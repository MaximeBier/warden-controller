//! Tracks cleared: those where the time of a player on tmrpg.com is close enough to the world record.
//!
//! Nothing is won for good: with a better record, the track is there to clear again.

use super::{Remote, Session, session::RemoteState};
use crate::{config::Ranking, store::OnSite};
use std::collections::{HashMap, HashSet};

/// The record in percent of the time of a player, as tmrpg.com counts it.
fn needed(part: Ranking) -> u64 {
    match part {
        Ranking::Rpg => 90,
        Ranking::Mini => 97,
    }
}

/// The slowest time that clears a track. The game counts in hundredths.
fn target(record: u32, part: Ranking) -> u32 {
    let time = u64::from(record) * 100 / needed(part);
    u32::try_from(time / 10 * 10).unwrap_or(u32::MAX)
}

/// How far a player is on a track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Clearing {
    /// The time to beat, when it is known.
    pub target: Option<u32>,
    pub own: Option<u32>,
    /// The record in percent of their time.
    pub percent: Option<f64>,
    /// Nothing while it is not known.
    pub cleared: Option<bool>,
}

impl Clearing {
    /// `rank` is the one of the player, if they have one.
    fn new(part: Option<Ranking>, record: Option<u32>, own: Option<u32>, rank: Option<usize>) -> Self {
        let target = record.zip(part).map(|(record, part)| target(record, part));
        let percent = record.zip(own).map(|(record, own)| f64::from(record) * 100.0 / f64::from(own.max(1)));
        let cleared = match rank {
            None => Some(false),
            // Whatever the time is.
            Some(1) => Some(true),
            Some(_) => own.zip(target).map(|(own, target)| own <= target),
        };
        Self { target, own, percent, cleared }
    }
}

/// How many tracks somebody cleared.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Count {
    pub login: String,
    pub nickname: String,
    pub cleared: usize,
}

/// Those of everybody on tmrpg.com.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Counts {
    pub players: Vec<Count>,
    /// How many tracks there are to clear, and on how many the times are known.
    pub tracks: usize,
    pub known: usize,
}

impl Session {
    /// The part of the site with the current track.
    pub(super) fn part_here(&self) -> Option<Ranking> {
        let part = match self.remote.get(&Remote::Rpg) {
            Some(RemoteState::Ready { part, .. }) => *part,
            _ => None,
        };
        part.or(self.settings.ranking)
    }

    /// Of the current track, once its records are there.
    pub(super) fn clearing_here(&self, login: &str) -> Option<Clearing> {
        let board = self.board(Remote::Rpg)?;
        let (rank, own) = self.own(board, login).map(|(rank, r)| (rank, r.time)).unzip();
        Some(Clearing::new(self.part_here(), board.best().map(|r| r.time), own, rank))
    }

    /// Of the tracks of this server that tmrpg.com has, by UID.
    pub(super) fn clearings(&self, login: &str) -> HashMap<String, Clearing> {
        let clearing = |t: OnSite| {
            let own = if t.rank == Some(1) { t.record } else { t.time };
            // Without any rank, nobody finished it or nobody asked yet.
            let clearing = Clearing::new(t.part.or(self.settings.ranking), t.record, own, t.rank);
            (t.uid, clearing)
        };
        // The best account of the player comes last.
        let times = self.store.site_times(self.accounts.main(login));
        let mut all: HashMap<String, Clearing> = times.into_iter().map(clearing).collect();
        if let Some(here) = self.clearing_here(login) {
            all.insert(self.map.uid.clone(), here);
        }
        let mut here = HashMap::new();
        for map in &self.maps {
            if let Some(clearing) = all.remove(&map.uid) {
                here.insert(map.uid.clone(), clearing);
            }
        }
        here
    }

    /// Of everybody, on the tracks of this server or on all of them, in one part of the site or in both.
    pub(super) fn cleared_counts(&self, all: bool, part: Option<Ranking>) -> Counts {
        let Some(facts) = &self.facts else { return Counts::default() };
        let here: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        let parts: Vec<Option<Ranking>> = facts
            .tracks
            .iter()
            .map(|t| t.part.or(self.settings.ranking.filter(|_| here.contains(t.uid.as_str()))))
            .collect();
        let counts = |map: usize| {
            let track = &facts.tracks[map];
            track.on_site
                && (all || here.contains(track.uid.as_str()))
                && part.is_none_or(|part| parts[map] == Some(part))
        };
        let there: Vec<bool> = (0..facts.tracks.len()).map(counts).collect();
        let mut targets: Vec<Option<u32>> = vec![None; facts.tracks.len()];
        for r in facts.site.ranks.iter().filter(|r| r.rank == 1) {
            targets[r.map as usize] = r.time.zip(parts[r.map as usize]).map(|(time, part)| target(time, part));
        }
        let mut cleared = vec![0; facts.site.people.len()];
        // Where several accounts of a player did it, it counts once.
        let mut linked: HashMap<&str, HashSet<u32>> = HashMap::new();
        for r in facts.site.ranks.iter().filter(|r| there[r.map as usize]) {
            let enough = r.time.zip(targets[r.map as usize]).is_some_and(|(time, target)| time <= target);
            if r.rank > 1 && !enough {
                continue;
            }
            let login = &facts.site.people[r.who as usize].0;
            match self.accounts.of(login).as_slice() {
                [_] => cleared[r.who as usize] += 1,
                accounts => drop(linked.entry(accounts[0]).or_default().insert(r.map)),
            }
        }
        let people = facts.site.people.iter().zip(cleared).filter(|(_, cleared)| *cleared > 0);
        let mut players: Vec<Count> = people
            .map(|((login, nickname), cleared)| Count { login: login.clone(), nickname: nickname.clone(), cleared })
            .collect();
        players.extend(linked.into_iter().map(|(main, maps)| {
            let known = facts.site.people.iter().find(|(login, _)| login == main);
            let nickname = known.map_or_else(|| self.nickname_of(main), |(_, nickname)| nickname.clone());
            Count { login: main.to_owned(), nickname, cleared: maps.len() }
        }));
        players.sort_by(|a, b| b.cleared.cmp(&a.cleared).then_with(|| a.login.cmp(&b.login)));
        let known = targets.iter().zip(&there).filter(|(target, there)| **there && target.is_some()).count();
        Counts { players, tracks: there.iter().filter(|there| **there).count(), known }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_cleared_at_the_percentage_of_its_part() {
        // 60 s / 0.97 = 61.855 s, and 10 min / 0.9 = 11:06.666.
        assert_eq!(target(60_000, Ranking::Mini), 61_850);
        assert_eq!(target(600_000, Ranking::Rpg), 666_660);
        assert_eq!(target(90_000, Ranking::Rpg), 100_000);
        let rpg = |own, rank| Clearing::new(Some(Ranking::Rpg), Some(90_000), own, rank).cleared;
        assert_eq!([rpg(Some(100_000), Some(2)), rpg(Some(100_010), Some(2))], [Some(true), Some(false)]);
        // The rank alone is known: only the first one is sure.
        assert_eq!([rpg(None, Some(1)), rpg(None, Some(2)), rpg(None, None)], [Some(true), None, Some(false)]);
    }
}
