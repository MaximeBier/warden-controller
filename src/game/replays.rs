//! Checkpoint times for the records of tmrpg.com, which come without any.
//!
//! The same run is often known elsewhere: on Dedimania, in the local records or
//! as a replay on TMX. It is the same one when the login and the time are both
//! equal. Dedimania keeps the runs driven in Rounds apart: they are asked for
//! once per map when records still lack checkpoints, and used for nothing else.
//! On TMX the login may be another account of the same player, which is
//! accepted when nobody else can be meant. TMX is asked for its list once per
//! map, which gives its best time too, then for the records somebody compares
//! with. For those, tmrpg.com may have the replay itself: it comes first. What
//! they answer is kept in the database. A replay also tells the route of its run,
//! and `replay_queue.rs` reads the others little by little.

use super::{
    Remote,
    checkpoints::Table,
    compare::{Source, Target},
    events::Action,
    player::Player,
    records::{Leaderboard, Record},
    replay_queue::ReplaySite,
    route::UNKNOWN,
    run::is_complete,
    session::{RemoteState, Session},
    text,
};
use crate::{
    services::tmrpg::{self, Upload},
    store::Write,
};
use std::collections::{HashMap, HashSet};

/// Seconds between two questions, and after a failure.
const PAUSE: i64 = 3;
const LONG_PAUSE: i64 = 10 * 60;
/// A replay may be published later, so a failed search is done again.
const SEARCH_AGAIN: i64 = 7 * 24 * 3600;
/// A map that comes back sooner keeps the best time known.
const BEST_AGAIN: i64 = 3600;
/// Replays read before anybody asks, at most per map, and seconds between them.
const MAX_UNASKED: usize = 20;
const UNASKED_PAUSE: i64 = 10;
/// Seconds somebody waits for checkpoints before being told to try later.
pub(super) const WAIT: i64 = 30;
/// Replays with exactly the time of the record, at most.
const MAX_READS: usize = 3;
/// Replays read for the table of the TMX records, the best first.
const TABLE_READS: usize = 10;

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
    /// The day it was first sent there, since 1970. Changing the track later does not move it.
    pub released: Option<i64>,
}

/// What TMX knows of a map. Empty when it does not have it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmxMap {
    pub track: Option<TmxTrack>,
    pub replays: Vec<TmxReplay>,
    /// Those sent before the track was last changed: perhaps driven on another one.
    pub older: Vec<TmxReplay>,
}

/// A run read from a replay, on the right map and with the right time.
#[derive(Debug, Clone, PartialEq)]
pub struct TmxRun {
    /// Number of the replay on TMX.
    pub id: i64,
    pub login: String,
    pub checkpoints: Vec<u32>,
    /// The checkpoints of the track behind these times. Empty when they are not known.
    pub gates: Vec<u16>,
}

/// A run read from a replay of tmrpg.com: who sent it, its times, and the
/// checkpoints behind them, as in [`TmxRun`].
pub type SiteRun = (Upload, Vec<u32>, Vec<u16>);

/// The times of a run and the checkpoints behind them, as in [`TmxRun`].
type ReadRun = (Vec<u32>, Vec<u16>);

