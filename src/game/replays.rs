//! Checkpoint times for the records of tmrpg.com, which come without any.
//!
//! The same run is often known elsewhere: on Dedimania, in the local records or
//! as a replay on TMX. It is the same one only when the login and the time are
//! both equal. TMX is asked for the records somebody compares with, one at a
//! time, and what it answers is kept in the database.

use super::{
    Remote,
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
/// Replays with exactly the time of the record, at most.
const MAX_READS: usize = 3;

/// A replay published on TMX.
#[derive(Debug, Clone, PartialEq)]
pub struct TmxReplay {
    pub id: i64,
    pub time: u32,
}

/// What is known about the current map.
#[derive(Debug, Default)]
pub(super) struct ReplaySearch {
    /// Checkpoints by login and time. Empty when TMX does not have them.
    known: HashMap<(String, u32), Vec<u32>>,
    list: Option<Vec<TmxReplay>>,
    busy: bool,
}

impl Session {
    pub(super) fn new_replay_search(&mut self) {
        let known = self.store.replay_times(&self.map.uid, self.now - SEARCH_AGAIN).into_iter().collect();
        self.replays = ReplaySearch { known, ..ReplaySearch::default() };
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
    pub(super) fn wanted_replay(&self, login: &str) -> Option<(String, u32)> {
        let board = self.board(Remote::Rpg).filter(|_| self.settings.tmx_replays)?;
        let rank = self.players.get(login)?.target.rpg_rank(board, login)?;
        let record = board.all().get(rank - 1)?;
        let run = (record.login.clone(), record.time);
        (record.checkpoints.is_empty() && !self.replays.known.contains_key(&run)).then_some(run)
    }

    /// Whether TMX can be asked within seconds, so not after a failure.
    pub(super) fn tmx_answers(&self) -> bool {
        self.no_replay_before <= self.now + PAUSE
    }

    /// Called every second. Asks TMX one thing, if there is one to ask.
    pub(super) fn search_replays(&mut self) {
        // Dedimania comes first: it answers for many records at once.
        let dedimania = self.remote.get(&Remote::Dedimania);
        if self.replays.busy
            || self.now < self.no_replay_before
            || matches!(dedimania, Some(RemoteState::Waiting | RemoteState::Loading))
        {
            return;
        }
        let Some((login, time)) = self.players.keys().find_map(|login| self.wanted_replay(login)) else { return };
        let uid = self.map.uid.clone();
        let Some(list) = &self.replays.list else {
            self.replays.busy = true;
            return self.act(Action::ListReplays { uid });
        };
        let ids: Vec<i64> = list.iter().filter(|r| r.time == time).map(|r| r.id).take(MAX_READS).collect();
        if ids.is_empty() {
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
            self.replays.list = result.ok();
            if self.replays.list.is_none() {
                self.replays_failed(uid);
            }
        }
    }

    pub(super) fn replay_read(&mut self, uid: String, login: String, time: u32, result: Result<Vec<u32>, String>) {
        if uid == self.map.uid {
            self.replays.busy = false;
        }
        match result {
            Ok(checkpoints) => {
                self.no_replay_before = self.now + PAUSE;
                self.replay_found(uid, login, time, checkpoints);
            }
            Err(e) => {
                tracing::warn!("TMX replay unavailable: {e}");
                self.no_replay_before = self.now + LONG_PAUSE;
                self.replays_failed(&uid);
            }
        }
    }

    /// TMX did not answer: those who wait are told what there is.
    fn replays_failed(&mut self, uid: &str) {
        if uid == self.map.uid {
            for login in self.logins() {
                if std::mem::take(&mut self.players.get_mut(&login).unwrap().awaits_replay) {
                    self.tell_reference(&login);
                }
            }
        }
    }

    /// Tells those whose search is over, whatever it gave.
    fn tell_waiting(&mut self) {
        for login in self.logins() {
            if self.players[&login].awaits_replay && self.wanted_replay(&login).is_none() {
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
            self.refresh_all_compare();
            self.tell_waiting();
        }
    }
}
