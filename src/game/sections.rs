//! The best time of each section, on each route of a track.
//!
//! Players may take the checkpoints in another order: each order that led to the finish is a route,
//! with its own best times. Where two routes begin alike, they share them: nobody knows yet which
//! one the player takes. Where a car was is not known for all times. Those only count where all
//! routes they may belong to are still alike, and not when they are much faster than in all good
//! runs. Nothing is ever deleted: what counts is worked out again each time, and moderators have
//! the last word.
//!
//! The same runs tell how soon each player reached each checkpoint.

use super::route::{FINISH, START, UNKNOWN, begins_with};
use std::collections::{HashMap, HashSet, hash_map::Entry};

/// Sections closer to the good runs than this are never suspicious.
const CLOSE: u32 = 500;
/// Runs on the same route have about the same share of time in most sections.
const SAME_ROUTE: f64 = 0.35;

/// In percent of the best time of the good runs.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Limits {
    /// Otherwise only moderators hide sections.
    pub automatic: bool,
    /// Faster sections are hidden.
    pub hide: u32,
    /// Good runs needed before anything is hidden.
    pub runs: usize,
    /// How far apart, in percent, the best of these runs may be in a section.
    /// Until they agree, players are still finding out how to drive it.
    pub agree: u32,
    /// Finds out which checkpoints of the track are behind each time.
    pub routes: bool,
    /// How long the game server may stand still, in milliseconds, to tell where
    /// the cars were. Beyond, Warden asks when the track ends.
    pub pause: u32,
    /// The same when somebody finished, as that tells the whole route.
    pub pause_at_finish: u32,
    /// The same at the end of a track, where nobody drives. Beyond, nobody asks: Warden gives up
    /// after 30 seconds without an answer.
    pub pause_at_end: u32,
    /// Players are told of a time below this percentage of the best one in the
    /// runs that finished. 0: never.
    pub warn: u32,
    /// The same on a track they never finished.
    pub warn_first: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            automatic: true,
            hide: 85,
            runs: 5,
            agree: 5,
            routes: true,
            pause: 300,
            pause_at_finish: 500,
            pause_at_end: 10_000,
            warn: 85,
            warn_first: 97,
        }
    }
}

/// One run, finished or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Driven {
    /// Place in [`Drives::people`].
    pub who: usize,
    pub at: i64,
    pub checkpoints: Vec<u32>,
}

impl Driven {
    /// Not later than it did.
    fn began(&self) -> i64 {
        self.at - i64::from(self.checkpoints.last().copied().unwrap_or(0) / 1000)
    }
}

/// An order of the checkpoints, the finish line last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub gates: Vec<u16>,
    /// Of its fastest run. None for the route of the record, while nobody finished on it here.
    pub time: Option<u32>,
}

/// A section of a route, from 0. Where several routes began alike, it is the one of the first of
/// them. Without any route, all times go by their number, as if there were one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    pub route: usize,
    pub section: usize,
}

/// The sections of a run whose both ends are known: number, time, and the checkpoints of the track
/// they go between.
pub fn sections_between(checkpoints: &[u32], gates: &[u16]) -> Vec<(usize, u32, u16, u16)> {
    let mut sections = Vec::new();
    let (mut from, mut before) = (START, 0);
    for (i, (&time, &to)) in checkpoints.iter().zip(gates).enumerate() {
        if from != UNKNOWN && to != UNKNOWN {
            sections.push((i, time.saturating_sub(before), from, to));
        }
        (from, before) = (to, time);
    }
    sections
}

/// The two best times of a section, each with its player: one of them may be the time to compare.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Best([Option<(u32, usize)>; 2]);

impl Best {
    pub fn add(&mut self, time: u32, who: usize) {
        let new = Some((time, who));
        let [first, second] = self.0;
        if first.is_none() || new < first {
            self.0 = [new, first];
        } else if second.is_none() || new < second {
            self.0[1] = new;
        }
    }

    pub fn time(&self) -> Option<u32> {
        self.0[0].map(|(time, _)| time)
    }

