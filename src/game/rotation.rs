//! From one track to the next, and what is read when it begins.

use super::{
    MapInfo, Remote, RemoteRecords,
    activity::Kind,
    clear::Moving,
    events::Action,
    mode::Mode,
    records::{Leaderboard, Record},
    session::{CHANGE_ASKED, CHANGE_WINDOW, PLAYED_SINCE, RACE_BEGAN, RemoteState, Session},
    text::{self, color::*},
};
use crate::{
    rpc::{Call, Value},
    services::{dedimania, tmrpg},
    store::Write,
    ui::Panel,
};
use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

/// The automatic return to a map is not tried more often than this.
const HOLD_PAUSE: i64 = 5 * 60;
/// The game server leaves a map by itself after 4 hours of race, whatever its
/// limits. It was only seen without players. When nobody is on the track, Warden
/// starts the map again before that.
const LONGEST_RACE: i64 = 4 * 3600 - 10 * 60;
/// Between two tracks whose RPG ranks are read, and after a failure.
const RANKS_PAUSE: i64 = 60;
const RANKS_AFTER_FAILURE: i64 = 30 * 60;
/// The track and its page on tmrpg.com, for the dashboard.
const TRACK_PAGE: &str = "track page";

impl Session {
    pub(super) fn open_map(&mut self, map: MapInfo) {
        self.save(Write::Map(map.clone()));
        self.local = Leaderboard::new(self.store.records(&map.uid));
        self.map = map;
        self.forget_tallies();
        self.map_since = self.now;
        self.played_since = self.now;
        // Nobody played while the scoreboard was there.
        for player in self.players.values_mut() {
            (player.driven, player.driven_until) = (0, self.now);
        }
        self.remote.clear();
        self.sent.clear();
        self.new_replay_search();
        self.last_driven = self.store.time_on_map(&self.map.uid).1;
        self.record_buttons.get_mut().new_map();
        self.load_ratings();
        self.new_paths();
        if self.settings.rpg {
            self.remote.insert(Remote::Rpg, RemoteState::Waiting);
        }
        if self.settings.dedimania {
            self.remote.insert(Remote::Dedimania, RemoteState::Waiting);
        }
        self.keep_track_page();
        if self.map.checkpoints.is_none() {
            self.act(Action::ReadMap);
        }
    }

    /// Until the site answers, a page is only kept for a map known to be there.
    pub(super) fn keep_track_page(&mut self) {
        let (server, name) = (self.settings.key.clone(), TRACK_PAGE.to_owned());
        let answered =
            matches!(self.remote.get(&Remote::Rpg), Some(RemoteState::Ready { .. } | RemoteState::UnknownMap));
        if !answered {
            // Relaunched on the same map: what the site answered before is better than a guess.
            let kept = self.store.setting(&server, TRACK_PAGE);
            if kept.is_some_and(|k| k.split_once(' ').is_some_and(|(uid, _)| uid == self.map.uid)) {
                return;
            }
        }
        let known = answered || self.settings.ranking.is_some() && self.store.on_tmrpg(&self.map.uid) == Some(true);
        let page = self.tmrpg_page().filter(|_| known);
        let value = page.map_or_else(String::new, |page| format!("{} {page}", self.map.uid));
        self.save(Write::Setting { server, name, value });
    }

    /// One read per map, and only when somebody is there to see it.
    pub(super) fn load_remote(&mut self) {
        if self.players.is_empty() {
            return;
        }
        for remote in [Remote::Rpg, Remote::Dedimania] {
            if let Some(state @ RemoteState::Waiting) = self.remote.get_mut(&remote) {
                *state = RemoteState::Loading;
                self.act(Action::LoadRemote { remote, map: self.map.clone() });
            }
        }
    }

