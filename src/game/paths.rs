//! Asks the game server where the cars were, to know which checkpoints are
//! behind a section time.
//!
//! The answer holds all that was driven since the track began, and the game
//! server does nothing else meanwhile. So it is only asked when a time may be
//! the best of its section, and not again at once. When that takes too long, it
//! is asked one last time at the end of the track.

use super::{
    checkpoints::ALL_SOURCES,
    events::Action,
    route::{FINISH, Gate, Path, START, UNKNOWN, begins_with, place_at},
    sections::is_below,
    session::Session,
    text,
};
use crate::store::Write;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Milliseconds the game server needs in any case, and for a second of driving.
/// It took 60 after 4 minutes of one player, and 138 after 33 minutes of four.
const LEAST: f64 = 50.0;
const COST: f64 = 0.02;
/// Seconds of driving after which what was measured on this track weighs more.
const TRUST: f64 = 4_000.0;
/// Failures before Warden leaves this track alone.
const PATIENCE: u32 = 3;
/// Seconds between two questions. Times that come meanwhile share the next one.
pub(super) const REST: i64 = 30;
/// A section time older than this, in milliseconds, is no news any more.
pub(super) const OLD: i64 = 2 * REST * 1000;
/// A run this many percent behind the best record still tells what is fast.
const GOOD: u64 = 10;
/// The blue of the original messages about sections.
const SECTOR: &str = "$29f";

/// Login, checkpoints as they were read, and the new section times with their number.
type ReadRun = (String, Vec<u16>, Vec<(usize, u32)>);

/// A section, by its number until its checkpoints are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Mark {
    Number(usize),
    Place((u16, u16)),
}

#[derive(Debug, Default)]
pub(super) struct Paths {
    gates: Option<Arc<Vec<Gate>>>,
    /// Runs that ended on this track and were not looked at.
    ended: Vec<Path>,
    /// When the run of each player began, in milliseconds.
    starts: HashMap<String, i64>,
    /// A time that may count was not looked at yet.
    waiting: bool,
    /// Players whose run left the known routes. If it finishes, that is a new one.
    strayed: HashSet<String>,
    /// The checkpoints of each run going on, as far as they were read.
    ways: HashMap<String, Vec<u16>>,
    /// Sections of each run going on that are told once its way is read, so that they come in order.
    held: HashMap<String, Vec<usize>>,
    /// Told in this run that they left the route of the record.
    pub off_record: HashSet<String>,
    /// One checkpoint was not the one of the record: the next one tells.
    pub perhaps_off: HashSet<String>,
    /// Players who drove here so long that the game server no longer keeps their way.
    full: HashSet<String>,
    asked: bool,
    pub asked_at: i64,
    /// A question that comes too early waits until then.
    due: Option<i64>,
    failures: u32,
    /// Player and section: told once that they are very fast there.
    warned: HashSet<(String, usize)>,
    /// Player, section and time: told that it is the best.
    told: HashSet<(String, usize, u32)>,
    /// The same, when it was too fast to be told.
    doubted: HashSet<(String, usize, u32)>,
    /// Seconds of driving on this track, by all players.
    driven: u32,
    /// How long the last answer took in milliseconds, and `driven` then.
    last: Option<(u32, u32)>,
    /// Times to beat, on each route.
    bests: Option<Vec<Vec<Option<u32>>>>,
    /// Better ones of the runs going on.
    beaten: HashMap<Mark, u32>,
}

impl Paths {
    pub fn forget_bests(&mut self) {
        self.bests = None;
        self.beaten.clear();
    }

    pub fn answer_lost(&mut self) {
        self.waiting |= std::mem::take(&mut self.asked);
    }

    /// Whether an answer would tell where this player was.
    pub fn may_tell(&self, login: &str) -> bool {
        !self.full.contains(login)
    }