    /// Without this time of this player, which is one of those added.
    pub fn besides(&self, time: u32, who: usize) -> Option<u32> {
        let [first, second] = self.0;
        if first == Some((time, who)) { second } else { first }.map(|(time, _)| time)
    }
}

/// Where, by whom and in which time a section was driven: when first, how often, and whether that is
/// hidden.
type Times = HashMap<(Place, usize, u32), (i64, usize, Option<Hidden>)>;

/// Everything known about the sections of a map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drives {
    /// Login and nickname.
    pub people: Vec<(String, String)>,
    pub runs: Vec<Driven>,
    /// Section, time and player, without their run.
    pub alone: Vec<(usize, u32, usize)>,
    /// What moderators keep or not: player, section and time.
    pub choices: HashMap<(usize, usize, u32), Choice>,
    /// Between which checkpoints of the track they drove, with the same keys.
    pub places: HashMap<(usize, usize, u32), (u16, u16)>,
    /// The one of the record first, or else the fastest. The others in the order they were found.
    pub routes: Vec<Route>,
    /// Those somebody finished on, in the order they were found.
    found: Vec<Route>,
    /// The route of the best run of all.
    record: Option<Vec<u16>>,
    /// How many checkpoints each pair of routes has in common before they part.
    alike: Vec<Vec<usize>>,
    /// Only runs that began after this date count, or all with 0.
    pub since: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hidden {
    TooFast,
    ByHand,
    /// By the player who drove it.
    ByOwner,
}

impl Hidden {
    pub fn name(self) -> &'static str {
        match self {
            Self::ByHand => "Removed",
            Self::ByOwner => "Hidden",
            Self::TooFast => "Too fast",
        }
    }
}

/// Somebody's word on a time, against the automatic rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub kept: bool,
    /// It came from the player who drove it.
    pub own: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    /// From 0.
    pub section: usize,
    pub time: u32,
    pub who: usize,
    at: i64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Judged {
    /// The best time of each player, by section, then by time.
    pub shown: Vec<Time>,
    /// Those that would be better than what is shown of the same player.
    pub hidden: Vec<(Time, Hidden)>,
}

/// A run at a checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passage {
    /// From 0.
    pub checkpoint: usize,
    /// Since the start line.
    pub time: u32,
    pub who: usize,
    /// Since the checkpoint before: [`Choice`]s are about sections.
    pub section: u32,
    at: i64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Passages {
    /// The earliest of each player, by checkpoint, then by time.
    pub shown: Vec<Passage>,
    /// Where a run stops to count, when it would be ahead of what is shown of the same player there
    /// or further on.
    pub hidden: Vec<(Passage, Hidden)>,
}

fn split(checkpoints: &[u32]) -> Vec<u32> {
    let before = std::iter::once(&0).chain(checkpoints);
    checkpoints.iter().zip(before).map(|(time, before)| time.saturating_sub(*before)).collect()
}

/// The time to expect in each section, from whole runs. None without enough of
/// them, or where they do not agree.
pub fn expected(runs: &[&[u32]], limits: &Limits) -> Option<Vec<Option<u32>>> {
    let fastest = *runs.iter().min_by_key(|r| r.last())?;
    let route = split(fastest);
    let mut known = HashSet::new();
    let like_it = |other: &Vec<u32>| {
        let ratio = |(&a, &b): (&u32, &u32)| (f64::from(a.max(1)) / f64::from(b.max(1))).ln().abs();
        let mut ratios: Vec<f64> = other.iter().zip(&route).map(ratio).collect();
        ratios.sort_by(f64::total_cmp);
        ratios[ratios.len() / 2] < SAME_ROUTE
    };
    let good: Vec<Vec<u32>> = runs
        .iter()
        .filter(|r| r.len() == fastest.len() && known.insert(**r))
        .map(|r| split(r))
        .filter(like_it)
        .collect();
    if !limits.automatic || good.len() < limits.runs.max(1) {
        return None;
    }
    let of_section = |i: usize| {
        let mut times: Vec<u32> = good.iter().map(|r| r[i]).collect();
        times.sort_unstable();
        // Even a whole run may have taken another way here.
        let alone = |pair: &[u32]| pair[0] != route[i] && is_below(pair[0], pair[1], limits.hide);
        let first = times.windows(2).position(|pair| !alone(pair)).unwrap_or(times.len() - 1);
        let best = times[first].min(route[i]);
        let last = *times.get(first + limits.runs.max(1) - 1)?;
        let agree =
            last <= best + CLOSE / 2 || u64::from(last) * 100 <= u64::from(best) * u64::from(100 + limits.agree);
        agree.then_some(best)
    };
    Some((0..route.len()).map(of_section).collect())
}

