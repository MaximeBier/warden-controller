//! Asks the game server where the cars were, to know which checkpoints are
//! behind a section time.
//!
//! The answer holds all that was driven since the track began, and the game
//! server does nothing else meanwhile. So it is only asked when a time may be
//! the best of its section, or tell something else that is new, and not again
//! at once. When that takes too long, it is asked one last time at the end of
//! the track. Until then, a run that finished may be asked for alone, which is
//! short: the game server only gives the best one of a player.

use super::{
    checkpoints::ALL_SOURCES,
    events::Action,
    route::{FINISH, Gate, Leaves, Path, UNKNOWN},
    sections::{Best, Driven, Place, is_below, sections_between},
    session::Session,
    text,
};
use crate::store::Write;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
};

/// Milliseconds the game server needs in any case, and for a second of driving.
/// It took 60 after 4 minutes of one player, and 138 after 33 minutes of four.
const LEAST: f64 = 50.0;
const COST: f64 = 0.02;
/// The most that was seen for each second of driving, with the detailed positions of some servers.
const WORST: f64 = 0.25;
/// Seconds of driving after which what was measured on this track weighs more than `COST`.
const TRUST: f64 = 4_000.0;
/// The same against what this server needed before: its settings may have changed since.
const LEARNT: f64 = 500.0;
/// What was learnt before a relaunch may be too low for the rest of the track: a pause that should
/// have taken 248 ms took 429. The first question allows for so many times more.
const UNSURE: f64 = 1.5;
/// Seconds of a player's driving that the game server keeps in the detailed form. What comes after
/// costs nothing. It keeps all of the short form.
const KEPT: u32 = 36 * 60;
/// From here on, in milliseconds for each second of driving, the positions are detailed.
const DETAILED: f64 = 0.12;
/// What this server needs for each second of driving, in the database.
const PACE: &str = "paths cost";
/// The finished runs whose way was not read, in the database: their track, then one on each line.
const TO_READ: &str = "paths to read";
/// The track, then who was told there that they left the route of the record, in the database.
const TOLD_LEFT: &str = "left the route";
/// Failures before Warden leaves this track alone.
const PATIENCE: u32 = 3;
/// Seconds between two questions, at least. Times that come meanwhile share the next one.
pub(super) const REST: i64 = 5;
/// An answer that takes no longer, in milliseconds, is felt by nobody.
const SHORT: i64 = 50;
/// Up to what is expected to take so many milliseconds, a first time where routes part is read too.
const EARLY: f64 = 100.0;
/// For so many milliseconds more, the next question waits another second.
const LONGER: i64 = 4;
/// Seconds after a relaunch before the runs that were not read are asked for.
const SETTLED: i64 = 30;
/// Two answers about the same run may differ by so many milliseconds in when it began.
const SAME_RUN: i64 = 1_000;
/// A section time older than this, in milliseconds, is no news any more.
const OLD: i64 = 60_000;
/// A run this many percent behind the best record still tells what is fast.
const GOOD: u64 = 10;
/// The blue of the original messages about sections.
const SECTOR: &str = "$29f";

/// A run, from its first checkpoint on: what is known of its way, and what was said of it.
#[derive(Debug)]
pub(super) struct Course {
    login: String,
    /// When it began, in milliseconds.
    pub start: i64,
    /// Its checkpoints, as far as they were read.
    pub way: Vec<u16>,
    /// So many of its sections were compared with the best ones. The next ones wait until the way
    /// is read, so that they are told in their order.
    compared: usize,
    /// Those of them that may be the best on their route, while nothing could tell which one it is.
    unsure: Vec<usize>,
    /// Whether it left the route of the record, and the player was told.
    pub left: Leaves,
    pub over: bool,
    /// It ended, and was not looked at since.
    to_read: Option<Path>,
}