    /// The checkpoints of the run of this player, as far as they were read.
    pub fn way(&self, login: &str) -> Option<&[u16]> {
        self.ways.get(login).map(Vec::as_slice)
    }

    /// When the run going on began.
    pub fn start_of(&self, login: &str) -> Option<i64> {
        self.starts.get(login).copied()
    }

    /// What the next answer should take, in milliseconds.
    fn cost(&self) -> f64 {
        let (took, driven) = self.last.map_or((0.0, 0.0), |(took, driven)| (f64::from(took), f64::from(driven)));
        let each = ((took - LEAST).max(0.0) + COST * TRUST) / (driven + TRUST);
        (LEAST + each * f64::from(self.driven)).max(took)
    }
}

impl Session {
    /// Another track, or the same one again: the game server forgot the ways.
    pub(super) fn new_paths(&mut self) {
        self.paths = Paths::default();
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

    /// Before the run knows this checkpoint. Tells whether the time may count.
    pub(super) fn path_goes_on(&mut self, login: &str, time: u32, index: usize) -> bool {
        let start = self.clock() - i64::from(time);
        let known = self.paths.starts.entry(login.to_owned()).or_insert(start);
        // News may come late, never early.
        *known = if index == 0 { start } else { start.min(*known) };
        if index == 0 {
            self.paths.strayed.remove(login);
            self.paths.ways.remove(login);
            self.paths.held.remove(login);
            self.paths.off_record.remove(login);
            self.paths.perhaps_off.remove(login);
        }
        let section = self.section_time(login, time, index);
        let counts = section.is_some_and(|time| self.may_count(index, time));
        if counts {
            tracing::debug!("section {} of {login} in {section:?} may count", index + 1);
        }
        counts && self.paths.may_tell(login)
    }

    /// Since the checkpoint before, when the run is known from its start.
    pub(super) fn section_time(&self, login: &str, time: u32, index: usize) -> Option<u32> {
        let run = &self.players.get(login)?.run;
        let known = index == 0 || run.is_trusted() && run.checkpoints().len() == index;
        known.then(|| time.saturating_sub(index.checked_sub(1).map_or(0, |i| run.checkpoints()[i])))
    }

    /// Whoever misses a checkpoint is glad to know at once. Nothing is hidden.
    /// Tells whether the time is that fast, also when it was said before.
    pub(super) fn warn_if_too_fast(&mut self, login: &str, section: usize, time: u32) -> bool {
        let limits = &self.settings.section_limits;
        let first = self.personal_best(login).is_none();
        let percent = if first { limits.warn_first } else { limits.warn };
        // Over the finish line, no checkpoint is missing.
        let last = self.map.checkpoints == Some(section as u32 + 1);
        let too_fast = !last && self.best_known_section(section).is_some_and(|best| is_below(time, best, percent));
        if too_fast {
            self.paths.doubted.insert((login.to_owned(), section, time));
        }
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
    /// once when all routes they may be on have this section and nothing looks like another one.
    /// Otherwise `tell_read_records` does it, once their way is read, and those that follow wait too.
    /// Tells whether it has to be read.
    pub(super) fn tell_section_record(&mut self, login: &str, section: usize, time: u32) -> bool {
        let counts = self.may_count(section, time);
        let places = self.places_left(login, section);
        let bests = self.best_sections().to_vec();
        let readable = self.paths.cost() <= f64::from(self.settings.section_limits.pause) && self.gates().is_some();
        let readable = readable && self.paths.may_tell(login);
        let routes = &self.drives().routes;
        let best_on = |route: &Vec<Option<u32>>| route.get(section).copied().flatten();
        let best_at = |place: &(u16, u16)| {
            let here = routes.iter().zip(&bests).filter(|(r, _)| place_at(&r.gates, section) == Some(*place));
            here.filter_map(|(_, best)| best_on(best)).min()
        };
        let known = match &places[..] {
            // Without a route that counts, all times went by their number.
            [] | [_] if routes.is_empty() => bests.iter().find_map(best_on),
            [place] => best_at(place),
            // Nobody will tell which one it was, so it has to be the best on all of them.
            [_, ..] if !readable => {
                places.iter().map(best_at).collect::<Option<Vec<_>>>().and_then(|t| t.into_iter().min())
            }
            _ => None,
        };
        let without_route = routes.is_empty();
        let place = Some(&places[..]).filter(|p| p.len() == 1).map(|p| p[0]);
        // The first runs after a reset are slow: a time like the one of the record is no surprise.
        let expected = place.and_then(|place| self.record_section(section, place));
        let expected = known.map(|old| expected.map_or(old, |record| record.min(old)));
        let far = expected.is_some_and(|best| is_below(time, best, self.settings.section_limits.hide));
        let far = far && !without_route;
        let Some(old) = known.filter(|_| !far) else {
            tracing::debug!("section {} of {login} in {time} waits until their way is known", section + 1);
            let waits = readable && !without_route && (far || place.is_none() && counts);
            if waits {
                self.paths.held.entry(login.to_owned()).or_default().push(section);
            }
            return waits;
        };
        let marks = || places.iter().map(|p| Mark::Place(*p)).chain([Mark::Number(section)]);
        let Some(old) = marks().filter_map(|m| self.paths.beaten.get(&m).copied()).chain([old]).min() else {
            return false;
        };
        if time >= old {
            return false;
        }
        // A route nobody knows has other sections with these numbers. The way is read anyway.
        let doubtful = readable && counts && place.is_some_and(|p| !self.is_like_record(login, section, time, p));
        if doubtful {
            tracing::debug!("section {} of {login} in {time} is not like the record: it waits", section + 1);
        }
        if readable && (doubtful || self.paths.held.contains_key(login)) {
            self.paths.held.entry(login.to_owned()).or_default().push(section);
            return true;
        }
        self.paths.beaten.insert(place.map_or(Mark::Number(section), Mark::Place), time);
        self.paths.told.insert((login.to_owned(), section, time));
        let way = self.paths.ways.get(login).cloned().unwrap_or_default();
        self.say_section_record(login, &way, (section, place), time, old);
        false
    }

    /// Between which checkpoints this section goes, on the known routes the player did not leave
    /// yet: those driven here, also before a reset, and the one of the record.
    pub(super) fn places_left(&mut self, login: &str, section: usize) -> Vec<(u16, u16)> {
        let way = self.paths.ways.get(login).cloned().unwrap_or_default();
        let drives = self.drives();
        let known = drives.all_routes().iter().map(|r| &r.gates[..]).chain(drives.record());
        let mut places: Vec<_> = known.filter(|r| begins_with(r, &way)).filter_map(|r| place_at(r, section)).collect();
        places.sort_unstable();
        places.dedup();
        places
    }

    /// Now that the ways are known: section times that are the best between the same two
    /// checkpoints, and were not told at once. Each run comes with its checkpoints.
    fn tell_read_records(&mut self, read: Vec<ReadRun>) {
        let limits = self.settings.section_limits.clone();
        let count = self.map.checkpoints.map(|n| n as usize);
        let times = read.iter().flat_map(|(login, way, times)| times.iter().map(move |t| (login, way, *t)));
        for (login, way, (number, time)) in times {
            let key = (login.clone(), number, time);
            if self.paths.told.contains(&key) || !self.players.contains_key(login) {
                continue;
            }
            let (_, expected, now) = self.for_judging();
            let drives = self.drives();
            let Some(who) = drives.people.iter().position(|(l, _)| l == login) else { continue };
            let best = drives.best_besides((who, number, time), count, expected.as_deref(), &limits, &now);
            // Between these two checkpoints it may not be that fast after all.
            let doubted = |old| self.paths.doubted.contains(&key) && is_below(time, old, limits.hide);
            if let Some(old) = best.filter(|old| time < *old && !doubted(*old)) {
                self.paths.told.insert(key);
                self.say_section_record(login, way, (number, place_at(way, number)), time, old);
            }
        }
    }

    /// `way` is what is known of the run, and `here` its section: the number the player counts, and
    /// between which checkpoints it is, when that is sure.
    fn say_section_record(&mut self, login: &str, way: &[u16], here: (usize, Option<(u16, u16)>), time: u32, old: u32) {
        let (section, route) = match here {
            (number, Some(place)) => self.drives().find_section(way, number, place),
            (number, None) => (number, None),
        };
        let of = route.map_or_else(String::new, |r| format!(" of route {}", r + 1));
        let (name, gap) = (self.section_name(section), text::gap(i64::from(time) - i64::from(old)));
        tracing::info!("{login} has the best time of section {name}{of}: {time}, was {old}");
        let words = format!("{SECTOR}New secrec in sector {name}{of}: {} ({gap})", text::time(time));
        self.tell_with_watchers(login, &words);
    }

    /// Who drove a route that `/secrecs` did not have, and its number there now: the fastest is
    /// the first.
    fn tell_new_routes(&mut self, found: Vec<(String, Vec<u16>)>) {
        for (login, gates) in found {
            let Some(route) = self.drives().routes.iter().position(|r| r.gates == gates) else { continue };
            tracing::info!("{login} found route {} of {}: {gates:?}", route + 1, self.map.uid);
            if self.players.contains_key(&login) {
                // The others then have another number than before.
                let fastest = if route == 0 { ", the fastest" } else { "" };
                let words = format!("{SECTOR}New route found{fastest}: Route {} in /secrecs.", route + 1);
                self.tell_with_watchers(&login, &words);
            }
        }
    }

    fn tell_with_watchers(&mut self, login: &str, words: &str) {
        self.tell(login, words);
        let id = self.players.get(login).map(|p| p.id);
        for (watcher, _) in self.watchers().into_iter().filter(|(_, watching)| watching.is_some() && *watching == id) {
            self.tell(&watcher, words);
        }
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
        let Some(start) = self.paths.starts.remove(login) else { return };
        if checkpoints.is_empty() || !self.settings.section_limits.routes || !self.paths.may_tell(login) {
            return;
        }
        self.paths.ended.push(Path { login: login.to_owned(), start, checkpoints: checkpoints.to_vec(), finished });
        // Only a finished run makes a route.
        if finished && (self.paths.strayed.contains(login) || self.drives().routes.is_empty()) {
            self.look_at_paths();
        }
    }

    /// Whether this would be the best time of the section on some route.
    /// Without any route, there is nothing to tell apart yet.
    fn may_count(&mut self, section: usize, time: u32) -> bool {
        if self.paths.gates.is_none() || self.drives().routes.is_empty() {
            return false;
        }
        // Nothing to beat on a route nobody finished on.
        let driven: Vec<bool> = self.drives().routes.iter().map(|r| r.time.is_some()).collect();
        let mut bests = self.best_sections().iter().zip(driven).filter(|(_, driven)| *driven);
        bests.any(|(route, _)| route.get(section).copied().flatten().is_none_or(|best| time < best))
    }

    /// On each route, or as if there were one.
    fn best_sections(&mut self) -> &[Vec<Option<u32>>] {
        if self.paths.bests.is_none() {
            let routes = self.drives().routes.len().max(1);
            let best = |route| {
                let mut times: Vec<Option<u32>> = Vec::new();
                // The best of each section comes first.
                for t in self.judged(route).0.shown {
                    times.resize(times.len().max(t.section + 1), None);
                    times[t.section].get_or_insert(t.time);
                }
                times
            };
            self.paths.bests = Some((0..routes).map(best).collect());
        }
        self.paths.bests.as_deref().unwrap_or_default()
    }

    /// Whether a question would be asked while they drive, at once or soon.
    pub(super) fn may_ask_now(&self) -> bool {
        self.gates().is_some() && self.paths.cost() <= f64::from(self.settings.section_limits.pause)
    }

    pub(super) fn look_at_paths(&mut self) {
        self.paths.waiting = true;
        let cost = self.paths.cost();
        if self.paths.asked || self.gates().is_none() {
            return;
        }
        if self.now < self.paths.asked_at + REST {
            self.paths.due = Some(self.paths.asked_at + REST);
            return;
        }
        if cost > f64::from(self.settings.section_limits.pause) {
            tracing::debug!("the ways of the cars would take about {cost:.0} ms: at the end of the track");
            return;
        }
        self.ask_paths();
    }

    /// Nobody drives any more.
    pub(super) fn look_at_last_paths(&mut self) {
        // A finished run may be on a route nobody knows.
        if !self.paths.waiting && !self.paths.ended.iter().any(|p| p.finished) {
            return;
        }
        let cost = self.paths.cost();
        if cost > f64::from(self.settings.section_limits.pause_at_end) {
            tracing::info!("the ways of the cars would take about {cost:.0} ms: not read on this track");
            return;
        }
        self.ask_paths();
    }

    fn ask_paths(&mut self) {
        let Some(gates) = self.gates() else { return };
        let mut paths = self.paths.ended.clone();
        for (login, player) in &self.players {
            if let Some(&start) = self.paths.starts.get(login)
                && player.run.is_trusted()
                && self.paths.may_tell(login)
            {
                let checkpoints = player.run.checkpoints().to_vec();
                paths.push(Path { login: login.clone(), start, checkpoints, finished: false });
            }
        }
        if paths.is_empty() {
            return;
        }
        (self.paths.asked, self.paths.waiting) = (true, false);
        (self.paths.asked_at, self.paths.due) = (self.now, None);
        let ended = self.paths.ended.len();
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
        let here = uid == self.map.uid && self.paths.asked;
        if here {
            self.paths.asked = false;
            self.paths.last = Some((took, self.paths.driven));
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
            self.paths.ended.drain(..ended.min(self.paths.ended.len()));
            let Paths { ended, full, .. } = &mut self.paths;
            ended.retain(|p| !full.contains(&p.login));
        }
        let unknown = places.iter().flatten().filter(|g| **g == UNKNOWN).count();
        let all: usize = places.iter().map(Vec::len).sum();
        tracing::info!(
            "{}: read the ways of {} runs in {took} ms, {} of {all} checkpoints found",
            self.settings.key,
            paths.len(),
            all - unknown
        );
        let (mut read, mut found) = (Vec::new(), Vec::new());
        for (number, (path, gates)) in paths.iter().zip(&places).enumerate() {
            let mut sections = Vec::new();
            let (mut from, mut before) = (START, 0);
            for (i, (&time, &to)) in path.checkpoints.iter().zip(gates).enumerate() {
                if from != UNKNOWN && to != UNKNOWN {
                    sections.push((i, time.saturating_sub(before), from, to));
                }
                (from, before) = (to, time);
            }
            let known = |(_, _, from, to): &(usize, u32, u16, u16)| {
                self.drives().driven().any(|r| r.sections((*from, *to)).next().is_some())
            };
            let strayed = !sections.iter().all(known);
            // Without any route, there is none to leave.
            if here && number >= ended && strayed && !self.drives().routes.is_empty() {
                self.paths.strayed.insert(path.login.clone());
            }
            let goes_on = self.paths.start_of(&path.login).is_some_and(|start| (start - path.start).abs() < 1_000);
            if here && number >= ended && goes_on {
                self.paths.ways.insert(path.login.clone(), gates.clone());
            }
            // Not for an older run of the same player.
            let last_run = here && (goes_on || self.paths.start_of(&path.login).is_none());
            let held = self.paths.held.get(&path.login).filter(|_| last_run).cloned().unwrap_or_default();
            if here && !self.ending {
                let recent = self.clock() - path.start - OLD;
                let drives = self.drives();
                let who = drives.people.iter().position(|(l, _)| *l == path.login);
                let new = |(i, time): (usize, u32)| {
                    i64::from(path.checkpoints[i]) >= recent
                        && (held.contains(&i) || who.is_none_or(|who| !drives.places.contains_key(&(who, i, time))))
                };
                let new = sections.iter().map(|&(i, time, ..)| (i, time)).filter(|s| new(*s)).collect();
                read.push((path.login.clone(), gates.clone(), new));
            }
            if let Some(held) = self.paths.held.get_mut(&path.login).filter(|_| last_run) {
                held.retain(|section| *section >= path.checkpoints.len());
            }
            self.paths.held.retain(|_, held| !held.is_empty());
            if !sections.is_empty() {
                self.save(Write::SectionPlaces { uid: uid.to_owned(), login: path.login.clone(), sections });
            }
            if path.finished && !gates.contains(&UNKNOWN) {
                let time = *path.checkpoints.last().unwrap_or(&0);
                let old = here && path.start < self.drives().since * 1000;
                // The first one is the only way there is: nothing to tell apart.
                let drives = self.drives();
                let record = drives.record().filter(|gates| !gates.contains(&UNKNOWN));
                let mut known = drives.routes.iter().map(|r| &r.gates[..]).chain(record).peekable();
                if here && !old && known.peek().is_some() && known.all(|r| r != gates) {
                    found.push((path.login.clone(), gates.clone()));
                }
                self.save(Write::Route { uid: uid.to_owned(), gates: gates.clone(), time, old });
            }
        }
        // First, as it may change the numbers of the routes.
        self.tell_new_routes(found);
        self.tell_read_records(read);
        if here && !self.ending {
            let runs = paths.iter().zip(&places).enumerate();
            let live = runs.filter(|(number, (path, _))| *number >= ended || path.finished).map(|(_, run)| run);
            self.tell_who_left(live.collect());
        }
        // Some gaps may be between two routes.
        if here && !self.ending {
            for path in paths {
                self.show_compare(&path.login);
            }
        }
        // A better time came meanwhile, or the finish of a new route.
        let finished = |p: &Path| p.finished && self.paths.strayed.contains(&p.login);
        if here && !self.ending && (self.paths.waiting || self.paths.ended.iter().any(finished)) {
            self.look_at_paths();
        }
    }

    /// Warden comes back in the middle of a track: the game server still has all
    /// that was driven since then, also by those who left.
    pub(super) fn count_paths_before(&mut self, since: i64, drivers: usize) {
        let (driven, seen) = self.store.driven_since(&self.settings.key, &self.map.uid, since);
        // Nobody counted while Warden was away.
        let away = (self.now - seen.unwrap_or(since)).max(0) * drivers as i64;
        let driven = u32::try_from(driven + away).unwrap_or(u32::MAX);
        self.paths.driven = self.paths.driven.max(driven);
        tracing::info!("{}: about {} s were driven on this track before", self.settings.key, self.paths.driven);
    }

    /// Every second.
    pub(super) fn count_paths(&mut self) {
        self.paths.driven += self.players.values().filter(|p| p.is_driving()).count() as u32;
        if self.paths.due.is_some_and(|due| self.now >= due) {
            self.paths.due = None;
            if !self.ending {
                self.look_at_paths();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_answer_costs() {
        let cost = |last, driven| Paths { last, driven, ..Paths::default() }.cost() as u32;
        assert_eq!(cost(None, 0), 50);
        // As it was measured.
        assert!((130..230).contains(&cost(Some((60, 240)), 7_920)));
        assert_eq!(cost(Some((138, 7_920)), 7_920), 161);
        assert!(cost(Some((138, 7_920)), 30_000) > 300);
        assert_eq!(cost(Some((400, 240)), 300), 400, "a slow server is not asked again");
    }
}