pub(super) fn is_below(time: u32, expected: u32, percent: u32) -> bool {
    time + CLOSE < expected && u64::from(time) * 100 < u64::from(expected) * u64::from(percent)
}

impl Drives {
    pub fn person(&mut self, login: &str, nickname: &str) -> usize {
        self.people.iter().position(|(l, _)| l == login).unwrap_or_else(|| {
            self.people.push((login.to_owned(), nickname.to_owned()));
            self.people.len() - 1
        })
    }

    pub fn forget(&mut self, login: &str) {
        let Some(who) = self.people.iter().position(|(l, _)| l == login) else { return };
        self.runs.retain(|r| r.who != who);
        self.alone.retain(|a| a.2 != who);
    }

    /// In the time of a run that finished on it.
    pub fn know_route(&mut self, gates: &[u16], time: u32) {
        match self.found.iter_mut().find(|r| r.gates == gates) {
            Some(route) => route.time = route.time.min(Some(time)),
            None => self.found.push(Route { gates: gates.to_vec(), time: Some(time) }),
        }
        self.arrange();
    }

    /// Tells whether that is another one than before.
    pub fn set_record(&mut self, gates: Option<Vec<u16>>) -> bool {
        let changes = self.record != gates;
        if changes {
            self.record = gates;
            self.arrange();
        }
        changes
    }

    pub fn record(&self) -> Option<&[u16]> {
        self.record.as_deref()
    }

    /// Whether the first route is the one of the record, with all its checkpoints.
    pub fn begins_with_record(&self) -> bool {
        self.record.as_ref().is_some_and(|gates| self.routes.first().is_some_and(|r| r.gates == *gates))
    }

    fn arrange(&mut self) {
        let mut routes = self.found.clone();
        let first = match self.record.as_ref().filter(|gates| !gates.contains(&UNKNOWN)) {
            Some(gates) => {
                let known = routes.iter().position(|r| r.gates == *gates);
                Some(known.map_or_else(|| Route { gates: gates.clone(), time: None }, |i| routes.remove(i)))
            }
            None => (0..routes.len()).min_by_key(|i| (routes[*i].time, *i)).map(|i| routes.remove(i)),
        };
        self.routes = first.into_iter().chain(routes).collect();
        let alike = |a: &Route, b: &Route| a.gates.iter().zip(&b.gates).take_while(|(a, b)| a == b).count();
        self.alike = self.routes.iter().map(|a| self.routes.iter().map(|b| alike(a, b)).collect()).collect();
    }

    /// The first route somebody finished on: `/secrecs` opens it.
    pub fn home(&self) -> usize {
        self.routes.iter().position(|r| r.time.is_some()).unwrap_or_default()
    }

    /// The route whose fastest run took this long.
    pub fn route_in(&self, time: u32) -> Option<&[u16]> {
        self.found.iter().find(|r| r.time == Some(time)).map(|r| &r.gates[..])
    }

    /// The checkpoints behind the times of a finished run of this player, when its whole way was read.
    pub fn way(&self, who: usize, checkpoints: &[u32]) -> Option<Vec<u16>> {
        let way = self.way_read(who, &split(checkpoints));
        (way.last() == Some(&FINISH) && !way.contains(&UNKNOWN)).then_some(way)
    }