    /// The ranks of one more track, for `/list`.
    pub(super) fn fill_ranks(&mut self) {
        if !self.settings.fill_ranks || self.now < self.next_ranks {
            return;
        }
        self.next_ranks = self.now + RANKS_PAUSE;
        if self.store.site_rest() > self.now {
            return;
        }
        if self.unranked.is_none() {
            let known = self.store.maps_with_ranks();
            let there = self.maps.iter().map(|m| m.uid.clone()).filter(|uid| !known.contains(uid));
            let there: Vec<String> = there.collect();
            tracing::info!("RPG ranks to read: {} of {} tracks", there.len(), self.maps.len());
            self.unranked = Some(there);
        }
        if self.unranked.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        // The other servers of this Warden read some of them too.
        let known = self.store.maps_with_ranks();
        while let Some(uid) = self.unranked.as_mut().and_then(Vec::pop) {
            let wanted = uid != self.map.uid && !known.contains(&uid);
            if let Some(map) = self.find_map(&uid).filter(|_| wanted).cloned() {
                return self.act(Action::ReadRanks(map));
            }
        }
    }

    /// The list of a service, with the times driven here that it does not show yet. Without them,
    /// an old list would come back when Warden is relaunched or when the track is played again.
    fn with_sent_times(&self, remote: Remote, uid: &str, records: Vec<Record>) -> Leaderboard {
        let mut board = Leaderboard::new(records);
        let mut sent = self.store.sent_times(remote.key(), uid, self.now - tmrpg::SLOWEST_UPDATE);
        if uid == self.map.uid {
            sent.extend(self.sent.iter().filter(|(to, _)| *to == remote).map(|(_, record)| record.clone()));
        }
        if remote == Remote::Dedimania {
            let last = board.all().get(dedimania::MAX_RANK as usize - 1).map(|r| r.time);
            sent.retain(|r| last.is_none_or(|last| r.time < last));
        }
        board.catch_up(sent);
        board
    }

    pub(super) fn remote_loaded(&mut self, remote: Remote, uid: &str, result: Result<Option<RemoteRecords>, String>) {
        if let (Remote::Rpg, Ok(found)) = (remote, &result) {
            self.save(Write::MapOnRpg { uid: uid.into(), known: found.is_some() });
        }
        if let Ok(Some(RemoteRecords { stars: Some(stars @ 1..), .. })) = &result {
            self.save(Write::MapStars { uid: uid.into(), stars: *stars });
        }
        if uid != self.map.uid {
            match result {
                // Another track, but its ranks are worth keeping.
                Ok(Some(found)) if remote == Remote::Rpg => {
                    let board = self.with_sent_times(remote, uid, found.records);
                    self.save(Write::RpgRanks { uid: uid.into(), records: board.times(), part: found.part });
                }
                Err(e) if remote == Remote::Rpg => {
                    tracing::warn!("{} ranks of {uid} unavailable: {e}", remote.name());
                    self.next_ranks = self.now + RANKS_AFTER_FAILURE;
                    self.unranked.get_or_insert_default().push(uid.into());
                }
                _ => {}
            }
            return;
        }
        if !self.remote.contains_key(&remote) {
            return;
        }
        let state = match result {
            Ok(None) => RemoteState::UnknownMap,
            Ok(Some(r)) => {
                let board = self.with_sent_times(remote, uid, r.records);
                RemoteState::Ready { board, stars: r.stars, part: r.part }
            }
            Err(e) => {
                tracing::warn!("{} records unavailable: {e}", remote.name());
                RemoteState::Failed
            }
        };
        self.remote.insert(remote, state);
        self.forget_tallies();
        if remote == Remote::Rpg
            && let Some(board) = self.board(remote)
        {
            self.save(Write::RpgRanks { uid: uid.into(), records: board.times(), part: self.part_here() });
            let players: Vec<String> = self.players.keys().cloned().collect();
            players.iter().for_each(|login| self.read_pages(login));
        }
        if remote == Remote::Rpg {
            self.keep_track_page();
        }
        self.complete_rpg_records();
        if !self.is_loading(Remote::Rpg) && !self.is_loading(Remote::Dedimania) {
            self.log_incomplete(uid);
        }
        self.refresh_records_panels();
        self.tell_waiting();
    }