#[derive(Debug, Default)]
pub(super) struct Paths {
    gates: Option<Arc<Vec<Gate>>>,
    /// Those going on, the last one of each player, and those that ended and were not looked at.
    courses: Vec<Course>,
    /// A time that may count was not looked at yet.
    waiting: bool,
    /// The same for the first time in a section: the next finish is soon enough on a long track.
    unplaced: bool,
    /// Players who drove here so long that the game server no longer keeps their way.
    full: HashSet<String>,
    /// A finish waits for the next question.
    finish_waits: bool,
    asked: bool,
    pub asked_at: i64,
    /// A question that comes too early waits until then.
    due: Option<i64>,
    failures: u32,
    /// Finished runs that wait to be read alone, by their player.
    alone: BTreeMap<String, Path>,
    /// The best time of each player since the track began: the game server gives no other run.
    fastest: HashMap<String, u32>,
    /// Runs could not be read alone, so many times in a row.
    alone_failed: u32,
    /// How long the last one took, in milliseconds.
    alone_took: u32,
    /// Player and section: told once that they may have missed a checkpoint there.
    pub warned: HashSet<(String, usize)>,
    /// Told once on this track that they left the route of the record, also when it begins again.
    pub told_left: BTreeSet<String>,
    /// The track they are of.
    uid: String,
    /// Seconds of driving on this track, by each player.
    driven_by: HashMap<String, u32>,
    /// How long the last answer took in milliseconds, and [`Paths::kept`] then.
    last: Option<(u32, u32)>,
    /// Milliseconds for each second of driving, as this server needed them before.
    learnt: Option<f64>,
    /// Players drove on this track before Warden came.
    driven_before: bool,
    /// Times to beat, those of the runs going on included.
    bests: Option<HashMap<Place, Best>>,
}

impl Paths {
    /// This player drove some more seconds.
    fn count(&mut self, login: &str, seconds: u32) {
        let driven = self.driven_by.entry(login.to_owned()).or_default();
        *driven = driven.saturating_add(seconds);
    }

    /// Seconds of driving on this track that the game server keeps.
    fn kept(&self) -> u32 {
        let detailed = self.each(self.before()) >= DETAILED;
        let kept = self.driven_by.values().map(|n| if detailed { *n.min(&KEPT) } else { *n });
        kept.fold(0, u32::saturating_add)
    }

    pub fn forget_bests(&mut self) {
        self.bests = None;
    }

    pub fn answer_lost(&mut self) {
        self.waiting |= std::mem::take(&mut self.asked);
    }

    /// Whether an answer would tell where this player was.
    pub fn may_tell(&self, login: &str) -> bool {
        !self.full.contains(login)
    }

    /// The run a player is in, or their last one.
    pub fn last_course(&self, login: &str) -> Option<&Course> {
        self.courses.iter().rev().find(|c| c.login == login)
    }

    fn course_going_on(&mut self, login: &str) -> Option<&mut Course> {
        self.courses.iter_mut().rev().find(|c| c.login == login).filter(|c| !c.over)
    }

    /// The run of an answer.
    pub fn course_of(&mut self, path: &Path) -> Option<&mut Course> {
        self.courses.iter_mut().find(|c| c.login == path.login && (c.start - path.start).abs() < SAME_RUN)
    }

    /// Seconds between the last question and the next one. The game stops for the answer: after
    /// 100 ms, that is 17 seconds, and nearly two minutes after 500 ms.
    pub fn rest(&self) -> i64 {
        let took = self.last.map_or(0, |(took, _)| i64::from(took));
        REST + (took - SHORT).max(0) / LONGER
    }

    /// The age, in milliseconds, up to which something is still news: it may have waited for its turn.
    pub fn news_age(&self) -> i64 {
        OLD.max((self.rest() + SETTLED) * 1_000)
    }

    /// What the next answer should take, in milliseconds.
    fn cost(&self) -> f64 {
        let took = self.last.map_or(0.0, |(took, _)| f64::from(took));
        let margin = if self.driven_before && self.last.is_none() && self.learnt.is_some() { UNSURE } else { 1.0 };
        (LEAST + margin * self.each(self.before()) * f64::from(self.kept())).max(took)
    }

    /// The part of it for each second of driving, and the seconds after which this track tells more.
    fn before(&self) -> (f64, f64) {
        match self.learnt {
            Some(each) => (each, LEARNT),
            // No early answer told what a long track costs.
            None if self.driven_before => (WORST, LEARNT),
            None => (COST, TRUST),
        }
    }

    /// The same, once this track told its own.
    fn each(&self, (before, trust): (f64, f64)) -> f64 {
        let (took, driven) = self.last.map_or((0.0, 0.0), |(took, driven)| (f64::from(took), f64::from(driven)));
        ((took - LEAST).max(0.0) + before * trust) / (driven + trust)
    }

    /// What to remember of it.
    fn learn(&self) -> Option<f64> {
        self.last.map(|_| self.each((self.before().0, LEARNT))).or(self.learnt)
    }
}

