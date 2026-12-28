//! Everything the statistics are made of, read at once and away from the game.
//!
//! Players and maps are places in their lists. Checkpoints are left out, so
//! that thousands of runs stay small.

use super::Reader;
use crate::game::sections::{Limits, expected};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Person {
    pub login: String,
    pub nickname: String,
    /// 0 when it was before Warden.
    pub first_seen: i64,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub uid: String,
    pub name: String,
    pub author: String,
    pub stars: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finish {
    pub map: usize,
    pub player: usize,
    pub time: u32,
    pub at: i64,
    /// The same moment on the clock of this machine.
    pub local: i64,
}

/// A run that did not reach the finish line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaveUp {
    pub map: usize,
    pub player: usize,
    pub at: i64,
    /// The last checkpoint reached.
    pub after: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeOn {
    pub map: usize,
    pub player: usize,
    pub driving: i64,
    pub watching: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visit {
    pub player: usize,
    pub joined_at: i64,
    pub left_at: i64,
    /// Arrival on the clock of this machine.
    pub local: i64,
    pub driving: i64,
    pub watching: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub read_at: i64,
    /// What to add to a time to read it on the clock of this machine.
    pub offset: i64,
    pub people: Vec<Person>,
    pub tracks: Vec<Track>,
    /// Oldest first.
    pub finishes: Vec<Finish>,
    pub gave_up: Vec<GaveUp>,
    pub time: Vec<TimeOn>,
    /// Map, player and score.
    pub ratings: Vec<(usize, usize, i64)>,
    /// Map, player and rank on tmrpg.com.
    pub rpg: Vec<(usize, usize, usize)>,
    /// How many section records each player holds.
    pub sections: BTreeMap<usize, usize>,
    /// Oldest first.
    pub visits: Vec<Visit>,
}

impl Reader {
    /// Slow: never in the main loop.
    pub fn facts(&self, now: i64, limits: &Limits) -> Facts {
        let mut facts = Facts { read_at: now, ..Facts::default() };
        facts.offset = self
            .one("SELECT CAST(strftime('%s', ?1, 'unixepoch', 'localtime') AS INTEGER)", [now], |r| r.get::<_, i64>(0))
            .map_or(0, |local| local - now);

        let (mut people, mut logins, mut tracks) = (HashMap::new(), HashMap::new(), HashMap::new());
        let all = self.list("SELECT id, login, nickname, first_seen, last_seen FROM players", [], |r| {
            let person = Person { login: r.get(1)?, nickname: r.get(2)?, first_seen: r.get(3)?, last_seen: r.get(4)? };
            Ok((r.get::<_, i64>(0)?, person))
        });
        for (id, person) in all {
            people.insert(id, facts.people.len());
            logins.insert(person.login.clone(), facts.people.len());
            facts.people.push(person);
        }
        let all = self.list("SELECT id, uid, name, author, stars FROM maps", [], |r| {
            let track = Track { uid: r.get(1)?, name: r.get(2)?, author: r.get(3)?, stars: r.get(4)? };
            Ok((r.get::<_, i64>(0)?, track))
        });
        for (id, track) in all {
            tracks.insert(id, facts.tracks.len());
            facts.tracks.push(track);
        }
        // The tables only name players and maps that exist.
        let who = |id: i64| people.get(&id).copied().unwrap_or_default();
        let which = |id: i64| tracks.get(&id).copied().unwrap_or_default();

        facts.finishes = self.list(
            "SELECT map_id, player_id, time, finished_at,
                    CAST(strftime('%s', finished_at, 'unixepoch', 'localtime') AS INTEGER)
             FROM runs ORDER BY finished_at, id",
            [],
            |r| {
                Ok(Finish {
                    map: which(r.get(0)?),
                    player: who(r.get(1)?),
                    time: r.get(2)?,
                    at: r.get(3)?,
                    local: r.get(4)?,
                })
            },
        );
        facts.gave_up =
            self.list("SELECT map_id, player_id, ended_at, length(checkpoints) / 4 FROM attempts", [], |r| {
                Ok(GaveUp {
                    map: which(r.get(0)?),
                    player: who(r.get(1)?),
                    at: r.get(2)?,
                    after: r.get::<_, i64>(3)? as usize,
                })
            });
        facts.time = self.list(
            "SELECT map_id, player_id, coalesce(sum(seconds) FILTER (WHERE mode = 1), 0),
                    coalesce(sum(seconds) FILTER (WHERE mode = 2), 0)
             FROM play_time GROUP BY map_id, player_id",
            [],
            |r| Ok(TimeOn { map: which(r.get(0)?), player: who(r.get(1)?), driving: r.get(2)?, watching: r.get(3)? }),
        );
        facts.ratings = self.list("SELECT map_id, player_id, score FROM ratings", [], |r| {
            Ok((which(r.get(0)?), who(r.get(1)?), r.get(2)?))
        });
        facts.rpg = self
            .list("SELECT map_id, login, rank FROM rpg_ranks", [], |r| {
                Ok((
                    which(r.get(0)?),
                    logins.get(&r.get::<_, String>(1)?).copied(),
                    r.get::<_, i64>(2)?.max(1) as usize,
                ))
            })
            .into_iter()
            .filter_map(|(map, player, rank)| Some((map, player?, rank)))
            .collect();
        facts.visits = self.list(
            "SELECT player_id, joined_at, left_at, CAST(strftime('%s', joined_at, 'unixepoch', 'localtime') AS INTEGER),
                    driving, watching
             FROM visits ORDER BY joined_at, id",
            [],
            |r| {
                Ok(Visit {
                    player: who(r.get(0)?),
                    joined_at: r.get(1)?,
                    left_at: r.get(2)?,
                    local: r.get(3)?,
                    driving: r.get(4)?,
                    watching: r.get(5)?,
                })
            },
        );
        for track in &facts.tracks {
            for login in self.section_holders(&track.uid, limits) {
                if let Some(&who) = logins.get(&login) {
                    *facts.sections.entry(who).or_default() += 1;
                }
            }
        }
        facts
    }

    /// Who has the best time of each section of a map.
    fn section_holders(&self, uid: &str, limits: &Limits) -> Vec<String> {
        let drives = self.drives(uid);
        let count = self
            .one("SELECT checkpoints FROM maps WHERE uid = ?1", [uid], |r| r.get::<_, Option<i64>>(0))
            .flatten()
            .map(|n| n as usize);
        let records = self.records(uid);
        let whole: Vec<&[u32]> =
            records.iter().map(|r| r.checkpoints.as_slice()).filter(|c| c.len() == count.unwrap_or(c.len())).collect();
        let judged = drives.judge(count, expected(&whole, limits).as_deref(), limits);
        judged.shown.chunk_by(|a, b| a.section == b.section).map(|s| drives.people[s[0].who].0.clone()).collect()
    }
}