    pub(super) fn map_began(&mut self, map: MapInfo) {
        self.door_map_began();
        self.keep_attempts();
        self.racing = false;
        self.ending = false;
        let asked = self.change_asked.take().is_some_and(|at| self.now - at <= CHANGE_WINDOW);
        if asked {
            self.remember_change(0);
        }
        let previous = std::mem::take(&mut self.map);
        if !asked && self.mode() == Mode::TimeAttack && !previous.uid.is_empty() && !self.players.is_empty() {
            let watching = self.players.values().filter(|p| p.spectator).count();
            tracing::warn!(
                "the game server ended {} by itself after {} s, with {} players and {watching} spectators",
                previous.uid,
                self.now - self.race_since,
                self.players.len() - watching,
            );
        }
        self.limit.goes_on = previous.uid == map.uid && (!asked || self.limit.goes_on);
        let queued = self.queue.iter().find(|q| q.uid == map.uid).map(|q| format!("chosen by {}", q.login));
        let reasons: Vec<_> = self.change_reason.take().into_iter().chain(queued).collect();
        let reasons = if reasons.is_empty() { String::new() } else { format!(" ({})", reasons.join(", ")) };
        self.keep(Kind::Track, "", &format!("{} started{reasons}", text::plain(&map.name)), "");
        for login in self.logins() {
            let player = self.players.get_mut(&login).unwrap();
            player.forget_run();
            player.reference = None;
            player.awaits_times = None;
        }
        if previous.uid == map.uid {
            // Replayed, by us or by the game server.
            self.map = previous;
            self.new_paths();
            self.leave_queue(&map.uid);
            // Perhaps in another mode.
            self.read_server();
            for login in self.logins() {
                self.show_panels(&login);
            }
            return;
        }
        // In rounds, a track ends by itself.
        let expected = asked || self.mode() != Mode::TimeAttack;
        let must_return =
            self.settings.hold_map && !expected && !previous.file.is_empty() && self.now - self.held_at >= HOLD_PAUSE;
        if must_return {
            tracing::warn!("the game server left {} by itself, going back", previous.uid);
            self.change_reason = Some("back to it".into());
            self.held_at = self.now;
            // Not a map that was really played.
            self.going_back = true;
            self.request_change(vec![
                Call::new("ChooseNextChallenge", vec![previous.file.as_str().into()]),
                Call::new("NextChallenge", vec![]),
            ]);
        } else if !previous.uid.is_empty() && !std::mem::take(&mut self.going_back) {
            self.history.push(previous.uid);
            let extra = self.history.len().saturating_sub(50);
            self.history.drain(..extra);
        }
        self.leave_queue(&map.uid);
        self.open_map(map);
        self.load_remote();
        self.tell_week();
        // New limits count from the next map on.
        self.read_server();
        self.refresh_records_panels();
        for login in self.logins() {
            self.show_panels(&login);
        }
    }

    pub(super) fn map_ended(&mut self) {
        self.keep_attempts();
        self.look_at_last_paths();
        self.read_facts();
        self.racing = false;
        self.ending = true;
        if self.change_asked.is_none() {
            self.change_to = None;
            self.choose_after_rounds();
        }
        for login in self.logins() {
            self.count_play_time(&login);
            self.players.get_mut(&login).unwrap().wait_for_start();
            self.close_window(&login);
            // The scoreboard comes now.
            for slot in Panel::ALL.into_iter().flat_map(Panel::slots).filter(|slot| slot.is_under_scores()) {
                self.set_aside(&login, *slot);
            }
            self.moves(&login, Moving::No);
        }
        self.end_vote();
    }

    pub(super) fn find_map(&self, uid: &str) -> Option<&MapInfo> {
        self.maps.iter().find(|m| m.uid == uid)
    }

    pub(super) fn first_queued(&self) -> Option<&MapInfo> {
        self.queue.iter().find_map(|q| self.find_map(&q.uid))
    }

    /// Whether Warden asked for another track, and it is not there yet.
    pub(super) fn is_changing(&self) -> bool {
        self.change_asked.is_some_and(|at| self.now - at <= CHANGE_WINDOW)
    }