    /// The same for any run, as far as it is known, from the time of each of its sections.
    fn way_read(&self, who: usize, sections: &[u32]) -> Vec<u16> {
        let mut way: Vec<u16> = Vec::with_capacity(sections.len());
        for (section, time) in sections.iter().enumerate() {
            let Some(&(from, to)) = self.places.get(&(who, section, *time)) else {
                way.push(UNKNOWN);
                continue;
            };
            let before = way.last().copied().unwrap_or(START);
            // Another run had one of these two times elsewhere: nobody knows which one.
            let sure = before == from || before == UNKNOWN;
            if let Some(last) = way.last_mut() {
                *last = if sure { from } else { UNKNOWN };
            }
            way.push(if sure { to } else { UNKNOWN });
        }
        way
    }

    /// Only what is driven from now on counts, or everything again with 0. The routes stay.
    pub fn count_from(&mut self, since: i64) {
        self.since = since;
    }

    /// Forgets which checkpoints are behind the times: they go by their number.
    pub fn go_by_number(&mut self) {
        self.places.clear();
        self.found.clear();
        self.arrange();
    }

    /// Where this section of a route counts.
    pub fn place(&self, route: usize, section: usize) -> Place {
        let first = self.alike.get(route).and_then(|alike| alike.iter().position(|n| *n > section));
        Place { route: first.unwrap_or(route), section }
    }

    /// For each section of a run, where it may count, as far as its way is known: everywhere the run
    /// may be, or nowhere on a route nobody knows.
    fn places_on(&self, way: &[u16], sections: usize) -> impl Iterator<Item = Vec<Place>> {
        let mut left: Vec<usize> = (0..self.routes.len()).collect();
        (0..sections).map(move |section| {
            if self.routes.is_empty() {
                return vec![Place { route: 0, section }];
            }
            let taken = way.get(section).filter(|gate| **gate != UNKNOWN);
            left.retain(|r| {
                let gate = self.routes[*r].gates.get(section);
                gate.is_some() && taken.is_none_or(|taken| gate == Some(taken))
            });
            let mut places: Vec<Place> = Vec::new();
            for route in &left {
                let place = self.place(*route, section);
                if !places.contains(&place) {
                    places.push(place);
                }
            }
            places
        })
    }

    /// Where a section of a run that went this way may count.
    pub fn places_left(&self, way: &[u16], section: usize) -> Vec<Place> {
        self.places_on(way, section + 1).last().unwrap_or_default()
    }

    /// Whether a run that went this way so far is on none of the routes somebody finished on.
    pub fn is_new(&self, way: &[u16]) -> bool {
        self.found.iter().all(|r| !begins_with(&r.gates, way))
    }

    /// Whether somebody finished on a route with this section.
    pub fn is_driven(&self, place: Place) -> bool {
        self.routes.iter().enumerate().any(|(r, route)| route.time.is_some() && self.place(r, place.section) == place)
    }

    /// Why this time of a section does not count, if so. `sure`: its way was read.
    fn why_hidden(
        &self,
        (who, section, time): (usize, usize, u32),
        sure: bool,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
    ) -> Option<Hidden> {
        match self.choices.get(&(who, section, time)) {
            Some(Choice { kept: true, .. }) => None,
            Some(Choice { own: true, .. }) => Some(Hidden::ByOwner),
            Some(_) => Some(Hidden::ByHand),
            None => {
                let expected = expected.and_then(|e| *e.get(section)?);
                (!sure && expected.is_some_and(|e| is_below(time, e, limits.hide))).then_some(Hidden::TooFast)
            }
        }
    }

    /// Those since the date, with the runs going on.
    fn counting<'a>(&'a self, count: Option<usize>, now: &'a [Driven]) -> impl Iterator<Item = &'a Driven> {
        self.runs.iter().chain(now).filter(move |r| {
            (self.since == 0 || r.began() >= self.since) && count.is_none_or(|n| r.checkpoints.len() <= n)
        })
    }

