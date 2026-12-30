//! The best time of each section, from one checkpoint of the track to another.
//!
//! Players may take the checkpoints in another order: each order that led to
//! the finish is a route, and routes share the sections they have in common.
//! Where a car was is not known for all times. Those count on the route of the
//! fastest run, but not when they are much faster than in all good runs.
//! Nothing is ever deleted: what counts is worked out again each time, and
//! moderators have the last word.

use super::route::{FINISH, START, UNKNOWN, begins_with, place_at};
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
    /// The same at the end of a track, where nobody drives. Beyond, nobody asks.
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
            pause: 150,
            pause_at_end: 1_000,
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

impl Route {
    /// Which of its sections go from one of these checkpoints to the other.
    pub fn sections(&self, (from, to): (u16, u16)) -> impl Iterator<Item = usize> {
        let before = std::iter::once(&START).chain(&self.gates);
        before.zip(&self.gates).enumerate().filter(move |(_, p)| *p == (&from, &to)).map(|(i, _)| i)
    }
}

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
    /// The one of the record first, when it is known, then the fastest. Empty until somebody
    /// finished here.
    pub routes: Vec<Route>,
    /// The route of the best run of all.
    record: Option<Vec<u16>>,
    /// Those of all times, when only the runs after a date count.
    all_routes: Vec<Route>,
    /// This date, or 0.
    pub since: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hidden {
    TooFast,
    ByHand,
    /// By the player who drove it.
    ByOwner,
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
    /// On the route, from 0.
    pub section: usize,
    /// In the run it was driven in.
    pub number: usize,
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

    /// With its best time ever, and the one since the date.
    pub fn know_route(&mut self, gates: &[u16], time: u32, since: Option<u32>) {
        let add = |routes: &mut Vec<Route>, time: u32| {
            match routes.iter_mut().find(|r| r.gates == gates) {
                Some(route) => route.time = Some(route.time.map_or(time, |best| best.min(time))),
                None => routes.push(Route { gates: gates.to_vec(), time: Some(time) }),
            }
            routes.sort_by(|a, b| (a.time, &a.gates).cmp(&(b.time, &b.gates)));
        };
        add(&mut self.all_routes, time);
        if let Some(time) = if self.since == 0 { Some(time) } else { since } {
            add(&mut self.routes, time);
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

    fn arrange(&mut self) {
        self.routes.retain(|r| r.time.is_some());
        let record = self.record.as_ref().filter(|gates| !gates.contains(&UNKNOWN));
        if let Some(gates) = record
            && !self.routes.is_empty()
            && self.routes.iter().all(|r| r.gates != *gates)
        {
            self.routes.push(Route { gates: gates.clone(), time: None });
        }
        self.routes.sort_by(|a, b| {
            let key = |r: &Route| (Some(&r.gates) != record, r.time);
            key(a).cmp(&key(b)).then_with(|| a.gates.cmp(&b.gates))
        });
    }

    /// Those somebody finished on.
    pub fn driven(&self) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(|r| r.time.is_some())
    }

    /// The first route somebody finished on: `/secrecs` opens it, and it gets the times nobody
    /// knows the place of.
    pub fn home(&self) -> usize {
        self.routes.iter().position(|r| r.time.is_some()).unwrap_or_default()
    }

    /// The route whose fastest run of all times took this long.
    pub fn route_in(&self, time: u32) -> Option<&[u16]> {
        self.all_routes.iter().find(|r| r.time == Some(time)).map(|r| &r.gates[..])
    }

    /// The checkpoints behind the times of a finished run of this player, when its whole way was read.
    pub fn way(&self, who: usize, checkpoints: &[u32]) -> Option<Vec<u16>> {
        let mut last = START;
        let gate = |(i, time): (usize, u32)| {
            // Each section begins where the one before ended, or they come from several runs.
            let (from, to) = *self.places.get(&(who, i, time))?;
            (from == std::mem::replace(&mut last, to)).then_some(to)
        };
        let way: Option<Vec<u16>> = split(checkpoints).into_iter().enumerate().map(gate).collect();
        way.filter(|way| way.last() == Some(&FINISH))
    }

    /// Also those nobody drove since the date.
    pub fn all_routes(&self) -> &[Route] {
        &self.all_routes
    }

    /// The number of a section in `/secrecs`, and the route it is on when that is not clear. The
    /// route of the run comes first, with the number the player counts, then the first one.
    pub fn find_section(&self, way: &[u16], number: usize, place: (u16, u16)) -> (usize, Option<usize>) {
        let here = |r: &Route| place_at(&r.gates, number) == Some(place);
        if self.routes.iter().all(here) {
            return (number, None);
        }
        let own = self.routes.iter().position(|r| here(r) && begins_with(&r.gates, way)).map(|r| (number, r));
        let other = || self.routes.iter().enumerate().find_map(|(i, r)| Some((r.sections(place).next()?, i)));
        own.or_else(other).map_or((number, None), |(section, route)| (section, Some(route)))
    }

    /// Only what is driven from now on counts, or everything again with 0.
    pub fn count_from(&mut self, since: i64) {
        self.since = since;
        self.routes = if since == 0 { self.all_routes.clone() } else { vec![] };
        self.arrange();
    }

    /// Where a time counts on this route, and whether that is sure.
    fn on_route(&self, route: usize, key: (usize, usize, u32)) -> (Vec<usize>, bool) {
        match (self.routes.get(route), self.places.get(&key)) {
            (Some(route), Some(place)) => (route.sections(*place).collect(), true),
            (None, _) | (_, None) if route == self.home() => (vec![key.1], false),
            _ => (vec![], false),
        }
    }

    /// All times that count since the date, when they were driven, and whether they are too fast.
    /// `count` is the number of sections of the map, when it is known, and `now`
    /// the runs going on.
    fn times(
        &self,
        count: Option<usize>,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
        now: &[Driven],
    ) -> HashMap<(usize, usize, u32), (i64, bool)> {
        let mut times: HashMap<(usize, usize, u32), (i64, bool)> = HashMap::new();
        // The same time may come from several runs: a good one is enough.
        let mut add = |key, at, too_fast| match times.entry(key) {
            Entry::Vacant(e) => drop(e.insert((at, too_fast))),
            Entry::Occupied(mut e) => {
                let old = *e.get();
                e.insert((old.0.min(at), old.1 && too_fast));
            }
        };
        let too_fast =
            |i: usize, time: u32| expected.and_then(|e| *e.get(i)?).is_some_and(|e| is_below(time, e, limits.hide));
        let counts = |r: &&Driven| {
            (self.since == 0 || r.began() >= self.since) && count.is_none_or(|n| r.checkpoints.len() <= n)
        };
        for run in self.runs.iter().chain(now).filter(counts) {
            for (i, time) in split(&run.checkpoints).into_iter().enumerate() {
                add((run.who, i, time), run.at, too_fast(i, time));
            }
        }
        for &(i, time, who) in self.alone.iter().filter(|a| self.since == 0 && count.is_none_or(|n| a.0 < n)) {
            add((who, i, time), 0, too_fast(i, time));
        }
        times
    }

    fn why_hidden(&self, key: (usize, usize, u32), too_fast: bool, sure: bool) -> Option<Hidden> {
        match self.choices.get(&key) {
            Some(Choice { kept: true, .. }) => None,
            Some(Choice { own: true, .. }) => Some(Hidden::ByOwner),
            Some(_) => Some(Hidden::ByHand),
            None => (too_fast && !sure).then_some(Hidden::TooFast),
        }
    }

    /// The best time between the two checkpoints of `this` one, which is left out.
    /// None when no route has this section.
    pub fn best_besides(
        &self,
        this: (usize, usize, u32),
        count: Option<usize>,
        expected: Option<&[Option<u32>]>,
        limits: &Limits,
        now: &[Driven],
    ) -> Option<u32> {
        let place = *self.places.get(&this)?;
        let same = |route: usize, (key, too_fast): ((usize, usize, u32), bool)| {
            let (sections, sure) = self.on_route(route, key);
            self.why_hidden(key, too_fast, sure).is_none()
                && sections.iter().any(|s| self.routes[route].sections(place).any(|here| here == *s))
        };
        let times = self.times(count, expected, limits, now);
        let others = times.iter().filter(|(key, _)| **key != this).map(|(key, (_, too_fast))| (*key, *too_fast));
        others.filter(|t| (0..self.routes.len()).any(|route| same(route, *t))).map(|(key, _)| key.2).min()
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
        let times = self.times(count, expected, limits, now);
        let mut best: HashMap<(usize, usize), Time> = HashMap::new();
        let mut hidden = Vec::new();
        for ((who, number, time), (at, too_fast)) in times {
            let (sections, sure) = self.on_route(route, (who, number, time));
            let why = self.why_hidden((who, number, time), too_fast, sure);
            for section in sections {
                let here = Time { section, number, time, who, at };
                match why {
                    Some(why) => hidden.push((here, why)),
                    None => {
                        let place = best.entry((who, section)).or_insert(here);
                        if time < place.time {
                            *place = here;
                        }
                    }
                }
            }
        }
        hidden.retain(|(t, _)| best.get(&(t.who, t.section)).is_none_or(|b| t.time < b.time));
        hidden.sort_by_key(|(t, _)| (t.section, t.time, t.who));
        let mut shown: Vec<Time> = best.into_values().collect();
        shown.sort_by_key(|t| (t.section, t.time, t.at, t.who));
        Judged { shown, hidden }
    }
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
}