impl Session {
    /// Another track, or the same one again: the game server forgot the ways.
    pub(super) fn new_paths(&mut self) {
        let (learnt, uid) = (self.paths.learn(), self.map.uid.clone());
        let told_left = if uid == self.paths.uid {
            std::mem::take(&mut self.paths.told_left)
        } else if self.paths.uid.is_empty() {
            // Warden was relaunched, on this track or on another one.
            let saved = self.store.setting(&self.settings.key, TOLD_LEFT).unwrap_or_default();
            let mut words = saved.split(' ').map(str::to_owned);
            if words.next().as_ref() == Some(&uid) { words.collect() } else { BTreeSet::new() }
        } else {
            let (server, name) = (self.settings.key.clone(), TOLD_LEFT.to_owned());
            self.save(Write::Setting { server, name, value: String::new() });
            BTreeSet::new()
        };
        self.paths = Paths { learnt, told_left, uid, ..Paths::default() };
        if self.settings.section_limits.routes && !self.map.file.is_empty() {
            self.act(Action::ReadGates { uid: self.map.uid.clone(), file: self.map.file.clone() });
        }
    }

    pub(super) fn gates_read(&mut self, uid: &str, gates: Result<Vec<Gate>, String>) {
        if uid != self.map.uid {
            return;
        }
        match gates {
            Ok(gates) => self.paths.gates = Some(Arc::new(gates)),
            Err(e) => tracing::warn!("the checkpoints of {uid} are not known, sections go by their number: {e}"),
        }
    }

    /// The checkpoints of the track, when they are those the game counts.
    pub(super) fn gates(&self) -> Option<Arc<Vec<Gate>>> {
        let gates = self.paths.gates.as_ref().filter(|g| self.paths.failures < PATIENCE && !g.is_empty())?;
        // With laps, all of them count again in each.
        let in_a_lap = gates.iter().filter(|g| g.id != FINISH).count() as u32 + 1;
        self.map.checkpoints.is_none_or(|n| n % in_a_lap == 0).then(|| gates.clone())
    }

    /// Before the run knows this checkpoint. Tells whether its way has to be read.
    pub(super) fn course_goes_on(&mut self, login: &str, time: u32, index: usize) -> bool {
        let start = self.clock() - i64::from(time);
        if index == 0 {
            self.paths.courses.retain(|c| c.login != login || c.to_read.is_some());
        }
        match self.paths.course_going_on(login).filter(|_| index > 0) {
            // News may come late, never early.
            Some(course) => course.start = course.start.min(start),
            None => self.paths.courses.push(Course {
                login: login.to_owned(),
                start,
                way: vec![],
                compared: index,
                unsure: vec![],
                left: Leaves::No,
                over: false,
                to_read: None,
            }),
        }
        let Some(section) = self.section_time(login, time, index) else { return false };
        let warned = self.warn_if_too_fast(login, index, section);
        self.compare_section(login, index, section, warned)
    }

    /// Since the checkpoint before, when the run is known from its start.
    fn section_time(&self, login: &str, time: u32, index: usize) -> Option<u32> {
        let run = &self.players.get(login)?.run;
        let known = index == 0 || run.is_trusted() && run.checkpoints().len() == index;
        known.then(|| time.saturating_sub(index.checked_sub(1).map_or(0, |i| run.checkpoints()[i])))
    }

    /// Whoever misses a checkpoint is glad to know at once. Nothing is hidden. When the route of the
    /// record is known, they are told that they left it instead.
    /// Tells whether the time is that fast, also when it was said before.
    fn warn_if_too_fast(&mut self, login: &str, section: usize, time: u32) -> bool {
        if self.drives().record().is_some() {
            return false;
        }
        let limits = &self.settings.section_limits;
        let first = self.personal_best(login).is_none();
        let percent = if first { limits.warn_first } else { limits.warn };
        // Over the finish line, no checkpoint is missing.
        let last = self.map.checkpoints == Some(section as u32 + 1);
        let too_fast = !last && self.best_known_section(section).is_some_and(|best| is_below(time, best, percent));
        if !too_fast || !self.paths.warned.insert((login.to_owned(), section)) {
            return too_fast;
        }
        let (name, time) = (section + 1, text::time(time));
        tracing::info!("{login} is told that {time} in section {name} is very fast (first run: {first})");
        let words = if first {
            format!("{time} in sector {name} beats all known times. You probably missed a checkpoint.")
        } else {
            format!(
                "{time} in sector {name} is unusually fast. If you missed a checkpoint, hide it with /secrecs {name}."
            )
        };
        self.tell(login, words);
        true
    }