    /// The map that comes next, when Warden is the one who chooses it. A change
    /// that is under way no longer looks at the jukebox.
    fn chosen_next(&self) -> Option<&MapInfo> {
        if !self.is_changing() && !self.ending && self.waiting.is_empty() {
            return self.first_queued();
        }
        let file = self.change_to.as_ref()?;
        self.maps.iter().chain([&self.map]).find(|m| m.file == *file)
    }

    /// `/nextmap`. The game server moves the tracks of its list, so it is asked.
    pub(super) fn ask_next_map(&mut self, login: &str) {
        match self.chosen_next().cloned() {
            Some(map) => self.tell_next_map(login, &map),
            None => self.act(Action::ReadNextMap { login: login.to_owned() }),
        }
    }

    pub(super) fn next_map_read(&mut self, login: &str, result: Result<MapInfo, String>) {
        // Somebody may have chosen one in the meantime.
        match self.chosen_next().cloned().map_or(result, Ok) {
            Ok(map) => self.tell_next_map(login, &map),
            Err(e) => {
                tracing::warn!("GetNextChallengeInfo: {e}");
                self.refuse(login, "The next track is not known!");
            }
        }
    }

    fn tell_next_map(&mut self, login: &str, map: &MapInfo) {
        let name = text::colored(&map.name);
        self.tell(login, format!("The next track will be {HIGHLIGHT}{name}$z$s{MESSAGE}."));
    }

    /// Its turn has come.
    fn leave_queue(&mut self, uid: &str) {
        if let Some(i) = self.queue.iter().position(|q| q.uid == uid) {
            self.queue.remove(i);
            self.save_queue();
        }
    }

    pub(super) fn save_queue(&mut self) {
        let entries = self.queue.iter().map(|q| (q.uid.clone(), q.login.clone())).collect();
        self.save(Write::Queue { server: self.settings.key.clone(), entries });
    }

    /// Goes to the first map of the queue that still exists, or to the next one of the list.
    pub(super) fn next_map(&mut self) {
        let known: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        let before = self.queue.len();
        self.queue.retain(|q| known.contains(q.uid.as_str()));
        if self.queue.len() != before {
            self.save_queue();
        }
        let file = self.first_queued().map(|m| m.file.clone());
        self.change_map(file);
    }

    fn change_map(&mut self, file: Option<String>) {
        self.end_vote();
        let choose = file.map(|file| Call::new("ChooseNextChallenge", vec![file.into()]));
        self.request_change(choose.into_iter().chain([Call::new("NextChallenge", self.cup_goes_on())]).collect());
    }

    /// Now, or as soon as the race is on. A later request takes the place of a waiting one.
    fn request_change(&mut self, calls: Vec<Call>) {
        self.change_asked = Some(self.now);
        self.change_to = calls.iter().find_map(|call| match call.method.as_str() {
            "ChooseNextChallenge" => call.params.first().map(|file| file.str().to_owned()),
            "ChallengeRestart" => Some(self.map.file.clone()),
            _ => None,
        });
        self.waiting = calls;
        if self.racing {
            self.send_waiting();
        }
    }

    pub(super) fn race_began(&mut self) {
        self.race_since = self.now;
        if !self.limit.goes_on {
            self.played_since = self.now;
            self.remember_track();
        }
        self.begin_limit();
        if self.settings.hold_map || self.settings.time_limit > 0 {
            let (server, name) = (self.settings.key.clone(), RACE_BEGAN.to_owned());
            self.save(Write::Setting { server, name, value: self.now.to_string() });
        }
    }

    pub(super) fn remember_track(&mut self) {
        let (server, name) = (self.settings.key.clone(), PLAYED_SINCE.to_owned());
        self.save(Write::Setting { server, name, value: format!("{} {}", self.played_since, self.map.uid) });
    }

    /// `/playtime`, in the words of XAseco.
    pub(super) fn tell_play_time(&mut self, login: &str) {
        let (name, time) = (text::plain(&self.map.name), text::countdown(self.now - self.played_since));
        self.tell(
            login,
            format!("Current track {HIGHLIGHT}{name}{MESSAGE} has been played for {HIGHLIGHT}{time}{MESSAGE}."),
        );
    }