    /// All times that count since the date.
    /// `count` is the number of sections of the map, when it is known, and `now`
    /// the runs going on.
    fn times(&self, count: Option<usize>, expected: Option<&[Option<u32>]>, limits: &Limits, now: &[Driven]) -> Times {
        let mut times = Times::new();
        let mut add = |place: Option<Place>, who: usize, time: u32, at: i64, sure: bool| {
            let Some(place) = place else { return };
            let why = self.why_hidden((who, place.section, time), sure, expected, limits);
            // The same time may come from several runs: a good one is enough.
            match times.entry((place, who, time)) {
                Entry::Vacant(e) => drop(e.insert((at, 1, why))),
                Entry::Occupied(mut e) => {
                    let old = *e.get();
                    e.insert((old.0.min(at), old.1 + 1, old.2.and(why)));
                }
            }
        };
        for run in self.counting(count, now) {
            let sections = split(&run.checkpoints);
            let way = self.way_read(run.who, &sections);
            let known = way.iter().take_while(|gate| **gate != UNKNOWN).count();
            for (i, (places, time)) in self.places_on(&way, sections.len()).zip(sections).enumerate() {
                add(only(places), run.who, time, run.at, i < known);
            }
        }
        for &(section, time, who) in self.alone.iter().filter(|a| self.since == 0 && count.is_none_or(|n| a.0 < n)) {
            let mut way = vec![UNKNOWN; section + 1];
            if let Some(&(from, to)) = self.places.get(&(who, section, time)) {
                way[section] = to;
                if let Some(before) = section.checked_sub(1) {
                    way[before] = from;
                }
            }
            let known = way[section] != UNKNOWN;
            add(only(self.places_left(&way, section)), who, time, 0, known);
        }
        times
    }

    /// The best times of all sections, with the same arguments as `times`.
    pub fn bests(
        &self,
        count: Option<usize>,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
        now: &[Driven],
    ) -> HashMap<Place, Best> {
        let mut bests: HashMap<Place, Best> = HashMap::new();
        for ((place, who, time), (_, often, why)) in self.times(count, expected, limits, now) {
            for _ in 0..if why.is_none() { often.min(2) } else { 0 } {
                bests.entry(place).or_default().add(time, who);
            }
        }
        bests
    }

    /// What counts on a route, with the same arguments as `times`.
    pub fn judge(
        &self,
        route: usize,
        count: Option<usize>,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
        now: &[Driven],
    ) -> Judged {
        let mut best: HashMap<(usize, usize), Time> = HashMap::new();
        let mut hidden = Vec::new();
        let times = self.times(count, expected, limits, now).into_iter();
        for ((place, who, time), (at, _, why)) in times.filter(|((p, ..), _)| self.place(route, p.section) == *p) {
            let here = Time { section: place.section, time, who, at };
            if let Some(why) = why {
                hidden.push((here, why));
                continue;
            }
            let known = best.entry((who, place.section)).or_insert(here);
            if time < known.time {
                *known = here;
            }
        }
        hidden.retain(|(t, _)| best.get(&(t.who, t.section)).is_none_or(|b| t.time < b.time));
        hidden.sort_by_key(|(t, _)| (t.section, t.time, t.who));
        let mut shown: Vec<Time> = best.into_values().collect();
        shown.sort_by_key(|t| (t.section, t.time, t.at, t.who));
        Judged { shown, hidden }
    }