    /// The player who beats the best time of a section is told, and whoever watches them. That is at
    /// once when all routes they may be on are still alike there, and nothing looks like another
    /// one. Otherwise `compare_read_sections` does it, once their way is read, and those that follow
    /// wait too.
    /// Tells whether the way has to be read.
    fn compare_section(&mut self, login: &str, section: usize, time: u32, warned: bool) -> bool {
        let Some(course) = self.paths.course_going_on(login) else { return false };
        let (way, others_wait) = (course.way.clone(), course.compared < section);
        let drives = self.drives();
        let places = drives.places_left(&way, section);
        // On a route nobody finished on, times are told without a question.
        let driven = places.iter().any(|place| drives.is_driven(*place));
        // Without any route, there is nothing to tell apart yet.
        let by_number = drives.routes.is_empty();
        let bests: Vec<Option<u32>> =
            places.iter().map(|place| self.best_of(*place).and_then(|best| best.time())).collect();
        let may_beat = bests.iter().flatten().any(|best| time < *best);
        let may_ask = !by_number && self.gates().is_some() && self.paths.may_tell(login);
        let first_here = may_ask && !places.is_empty() && bests.iter().all(Option::is_none);
        self.paths.unplaced |= first_here;
        // Early on a track, nobody feels it: where routes part, it is known at once which one it is.
        let tells = first_here && places.len() > 1 && self.paths.cost() <= EARLY;
        let readable = may_ask && self.may_ask_now();
        let best = match bests[..] {
            [best] => best,
            // Nobody will tell which one it was, so it has to be the best on all of them.
            _ if !readable => bests.into_iter().collect::<Option<Vec<_>>>().and_then(|all| all.into_iter().min()),
            _ => None,
        };
        let beaten = best.filter(|best| time < *best);
        let doubtful = beaten.is_some_and(|best| {
            warned || !by_number && self.is_doubtful(login, (section, time), (&places, best), readable)
        });
        if readable && (others_wait || places.len() > 1 && may_beat || doubtful) {
            tracing::debug!("section {} of {login} in {time} waits until their way is known", section + 1);
            return may_beat || tells;
        }
        let unsure = may_ask && may_beat && (doubtful || beaten.is_none());
        if let Some(course) = self.paths.course_going_on(login) {
            course.compared = section + 1;
            if unsure {
                course.unsure.push(section);
            }
        }
        if let Some(best) = beaten.filter(|_| !doubtful) {
            let who = self.who(login);
            if let Some(bests) = self.paths.bests.as_mut() {
                for place in places {
                    bests.entry(place).or_default().add(time, who);
                }
            }
            self.tell_section_record(login, section, time, best);
        }
        tells || may_ask && may_beat && driven
    }

    fn who(&mut self, login: &str) -> usize {
        let nickname = self.players.get(login).map(|p| p.nickname.clone()).unwrap_or_default();
        self.drives_mut().person(login, &nickname)
    }

    fn best_of(&mut self, place: Place) -> Option<Best> {
        if self.paths.bests.is_none() {
            let (_, expected, now) = self.for_judging();
            let limits = self.settings.section_limits.clone();
            let count = self.map.checkpoints.map(|n| n as usize);
            self.paths.bests = Some(self.drives().bests(count, expected.as_deref(), &limits, &now));
        }
        self.paths.bests.as_ref()?.get(&place).copied()
    }

    /// The way of a run is known up to here: its sections that were not told at once, and are the
    /// best on its route.
    fn compare_read_sections(&mut self, path: &Path) {
        let since = self.clock() - self.paths.news_age();
        let Some(course) = self.paths.course_of(path) else { return };
        let (from, way) = (course.compared, course.way.clone());
        course.compared = from.max(way.len());
        let mut sections = std::mem::take(&mut course.unsure);
        sections.extend(from..way.len());
        if !self.players.contains_key(&path.login) {
            return;
        }
        for section in sections.into_iter().filter(|s| *s < way.len().min(path.checkpoints.len())) {
            let end = path.checkpoints[section];
            let time = end - section.checked_sub(1).map_or(0, |before| path.checkpoints[before]);
            let places = self.drives().places_left(&way, section);
            let ([place], true) = (&places[..], way[section] != UNKNOWN && path.start + i64::from(end) >= since) else {
                continue;
            };
            // This one is among them.
            let who = self.who(&path.login);
            let best = self.best_of(*place).and_then(|best| best.besides(time, who));
            if let Some(best) = best.filter(|best| time < *best) {
                self.tell_section_record(&path.login, section, time, best);
            }
        }
    }

    fn tell_section_record(&mut self, login: &str, section: usize, time: u32, old: u32) {
        let (name, gap) = (self.section_name(section), text::gap(i64::from(time) - i64::from(old)));
        tracing::info!("{login} has the best time of section {name}: {time}, was {old}");
        let words = format!("{SECTOR}New secrec in sector {name}: {} ({gap})", text::time(time));
        for who in self.with_watchers(login) {
            if self.reads_of_sectors(&who) {
                self.tell(&who, &words);
            }
        }
    }

