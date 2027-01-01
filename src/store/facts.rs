//! Everything the statistics are made of, read at once and away from the game.
//!
//! Players and maps are places in their lists. Checkpoints are left out, so
//! that thousands of runs stay small.

use super::Reader;
use crate::{
    config::Ranking,
    game::sections::{Limits, expected},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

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
    /// tmrpg.com has it, in this part.
    pub on_site: bool,
    pub part: Option<Ranking>,
    /// The world record, from the page of a player, unless the ranks were read since.
    pub listed_record: Option<u32>,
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
    pub server: usize,
    pub player: usize,
    pub joined_at: i64,
    pub left_at: i64,
    /// Arrival on the clock of this machine.
    pub local: i64,
    pub driving: i64,
    pub watching: i64,
}

/// Somebody's place on a map at tmrpg.com.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteRank {
    pub map: u32,
    pub who: u32,
    pub rank: u32,
    /// Unknown when it was read before times were kept.
    pub time: Option<u32>,
}

/// The ranks of tmrpg.com. Most of these players never came here.
#[derive(Debug, Default, PartialEq)]
pub struct Site {
    /// Login and nickname.
    pub people: Vec<(String, String)>,
    pub ranks: Vec<SiteRank>,
    /// Map, login and best known replay of those whose time is not known.
    pub replays: Vec<(usize, String, u32)>,
    /// The players whose page was read.
    pub pages: Vec<(Ranking, String)>,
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
    /// Everybody on tmrpg.com, on the tracks whose ranks were read.
    pub site: Arc<Site>,
    /// Map, player and rank on tmrpg.com, for those who came here.
    pub rpg: Vec<(usize, usize, usize)>,
    /// Map and player of each section record.
    pub sections: Vec<(usize, usize)>,
    /// Their short names.
    pub servers: Vec<String>,
    /// Oldest first.
    pub visits: Vec<Visit>,
    /// Server, player and number of visits before Warden.
    pub visits_before: Vec<(usize, usize, usize)>,
}

