//! Checkpoint times for the records of tmrpg.com, which come without any.
//!
//! The same run is often known elsewhere: on Dedimania, in the local records or
//! as a replay on TMX. It is the same one when the login and the time are both
//! equal. Dedimania keeps the runs driven in Rounds apart: they are asked for
//! once per map when records still lack checkpoints, and used for nothing else.
//! On TMX the login may be another account of the same player, which is
//! accepted when nobody else can be meant. TMX is asked for its list once per
//! map, which gives its best time too, then for the records somebody compares
//! with. What both answer is kept in the database.

use super::{
    Remote,
    compare::Target,
    records::{Leaderboard, Record},
    run::is_complete,
    session::{Action, RemoteState, Session},
};
use crate::store::Write;
use std::collections::HashMap;

/// Seconds between two questions, and after a failure.
const PAUSE: i64 = 3;
const LONG_PAUSE: i64 = 10 * 60;
/// A replay may be published later, so a failed search is done again.
const SEARCH_AGAIN: i64 = 7 * 24 * 3600;
/// A map that comes back sooner keeps the best time known.
const BEST_AGAIN: i64 = 3600;
/// Replays with exactly the time of the record, at most.
const MAX_READS: usize = 3;

/// A replay published on TMX.
#[derive(Debug, Clone, PartialEq)]
pub struct TmxReplay {
    pub id: i64,
    pub time: u32,
    pub driver: String,
}

/// A map published on TMX.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TmxTrack {
    pub id: i64,
    pub awards: i64,
}

/// What TMX knows of a map. Empty when it does not have it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmxMap {
    pub track: Option<TmxTrack>,
    pub replays: Vec<TmxReplay>,
}

/// A run read from a replay, on the right map and with the right time.
#[derive(Debug, Clone, PartialEq)]
pub struct TmxRun {
    pub login: String,
    pub checkpoints: Vec<u32>,
}

/// What is known about the current map.
#[derive(Debug, Default)]
pub(super) struct ReplaySearch {
    /// Checkpoints by login and time. Empty when TMX does not have them.
    known: HashMap<(String, u32), Vec<u32>>,
    list: Option<Vec<TmxReplay>>,
    /// The same list as records, once it is there.
    board: Option<Leaderboard>,
    /// Whether the records in Rounds may still be asked for.
    rounds_wanted: bool,
    pub track: Option<TmxTrack>,
    /// The best time of all, and whether to ask for it again.
    pub best: Option<u32>,
    best_is_old: bool,
    busy: bool,
}

/// Stands for the login of a record of TMX, which gives none.
fn login_of(replay: i64) -> String {
    format!("#{replay}")
}

impl ReplaySearch {
    pub fn board(&self) -> Option<&Leaderboard> {
        self.board.as_ref()
    }

    fn records(&self, list: &[TmxReplay]) -> Leaderboard {
        let record = |r: &TmxReplay| {
            let login = login_of(r.id);
            let checkpoints = self.known.get(&(login.clone(), r.time)).cloned().unwrap_or_default();
            Record { login, nickname: r.driver.clone(), time: r.time, set_at: r.id, checkpoints }
        };
        Leaderboard::new(list.iter().map(record).collect())
    }
}

impl Session {
    pub(super) fn new_replay_search(&mut self) {
        let known = self.store.replay_times(&self.map.uid, self.now - SEARCH_AGAIN).into_iter().collect();
        let (track, best, checked_at) = self.store.tmx(&self.map.uid).unwrap_or_default();
        let best_is_old = self.settings.tmx_replays && checked_at <= self.now - BEST_AGAIN;
        let rounds_wanted =
            self.settings.dedimania && self.store.rounds_read_at(&self.map.uid) <= self.now - SEARCH_AGAIN;
        self.replays = ReplaySearch { known, track, best, best_is_old, rounds_wanted, ..ReplaySearch::default() };
        // An old list still shows the records until the new one comes.
        if self.settings.tmx_replays && checked_at > 0 {
            let list = self.store.tmx_replays(&self.map.uid);
            self.replays.board = Some(self.replays.records(&list));
            self.replays.list = (!best_is_old).then_some(list);
        }
    }

    /// Gives the RPG records the checkpoints of the same runs found elsewhere.
    pub(super) fn complete_rpg_records(&mut self) {
        let Some(rpg) = self.board(Remote::Rpg) else { return };
        let boards = [Some(&self.local), self.board(Remote::Dedimania)];
        let same_run = |r: &Record| {
            let elsewhere = boards.iter().flatten().filter_map(|b| b.of(&r.login)).map(|(_, other)| other);
            let known = self.replays.known.get(&(r.login.clone(), r.time));
            elsewhere
                .filter(|other| other.time == r.time)
                .map(|other| &other.checkpoints)
                .chain(known)
                .find(|c| is_complete(c, r.time, self.map.checkpoints))
                .map(|c| (r.login.clone(), c.clone()))
        };
        let found: Vec<_> = rpg.all().iter().filter(|r| r.checkpoints.is_empty()).filter_map(same_run).collect();
        if let Some(RemoteState::Ready { board, .. }) = self.remote.get_mut(&Remote::Rpg) {
            for (login, checkpoints) in found {
                board.complete(&login, checkpoints);
            }
        }
    }