/// What is known about the current map.
#[derive(Debug, Default)]
pub(super) struct ReplaySearch {
    /// Checkpoints by login and time. Empty when TMX does not have them.
    pub known: HashMap<(String, u32), Vec<u32>>,
    /// The checkpoints of the track behind the times of a run, as its replay told them. All are
    /// unknown when it was read for nothing.
    pub routes: HashMap<Vec<u32>, Vec<u16>>,
    /// Records whose replay on tmrpg.com was asked for since this map began.
    site_asked: HashSet<(String, u32)>,
    /// Records whose replay is known to be there.
    on_site: HashSet<(String, u32)>,
    list: Option<Vec<TmxReplay>>,
    /// The same list as records, once it is there.
    board: Option<Leaderboard>,
    /// Whether the records in Rounds may still be asked for, then whether they are being read.
    rounds_wanted: bool,
    rounds_reading: bool,
    /// Replays read on this map, and when the next one nobody asked for may come.
    read: usize,
    next_unasked: i64,
    pub track: Option<TmxTrack>,
    /// The time of the best run and its checkpoints in their order, none when its replay did not tell.
    pub route: Option<(u32, Vec<u16>)>,
    /// The time whose replay was asked for since this map began, only for its route.
    pub route_asked: Option<u32>,
    /// Whether the replay being read is asked for its route as well.
    with_gates: bool,
    /// The best time of all, and whether to ask for it again.
    pub best: Option<u32>,
    best_is_old: bool,
    /// The replays asked for once and for all, or today, and whether the site answered.
    pub asked: HashMap<(ReplaySite, String, u32), bool>,
    /// Who drove the replays read so far: two players may have the same time.
    drivers: HashMap<i64, String>,
    busy: bool,
    /// Who opened the table of the TMX records on this map.
    pub tables: HashMap<String, Table>,
}

/// The route of a run whose replay does not tell it: there is no need to read it again.
fn not_told(checkpoints: &[u32]) -> Vec<u16> {
    vec![UNKNOWN; checkpoints.len()]
}

/// Stands for the login of a record of TMX, which gives none.
fn login_of(replay: i64) -> String {
    format!("#{replay}")
}

impl ReplaySearch {
    pub fn board(&self) -> Option<&Leaderboard> {
        self.board.as_ref()
    }

