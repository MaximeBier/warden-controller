//! Checkpoint times for the records of tmrpg.com, which come without any.
//!
//! The same run is often known elsewhere: on Dedimania, in the local records or
//! as a replay on TMX. It is the same one when the login and the time are both
//! equal. On TMX the login may be another account of the same player, which is
//! accepted when nobody else can be meant. TMX is asked for its list once per map, which gives its best
//! time too, then for the records somebody compares with. What it answers is kept in the database.

use super::{
    Remote,
    compare::Target,
    records::Record,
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
    /// The best time of all, and whether to ask for it again.
    pub best: Option<u32>,
    best_is_old: bool,
    busy: bool,
}

impl Session {
    pub(super) fn new_replay_search(&mut self) {
        let known = self.store.replay_times(&self.map.uid, self.now - SEARCH_AGAIN).into_iter().collect();
        let (best, checked_at) = self.store.tmx_best(&self.map.uid).unwrap_or_default();
        let best_is_old = self.settings.tmx_replays && checked_at <= self.now - BEST_AGAIN;
        self.replays = ReplaySearch { known, best, best_is_old, ..ReplaySearch::default() };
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

    /// The RPG record this player compares with, when TMX may have its checkpoints.
    fn wanted_replay(&self, login: &str, target: Target) -> Option<(String, u32)> {
        let board = self.board(Remote::Rpg).filter(|_| self.settings.tmx_replays)?;
        let rank = target.rpg_rank(board, login)?;
        let record = board.all().get(rank - 1)?;
        let run = (record.login.clone(), record.time);
        (record.checkpoints.is_empty() && !self.replays.known.contains_key(&run)).then_some(run)
    }

    /// Whether the checkpoints of that RPG record may still come within seconds.
    pub(super) fn may_come(&self, login: &str, target: Target) -> bool {
        // After a failure, TMX is left alone for longer.
        let answers = self.no_replay_before <= self.now + PAUSE;
        target.asks_rpg() && matches!(self.remote.get(&Remote::Rpg), Some(RemoteState::Waiting | RemoteState::Loading))
            || answers && self.wanted_replay(login, target).is_some()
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
        if self.replays.list.is_none() && (wanted.is_some() || self.replays.best_is_old) {
            self.replays.busy = true;
            return self.act(Action::ListReplays { uid });
        }
        let (Some((login, time)), Some(list)) = (wanted, &self.replays.list) else { return };
        let ids: Vec<i64> = list.iter().filter(|r| r.time == time).map(|r| r.id).take(MAX_READS).collect();
        if ids.is_empty() {
            tracing::info!("TMX has no replay in {time} on {uid}, the time of {login} on tmrpg.com");
            return self.replay_found(uid, login, time, Vec::new());
        }
        self.replays.busy = true;
        self.act(Action::ReadReplay { uid, login, time, ids });
    }

    pub(super) fn replays_listed(&mut self, uid: &str, result: Result<Vec<TmxReplay>, String>) {
        let pause = if result.is_ok() { PAUSE } else { LONG_PAUSE };
        self.no_replay_before = self.now + pause;
        if let Err(e) = &result {
            tracing::warn!("TMX replays unavailable: {e}");
        }
        if uid == self.map.uid {
            self.replays.busy = false;
            if let Ok(list) = result {
                let best = list.iter().map(|r| r.time).min();
                self.save(Write::TmxBest { uid: uid.into(), time: best, at: self.now });
                self.replays.best_is_old = false;
                self.replays.list = Some(list);
                if self.replays.best != best {
                    self.replays.best = best;
                    self.refresh_records_panels();
                }
            }
            self.tell_waiting();
        }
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
            self.replays.known.insert((login, time), checkpoints);
            self.complete_rpg_records();
            self.tell_waiting();
        }
    }
}