impl Facts {
    /// What concerns these tracks, and the visits of one server. Everybody keeps
    /// their place, but those who were never there lose their dates.
    pub fn only(&self, uids: &HashSet<&str>, server: &str) -> Facts {
        let on: Vec<bool> = self.tracks.iter().map(|t| uids.contains(t.uid.as_str())).collect();
        let place = self.servers.iter().position(|s| s == server);
        fn keep<T: Clone>(all: &[T], there: impl Fn(&T) -> bool) -> Vec<T> {
            all.iter().filter(|x| there(x)).cloned().collect()
        }
        let mut facts = Facts {
            read_at: self.read_at,
            offset: self.offset,
            people: self.people.clone(),
            tracks: self.tracks.clone(),
            finishes: keep(&self.finishes, |f| on[f.map]),
            gave_up: keep(&self.gave_up, |g| on[g.map]),
            time: keep(&self.time, |t| on[t.map]),
            ratings: keep(&self.ratings, |r| on[r.0]),
            site: self.site.clone(),
            rpg: keep(&self.rpg, |r| on[r.0]),
            sections: keep(&self.sections, |s| on[s.0]),
            servers: self.servers.clone(),
            visits: keep(&self.visits, |v| Some(v.server) == place),
            visits_before: keep(&self.visits_before, |v| Some(v.0) == place),
        };
        let mut came = vec![false; facts.people.len()];
        let players = facts.finishes.iter().map(|f| f.player).chain(facts.time.iter().map(|t| t.player));
        let visitors = facts.visits.iter().map(|v| v.player).chain(facts.visits_before.iter().map(|v| v.1));
        players.chain(visitors).for_each(|p| came[p] = true);
        for (person, _) in facts.people.iter_mut().zip(came).filter(|(_, came)| !came) {
            (person.first_seen, person.last_seen) = (0, 0);
        }
        facts
    }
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
        // Several accounts are one person, with the name of the main one.
        let accounts = self.accounts();
        for (id, person) in all {
            let main = accounts.main(&person.login).to_owned();
            let place = *logins.entry(main.clone()).or_insert(facts.people.len());
            if place == facts.people.len() {
                facts.people.push(Person { login: main, nickname: person.nickname.clone(), ..Person::default() });
            }
            people.insert(id, place);
            logins.insert(person.login.clone(), place);
            let known = &mut facts.people[place];
            if known.login == person.login {
                known.nickname = person.nickname;
            }
            // One that never came says nothing.
            if person.first_seen.max(person.last_seen) > 0 {
                let alone = known.first_seen.max(known.last_seen) == 0;
                known.first_seen = if alone { person.first_seen } else { known.first_seen.min(person.first_seen) };
                known.last_seen = known.last_seen.max(person.last_seen);
            }
        }
        let all =
            self.list("SELECT id, uid, name, author, stars, on_tmrpg IS 1, part, listed_record FROM maps", [], |r| {
                let track = Track {
                    uid: r.get(1)?,
                    name: r.get(2)?,
                    author: r.get(3)?,
                    stars: r.get(4)?,
                    on_site: r.get(5)?,
                    part: r.get::<_, Option<String>>(6)?.as_deref().and_then(Ranking::from_key),
                    listed_record: r.get(7)?,
                };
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
        // Those who came here have their newest nickname.
        let mut nicknames: HashMap<String, String> = self
            .list("SELECT login, nickname FROM site_ranking", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .into_iter()
            .chain(facts.people.iter().map(|p| (p.login.clone(), p.nickname.clone())))
            .collect();
        let mut site = Site::default();
        let mut places: HashMap<String, u32> = HashMap::new();
        site.ranks = self.list("SELECT map_id, login, rank, time FROM rpg_ranks", [], |r| {
            let login = r.get_ref(1)?.as_str()?;
            let person = match places.get(login) {
                Some(person) => *person,
                None => {
                    let person = site.people.len() as u32;
                    let nickname = nicknames.remove(login).unwrap_or_else(|| login.to_owned());
                    site.people.push((login.to_owned(), nickname));
                    places.insert(login.to_owned(), person);
                    person
                }
            };
            let (map, rank) = (which(r.get(0)?) as u32, r.get::<_, i64>(2)?.max(1) as u32);
            Ok(SiteRank { map, who: person, rank, time: r.get(3)? })
        });
        site.replays = self.list(
            "SELECT r.map_id, r.login, min(t.time) FROM (SELECT map_id, login, time FROM site_replays
                 UNION ALL SELECT map_id, login, time FROM replay_times) t JOIN rpg_ranks r USING (map_id, login)
             WHERE r.time IS NULL GROUP BY r.map_id, r.login",
            [],
            |r| Ok((which(r.get(0)?), r.get(1)?, r.get(2)?)),
        );
        let pages = self.list("SELECT game, login FROM site_pages WHERE read_at > 0", [], |r| {
            Ok((Ranking::from_key(&r.get::<_, String>(0)?), r.get(1)?))
        });
        site.pages = pages.into_iter().filter_map(|(game, login)| Some((game?, login))).collect();
        let known: Vec<Option<usize>> = site.people.iter().map(|(login, _)| logins.get(login).copied()).collect();
        let ranks = site.ranks.iter();
        facts.rpg = ranks.filter_map(|r| Some((r.map as usize, known[r.who as usize]?, r.rank as usize))).collect();
        if !accounts.is_empty() {
            facts.rpg.sort_unstable();
            facts.rpg.dedup_by_key(|(map, who, _)| (*map, *who));
        }
        facts.site = Arc::new(site);
        let servers = self.list("SELECT id, key FROM servers", [], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)));
        let (numbers, names): (Vec<i64>, Vec<String>) = servers.into_iter().unzip();
        facts.servers = names;
        let place = |server: i64| numbers.iter().position(|&n| n == server).unwrap_or_default();
        facts.visits_before = self.list("SELECT server_id, player_id, visits FROM visits_before", [], |r| {
            Ok((place(r.get(0)?), who(r.get(1)?), r.get::<_, i64>(2)? as usize))
        });
        facts.visits = self.list(
            "SELECT player_id, joined_at, left_at, CAST(strftime('%s', joined_at, 'unixepoch', 'localtime') AS INTEGER),
                    driving, watching, server_id
             FROM visits ORDER BY joined_at, id",
            [],
            |r| {
                Ok(Visit {
                    server: place(r.get(6)?),
                    player: who(r.get(0)?),
                    joined_at: r.get(1)?,
                    left_at: r.get(2)?,
                    local: r.get(3)?,
                    driving: r.get(4)?,
                    watching: r.get(5)?,
                })
            },
        );
        for (map, track) in facts.tracks.iter().enumerate() {
            for login in self.section_holders(&track.uid, limits) {
                if let Some(&who) = logins.get(&login) {
                    facts.sections.push((map, who));
                }
            }
        }
        facts
    }

    /// Who has the best time of each section of a map, on all its routes. Where some begin alike,
    /// their sections count once.
    fn section_holders(&self, uid: &str, limits: &Limits) -> Vec<String> {
        let drives = self.drives(uid);
        let count = self
            .one("SELECT checkpoints FROM maps WHERE uid = ?1", [uid], |r| r.get::<_, Option<i64>>(0))
            .flatten()
            .map(|n| n as usize);
        let records = self.records(uid);
        let whole: Vec<&[u32]> =
            records.iter().map(|r| r.checkpoints.as_slice()).filter(|c| c.len() == count.unwrap_or(c.len())).collect();
        let expected = expected(&whole, limits);
        let mut holders = Vec::new();
        for route in 0..drives.routes.len().max(1) {
            let judged = drives.judge(route, count, expected.as_deref(), limits, &[]);
            let firsts = judged.shown.chunk_by(|a, b| a.section == b.section).map(|s| &s[0]);
            let own = firsts.filter(|t| drives.place(route, t.section).route == route);
            holders.extend(own.map(|t| drives.people[t.who].0.clone()));
        }
        holders
    }
}
