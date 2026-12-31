//! Replays read little by little, when nobody waits for them: they tell the
//! checkpoints of the records and the route behind.
//!
//! One every few minutes on each site, for all servers together, on the track
//! somebody plays: those of the players who are there first, then the best records. None is asked for twice, also
//! when it is not there, and nothing is after a refusal.

use super::{Remote, records::Record, session::Session};
use crate::store::Write;
use std::sync::atomic::{AtomicI64, Ordering};

/// Seconds between two of them on the same site.
pub(super) const SLOW_PAUSE: i64 = 5 * 60;
/// tmrpg.com may say the same of a replay it does not have and of one it refuses: after so many in
/// a row, it is left alone for a day.
const MISSING: usize = 5;
/// Until when, in the database.
const LEFT_ALONE: &str = "replays rest";
const DAY: i64 = 24 * 3600;

/// Where replays are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplaySite {
    Tmx,
    Tmrpg,
}

impl ReplaySite {
    /// How many are read in a day, at most. tmrpg.com has its ranks read every day as well.
    fn each_day(self) -> usize {
        match self {
            Self::Tmx => 100,
            Self::Tmrpg => 30,
        }
    }

    /// In the database.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tmx => "tmx",
            Self::Tmrpg => "tmrpg",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Tmx, Self::Tmrpg].into_iter().find(|s| s.name() == name)
    }
}

/// When each site was last asked. All servers share it, so that one of them asks at a time.
#[derive(Debug, Default)]
pub struct ReplayClock([AtomicI64; 2]);

impl ReplayClock {
    /// The time to wait for, unless it is the turn of who asks. `known` is from the database.
    fn claim(&self, site: ReplaySite, now: i64, known: i64) -> Result<(), i64> {
        let clock = &self.0[site as usize];
        let last = clock.load(Ordering::SeqCst);
        let next = last.max(known) + SLOW_PAUSE;
        if now < next {
            return Err(next);
        }
        let mine = clock.compare_exchange(last, now, Ordering::SeqCst, Ordering::SeqCst);
        mine.map(|_| ()).map_err(|other| other + SLOW_PAUSE)
    }
}

/// When each site is looked at again by this server.
#[derive(Debug, Default)]
pub(super) struct SlowReads([i64; 2]);

impl Session {
    /// Asks for one replay, if there is one to ask for.
    pub(super) fn read_slowly(&mut self) {
        // Without the checkpoints of the track, a replay does not tell its route.
        if self.gates().is_none() {
            return;
        }
        for site in [ReplaySite::Tmx, ReplaySite::Tmrpg] {
            if self.now < self.slow_reads.0[site as usize] {
                continue;
            }
            let next = match site {
                ReplaySite::Tmx => self.next_on_tmx(),
                ReplaySite::Tmrpg => self.next_on_tmrpg(),
            };
            let Some((login, time)) = next else { continue };
            if let Err(later) = self.may_read_slowly(site) {
                self.slow_reads.0[site as usize] = later;
                continue;
            }
            self.slow_reads.0[site as usize] = self.now + SLOW_PAUSE;
            return match site {
                ReplaySite::Tmx => {
                    self.replay_asked(site, &login, time);
                    self.ask_tmx(login, time);
                }
                ReplaySite::Tmrpg => self.ask_tmrpg(login, time),
            };
        }
    }

    /// Or the time to look again.
    fn may_read_slowly(&mut self, site: ReplaySite) -> Result<(), i64> {
        let rest = match site {
            ReplaySite::Tmx => self.store.tmx_rest(),
            ReplaySite::Tmrpg => self.store.site_rest(),
        };
        if rest > self.now {
            return Err(rest);
        }
        if site == ReplaySite::Tmrpg {
            // Players who compare may miss some more meanwhile: that changes nothing.
            let until = self.store.setting(&self.settings.key, LEFT_ALONE).and_then(|at| at.parse().ok()).unwrap_or(0);
            if until > self.now {
                return Err(until);
            }
            if let Some(last) = self.store.replays_missing(site, MISSING, until.max(self.now - DAY)) {
                let until = last + DAY;
                self.save(Write::SharedSetting { name: LEFT_ALONE.into(), value: until.to_string() });
                return Err(until);
            }
        }
        let (count, last) = self.store.replays_asked_since(site, self.now - DAY);
        if count >= site.each_day() {
            return Err(self.now + 2 * SLOW_PAUSE);
        }
        self.settings.replay_clock.claim(site, self.now, last)
    }

