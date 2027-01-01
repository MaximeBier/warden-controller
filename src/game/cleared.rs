//! Tracks cleared: those where the time of a player on tmrpg.com is close enough to the world record.
//!
//! Nothing is won for good: with a better record, the track is there to clear again. The number of
//! a player counts one part of the site, on the tracks of all open servers. `/cleared` explains it.
//! The times driven here count too, as not every time of the site is known.

use super::{
    Action, Remote, Session,
    session::RemoteState,
    text::{self, color::HIGHLIGHT},
    windows::{OpenWindow, RECORDS_ICON, Row, Tab, button, cell},
};
use crate::{config::Ranking, store::OnSite};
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
    /// `time` is the one on the site, and `driven` the best one known here.
    fn new(
        part: Option<Ranking>,
        record: Option<u32>,
        rank: Option<usize>,
        time: Option<u32>,
        driven: Option<u32>,
    ) -> Self {
        let target = record.zip(part).map(|(record, part)| target(record, part));
        let own = time.into_iter().chain(driven).min();
        let percent = record.zip(own).map(|(record, own)| f64::from(record) * 100.0 / f64::from(own.max(1)));
        let enough = own.zip(target).map(|(own, target)| own <= target);
        let cleared = match rank {
            // Whatever the time is.
            Some(1) if enough.is_none() => Some(true),
            None if own.is_none() => Some(false),
            // They may have done better there.
            Some(_) if time.is_none() => enough.filter(|enough| *enough),
            _ => enough,
        };
        Self { target, own, percent, cleared }
    }
}

/// Seconds a number is kept: one is asked for with each message in the chat.
const TALLY_AGE: i64 = 60;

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
    /// How many tracks there are to clear, and on how many all times are known.
    pub tracks: usize,
    pub known: usize,
    /// Only those whose page on the site was read.
    pub chosen: bool,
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

    /// The page of a player tells all their times in the part of the site that is driven here.
    pub(super) fn read_pages(&mut self, login: &str) {
        if let Some(game) = self.part_here().filter(|_| self.settings.rpg) {
            let logins = self.accounts.of(login).into_iter().map(str::to_owned).collect();
            self.act(Action::ReadPages { game, logins });
        }
    }

    /// Of the current track, once its records are there.
    pub(super) fn clearing_here(&self, login: &str) -> Option<Clearing> {
        let board = self.board(Remote::Rpg)?;
        let (rank, time) = self.own(board, login).map(|(rank, r)| (rank, r.time)).unzip();
        let driven = self.own(&self.local, login).map(|(_, r)| r.time);
        Some(Clearing::new(self.part_here(), board.best().map(|r| r.time), rank, time, driven))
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
            let time = t.time.or(t.record.filter(|_| t.rank == Some(1)));
            Some((t.uid, (part, Clearing::new(part, t.record, t.rank, time, t.driven))))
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
        let mut records: Vec<Option<u32>> = facts.tracks.iter().map(|t| t.listed_record).collect();
        for r in facts.site.ranks.iter().filter(|r| r.rank == 1) {
            let record = &mut records[r.map as usize];
            *record = record.iter().copied().chain(r.time).min();
        }
        let targets: Vec<Option<u32>> =
            records.iter().zip(&parts).map(|(record, part)| Some(target((*record)?, (*part)?))).collect();
        let enough = |map: usize, time: u32| there[map] && targets[map].is_some_and(|target| time <= target);
        // Where a player did it here and there, or with several accounts, it counts once.
        let mut several: HashMap<&str, HashSet<usize>> = HashMap::new();
        for f in facts.finishes.iter().filter(|f| enough(f.map, f.time)) {
            several.entry(&facts.people[f.player].login).or_default().insert(f.map);
        }
        for (map, login, _) in facts.site.replays.iter().filter(|(map, _, time)| enough(*map, *time)) {
            several.entry(self.accounts.main(login)).or_default().insert(*map);
        }
        let mut cleared = vec![0; facts.site.people.len()];
        for r in facts.site.ranks.iter().filter(|r| there[r.map as usize]) {
            let map = r.map as usize;
            let cleared_it = match (r.time, targets[map]) {
                (Some(time), Some(target)) => time <= target,
                _ => r.rank == 1,
            };
            if !cleared_it {
                continue;
            }
            let accounts = self.accounts.of(&facts.site.people[r.who as usize].0);
            match several.get_mut(accounts[0]) {
                Some(maps) => drop(maps.insert(map)),
                None if accounts.len() == 1 => cleared[r.who as usize] += 1,
                None => drop(several.insert(accounts[0], HashSet::from([map]))),
            }
        }
        let people = facts.site.people.iter().zip(cleared).filter(|(_, cleared)| *cleared > 0);
        let mut players: Vec<Count> = people
            .map(|((login, nickname), cleared)| Count { login: login.clone(), nickname: nickname.clone(), cleared })
            .collect();
        players.extend(several.into_iter().map(|(main, maps)| {
            let known = facts.site.people.iter().find(|(login, _)| login == main);
            let nickname = known.map_or_else(|| self.nickname_of(main), |(_, nickname)| nickname.clone());
            Count { login: main.to_owned(), nickname, cleared: maps.len() }
        }));
        let mut known: HashSet<u32> =
            facts.site.ranks.iter().filter(|r| there[r.map as usize]).map(|r| r.map).collect();
        facts.site.ranks.iter().filter(|r| r.time.is_none()).for_each(|r| _ = known.remove(&r.map));
        let known = known.len();
        let tracks = there.iter().filter(|there| **there).count();
        // Until all times are known, only these players have their right number.
        let pages = facts.site.pages.iter().filter(|(game, _)| part.is_none_or(|part| part == *game));
        let whole: HashSet<&str> = pages.map(|(_, login)| self.accounts.main(login)).collect();
        let chosen = known < tracks && !whole.is_empty();
        if chosen {
            players.retain(|p| whole.contains(self.accounts.main(&p.login)));
        }
        players.sort_by(|a, b| b.cleared.cmp(&a.cleared).then_with(|| a.login.cmp(&b.login)));
        Counts { players, tracks, known, chosen }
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
        let (enough, slow) = (Some(100_000), Some(100_010));
        let rpg = |rank, time, driven| Clearing::new(Some(Ranking::Rpg), Some(90_000), rank, time, driven).cleared;
        assert_eq!([rpg(Some(2), enough, None), rpg(Some(2), slow, None)], [Some(true), Some(false)]);
        // The rank alone is known: only the first one is sure.
        assert_eq!([rpg(Some(1), None, None), rpg(Some(2), None, None)], [Some(true), None]);
        // A time driven here counts, but the one of the site may be better.
        assert_eq!([rpg(Some(2), None, enough), rpg(Some(2), None, slow)], [Some(true), None]);
        assert_eq!([rpg(Some(2), slow, enough), rpg(None, None, enough)], [Some(true), Some(true)]);
        assert_eq!([rpg(None, None, slow), rpg(None, None, None)], [Some(false), Some(false)]);
    }
}