    /// Not again on this track.
    pub(super) fn keep_told_left(&mut self, login: &str) {
        self.paths.told_left.insert(login.to_owned());
        let told = self.paths.told_left.iter().map(String::as_str);
        let value = std::iter::once(&*self.map.uid).chain(told).collect::<Vec<_>>().join(" ");
        self.save(Write::Setting { server: self.settings.key.clone(), name: TOLD_LEFT.to_owned(), value });
    }

    /// Whether this player wants to read what happens in the sectors.
    pub(super) fn reads_of_sectors(&self, login: &str) -> bool {
        self.players.get(login).is_some_and(|p| p.sector_messages)
    }

    /// Who finished on a route nobody knew, and its number.
    fn tell_new_routes(&mut self, found: Vec<(String, Vec<u16>)>) {
        for (login, gates) in found {
            let Some(route) = self.drives().routes.iter().position(|r| r.gates == gates) else { continue };
            tracing::info!("{login} found route {} of {}: {gates:?}", route + 1, self.map.uid);
            if self.players.contains_key(&login) {
                // The others then have another number than before.
                let fastest = if route == 0 { ", the fastest" } else { "" };
                let words = format!("{SECTOR}New route found{fastest}: Route {} in /secrecs.", route + 1);
                for who in self.with_watchers(&login) {
                    self.tell(&who, &words);
                }
            }
        }
    }

    /// This player, and whoever watches them.
    fn with_watchers(&self, login: &str) -> Vec<String> {
        let id = self.players.get(login).map(|p| p.id);
        let watchers = self.watchers().into_iter().filter(|(_, watching)| watching.is_some() && *watching == id);
        std::iter::once(login.to_owned()).chain(watchers.map(|(watcher, _)| watcher)).collect()
    }

    /// In all runs that finished and whose times are known, here or elsewhere.
    /// None when even the best of them is slow: beating it says nothing.
    fn best_known_section(&self, section: usize) -> Option<u32> {
        let boards = || ALL_SOURCES.into_iter().filter_map(|s| self.source(s));
        let record = boards().filter_map(|b| b.best()).map(|r| r.time).min()?;
        let runs = || boards().flat_map(|b| b.all()).filter(|r| self.has_times(r));
        let best = runs().map(|r| r.time).min()?;
        if u64::from(best) * 100 > u64::from(record) * (100 + GOOD) {
            return None;
        }
        let time = |c: &[u32]| Some(c.get(section)? - section.checked_sub(1).map_or(0, |i| c[i]));
        runs().filter_map(|r| time(&r.checkpoints)).min()
    }

    pub(super) fn path_ends(&mut self, login: &str, checkpoints: &[u32], finished: bool) {
        let known = !checkpoints.is_empty() && self.settings.section_limits.routes && self.paths.may_tell(login);
        let Some(course) = self.paths.course_going_on(login) else { return };
        course.over = true;
        if !known {
            return;
        }
        let checkpoints = checkpoints.to_vec();
        let path = Path { login: login.to_owned(), start: course.start, checkpoints, finished };
        course.to_read = Some(path.clone());
        let way = course.way.clone();
        if !finished {
            return;
        }
        self.keep_paths_to_read();
        if self.may_read_alone(&path) {
            self.paths.alone.insert(path.login.clone(), path);
            self.read_alone();
        } else if self.tells_a_route(&way) {
            self.look_at_paths(true);
        }
    }

    /// Whether the way of a run that finished has to be read. Only such a run makes a route.
    fn tells_a_route(&mut self, way: &[u16]) -> bool {
        self.paths.unplaced || self.drives().is_new(way)
    }

    /// Whether this run, which just finished, is better asked for without all the others: they would
    /// take too long, and the game server has it.
    fn may_read_alone(&mut self, path: &Path) -> bool {
        let time = path.checkpoints.last().copied().unwrap_or(0);
        let before = self.paths.fastest.get(&path.login).copied();
        if before.is_some_and(|before| before <= time) {
            return false;
        }
        self.paths.fastest.insert(path.login.clone(), time);
        let short = self.paths.alone_took <= self.settings.section_limits.pause;
        short && self.paths.alone_failed < PATIENCE && self.gates().is_some() && !self.may_ask_now()
    }

    /// The next one of them, not at once after another question.
    fn read_alone(&mut self) {
        if self.paths.asked || self.ending || self.now < self.paths.asked_at + REST {
            return;
        }
        let Some(gates) = self.gates() else { return };
        let Some((_, path)) = self.paths.alone.pop_first() else { return };
        (self.paths.asked, self.paths.asked_at) = (true, self.now);
        self.act(Action::ReadRun { uid: self.map.uid.clone(), gates, path });
    }