    /// The record this player compares with, when TMX may have its checkpoints.
    fn wanted_replay(&self, login: &str, target: Target) -> Option<(String, u32)> {
        let board = match target.tmx_rank() {
            Some(_) => self.replays.board(),
            None => self.board(Remote::Rpg),
        };
        let board = board.filter(|_| self.settings.tmx_replays)?;
        let rank = target.tmx_rank().or_else(|| target.rpg_rank(board, login))?;
        let record = board.all().get(rank - 1)?;
        let run = (record.login.clone(), record.time);
        (record.checkpoints.is_empty() && !self.replays.known.contains_key(&run)).then_some(run)
    }

    fn wants_list(&self, target: Target) -> bool {
        self.settings.tmx_replays && target.tmx_rank().is_some() && self.replays.list.is_none()
    }

    /// Whether TMX did not answer the last time.
    pub(super) fn tmx_failed(&self) -> bool {
        self.no_replay_before > self.now + PAUSE
    }

    /// Whether the checkpoints of that record may still come within seconds.
    pub(super) fn may_come(&self, login: &str, target: Target) -> bool {
        // After a failure, TMX is left alone for longer.
        let answers = !self.tmx_failed();
        target.asks_rpg() && matches!(self.remote.get(&Remote::Rpg), Some(RemoteState::Waiting | RemoteState::Loading))
            || answers && (self.wants_list(target) || self.wanted_replay(login, target).is_some())
    }

    /// Why an RPG record has no checkpoints, for the log.
    pub(super) fn why_not_rpg(&self, rank: usize) -> String {
        let board = match self.remote.get(&Remote::Rpg) {
            None => return "no RPG records on this server".into(),
            Some(RemoteState::Waiting | RemoteState::Loading) => return "RPG records are not there yet".into(),
            Some(RemoteState::Failed) => return "tmrpg.com did not answer".into(),
            Some(RemoteState::UnknownMap) => return "tmrpg.com does not know the map".into(),
            Some(RemoteState::Ready { board, .. }) => board,
        };
        let Some(record) = board.all().get(rank - 1) else { return "no RPG record at this rank".into() };
        let run = format!("{} in {}", record.login, record.time);
        match (self.replays.known.get(&(record.login.clone(), record.time)), &self.replays.list) {
            (Some(times), _) if times.is_empty() => format!("TMX has no usable replay of {run}"),
            (Some(times), _) => {
                format!("the replay of {run} has {} checkpoints, not {:?}", times.len(), self.map.checkpoints)
            }
            (None, Some(_)) => format!("the replay of {run} was not read"),
            (None, None) => format!("TMX was not asked for {run}, or did not answer"),
        }
    }

    /// Called every second. Asks TMX one thing, if there is one to ask.
    pub(super) fn search_replays(&mut self) {
        // Dedimania comes first: it answers for many records at once.
        let dedimania = self.remote.get(&Remote::Dedimania);
        if self.replays.busy
            || self.players.is_empty()
            || self.now < self.no_replay_before
            || matches!(dedimania, Some(RemoteState::Waiting | RemoteState::Loading))
        {
            return;
        }
        let wanted = self.players.values().find_map(|p| self.wanted_replay(&p.login, p.target));
        let uid = self.map.uid.clone();
        // Not between two maps: the answer to an old map must not come last.
        if self.replays.rounds_wanted
            && self.racing
            && self.board(Remote::Rpg).is_some_and(|b| b.all().iter().any(|r| r.checkpoints.is_empty()))
        {
            self.replays.rounds_wanted = false;
            self.replays.busy = true;
            return self.act(Action::LoadRounds(self.map.clone()));
        }
        if self.replays.list.is_none()
            && (wanted.is_some()
                || self.replays.best_is_old
                || self.players.values().any(|p| self.wants_list(p.target)))
        {
            self.replays.busy = true;
            return self.act(Action::ListReplays { uid });
        }
        let (Some((login, time)), Some(list)) = (wanted, &self.replays.list) else { return };
        let this_one = |r: &&TmxReplay| login == login_of(r.id);
        let ids: Vec<i64> = list
            .iter()
            .filter(|r| r.time == time && (!login.starts_with('#') || this_one(r)))
            .map(|r| r.id)
            .take(MAX_READS)
            .collect();
        if ids.is_empty() {
            tracing::info!("TMX has no replay in {time} on {uid}, the time of {login} on tmrpg.com");
            return self.replay_found(uid, login, time, Vec::new());
        }
        self.replays.busy = true;
        self.act(Action::ReadReplay { uid, login, time, ids });
    }