    /// No run is lost, and the game server counts from zero again.
    pub(super) fn stay_on_map(&mut self) {
        let long = self.now - self.race_since >= LONGEST_RACE;
        let free = self.racing && !self.is_changing() && self.mode() == Mode::TimeAttack;
        if self.settings.hold_map && long && free && self.players.values().all(|p| p.spectator) {
            // Tried again later if the game server refuses.
            self.race_since += HOLD_PAUSE;
            self.change_reason = Some("again, to stay on it".into());
            self.limit.goes_on = true;
            self.replay_map();
        }
    }

    fn remember_change(&mut self, at: i64) {
        let (server, name) = (self.settings.key.clone(), CHANGE_ASKED.to_owned());
        self.save(Write::Setting { server, name, value: at.to_string() });
    }

    pub(super) fn send_waiting(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        self.change_asked = Some(self.now);
        self.remember_change(self.now);
        // Another one would be refused until the next race.
        self.racing = false;
        for call in std::mem::take(&mut self.waiting) {
            self.act(Action::Call(call));
        }
    }

    pub(super) fn previous_map(&mut self) -> bool {
        while let Some(uid) = self.history.pop() {
            if let Some(file) = self.find_map(&uid).map(|m| m.file.clone()) {
                self.change_map(Some(file));
                self.going_back = true;
                return true;
            }
        }
        false
    }

    /// A cup keeps its scores when somebody skips or restarts a track.
    fn cup_goes_on(&self) -> Vec<Value> {
        if self.mode() == Mode::Cup { vec![true.into()] } else { vec![] }
    }

    pub(super) fn replay_map(&mut self) {
        self.end_vote();
        self.request_change(vec![Call::new("ChallengeRestart", self.cup_goes_on())]);
    }

    /// The scores start again too.
    pub(super) fn restart_match(&mut self) {
        self.end_vote();
        self.request_change(vec![Call::new("ChallengeRestart", vec![])]);
    }

    /// `/shuffle`. The tracks only move, so none can be lost. Their numbers in
    /// `/list` stay the same.
    pub(super) fn shuffle_maps(&mut self, login: &str, arguments: &str) {
        // The next track is already chosen then, and would no longer be the next one.
        if !self.racing || self.is_changing() {
            return self.refuse(login, "The track is changing, try again in a moment!");
        }
        let others = self.maps.iter().filter(|m| m.uid != self.map.uid);
        let mut others: Vec<(&str, &str)> = others.map(|m| (m.uid.as_str(), m.file.as_str())).collect();
        if others.len() < 2 {
            return self.refuse(login, "There are not enough tracks to shuffle!");
        }
        if arguments != "confirm" {
            let question = format!("Shuffle the {} tracks of the server", self.maps.len());
            let warning = Some("Their current order will be lost!");
            return self.ask_warned(login, &question, warning, "Shuffle", "admin shuffle confirm".into());
        }
        others.sort_by_cached_key(|(uid, _)| {
            let mut dice = DefaultHasher::new();
            (self.now, &self.settings.key, uid).hash(&mut dice);
            dice.finish()
        });
        let files: Vec<Value> = others.into_iter().map(|(_, file)| file.into()).collect();
        self.close_window(login);
        self.call("ChooseNextChallengeList", vec![files.into()]);
        self.save_map_list();
        let who = self.signed(login);
        self.say(format!("{who} shuffles the tracks!"));
    }

    /// For the dashboard.
    pub(super) fn tell_maps(&mut self) {
        let uids = self.maps.iter().map(|m| m.uid.clone()).collect();
        self.save(Write::ServerMaps { server: self.settings.key.clone(), uids });
    }

    pub(super) fn save_map_list(&mut self) {
        let file = self.settings.match_settings.clone();
        if !file.is_empty() {
            self.call("SaveMatchSettings", vec![file.into()]);
        }
        self.tell_maps();
        self.act(Action::ReadMapList);
    }
}