    /// `took` is in milliseconds.
    pub(super) fn run_read(&mut self, uid: &str, path: Path, took: u32, places: Result<Vec<u16>, String>) {
        let here = uid == self.map.uid;
        if here {
            (self.paths.asked, self.paths.alone_took) = (false, took);
        }
        match places {
            Ok(gates) => {
                tracing::info!("{}: read the way of one run in {took} ms", self.settings.key);
                self.paths.alone_failed = 0;
                self.ways_known(uid, here, &[path], &[gates], 1);
            }
            Err(e) => {
                tracing::info!("{}: the way of a run was not read alone: {e}", self.settings.key);
                if !here {
                    return;
                }
                self.paths.alone_failed += 1;
                let way = self.paths.course_of(&path).map(|c| c.way.clone()).unwrap_or_default();
                if !self.ending && (self.paths.waiting || self.tells_a_route(&way)) {
                    self.look_at_paths(true);
                }
            }
        }
    }

    /// The game server still has their ways when Warden is relaunched.
    fn keep_paths_to_read(&mut self) {
        let mut value = self.map.uid.clone();
        for path in self.paths.courses.iter().filter_map(|c| c.to_read.as_ref()).filter(|p| p.finished) {
            let times: Vec<String> = path.checkpoints.iter().map(u32::to_string).collect();
            value += &format!("\n{} {} {}", path.start, times.join(","), path.login);
        }
        self.save(Write::Setting { server: self.settings.key.clone(), name: TO_READ.into(), value });
    }

    /// Those of this track, which began at this date.
    fn find_paths_to_read(&mut self, since: i64) {
        if !self.settings.section_limits.routes {
            return;
        }
        let saved = self.store.setting(&self.settings.key, TO_READ).unwrap_or_default();
        let mut lines = saved.lines();
        if lines.next() != Some(&self.map.uid) {
            return;
        }
        for line in lines {
            let mut words = line.splitn(3, ' ');
            let (Some(start), Some(times), Some(login)) = (words.next(), words.next(), words.next()) else { continue };
            let Ok(start) = start.parse() else { continue };
            let Ok(checkpoints) = times.split(',').map(str::parse).collect::<Result<Vec<u32>, _>>() else { continue };
            let path = Path { login: login.to_owned(), start, checkpoints, finished: true };
            if start < since * 1_000 || self.paths.course_of(&path).is_some() {
                continue;
            }
            tracing::info!("{}: the way of a run of {login} is still to read", self.settings.key);
            self.paths.courses.push(Course {
                login: login.to_owned(),
                start,
                way: vec![],
                compared: path.checkpoints.len(),
                unsure: vec![],
                left: Leaves::Yes,
                over: true,
                to_read: Some(path),
            });
            self.paths.due = Some(self.now + SETTLED);
            self.paths.finish_waits = true;
        }
    }

    /// Whether a question would be asked for a run that goes on, at once or soon.
    pub(super) fn may_ask_now(&self) -> bool {
        self.gates().is_some() && self.paths.cost() <= f64::from(self.settings.section_limits.pause)
    }

    /// For a run that ended, or one that goes on. Not at once after another question.
    pub(super) fn look_at_paths(&mut self, finished: bool) {
        self.paths.waiting = true;
        self.paths.finish_waits |= finished;
        if self.paths.asked || self.gates().is_none() {
            return;
        }
        let next = self.paths.asked_at + self.paths.rest();
        if self.now < next {
            self.paths.due = Some(self.paths.due.map_or(next, |due| due.min(next)));
            return;
        }
        self.ask_if_short();
    }

    fn ask_if_short(&mut self) {
        if self.paths.asked || self.gates().is_none() {
            return;
        }
        let (cost, limits) = (self.paths.cost(), &self.settings.section_limits);
        if cost > f64::from(if self.paths.finish_waits { limits.pause_at_finish } else { limits.pause }) {
            tracing::debug!("the ways of the cars would take about {cost:.0} ms: at the end of the track");
            return;
        }
        self.ask_paths();
    }

    /// Nobody drives any more.
    pub(super) fn look_at_last_paths(&mut self) {
        // A finished run may be on a route nobody knows.
        let finished = |c: &Course| c.to_read.as_ref().is_some_and(|p| p.finished);
        let known = self.paths.waiting || self.paths.unplaced || self.paths.courses.iter().any(finished);
        if !known && !self.may_pass_earlier() {
            return;
        }
        let cost = self.paths.cost();
        if cost > f64::from(self.settings.section_limits.pause_at_end) {
            tracing::info!("the ways of the cars would take about {cost:.0} ms: not read on this track");
            return;
        }
        self.ask_paths();
    }