    pub(super) fn replays_listed(&mut self, uid: &str, result: Result<TmxMap, String>) {
        let pause = if result.is_ok() { PAUSE } else { LONG_PAUSE };
        self.no_replay_before = self.now + pause;
        if let Err(e) = &result {
            tracing::warn!("TMX replays unavailable: {e}");
        }
        if uid == self.map.uid {
            self.replays.busy = false;
            if let Ok(TmxMap { track, replays: list }) = result {
                let best = list.iter().map(|r| r.time).min();
                self.save(Write::Tmx { uid: uid.into(), track, replays: list.clone(), at: self.now });
                self.replays.best_is_old = false;
                self.replays.track = track;
                self.replays.board = Some(self.replays.records(&list));
                self.replays.list = Some(list);
                if self.replays.best != best {
                    self.replays.best = best;
                    self.refresh_records_panels();
                }
            }
            self.tell_waiting();
        }
    }

    /// Keeps the runs that are records on tmrpg.com too.
    pub(super) fn rounds_loaded(&mut self, uid: &str, result: Result<Vec<Record>, String>) {
        if uid != self.map.uid {
            return;
        }
        self.replays.busy = false;
        let rounds = match result {
            Ok(records) => records,
            Err(e) => return tracing::warn!("Rounds records of Dedimania unavailable: {e}"),
        };
        self.save(Write::RoundsRead { uid: uid.into(), at: self.now });
        let rpg = self.board(Remote::Rpg).map_or(&[][..], |b| b.all());
        let count = |all: &[Record]| all.iter().filter(|r| !r.checkpoints.is_empty()).count();
        let (total, before) = (rpg.len(), count(rpg));
        let found: Vec<_> = rounds
            .into_iter()
            .filter(|run| is_complete(&run.checkpoints, run.time, self.map.checkpoints))
            .filter(|run| rpg.iter().any(|r| r.checkpoints.is_empty() && r.login == run.login && r.time == run.time))
            .collect();
        for run in found {
            self.replay_found(uid.to_owned(), run.login, run.time, run.checkpoints);
        }
        let after = self.board(Remote::Rpg).map_or(0, |b| count(b.all()));
        tracing::info!("RPG records of {uid} with checkpoints: {before} of {total}, now {after}");
    }

    pub(super) fn replay_read(&mut self, uid: String, login: String, time: u32, result: Result<Vec<TmxRun>, String>) {
        if uid == self.map.uid {
            self.replays.busy = false;
        }
        match result {
            Ok(runs) => {
                let checkpoints = self.choose_run(&uid, &login, time, runs);
                self.no_replay_before = self.now + PAUSE;
                self.replay_found(uid, login, time, checkpoints);
            }
            Err(e) => {
                tracing::warn!("TMX replay unavailable: {e}");
                self.no_replay_before = self.now + LONG_PAUSE;
                self.tell_waiting();
            }
        }
    }

    fn choose_run(&self, uid: &str, login: &str, time: u32, runs: Vec<TmxRun>) -> Vec<u32> {
        let same = |other: &str| other.eq_ignore_ascii_case(login);
        if let Some(run) = runs.iter().find(|r| same(&r.login)) {
            return run.checkpoints.clone();
        }
        let [run] = &runs[..] else { return Vec::new() };
        // Asked for by its number: whoever drove it.
        if login.starts_with('#') {
            return run.checkpoints.clone();
        }
        let records = self.board(Remote::Rpg).filter(|_| uid == self.map.uid).map_or(&[][..], |b| b.all());
        let only_record = records.iter().filter(|r| r.time == time).count() == 1;
        let only_replay = self.replays.list.iter().flatten().filter(|r| r.time == time).count() == 1;
        let somebody_else = records.iter().any(|r| r.login.eq_ignore_ascii_case(&run.login));
        let accepted = only_record && only_replay && !somebody_else;
        let verdict = if accepted { "accepted" } else { "refused" };
        tracing::info!("the replay of {} in {time} on {uid} is {verdict} for {login}", run.login);
        if accepted { run.checkpoints.clone() } else { Vec::new() }
    }

    /// Tells those whose search is over, whatever it gave.
    pub(super) fn tell_waiting(&mut self) {
        self.refresh_all_compare();
        for login in self.logins() {
            let player = &self.players[&login];
            if player.awaits_replay && !self.may_come(&login, player.target) {
                self.players.get_mut(&login).unwrap().awaits_replay = false;
                self.tell_reference(&login);
            }
        }
    }

    fn replay_found(&mut self, uid: String, login: String, time: u32, checkpoints: Vec<u32>) {
        self.save(Write::ReplayTimes {
            uid: uid.clone(),
            login: login.clone(),
            time,
            checkpoints: checkpoints.clone(),
            at: self.now,
        });
        if uid == self.map.uid {
            if let Some(board) = self.replays.board.as_mut().filter(|_| login.starts_with('#')) {
                board.complete(&login, checkpoints.clone());
            }
            self.replays.known.insert((login, time), checkpoints);
            self.complete_rpg_records();
            self.tell_waiting();
        }
    }
}
