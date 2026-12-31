//! Checkpoints, finishes and new records, and the time everybody plays.

use super::{
    Remote, ServerTime,
    clear::Moving,
    events::Action,
    news::{News, words},
    player::Player,
    records::Record,
    run::{Finish, is_complete},
    sections::{Choice, Driven, Drives},
    session::{RemoteState, Session},
    text::{self, color::*},
};
use crate::{
    services::dedimania,
    store::{Spent, Write},
};

/// Section times are read again after this long.
const SECTIONS_AGE: i64 = 5 * 60;
/// Better local ranks than this are announced to everybody.
pub(super) const LOCAL_TOP: usize = 100;
/// Dedimania refuses shorter runs, and maps with a shorter author time.
const DEDIMANIA_MIN_TIME: u32 = 6_000;
const DEDIMANIA_MIN_AUTHOR: u32 = 8_000;

/// The login of a player on the local network ends with an address.
pub(super) fn is_on_lan(login: &str) -> bool {
    login.contains('/') || login.rsplit('_').nth(1).is_some_and(|ip| ip.contains('.'))
}

impl Session {
    pub(super) fn checkpoint(&mut self, login: &str, time: u32, index: usize) {
        self.active(login);
        if index == 0 {
            self.keep_attempt(login);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        if index == 0 {
            player.forget_run();
            // The reference may have changed since the last run.
            player.reference = None;
        }
        let mut look = self.course_goes_on(login, time, index);
        let Some(player) = self.players.get_mut(login) else { return };
        player.run.checkpoint(index, time);
        player.on_the_way = true;
        let checkpoints = player.run.checkpoints().to_vec();
        // The last one is the finish line.
        if self.map.checkpoints.is_none_or(|n| index + 1 < n as usize) {
            self.is_on_the_way(login);
        }
        self.save(Write::LiveRun {
            server: self.settings.key.clone(),
            login: login.to_owned(),
            uid: self.map.uid.clone(),
            checkpoints,
        });
        self.refresh_compare(login);
        look |= self.seems_off_record(login);
        if look {
            self.look_at_paths(false);
        }
    }

    /// Most runs end before the finish line, and still have good sections.
    pub(super) fn keep_attempt(&mut self, login: &str) {
        let Some(checkpoints) = self.players.get_mut(login).and_then(|p| p.run.give_up()) else { return };
        tracing::debug!("{login} gave up after {} checkpoints", checkpoints.len());
        self.path_ends(login, &checkpoints, false);
        self.save(Write::Attempt {
            server: self.settings.key.clone(),
            login: login.to_owned(),
            uid: self.map.uid.clone(),
            checkpoints,
            at: self.now,
        });
    }

    /// The sections of this map. Other servers may add some, so they are read again sometimes.
    pub(super) fn drives(&mut self) -> &Drives {
        self.drives_mut()
    }

    pub(super) fn drives_mut(&mut self) -> &mut Drives {
        let record = self.record_time();
        let (uid, now) = (&self.map.uid, self.now);
        if self.drives.as_ref().is_none_or(|(of, at, _)| of != uid || now - at > SECTIONS_AGE) {
            let mut drives = self.store.drives(uid);
            if !self.settings.section_limits.routes {
                drives.go_by_number();
            }
            self.drives = Some((uid.clone(), now, drives));
            self.paths.forget_bests();
        }
        let drives = &mut self.drives.as_mut().unwrap().2;
        let route = record.filter(|_| self.settings.section_limits.routes).and_then(|time| {
            let read = self.replays.route.as_ref().filter(|(of, gates)| *of == time && !gates.is_empty());
            read.map(|(_, gates)| &gates[..]).or_else(|| drives.route_in(time)).map(<[u16]>::to_vec)
        });
        // The routes have other numbers then.
        if drives.set_record(route) {
            self.paths.forget_bests();
        }
        drives
    }

    /// Keeps them up to date: what was just saved cannot be read yet.
    pub(super) fn add_to_sections(&mut self, write: &Write) {
        if matches!(
            write,
            Write::Run { .. }
                | Write::Attempt { .. }
                | Write::SectionPlaces { .. }
                | Write::Route { .. }
                | Write::SectionChoice { .. }
                | Write::SectionsSince { .. }
                | Write::DeleteRecord { .. }
        ) {
            self.paths.forget_bests();
        }
        let Some((of, _, drives)) = &mut self.drives else { return };
        match write {
            Write::SectionPlaces { uid, login, sections } if uid == of => {
                let who = drives.person(login, self.players.get(login).map_or("", |p| &p.nickname));
                drives.places.extend(sections.iter().map(|&(i, time, from, to)| ((who, i, time), (from, to))));
            }
            Write::Route { uid, gates, time } if uid == of => drives.know_route(gates, *time),
            Write::Run { uid, login, checkpoints, at, .. } | Write::Attempt { uid, login, checkpoints, at, .. }
                if uid == of && !checkpoints.is_empty() =>
            {
                let who = drives.person(login, self.players.get(login).map_or("", |p| &p.nickname));
                drives.runs.push(Driven { who, at: *at, checkpoints: checkpoints.clone() });
            }
            Write::SectionChoice { uid, login, section, time, kept, by, .. } if uid == of => {
                let who = drives.person(login, "");
                drives.choices.insert((who, *section, *time), Choice { kept: *kept, own: by == login });
            }
            Write::SectionsSince { uid, at } if uid == of => drives.count_from(*at),
            Write::DeleteRecord { uid, login } if uid == of => drives.forget(login),
            _ => {}
        }
    }

    pub(super) fn keep_attempts(&mut self) {
        for login in self.logins() {
            self.keep_attempt(&login);
        }
    }

    pub(super) fn finish(&mut self, login: &str, time: u32) {
        let placed = time == 0 && self.players.get_mut(login).is_some_and(|p| p.is_placed(self.now));
        if !placed {
            self.active(login);
        }
        let count = self.map.checkpoints;
        let Some(player) = self.players.get_mut(login) else { return };
        let had_checkpoints = !player.run.checkpoints().is_empty();
        let ended = player.progress().to_vec();
        if time == 0 {
            self.keep_attempt(login);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        player.on_the_way = false;
        let finish = player.run.finish(time, count);
        if had_checkpoints || time > 0 {
            self.save(Write::ClearLiveRun { server: self.settings.key.clone(), login: login.to_owned() });
        }
        match finish {
            Finish::Abandoned => {
                let player = self.players.get_mut(login).unwrap();
                player.end_run(ended);
                self.refresh_compare(login);
            }
            Finish::Valid { time, checkpoints } => {
                let player = self.players.get_mut(login).unwrap();
                player.arrived.clone_from(&checkpoints);
                player.finished = true;
                let nickname = player.nickname.clone();
                self.show_compare(login);
                // Before: what is saved cannot be read at once.
                self.path_ends(login, &checkpoints, true);
                self.record(ServerTime { login: login.to_owned(), nickname, time, checkpoints }, false);
            }
            Finish::ToConfirm { time } => {
                tracing::info!("checking a finish of {login} ({time} ms) with the game server");
                let player = self.players.get_mut(login).unwrap();
                player.finished = true;
                if is_complete(&ended, time, count) {
                    player.arrived = ended;
                }
                self.show_compare(login);
                self.act(Action::ReadRanking);
            }
        }
        self.moves(login, Moving::No);
    }

    /// Takes the best times known to the game server that Warden missed.
    pub(super) fn confirm(&mut self, ranking: Vec<ServerTime>, quiet: bool) {
        for entry in ranking {
            let better = self.own(&self.local, &entry.login).is_none_or(|(_, r)| entry.time < r.time);
            if !better {
                continue;
            }
            if !is_complete(&entry.checkpoints, entry.time, self.map.checkpoints) {
                tracing::warn!("time of {} refused: its checkpoints do not match", entry.login);
                continue;
            }
            // A record deleted by an admin stays in the ranking of the game server.
            let deleted = self.store.preferences(&entry.login).remove(&format!("deleted:{}", self.map.uid));
            if deleted.is_some_and(|t| t == entry.time.to_string()) {
                continue;
            }
            self.record(entry, quiet);
        }
    }

    /// Saves a complete run, and announces it when it is a new record of the player.
    fn record(&mut self, run: ServerTime, quiet: bool) {
        self.save(Write::Run {
            server: self.settings.key.clone(),
            uid: self.map.uid.clone(),
            login: run.login.clone(),
            time: run.time,
            checkpoints: run.checkpoints.clone(),
            at: self.now,
        });
        let best = self.personal_best(&run.login);
        let record = Record {
            login: run.login.clone(),
            nickname: run.nickname.clone(),
            time: run.time,
            set_at: self.now,
            checkpoints: run.checkpoints,
        };
        // One message for all rankings. The remote ranks come from the lists
        // already loaded, so nobody waits for a web site.
        let mut ranks = Vec::new();
        let mut announce_all = false;
        let mut equaled: Vec<String> = Vec::new();
        let own = self.own(&self.local, &record.login).filter(|(_, r)| r.time == record.time);
        if let Some((rank, _)) = own {
            equaled.push(format!("{RANK}{rank}.{RECORD} Local"));
            announce_all |= rank <= LOCAL_TOP;
        }
        let local = self.local.submit_as(record.clone(), &self.accounts.of(&record.login));
        if let Some(gain) = &local {
            ranks.push(format!("{RANK}{}.{RECORD} Local", gain.rank));
            announce_all |= gain.rank <= LOCAL_TOP;
        }
        for remote in [Remote::Rpg, Remote::Dedimania] {
            // Only what was driven live goes to Dedimania, not what is caught up at the start.
            if !self.sends(remote) || (remote == Remote::Dedimania && (quiet || !self.fits_dedimania(&record))) {
                continue;
            }
            let mut moved = None;
            let mut first = false;
            let gain = match self.remote.get_mut(&remote) {
                Some(RemoteState::Ready { board, .. }) => match board.submit(record.clone()) {
                    Some(gain) if remote == Remote::Dedimania && gain.rank > dedimania::MAX_RANK as usize => {
                        board.remove(&record.login);
                        false
                    }
                    Some(gain) => {
                        first = gain.rank == 1;
                        ranks.push(format!("{RANK}{}.{RECORD} {}", gain.rank, remote.name()));
                        announce_all = true;
                        if let Some(game) = self.settings.ranking.filter(|_| remote == Remote::Rpg) {
                            let before = gain.previous.map(|(rank, _)| rank);
                            let passed = &board.all()[gain.rank..before.unwrap_or(board.all().len())];
                            moved = Some(Write::RankingMoved {
                                game,
                                login: record.login.clone(),
                                rank: gain.rank,
                                before,
                                passed: passed.iter().map(|r| r.login.clone()).collect(),
                            });
                        }
                        true
                    }
                    None => {
                        if let Some(rank) = board.equaled(&record.login, record.time) {
                            equaled.push(format!("{RANK}{rank}.{RECORD} {}", remote.name()));
                            announce_all = true;
                        }
                        false
                    }
                },
                // The other time is unknown: a new local record is worth sending.
                Some(RemoteState::Waiting | RemoteState::Loading | RemoteState::Failed) => local.is_some(),
                Some(RemoteState::UnknownMap) | None => false,
            };
            if let Some(moved) = moved {
                self.save(moved);
            }
            if gain
                && remote == Remote::Rpg
                && let Some(board) = self.board(remote)
            {
                let (uid, records) = (self.map.uid.clone(), board.times());
                self.save(Write::RpgRanks { uid, records, part: self.part_here() });
            }
            if gain {
                self.deliver(remote, &record, first);
            }
        }
        if best.is_none_or(|b| record.time < b) {
            self.tell_outside(|s| News::Record {
                name: words(&record.nickname),
                map: words(&s.map.name),
                time: record.time,
                gain: best.map(|b| b - record.time),
                ranks: words(&ranks.join(", ")),
            });
        }
        if ranks.is_empty() && equaled.is_empty() {
            return;
        }
        if !quiet {
            let nickname = text::colored(&record.nickname);
            let time = text::time(record.time);
            let gain = best.filter(|&b| b > record.time).map(|b| format!(" $n(-{})$m", text::time(b - record.time)));
            let message = if ranks.is_empty() {
                format!(
                    "{RECORD}{HIGHLIGHT}{nickname}$z$s{RECORD} equaled his/her {} Record!  Time: {HIGHLIGHT}{time}",
                    equaled.join(", ")
                )
            } else {
                ranks.extend(equaled.iter().map(|rank| format!("equaled {rank}")));
                format!(
                    "{RECORD}{HIGHLIGHT}{nickname}$z$s{RECORD} finished in {HIGHLIGHT}{time}{RECORD}{}: {} Record!",
                    gain.unwrap_or_default(),
                    ranks.join(", ")
                )
            };
            if announce_all {
                self.say(message);
            } else {
                self.tell(&record.login, message);
            }
        }
        self.refresh_records_panels();
    }

    fn fits_dedimania(&self, record: &Record) -> bool {
        self.map.author_time.is_none_or(|t| t >= DEDIMANIA_MIN_AUTHOR)
            && record.time >= DEDIMANIA_MIN_TIME
            && is_complete(&record.checkpoints, record.time, self.map.checkpoints)
            && !is_on_lan(&record.login)
    }

    fn deliver(&mut self, remote: Remote, record: &Record, first: bool) {
        self.sent.push((remote, record.clone()));
        match remote {
            Remote::Rpg => self.act(Action::SendReplay {
                uid: self.map.uid.clone(),
                login: record.login.clone(),
                time: record.time,
            }),
            Remote::Dedimania => {
                let payload = dedimania::Delivery::new(&self.map, record, first);
                self.save(Write::Deliver {
                    server: self.settings.key.clone(),
                    service: remote.key().into(),
                    subject: format!("{}/{}", self.map.uid, record.login),
                    payload: serde_json::to_string(&payload).unwrap_or_default(),
                    at: self.now,
                });
            }
        }
    }

    /// Time on the map since it was last saved.
    pub(super) fn time_lately(&self, player: &Player) -> Spent {
        if player.spectator {
            let seconds = (self.now - player.counted_from.max(self.map_since)).max(0);
            Spent { watching: seconds, ..Spent::default() }
        } else {
            Spent { driving: player.driven + player.driving_since(self.now), ..Spent::default() }
        }
    }

    pub(super) fn count_play_time(&mut self, login: &str) {
        let now = self.now;
        let Some(player) = self.players.get_mut(login) else { return };
        player.count_driving(now);
        let watched = (now - player.counted_from.max(self.map_since)).max(0);
        player.counted_from = now;
        let spectating = player.spectator;
        let driven = std::mem::take(&mut player.driven);
        let seconds = if spectating { watched } else { driven };
        let joined_at = player.joined_at;
        self.save(Write::Visit {
            server: self.settings.key.clone(),
            login: login.to_owned(),
            joined_at,
            spectating,
            seconds,
            at: now,
        });
        if seconds > 0 && !self.map.uid.is_empty() {
            self.save(Write::PlayTime {
                uid: self.map.uid.clone(),
                login: login.to_owned(),
                spectating,
                seconds,
                at: now,
            });
        }
    }
}