    /// How soon each player reached the checkpoints of each route, with the same arguments as
    /// `times`. A run counts from the start line to the first section that is hidden. Nothing is
    /// added up from several runs.
    fn passages(
        &self,
        count: Option<usize>,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
        now: &[Driven],
    ) -> (HashMap<(Place, usize), Passage>, Vec<Stopped>) {
        let mut best: HashMap<(Place, usize), Passage> = HashMap::new();
        let mut stopped = Vec::new();
        let mut add = |place: Place, new: Passage| {
            let known = best.entry((place, new.who)).or_insert(new);
            if (new.time, new.at) < (known.time, known.at) {
                *known = new;
            }
        };
        for run in self.counting(count, now) {
            let sections = split(&run.checkpoints);
            let way = self.way_read(run.who, &sections);
            let known = way.iter().take_while(|gate| **gate != UNKNOWN).count();
            let mut stop: Option<Stopped> = None;
            for (i, (places, section)) in self.places_on(&way, sections.len()).zip(sections).enumerate() {
                let here = Passage { checkpoint: i, time: run.checkpoints[i], who: run.who, section, at: run.at };
                if stop.is_none() {
                    let why = self.why_hidden((run.who, i, section), i < known, expected, limits);
                    stop = why.map(|why| Stopped { at: here, why, lost: Vec::new() });
                }
                let Some(place) = only(places) else { continue };
                match &mut stop {
                    Some(stop) => stop.lost.push((place, here.time)),
                    None => add(place, here),
                }
            }
            stopped.extend(stop);
        }
        // Without their run, only those of the first section are a time since the start line.
        for &(_, time, who) in self.alone.iter().filter(|a| self.since == 0 && a.0 == 0) {
            let gate = self.places.get(&(who, 0, time)).map(|(_, to)| *to);
            let here = Passage { checkpoint: 0, time, who, section: time, at: 0 };
            let Some(place) = only(self.places_left(gate.as_slice(), 0)) else { continue };
            match self.why_hidden((who, 0, time), gate.is_some_and(|gate| gate != UNKNOWN), expected, limits) {
                Some(why) => stopped.push(Stopped { at: here, why, lost: vec![(place, time)] }),
                None => add(place, here),
            }
        }
        (best, stopped)
    }

    /// The earliest of each player at the checkpoints of a route, with the same arguments as `times`.
    pub fn judge_passages(
        &self,
        route: usize,
        count: Option<usize>,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
        now: &[Driven],
    ) -> Passages {
        let (best, stopped) = self.passages(count, expected, limits, now);
        let here = |place: &Place| self.place(route, place.section) == *place;
        let ahead = |who: usize, (place, time): &(Place, u32)| {
            here(place) && best.get(&(*place, who)).is_none_or(|b| time < &b.time)
        };
        let mut hidden: Vec<(Passage, Hidden)> = Vec::new();
        for Stopped { at, why, lost } in stopped {
            // Several runs may have the same section time: one word is about all of them.
            let same =
                |(p, _): &(Passage, Hidden)| (p.who, p.checkpoint, p.section) == (at.who, at.checkpoint, at.section);
            if !lost.iter().any(|lost| ahead(at.who, lost)) {
                continue;
            }
            match hidden.iter_mut().find(|h| same(h)) {
                Some(known) if at.time < known.0.time => *known = (at, why),
                Some(_) => {}
                None => hidden.push((at, why)),
            }
        }
        hidden.sort_by_key(|(p, _)| (p.checkpoint, p.time, p.who));
        let mut shown: Vec<Passage> = best.iter().filter(|((place, _), _)| here(place)).map(|(_, p)| *p).collect();
        shown.sort_by_key(|p| (p.checkpoint, p.time, p.at, p.who));
        Passages { shown, hidden }
    }

    /// Whether one of these runs may be the earliest of its player somewhere, once its way is read.
    pub fn may_pass_earlier(&self, count: Option<usize>, limits: &Limits, runs: &[Driven]) -> bool {
        // On a single route, all of them count already.
        if self.routes.len() < 2 || runs.is_empty() {
            return false;
        }
        let (best, _) = self.passages(count, None, limits, &[]);
        runs.iter().any(|run| {
            let way = self.way_read(run.who, &split(&run.checkpoints));
            let places = self.places_on(&way, run.checkpoints.len());
            places.zip(&run.checkpoints).filter(|(places, _)| places.len() > 1).any(|(places, time)| {
                places.iter().any(|place| best.get(&(*place, run.who)).is_none_or(|b| *time < b.time))
            })
        })
    }
}

/// A run whose times stop to count.
struct Stopped {
    /// Where, and why.
    at: Passage,
    why: Hidden,
    /// What it had from there on.
    lost: Vec<(Place, u32)>,
}

