//! Tracks cleared: those where the time of a player on tmrpg.com is close enough to the world record.
//!
//! Nothing is won for good: with a better record, the track is there to clear again. The number of
//! a player counts one part of the site, on the tracks of all open servers. `/cleared` explains it.

use super::{
    Remote, Session,
    session::RemoteState,
    text::{self, color::HIGHLIGHT},
    windows::{OpenWindow, RECORDS_ICON, Row, Tab, button, cell},
};
use crate::{
    config::Ranking,
    store::{OnSite, Write},
};
use std::collections::{HashMap, HashSet};

const TITLE: &str = "Cleared tracks";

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

/// Seconds a number is kept: one is asked for with each message in the chat.
const TALLY_AGE: i64 = 60;
/// The preference of those who saw the page once.
pub(super) const SEEN: &str = "knows cleared";

/// The number of one player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tally {
    pub part: Ranking,
    pub cleared: usize,
    pub tracks: usize,
    /// Finished, but the time is not known yet.
    pub unknown: usize,
}

/// Those of the players who are here, with the time of the count.
pub(super) type Tallies = HashMap<String, (i64, Tally)>;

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

    /// The tracks of all open servers, with the part of the site that their server says.
    fn listed(&self) -> HashMap<String, Option<Ranking>> {
        let mut listed: HashMap<String, Option<Ranking>> = HashMap::new();
        for (key, part) in self.settings.open_servers.iter().filter(|(key, _)| *key != self.settings.key) {
            for uid in self.store.uids_of(key) {
                let known = listed.entry(uid).or_default();
                *known = known.or(*part);
            }
        }
        for map in &self.maps {
            let known = listed.entry(map.uid.clone()).or_default();
            *known = self.settings.ranking.or(*known);
        }
        listed
    }

    /// Of the tracks of all open servers that tmrpg.com has, by UID.
    fn all_clearings(&self, login: &str, records: bool) -> HashMap<String, (Option<Ranking>, Clearing)> {
        let listed = self.listed();
        let clearing = |t: OnSite| {
            let part = t.part.or(*listed.get(&t.uid)?);
            let own = if t.rank == Some(1) { t.record } else { t.time };
            // Without any rank, nobody finished it or nobody asked yet.
            Some((t.uid, (part, Clearing::new(part, t.record, own, t.rank))))
        };
        // The best account of the player comes last.
        let times = self.store.site_times(self.accounts.main(login), records);
        let mut all: HashMap<String, _> = times.into_iter().filter_map(clearing).collect();
        if let Some(here) = self.clearing_here(login) {
            let part = self.part_here().or_else(|| all.get(&self.map.uid).and_then(|(part, _)| *part));
            all.insert(self.map.uid.clone(), (part, here));
        }
        all
    }

    /// Of the tracks of this server that tmrpg.com has, by UID.
    pub(super) fn clearings(&self, login: &str) -> HashMap<String, Clearing> {
        let mut all = self.all_clearings(login, true);
        let mut here = HashMap::new();
        for map in &self.maps {
            if let Some((_, clearing)) = all.remove(&map.uid) {
                here.insert(map.uid.clone(), clearing);
            }
        }
        here
    }

    /// The number of a player, in the part of the site with the current track. Nothing without any
    /// track of it.
    pub(super) fn tally(&self, login: &str) -> Option<Tally> {
        if !self.settings.rpg {
            return None;
        }
        let fresh = |(at, tally): &(i64, Tally)| (self.now - at < TALLY_AGE).then_some(*tally);
        if let Some(tally) = self.tallies.borrow().get(login).and_then(fresh) {
            return Some(tally).filter(|t| t.tracks > 0);
        }
        let all = self.all_clearings(login, false);
        let here = all.get(&self.map.uid).and_then(|(part, _)| *part);
        let part = self.part_here().or(here).unwrap_or(Ranking::Rpg);
        let there: Vec<Option<bool>> = all.values().filter(|(p, _)| *p == Some(part)).map(|(_, c)| c.cleared).collect();
        let count = |wanted| there.iter().filter(|c| **c == wanted).count();
        let tally = Tally { part, cleared: count(Some(true)), tracks: there.len(), unknown: count(None) };
        self.tallies.borrow_mut().insert(login.to_owned(), (self.now, tally));
        Some(tally).filter(|t| t.tracks > 0)
    }

    /// Something changed: the next ones are counted again.
    pub(super) fn forget_tallies(&self) {
        self.tallies.borrow_mut().clear();
    }

    /// `/cleared`
    pub(super) fn cleared_window(&mut self, login: &str) {
        let tally = self.tally(login);
        let mut rows: Vec<Row> = Vec::new();
        let mut line = |text: String| rows.push(vec![cell(text)]);
        if let Some(t) = tally {
            line(format!("You have cleared {HIGHLIGHT}{} of {}$z$s {} tracks.", t.cleared, t.tracks, t.part.name()));
            if self.chat_is_routed() {
                line("This is the number before your name in the chat.".into());
            }
            line(String::new());
        }
        line("You clear a track when your time is close enough to the world record:".into());
        line("  RPG: 90% of the world record. For 10:00.00, you need 11:06.66 or faster.".into());
        line("  Mini RPG: 97% of the world record. For 1:00.00, you need 1:01.85 or faster.".into());
        if let Some(target) = self.clearing_here(login).and_then(|c| c.target) {
            line(format!("  This track: you need {HIGHLIGHT}{}$z$s or faster.", text::time(target)));
        }
        line(String::new());
        line("That is when your time counts towards the stars of the track on tmrpg.com.".into());
        line("Your number can go down: after a new world record, you may have to clear a track again.".into());
        line("All your times on tmrpg.com count, from any server.".into());
        if let Some(t) = tally.filter(|t| t.unknown > 0) {
            line(format!("Your number may still go up: your times on {} tracks are not loaded yet.", t.unknown));
        }
        let tab = |text: &str, command: &str| Tab { text: text.into(), command: command.into(), selected: false };
        let lines = rows.len();
        let window = OpenWindow::new(TITLE, RECORDS_ICON, &[1.0], rows)
            .wide()
            .actions(vec![tab("Tracks left to clear", "list notcleared"), tab("Leaderboard", "leaderboard cleared")])
            .rows_per_page(lines);
        self.open(login, window);
        self.has_seen_cleared(login);
    }

    fn has_seen_cleared(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login).filter(|p| !p.knows_cleared) else { return };
        player.knows_cleared = true;
        self.save(Write::Preference { login: login.into(), name: SEEN.into(), value: "yes".into() });
    }

    /// Once, for those who no longer see the welcome window.
    pub(super) fn present_cleared(&mut self, login: &str) {
        let wanted = self.players.get(login).is_some_and(|p| p.knows_commands && !p.knows_cleared);
        if wanted && self.tally(login).is_some() {
            self.cleared_window(login);
        }
    }

    /// For the welcome window.
    pub(super) fn cleared_in_words(&self, login: &str) -> Option<Row> {
        let t = self.tally(login)?;
        let what = match t.cleared {
            0 => "Clear a track: drive close to its world record".into(),
            n if self.chat_is_routed() => format!("{n} of {} tracks cleared: the number before your name", t.tracks),
            n => format!("You have cleared {n} of {} tracks. See what it means", t.tracks),
        };
        Some(vec![button("/cleared", "cleared"), cell(what)])
    }

    /// Of everybody, on the tracks of all open servers, in one part of the site or in both.
    pub(super) fn cleared_counts(&self, part: Option<Ranking>) -> Counts {
        let Some(facts) = &self.facts else { return Counts::default() };
        let listed = self.listed();
        let parts: Vec<Option<Ranking>> =
            facts.tracks.iter().map(|t| t.part.or(listed.get(&t.uid).copied().flatten())).collect();
        let counts = |map: usize| {
            let track = &facts.tracks[map];
            track.on_site && listed.contains_key(&track.uid) && part.is_none_or(|part| parts[map] == Some(part))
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