    /// Whether a run that was not read may be on `/best-cps`. During the track, nobody asks for that.
    fn may_pass_earlier(&mut self) -> bool {
        let paths: Vec<Path> = self.paths.courses.iter().filter_map(|c| c.to_read.clone()).collect();
        let (at, count) = (self.now, self.map.checkpoints.map(|n| n as usize));
        let runs: Vec<Driven> = paths
            .into_iter()
            .map(|path| Driven { who: self.who(&path.login), at, checkpoints: path.checkpoints })
            .collect();
        let limits = self.settings.section_limits.clone();
        self.drives().may_pass_earlier(count, &limits, &runs)
    }

    fn ask_paths(&mut self) {
        let Some(gates) = self.gates() else { return };
        let mut paths: Vec<Path> = self.paths.courses.iter().filter_map(|c| c.to_read.clone()).collect();
        let ended = paths.len();
        for (login, player) in &self.players {
            if let Some(course) = self.paths.last_course(login).filter(|c| !c.over)
                && player.run.is_trusted()
                && self.paths.may_tell(login)
            {
                let checkpoints = player.run.checkpoints().to_vec();
                paths.push(Path { login: login.clone(), start: course.start, checkpoints, finished: false });
            }
        }
        if paths.is_empty() {
            return;
        }
        (self.paths.asked, self.paths.waiting, self.paths.unplaced) = (true, false, false);
        (self.paths.asked_at, self.paths.due, self.paths.finish_waits) = (self.now, None, false);
        self.act(Action::ReadPaths { uid: self.map.uid.clone(), gates, paths, ended });
    }

    /// Comes with an answer: nobody will know where these players drive until the next track.
    pub(super) fn ways_end(&mut self, uid: &str, full: Vec<String>) {
        if uid != self.map.uid {
            return;
        }
        for login in full {
            if self.paths.full.insert(login.clone()) {
                tracing::info!("{}: the game server no longer keeps the way of {login} on {uid}", self.settings.key);
            }
        }
    }

    /// `ended` of these runs were over when it was asked. `took` is in milliseconds.
    pub(super) fn paths_read(
        &mut self,
        uid: &str,
        paths: &[Path],
        ended: usize,
        took: u32,
        places: Result<Vec<Vec<u16>>, String>,
    ) {
        // At the end of a track, two answers may come.
        let here = uid == self.map.uid && (self.paths.asked || self.ending);
        if here {
            self.paths.asked = false;
            self.paths.last = Some((took, self.paths.kept()));
            // For the next tracks, and when Warden is relaunched.
            let (server, name) = (self.settings.key.clone(), PACE.to_owned());
            let value = self.paths.learn().map_or_else(String::new, |each| format!("{each:.4}"));
            self.save(Write::Setting { server, name, value });
        }
        let places = match places {
            Ok(places) => places,
            Err(e) => {
                tracing::warn!("the ways of the cars on {uid} were not read: {e}");
                if here {
                    self.paths.failures += 1;
                    self.paths.waiting = true;
                }
                return;
            }
        };
        if here {
            self.paths.failures = 0;
        }
        let unknown = places.iter().flatten().filter(|g| **g == UNKNOWN).count();
        let all: usize = places.iter().map(Vec::len).sum();
        tracing::info!(
            "{}: read the ways of {} runs in {took} ms, {} of {all} checkpoints found",
            self.settings.key,
            paths.len(),
            all - unknown
        );
        self.ways_known(uid, here, paths, &places, ended);
    }

    /// The checkpoints of these runs, the first `ended` of which were over. `here`: on this track.
    fn ways_known(&mut self, uid: &str, here: bool, paths: &[Path], places: &[Vec<u16>], ended: usize) {
        let mut found = Vec::new();
        for (number, (path, gates)) in paths.iter().zip(places).enumerate() {
            if let Some(course) = self.paths.course_of(path).filter(|_| here) {
                course.way.clone_from(gates);
                if number < ended {
                    course.to_read = None;
                }
            }
            let sections = sections_between(&path.checkpoints, gates);
            if !sections.is_empty() {
                self.save(Write::SectionPlaces { uid: uid.to_owned(), login: path.login.clone(), sections });
            }
            if path.finished && !gates.contains(&UNKNOWN) {
                // The first one is the only way there is: nothing to tell apart.
                let known = &self.drives().routes;
                if here && !known.is_empty() && known.iter().all(|r| r.gates != *gates) {
                    found.push((path.login.clone(), gates.clone()));
                }
                let time = *path.checkpoints.last().unwrap_or(&0);
                self.save(Write::Route { uid: uid.to_owned(), gates: gates.clone(), time });
            }
        }
        if !here {
            return;
        }
        let Paths { courses, full, .. } = &mut self.paths;
        for course in courses.iter_mut().filter(|c| full.contains(&c.login)) {
            course.to_read = None;
        }
        if paths.iter().any(|p| p.finished) {
            self.keep_paths_to_read();
        }
        self.tell_new_routes(found);
        if self.ending {
            return;
        }
        for path in paths {
            self.compare_read_sections(path);
        }
        for path in paths {
            self.tell_if_left(path);
        }
        // A better time came meanwhile, or the finish of a new route.
        let drives = self.drives.as_ref().map(|(_, _, drives)| drives);
        let new = |c: &Course| {
            c.to_read.as_ref().is_some_and(|p| p.finished) && drives.is_some_and(|drives| drives.is_new(&c.way))
        };
        let finished = self.paths.courses.iter().any(new);
        if self.paths.waiting || finished {
            self.look_at_paths(finished);
        }
    }