/// Where a time counts, once all routes it may belong to are alike.
fn only(places: Vec<Place>) -> Option<Place> {
    if let [place] = places[..] { Some(place) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Pairs = Vec<(usize, u32)>;

    const GOOD: [[u32; 4]; 5] = [
        [10_000, 20_000, 40_000, 50_000],
        [10_200, 20_400, 40_600, 50_700],
        [10_300, 20_600, 41_000, 51_200],
        [10_400, 20_700, 41_200, 51_500],
        [10_500, 20_900, 41_500, 52_000],
    ];

    fn good() -> Vec<&'static [u32]> {
        GOOD.iter().map(|r| &r[..]).collect()
    }

    fn drives(runs: &[&[u32]]) -> Drives {
        let mut drives = Drives::default();
        for (who, checkpoints) in runs.iter().enumerate() {
            drives.person(&format!("p{who}"), "");
            drives.runs.push(Driven { who, at: who as i64, checkpoints: checkpoints.to_vec() });
        }
        drives
    }

    fn list(judged: &Judged) -> (Pairs, Pairs) {
        (
            judged.shown.iter().map(|t| (t.section, t.time)).collect(),
            judged.hidden.iter().map(|(t, _)| (t.section, t.time)).collect(),
        )
    }

    #[test]
    fn good_runs_tell_what_to_expect() {
        let limits = Limits::default();
        let all = [10_000, 10_000, 20_000, 10_000].map(Some);
        assert_eq!(expected(&good(), &limits).unwrap(), all);
        assert_eq!(expected(&good()[..4], &limits), None, "too few");
        assert_eq!(expected(&[], &limits), None);
        assert_eq!(expected(&good(), &Limits { automatic: false, ..Limits::default() }), None);
        // The same run on two sites counts once.
        let mut twice = good()[..4].to_vec();
        twice.push(&GOOD[0]);
        assert_eq!(expected(&twice, &limits), None);
        // Another route: left out as a whole, or where it is alone.
        let mut others = good();
        others.push(&[40_000, 45_000, 48_000, 90_000]);
        others.push(&[14_000, 17_000, 44_000, 56_000]);
        assert_eq!(expected(&others, &limits).unwrap(), all);
        // But the fastest run is always right: the others do not know this way yet.
        others.push(&[10_000, 15_000, 35_000, 45_000]);
        assert_eq!(expected(&others, &limits).unwrap(), [Some(10_000), None, Some(20_000), Some(10_000)]);
        // At first, players find a better way each time.
        let early: [&[u32]; 5] =
            [&[14_000, 24_000], &[12_500, 22_600], &[11_800, 21_900], &[16_000, 26_300], &[13_000, 23_200]];
        assert_eq!(expected(&early, &limits).unwrap(), [None, Some(10_000)]);
    }

    #[test]
    fn sections_of_another_route_are_hidden() {
        let limits = Limits::default();
        let expected = expected(&good(), &limits);
        let judge = |runs: &[&[u32]]| list(&drives(runs).judge(0, Some(4), expected.as_deref(), &limits, &[]));
        // Far too fast, then a little too fast: that is for a moderator to say.
        let (shown, hidden) = judge(&[&[10_100, 13_000, 31_000]]);
        assert_eq!((shown, hidden), (vec![(0, 10_100), (2, 18_000)], vec![(1, 2_900)]));
        // Half a second less may just be well driven.
        let (_, hidden) = judge(&[&[1_300, 11_300], &[9_600, 11_000]]);
        assert_eq!(hidden, [(0, 1_300), (1, 1_400)]);
        // Slow ones are no proof.
        assert_eq!(judge(&[&[10_100, 50_000, 68_000]]).1, []);
        // Without enough good runs, everything counts.
        assert_eq!(list(&drives(&[&[10_100, 13_000]]).judge(0, Some(4), None, &limits, &[])).0.len(), 2);
    }

    #[test]
    fn moderators_have_the_last_word() {
        let limits = Limits::default();
        let expected = expected(&good(), &limits);
        let mut d = drives(&[&[10_100, 13_000], &[9_900, 20_100]]);
        d.alone = vec![(1, 9_800, 1), (1, 5_000, 1), (9, 1, 1)];
        d.choices.insert((0, 1, 2_900), Choice { kept: true, own: false });
        d.choices.insert((1, 0, 9_900), Choice { kept: false, own: false });
        let judged = d.judge(0, Some(4), expected.as_deref(), &limits, &[]);
        assert_eq!(list(&judged), (vec![(0, 10_100), (1, 2_900), (1, 9_800)], vec![(0, 9_900), (1, 5_000)]));
        assert_eq!(judged.hidden[0].1, Hidden::ByHand);
        d.forget("p1");
        assert_eq!(list(&d.judge(0, Some(4), expected.as_deref(), &limits, &[])).0, [(0, 10_100), (1, 2_900)]);
    }

    fn passages(d: &Drives, route: usize, expected: Option<&[Option<u32>]>) -> (Pairs, Pairs) {
        let passages = d.judge_passages(route, Some(4), expected, &Limits::default(), &[]);
        (
            passages.shown.iter().map(|p| (p.checkpoint, p.time)).collect(),
            passages.hidden.iter().map(|(p, _)| (p.checkpoint, p.time)).collect(),
        )
    }

    #[test]
    fn a_passage_comes_from_one_run() {
        let mut d = drives(&[&[10_000, 25_000], &[11_000, 24_000]]);
        d.runs.iter_mut().for_each(|r| r.who = 0);
        // The best sections together would be there in 23.00: nobody drove that.
        assert_eq!(passages(&d, 0, None).0, [(0, 10_000), (1, 24_000)]);
        // Only the first section is also a time since the start.
        d.alone = vec![(0, 9_000, 1), (1, 5_000, 1)];
        assert_eq!(passages(&d, 0, None).0, [(0, 9_000), (0, 10_000), (1, 24_000)]);
        d.count_from(100);
        assert_eq!(passages(&d, 0, None).0, []);
    }

    #[test]
    fn nothing_counts_from_a_hidden_section_on() {
        let expected = expected(&good(), &Limits::default());
        let mut d = drives(&[&[10_100, 13_000, 33_000], &[10_300, 21_000]]);
        d.runs[1].who = 0;
        // Far too fast in the second section: the third one is right, but not its time since the start.
        let judged = passages(&d, 0, expected.as_deref());
        assert_eq!(judged, (vec![(0, 10_100), (1, 21_000)], vec![(1, 13_000)]));
        d.choices.insert((0, 1, 2_900), Choice { kept: true, own: false });
        let judged = passages(&d, 0, expected.as_deref());
        assert_eq!(judged, (vec![(0, 10_100), (1, 13_000), (2, 33_000)], vec![]));
        // Hidden, but nobody misses it.
        d.choices.insert((0, 1, 10_700), Choice { kept: false, own: true });
        assert_eq!(passages(&d, 0, expected.as_deref()), judged);
    }

    #[test]
    fn a_passage_counts_on_the_route_of_its_run() {
        let mut d = drives(&[&[10_000, 20_000, 30_000, 40_000], &[9_000, 21_000, 29_000]]);
        d.know_route(&[1, 2, 3, FINISH], 40_000);
        d.know_route(&[1, 3, 2, FINISH], 45_000);
        let read = |d: &mut Drives, who: usize, gates: &[u16]| {
            let sections = sections_between(&d.runs[who].checkpoints, gates);
            d.places.extend(sections.into_iter().map(|(i, time, from, to)| ((who, i, time), (from, to))));
        };
        read(&mut d, 0, &[1, 2, 3, FINISH]);
        let first = vec![(0, 9_000), (0, 10_000), (1, 20_000), (2, 30_000), (3, 40_000)];
        // Not read yet: it only counts before the routes part.
        assert_eq!(passages(&d, 0, None).0, first);
        assert_eq!(passages(&d, 1, None).0, first[..2]);
        let (limits, unread, known) = (Limits::default(), d.runs[1].clone(), d.runs[0].clone());
        assert!(d.may_pass_earlier(Some(4), &limits, std::slice::from_ref(&unread)));
        assert!(!d.may_pass_earlier(Some(4), &limits, &[known]));
        read(&mut d, 1, &[1, 3, 2]);
        assert!(!d.may_pass_earlier(Some(4), &limits, &[unread]));
        assert_eq!(passages(&d, 0, None).0, first);
        assert_eq!(passages(&d, 1, None).0, [(0, 9_000), (0, 10_000), (1, 21_000), (2, 29_000)]);
    }
}