    pub fn list(&self) -> Option<&[TmxReplay]> {
        self.list.as_deref()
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
        let known: HashMap<_, Vec<u32>> =
            self.store.replay_times(&self.map.uid, self.now - SEARCH_AGAIN).into_iter().collect();
        let (track, best, checked_at) = self.store.tmx(&self.map.uid).unwrap_or_default();
        let best_is_old = self.settings.tmx_replays && checked_at <= self.now - BEST_AGAIN;
        let rounds_wanted =
            self.settings.dedimania && self.store.rounds_read_at(&self.map.uid) <= self.now - SEARCH_AGAIN;
        let asked = self.store.replays_asked(&self.map.uid, self.now - 24 * 3600).into_iter().collect();
        let on_site = self.store.site_replays(&self.map.uid).into_iter().collect();
        let route = self.store.record_route(&self.map.uid, self.now - SEARCH_AGAIN);
        let mut routes: HashMap<_, _> = self.store.replay_routes(&self.map.uid).into_iter().collect();
        // Before version 0.37, only the time of the best run was kept with its route.
        if let Some((time, gates)) = route.as_ref().filter(|(_, gates)| !gates.is_empty()) {
            let mut runs = known.iter().filter(|((_, t), c)| t == time && !c.is_empty()).map(|(_, c)| c);
            if let Some(run) = runs.next().filter(|run| runs.all(|other| other == *run)) {
                routes.entry(run.clone()).or_insert_with(|| gates.clone());
            }
        }
        self.replays = ReplaySearch {
            known,
            routes,
            asked,
            on_site,
            track,
            route,
            best,
            best_is_old,
            rounds_wanted,
            ..ReplaySearch::default()
        };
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

    /// The record this player compares with, when tmrpg.com may have its replay.
    fn wanted_of_site(&self, login: &str, target: Target) -> Option<(String, u32)> {
        let board = self.board(Remote::Rpg).filter(|_| self.settings.rpg_replays && target.tmx_rank().is_none())?;
        let record = board.all().get(self.rpg_rank(target, board, login)? - 1)?;
        let asks = record.checkpoints.is_empty() && !self.site_answered(record) && !self.is_only_on_dedimania(record);
        asks.then(|| (record.login.clone(), record.time))
    }

    /// Whether tmrpg.com told already what it has of this record. One that was sent since is there.
    fn site_answered(&self, record: &Record) -> bool {
        let run = (record.login.clone(), record.time);
        let answered = self.replays.asked.get(&(ReplaySite::Tmrpg, run.0.clone(), run.1)) == Some(&true);
        self.replays.site_asked.contains(&run) || answered && !self.replays.on_site.contains(&run)
    }

    /// Whether the site took this record from Dedimania, which has no replays, and nobody sent it one:
    /// it never had any of those that were asked for.
    pub(super) fn is_only_on_dedimania(&self, record: &Record) -> bool {
        let there = self.board(Remote::Dedimania).and_then(|b| b.of(&record.login));
        there.is_some_and(|(_, r)| r.time == record.time)
            && !self.replays.on_site.contains(&(record.login.clone(), record.time))
            && !self.is_on_tmx(record)
    }

    pub(super) fn site_replay_read(
        &mut self,
        uid: String,
        login: String,
        time: u32,
        result: Result<Option<SiteRun>, String>,
    ) {
        let here = uid == self.map.uid;
        if here {
            self.replays.busy = false;
            self.replays.site_asked.insert((login.clone(), time));
        }
        let with_gates = here && self.replays.with_gates;
        if let Ok(found) = &result {
            self.replay_answered(ReplaySite::Tmrpg, &uid, &login, time, found.is_some());
        }
        match result {
            Ok(Some((from, checkpoints, mut gates))) => {
                if !gates.is_empty() {
                    self.keep_record_route(&uid, time, &gates);
                } else if with_gates {
                    gates = not_told(&checkpoints);
                }
                // The list of TMX tells the others.
                if from == Upload::Tmrpg {
                    self.replay_on_site(&uid, &login, time);
                }
                return self.replay_found(uid, login, time, checkpoints, gates);
            }
            Ok(None) => {
                tracing::info!("tmrpg.com has no usable replay of {login} in {time} on {uid}");
                let record = self.board(Remote::Rpg).and_then(|b| b.of(&login)).map(|(_, r)| r);
                let times = record.filter(|r| with_gates && r.time == time).map(|r| r.checkpoints.clone());
                if let Some(checkpoints) = times.filter(|c| !c.is_empty()) {
                    let gates = not_told(&checkpoints);
                    self.replay_found(uid, login, time, checkpoints, gates);
                }
            }
            Err(e) => tracing::warn!("replay of tmrpg.com unavailable: {e}"),
        }
        // TMX may have it.
        if here {
            self.tell_waiting();
        }
    }

    /// The replay of this record was sent to tmrpg.com: by Warden, or by somebody else and Warden read it.
    pub(super) fn replay_on_site(&mut self, uid: &str, login: &str, time: u32) {
        self.save(Write::SiteReplay { uid: uid.into(), login: login.into(), time });
        if uid == self.map.uid && self.replays.on_site.insert((login.into(), time)) {
            self.refresh_records_panels();
        }
    }

    fn was_sent(&self, record: &Record) -> bool {
        self.replays.on_site.contains(&(record.login.clone(), record.time))
    }

    /// Whether TMX has the replay of an RPG record. It gives another name to the
    /// driver: the time says which one it is, and the name when two records have it.
    fn is_on_tmx(&self, record: &Record) -> bool {
        let (Some(tmx), Some(rpg)) = (self.replays.board(), self.board(Remote::Rpg)) else { return false };
        let mut drivers = tmx.all().iter().filter(|r| r.time == record.time).peekable();
        if drivers.peek().is_none() {
            return false;
        }
        let alone = rpg.all().iter().filter(|r| r.time == record.time).count() == 1;
        let (login, name) = (record.login.to_lowercase(), text::plain(&record.nickname).to_lowercase());
        let same = |driver: String| driver == login || name.contains(&driver);
        alone || drivers.any(|d| same(d.nickname.to_lowercase()))
    }

    /// The page that plays an RPG record, only when its replay is sure to be on
    /// tmrpg.com. What TMX has is there too, sometimes as if it had been sent:
    /// the page then tries both files.
    pub(super) fn replay_page(&self, record: &Record) -> Option<String> {
        let (sent, on_tmx) = (self.was_sent(record), self.is_on_tmx(record));
        // Version 0.18 also took replays read from TMX for sent ones.
        let from = (!on_tmx).then_some(Upload::Tmrpg);
        (sent || on_tmx).then(|| tmrpg::viewer(&self.map.uid, &record.login, record.time, from))?
    }

    /// The record this player compares with, when TMX may have its checkpoints.
    fn wanted_replay(&self, login: &str, target: Target) -> Option<(String, u32)> {
        let board = match target.tmx_rank() {
            Some(_) => self.replays.board(),
            None => self.board(Remote::Rpg),
        };
        let board = board.filter(|_| self.settings.tmx_replays)?;
        let rank = target.tmx_rank().or_else(|| self.rpg_rank(target, board, login))?;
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

    pub(super) fn is_loading(&self, remote: Remote) -> bool {
        matches!(self.remote.get(&remote), Some(RemoteState::Waiting | RemoteState::Loading))
    }

    /// Whether the checkpoints of that record may still come within seconds: one
    /// of the places that may have them was not read yet.
    pub(super) fn may_come(&self, login: &str, target: Target) -> bool {
        if target.asks_rpg() || target == Target::Own {
            let rpg = self.board(Remote::Rpg).and_then(|b| b.all().get(self.rpg_rank(target, b, login)? - 1));
            let incomplete = rpg.is_some_and(|r| r.checkpoints.is_empty());
            let rounds = self.replays.rounds_wanted || self.replays.rounds_reading;
            // Without an RPG record, a rank alone means the one of Dedimania.
            let dedimania = incomplete || rpg.is_none() && matches!(target, Target::Main(_));
            if target.asks_rpg() && self.is_loading(Remote::Rpg)
                || dedimania && self.is_loading(Remote::Dedimania)
                || incomplete && rounds
            {
                return true;
            }
        }
        if matches!(target.source(), Some(Source::Remote(remote)) if self.is_loading(remote)) {
            return true;
        }
        if self.wanted_of_site(login, target).is_some() {
            return true;
        }
        // After a failure, TMX is left alone for longer.
        !self.tmx_failed() && (self.wants_list(target) || self.wanted_replay(login, target).is_some())
    }

    /// Why an RPG record has no checkpoints, for the log.
    pub(super) fn why_not_rpg(&self, login: &str, target: Target) -> String {
        let board = match self.remote.get(&Remote::Rpg) {
            None => return "no RPG records on this server".into(),
            Some(RemoteState::Waiting | RemoteState::Loading) => return "RPG records are not there yet".into(),
            Some(RemoteState::Failed) => return "tmrpg.com did not answer".into(),
            Some(RemoteState::UnknownMap) => return "tmrpg.com does not know the map".into(),
            Some(RemoteState::Ready { board, .. }) => board,
        };
        let rank = self.rpg_rank(target, board, login);
        let Some(record) = rank.and_then(|rank| board.all().get(rank - 1)) else {
            return "no RPG record at this rank".into();
        };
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
        // Dedimania comes first: it answers for many records at once. The records of tmrpg.com tell
        // what to look for.
        let is_loading = self.is_loading(Remote::Rpg) || self.is_loading(Remote::Dedimania);
        if self.replays.busy || self.players.is_empty() || is_loading {
            return;
        }
        // Not between two maps: the answer to an old map must not come last.
        if self.replays.rounds_wanted
            && !self.ending
            && self.board(Remote::Rpg).is_some_and(|b| b.all().iter().any(|r| r.checkpoints.is_empty()))
        {
            self.replays.rounds_wanted = false;
            self.replays.rounds_reading = true;
            self.replays.busy = true;
            return self.act(Action::LoadRounds(self.map.clone()));
        }
        // The very run. The list of TMX comes first: a record that is not on it
        // can only have been sent to the site, so one request is enough.
        let list_first = self.settings.tmx_replays && self.replays.list.is_none() && !self.tmx_failed();
        let wanted = |p: &Player| {
            let (login, target) = self.asks(p);
            self.wanted_of_site(login, target)
        };
        let site = self.players.values().filter(|_| !list_first).find_map(wanted);
        if let Some((login, time)) = site {
            return self.ask_tmrpg(login, time);
        }
        if self.now < self.no_replay_before {
            return;
        }
        let wanted = self.players.values().find_map(|p| {
            let (login, target) = self.asks(p);
            self.wanted_replay(login, target)
        });
        let uid = self.map.uid.clone();
        if self.replays.list.is_none()
            && (wanted.is_some()
                || self.replays.best_is_old && !self.tmx_rests()
                || !self.replays.tables.is_empty()
                || self.players.values().any(|p| self.wants_list(p.target)))
        {
            self.replays.busy = true;
            return self.act(Action::ListReplays { uid });
        }
        let wanted = wanted.or_else(|| self.wanted_by_table());
        if wanted.is_none()
            && let Some(TmxReplay { id, time, .. }) = self.replay_of_record()
            && !self.tmx_rests()
        {
            self.replays.busy = true;
            self.replays.route_asked = Some(time);
            let gates = self.gates();
            self.replays.with_gates = gates.is_some();
            return self.act(Action::ReadReplay { uid, login: login_of(id), time, ids: vec![id], gates });
        }
        // The times are all there for whoever waits: now the routes, of the runs driven here too.
        self.drives();
        if wanted.is_none()
            && let Some((login, time)) = self.players.values().find_map(|p| self.route_on_site(p))
        {
            return self.ask_tmrpg(login, time);
        }
        match wanted.or_else(|| self.unread_replay().filter(|_| !self.tmx_rests())) {
            Some((login, time)) => self.ask_tmx(login, time),
            None => self.read_slowly(),
        }
    }

    /// The replays of TMX in this time, or the one of this number.
    pub(super) fn ask_tmx(&mut self, login: String, time: u32) {
        let uid = self.map.uid.clone();
        let Some(list) = &self.replays.list else { return };
        let this_one = |r: &&TmxReplay| login == login_of(r.id);
        let ids: Vec<i64> = list
            .iter()
            .filter(|r| r.time == time && (!login.starts_with('#') || this_one(r)))
            // Not one that is known to be of somebody else.
            .filter(|r| {
                login.starts_with('#')
                    || self.replays.drivers.get(&r.id).is_none_or(|d| !self.has_rpg_record(d, &login))
            })
            .map(|r| r.id)
            .take(MAX_READS)
            .collect();
        if ids.is_empty() {
            tracing::info!("TMX has no replay in {time} on {uid}, the time of {login} on tmrpg.com");
            return self.replay_found(uid, login, time, Vec::new(), Vec::new());
        }
        self.replays.busy = true;
        self.replays.read += 1;
        self.replays.next_unasked = self.now + UNASKED_PAUSE;
        let gates = self.gates();
        self.replays.with_gates = gates.is_some();
        self.act(Action::ReadReplay { uid, login, time, ids, gates });
    }

    pub(super) fn ask_tmrpg(&mut self, login: String, time: u32) {
        self.replay_asked(ReplaySite::Tmrpg, &login, time);
        self.replays.busy = true;
        let record = self.board(Remote::Rpg).and_then(|b| b.of(&login)).map(|(_, record)| record);
        let on_tmx = record.is_some_and(|r| self.is_on_tmx(r));
        let from = (!on_tmx).then_some(Upload::Tmrpg);
        let gates = self.gates();
        self.replays.with_gates = gates.is_some();
        self.act(Action::ReadRpgReplay { uid: self.map.uid.clone(), login, time, from, gates });
    }

    /// The RPG record this player compares with, when only its replay on tmrpg.com can tell its
    /// route. Only on a track that has several.
    fn route_on_site(&self, player: &Player) -> Option<(String, u32)> {
        let (login, target) = self.asks(player);
        let rpg = self.board(Remote::Rpg).filter(|_| self.settings.rpg_replays && target.tmx_rank().is_none())?;
        let record = rpg.all().get(self.rpg_rank(target, rpg, login)? - 1)?;
        let on_tmx = self.replays.list.iter().flatten().any(|r| r.time == record.time);
        let absent = self.site_answered(record) || self.is_only_on_dedimania(record);
        let asks = !on_tmx && !absent && self.lacks_route(record);
        let several = asks && self.gates().is_some() && self.known_routes().len() > 1;
        (several && self.store.site_rest() <= self.now).then(|| (record.login.clone(), record.time))
    }

    /// Whether TMX refused something lately: then it is only asked for what somebody wants.
    fn tmx_rests(&mut self) -> bool {
        if self.now >= self.tmx_rests_until {
            self.tmx_rests_until = self.store.tmx_rest();
        }
        self.now < self.tmx_rests_until
    }

    /// Whether the checkpoints of a TMX record are still to be read for the table.
    pub(super) fn is_coming(&self, place: usize, record: &Record) -> bool {
        place < TABLE_READS
            && record.checkpoints.is_empty()
            && !self.tmx_failed()
            && !self.replays.known.contains_key(&(record.login.clone(), record.time))
    }

    pub(super) fn next_of_table(&self) -> Option<(String, u32)> {
        let mut records = self.replays.board()?.all().iter().enumerate();
        records.find(|(i, r)| self.is_coming(*i, r)).map(|(_, r)| (r.login.clone(), r.time))
    }

    fn wanted_by_table(&self) -> Option<(String, u32)> {
        if self.replays.tables.is_empty() { None } else { self.next_of_table() }
    }

    /// An RPG record that lacks checkpoints while TMX has a replay in this very
    /// time. Read without hurry when nobody waits, so that a click finds it ready.
    fn unread_replay(&self) -> Option<(String, u32)> {
        if !self.settings.tmx_replays || self.replays.read >= MAX_UNASKED || self.now < self.replays.next_unasked {
            return None;
        }
        let list = self.replays.list.as_ref()?;
        let unread = |r: &&Record| {
            r.checkpoints.is_empty()
                && !self.replays.known.contains_key(&(r.login.clone(), r.time))
                && list.iter().any(|t| t.time == r.time)
        };
        self.board(Remote::Rpg)?.all().iter().find(unread).map(|r| (r.login.clone(), r.time))
    }

    pub(super) fn replays_listed(&mut self, uid: &str, result: Result<TmxMap, String>) {
        let pause = if result.is_ok() { PAUSE } else { LONG_PAUSE };
        self.no_replay_before = self.now + pause;
        if let Err(e) = &result {
            tracing::warn!("TMX replays unavailable: {e}");
        }
        if uid == self.map.uid {
            self.replays.busy = false;
            if let Ok(TmxMap { track, replays: mut list, older }) = result {
                list.extend(older.into_iter().filter(|r| self.is_time_of_this_track(r.time)));
                let best = list.iter().map(|r| r.time).min();
                self.save(Write::Tmx { uid: uid.into(), track, replays: list.clone(), at: self.now });
                self.replays.best_is_old = false;
                self.replays.track = track;
                self.keep_track_page();
                self.replays.board = Some(self.replays.records(&list));
                self.replays.list = Some(list);
                self.replays.best = best;
                self.refresh_records_panels();
            }
            self.refresh_tables();
            self.tell_waiting();
        }
    }

    /// Whether somebody has this very time on this track. The other sites know the version of a track,
    /// so an older replay in this time was driven on this one.
    fn is_time_of_this_track(&self, time: u32) -> bool {
        let boards = [Some(&self.local), self.board(Remote::Rpg), self.board(Remote::Dedimania)];
        boards.into_iter().flatten().any(|b| b.all().iter().any(|r| r.time == time))
    }

    /// Keeps the runs that are records on tmrpg.com too.
    pub(super) fn rounds_loaded(&mut self, uid: &str, result: Result<Vec<Record>, String>) {
        if uid != self.map.uid {
            return;
        }
        self.replays.busy = false;
        self.replays.rounds_reading = false;
        match result {
            Ok(records) => self.keep_rounds(uid, records),
            Err(e) => tracing::warn!("Rounds records of Dedimania unavailable: {e}"),
        }
        self.tell_waiting();
    }

    fn keep_rounds(&mut self, uid: &str, rounds: Vec<Record>) {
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
            self.replay_found(uid.to_owned(), run.login, run.time, run.checkpoints, Vec::new());
        }
        let after = self.board(Remote::Rpg).map_or(0, |b| count(b.all()));
        tracing::info!("RPG records of {uid} with checkpoints: {before} of {total}, now {after}");
        self.log_incomplete(uid);
    }

    /// Written for whoever looks for the reason of a missing comparison.
    pub(super) fn log_incomplete(&self, uid: &str) {
        let without = self.board(Remote::Rpg).map_or(&[][..], |b| b.all()).iter().zip(1..);
        let without: Vec<_> = without
            .filter(|(r, _)| r.checkpoints.is_empty())
            .map(|(r, rank)| format!("{rank}. {} {}", r.login, r.time))
            .collect();
        tracing::info!("RPG records of {uid} without checkpoints: {}", without.join(", "));
    }

    pub(super) fn replay_read(&mut self, uid: String, login: String, time: u32, result: Result<Vec<TmxRun>, String>) {
        if uid == self.map.uid {
            self.replays.busy = false;
        }
        match result {
            Ok(mut runs) => {
                self.replay_answered(ReplaySite::Tmx, &uid, &login, time, !runs.is_empty());
                if uid == self.map.uid {
                    self.replays.drivers.extend(runs.iter().map(|r| (r.id, r.login.clone())));
                }
                // Also when it does not tell: once is enough.
                if self.replays.with_gates {
                    let gates = runs.iter().map(|r| &r.gates).find(|g| !g.is_empty());
                    self.keep_record_route(&uid, time, gates.map_or(&[], Vec::as_slice));
                    for run in runs.iter_mut().filter(|r| r.gates.is_empty()) {
                        run.gates = not_told(&run.checkpoints);
                    }
                }
                let also = self.same_runs(&uid, &login, time, &runs);
                let (checkpoints, gates) = self.choose_run(&uid, &login, time, runs).unwrap_or_default();
                self.no_replay_before = self.now + PAUSE;
                self.replay_found(uid.clone(), login, time, checkpoints, gates);
                for (login, (checkpoints, gates)) in also {
                    self.replay_found(uid.clone(), login, time, checkpoints, gates);
                }
            }
            Err(e) => {
                tracing::warn!("TMX replay unavailable: {e}");
                self.no_replay_before = self.now + LONG_PAUSE;
                self.refresh_tables();
                self.tell_waiting();
            }
        }
    }

    /// What these replays tell of other records: each is a record of TMX, and
    /// perhaps the one of its driver on tmrpg.com. No need to read them again.
    fn same_runs(&self, uid: &str, login: &str, time: u32, runs: &[TmxRun]) -> Vec<(String, ReadRun)> {
        if uid != self.map.uid {
            return Vec::new();
        }
        let is_on = |board: Option<&Leaderboard>, who: &str| {
            board.and_then(|b| b.of(who)).is_some_and(|(_, r)| r.time == time && r.checkpoints.is_empty())
        };
        let mut found = Vec::new();
        for run in runs {
            let number = login_of(run.id);
            if number != login && is_on(self.replays.board(), &number) {
                found.push((number, (run.checkpoints.clone(), run.gates.clone())));
            }
            if run.login != login && is_on(self.board(Remote::Rpg), &run.login) {
                found.push((run.login.clone(), (run.checkpoints.clone(), run.gates.clone())));
            } else if login.starts_with('#')
                && let Some(record) = self.only_record_in(time).filter(|r| r.checkpoints.is_empty())
                && self.is_other_account(run, record)
            {
                found.push((record.login.clone(), (run.checkpoints.clone(), run.gates.clone())));
            }
        }
        found
    }

    /// Whether somebody else than `login` drove for this record.
    fn has_rpg_record(&self, driver: &str, login: &str) -> bool {
        !driver.eq_ignore_ascii_case(login)
            && self.board(Remote::Rpg).is_some_and(|b| b.all().iter().any(|r| r.login.eq_ignore_ascii_case(driver)))
    }

    /// The RPG record in this time, when there is only one.
    fn only_record_in(&self, time: u32) -> Option<&Record> {
        let mut records = self.board(Remote::Rpg)?.all().iter().filter(|r| r.time == time);
        records.next().filter(|_| records.next().is_none())
    }

    /// Whether this replay is the run of the only RPG record in its time, sent from another account.
    fn is_other_account(&self, run: &TmxRun, record: &Record) -> bool {
        let records = self.board(Remote::Rpg).map_or(&[][..], |b| b.all());
        let only_replay = self.replays.list.iter().flatten().filter(|r| r.time == record.time).count() == 1;
        only_replay && !records.iter().any(|r| r.login.eq_ignore_ascii_case(&run.login))
    }

    fn choose_run(&self, uid: &str, login: &str, time: u32, runs: Vec<TmxRun>) -> Option<ReadRun> {
        let read = |run: &TmxRun| (run.checkpoints.clone(), run.gates.clone());
        let same = |other: &str| other.eq_ignore_ascii_case(login);
        if let Some(run) = runs.iter().find(|r| same(&r.login)) {
            return Some(read(run));
        }
        let [run] = &runs[..] else { return None };
        // Asked for by its number: whoever drove it.
        if login.starts_with('#') {
            return Some(read(run));
        }
        let record = self.only_record_in(time).filter(|_| uid == self.map.uid);
        let accepted = record.is_some_and(|r| self.is_other_account(run, r));
        let verdict = if accepted { "accepted" } else { "refused" };
        tracing::info!("the replay of {} in {time} on {uid} is {verdict} for {login}", run.login);
        accepted.then(|| read(run))
    }

    /// Tells those whose search is over, whatever it gave.
    pub(super) fn tell_waiting(&mut self) {
        self.refresh_all_compare();
        for login in self.logins() {
            let player = &self.players[&login];
            if player.awaits_times.is_some() && !self.may_come(&login, player.target) {
                self.players.get_mut(&login).unwrap().awaits_times = None;
                self.tell_reference(&login);
            }
        }
    }

    /// A service that does not answer keeps nobody waiting. What comes later still counts.
    pub(super) fn end_waits(&mut self) {
        for login in self.logins() {
            let player = self.players.get_mut(&login).unwrap();
            if player.awaits_times.is_some_and(|until| until <= self.now) {
                player.awaits_times = None;
                tracing::info!("{login} waited {WAIT} s for the times of {:?}", player.target);
                self.refuse(&login, "Checkpoint times are not available yet, try again later!");
            }
        }
    }

    fn replay_found(&mut self, uid: String, login: String, time: u32, mut checkpoints: Vec<u32>, mut gates: Vec<u16>) {
        if uid == self.map.uid && checkpoints.is_empty() {
            // Read again for its route, and TMX has it no more: what is known stays.
            checkpoints = self.replays.known.get(&(login.clone(), time)).cloned().unwrap_or_default();
            gates = not_told(&checkpoints);
        }
        if uid == self.map.uid && !checkpoints.is_empty() {
            // The same run may come again, without its route.
            if gates.iter().all(|g| *g == UNKNOWN)
                && let Some(known) = self.replays.routes.get(&checkpoints)
            {
                gates = known.clone();
            } else if !gates.is_empty() {
                self.replays.routes.insert(checkpoints.clone(), gates.clone());
            }
        }
        self.save(Write::ReplayTimes {
            uid: uid.clone(),
            login: login.clone(),
            time,
            checkpoints: checkpoints.clone(),
            gates,
            at: self.now,
        });
        if uid == self.map.uid {
            if let Some(board) = self.replays.board.as_mut().filter(|_| login.starts_with('#')) {
                board.complete(&login, checkpoints.clone());
            }
            self.replays.known.insert((login, time), checkpoints);
            self.complete_rpg_records();
            self.refresh_tables();
            self.tell_waiting();
        }
    }
}