    /// Warden comes back in the middle of a track: the game server still has all
    /// that was driven since then, also by those who left.
    pub(super) fn count_paths_before(&mut self, since: i64, drivers: &[String]) {
        let seconds = |n: i64| u32::try_from(n.max(0)).unwrap_or(u32::MAX);
        let before = self.store.driven_since(&self.settings.key, &self.map.uid, since);
        let seen = before.iter().map(|(.., seen)| *seen).max().unwrap_or(since);
        // What was counted may be known already, when only the connection was lost.
        let mut paths = Paths::default();
        for (login, driven, _) in &before {
            paths.count(login, seconds(*driven));
        }
        // Nobody counted while Warden was away.
        for login in drivers {
            paths.count(login, seconds(self.now - seen));
        }
        for (login, driven) in paths.driven_by {
            let known = self.paths.driven_by.get(&login).copied().unwrap_or(0);
            self.paths.count(&login, driven.saturating_sub(known));
        }
        self.paths.driven_before = self.paths.kept() > 0;
        let saved = || self.store.setting(&self.settings.key, PACE)?.parse().ok();
        self.paths.learnt = self.paths.learnt.or_else(saved);
        self.find_paths_to_read(since);
        tracing::info!("{}: about {} s were driven on this track before", self.settings.key, self.paths.kept());
    }

    /// Every second.
    pub(super) fn count_paths(&mut self) {
        for player in self.players.values().filter(|p| p.is_driving()) {
            self.paths.count(&player.login, 1);
        }
        if self.paths.due.is_some_and(|due| self.now >= due) {
            self.paths.due = None;
            if !self.ending {
                self.ask_if_short();
            }
        }
        self.read_alone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_answer_costs() {
        // So many players drove on, none of them for too long.
        let by = |driven: u32| (0..10).map(|i| (i.to_string(), driven / 10)).collect::<HashMap<_, _>>();
        let cost = |last, driven| Paths { last, driven_by: by(driven), ..Paths::default() }.cost() as u32;
        assert_eq!(cost(None, 0), 50);
        // As it was measured.
        assert!((130..230).contains(&cost(Some((60, 240)), 7_920)));
        assert_eq!(cost(Some((138, 7_920)), 7_920), 161);
        assert!(cost(Some((138, 7_920)), 30_000) > 300);
        assert_eq!(cost(Some((400, 240)), 300), 400, "a slow server is not asked again");
        // What it needed before, until this track tells more.
        let cost = |learnt, last, driven| {
            Paths { learnt: Some(learnt), last, driven_by: by(driven), ..Paths::default() }.cost() as u32
        };
        assert_eq!(cost(0.236, None, 3_600), 899);
        assert_eq!(cost(0.02, None, 4_400), 138);
        assert!(cost(0.236, Some((60, 2_000)), 2_000) < 250, "its settings changed");
        // The first answer after a relaunch may take longer than that.
        let relaunched = |last| {
            Paths { learnt: Some(0.05), last, driven_by: by(4_000), driven_before: true, ..Paths::default() }.cost()
                as u32
        };
        assert_eq!((relaunched(None), relaunched(Some((250, 4_000)))), (350, 250));
    }

    #[test]
    fn what_is_not_kept_costs_nothing() {
        let mut paths = Paths { learnt: Some(0.25), ..Paths::default() };
        for (login, seconds) in [("ann", 2_000), ("bob", 100), ("ann", 500), ("ann", 500)] {
            paths.count(login, seconds);
        }
        assert_eq!(paths.kept(), KEPT + 100);
        // Without the details, all of it is kept.
        paths.learnt = Some(0.05);
        assert_eq!(paths.kept(), 3_100);
    }
}