    /// It counts as asked for whatever comes of it.
    pub(super) fn replay_asked(&mut self, site: ReplaySite, login: &str, time: u32) {
        self.replays.asked.insert((site, login.into(), time), false);
        let uid = self.map.uid.clone();
        self.save(Write::ReplayAsked { site, uid, login: login.into(), time, at: self.now });
    }

    /// The site has it or not, but there is no need to ask again.
    pub(super) fn replay_answered(&mut self, site: ReplaySite, uid: &str, login: &str, time: u32, found: bool) {
        if uid == self.map.uid
            && let Some(answered) = self.replays.asked.get_mut(&(site, login.into(), time))
        {
            *answered = true;
        }
        self.save(Write::ReplayAnswered { site, uid: uid.into(), login: login.into(), time, found });
    }

    /// Whether the times of this record are known without its route, and no replay was read for it.
    pub(super) fn lacks_route(&self, record: &Record) -> bool {
        let read = self.replays.known.get(&(record.login.clone(), record.time));
        !record.checkpoints.is_empty()
            && !self.replays.routes.contains_key(&record.checkpoints)
            && !read.is_some_and(|checkpoints| self.replays.routes.contains_key(checkpoints))
            && self.way_of_run(&record.login, &record.checkpoints).is_none()
    }

    /// Those that were read before routes were kept are read once more.
    fn next_on_tmx(&self) -> Option<(String, u32)> {
        let board = self.replays.board().filter(|_| self.settings.tmx_replays && self.replays.list().is_some())?;
        let unread = |r: &&Record| {
            let run = (r.login.clone(), r.time);
            let asked = self.was_asked(ReplaySite::Tmx, r) || self.replays.route_asked == Some(r.time);
            !asked && (self.lacks_route(r) || !self.replays.known.contains_key(&run) && !self.is_known_elsewhere(r))
        };
        self.first_to_read(board.all().iter().filter(unread))
    }

    /// Whether the times and the route of this record of TMX are known for the same run, driven here
    /// or read on tmrpg.com. TMX gives other logins: the time says so, when nobody else has it.
    fn is_known_elsewhere(&self, record: &Record) -> bool {
        let alone = self.replays.list().unwrap_or_default().iter().filter(|r| r.time == record.time).count() == 1;
        let boards = [Some(&self.local), self.board(Remote::Rpg), self.board(Remote::Dedimania)];
        alone
            && boards.into_iter().flatten().any(|b| {
                let mut same = b.all().iter().filter(|r| r.time == record.time);
                let run = same.next().filter(|_| same.next().is_none());
                run.is_some_and(|r| !r.checkpoints.is_empty() && !self.lacks_route(r))
            })
    }

    /// The replays of TMX are there too, but they are read on TMX.
    fn next_on_tmrpg(&self) -> Option<(String, u32)> {
        let board = self.board(Remote::Rpg).filter(|_| self.settings.rpg_replays && self.settings.fill_replays)?;
        let on_tmx = match self.replays.list() {
            None if self.settings.tmx_replays => return None,
            list => list.unwrap_or_default(),
        };
        let unread = |r: &&Record| {
            (r.checkpoints.is_empty() || self.lacks_route(r))
                && !self.was_asked(ReplaySite::Tmrpg, r)
                && !on_tmx.iter().any(|t| t.time == r.time)
                && !self.is_only_on_dedimania(r)
        };
        self.first_to_read(board.all().iter().filter(unread))
    }

    /// Those of the players who are here come first, then the best. TMX gives other logins, so the
    /// time says whose they are.
    fn first_to_read<'a>(&self, unread: impl Iterator<Item = &'a Record>) -> Option<(String, u32)> {
        let boards = [Some(&self.local), self.board(Remote::Rpg), self.board(Remote::Dedimania)];
        let of = |login| boards.iter().flatten().filter_map(move |b| self.own(b, login)).map(|(_, r)| r.time);
        let here: Vec<u32> = self.players.keys().flat_map(|login| of(login)).collect();
        unread.min_by_key(|r| !here.contains(&r.time)).map(|r| (r.login.clone(), r.time))
    }

    fn was_asked(&self, site: ReplaySite, record: &Record) -> bool {
        self.replays.asked.contains_key(&(site, record.login.clone(), record.time))
    }
}
