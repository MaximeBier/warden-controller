//! Which checkpoints of the track a run went through.
//!
//! The game only tells how many were passed, and when. Where they stand comes
//! from the file of the track, and where the cars were from the game server.

use std::{cmp::Ordering, collections::HashMap};

/// Stands for the start line, and for a checkpoint nobody could tell.
pub const START: u16 = 0;
pub const UNKNOWN: u16 = u16::MAX - 1;
pub const FINISH: u16 = u16::MAX;

/// A block of the track, in metres.
const BLOCK: f32 = 32.0;
const LEVEL: f32 = 8.0;
/// The game counts a checkpoint when the middle of the car is this far from the arch.
const REACH: f32 = 2.9;
/// From one point to the next: the car was not driven there but put back.
const JUMP: f32 = 15.0;
/// How far, in milliseconds, what is seen may be from what the game told.
const NEAR: i64 = 200;
/// News of a checkpoint may come late.
const LATE: i64 = 400;
/// The start of a saved run is only known this well.
const SECOND: i64 = 1_000;
/// How far, in milliseconds, the clock of the ways may be from where it has to be.
const SLACK: i64 = 1_000;

/// The game server stops to keep the way of a player there: 36 minutes at 30 ms. One was seen with
/// 71 997 points.
const FULL: usize = 71_900;

/// A checkpoint of the track, or its finish line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    /// From 1, in the order of the file, or [`FINISH`].
    pub id: u16,
    pub place: [u16; 3],
    /// Whether one drives through it from west to east or back.
    pub turned: bool,
    /// How high above the bottom of the block cars go through.
    pub heights: [f32; 2],
}

/// What the game server kept of a player: milliseconds since the track began,
/// and where the car was.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Way {
    pub login: String,
    pub points: Vec<(u32, [f32; 3])>,
}

/// A run to place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub login: String,
    /// When it began, by the clock of Warden, in milliseconds.
    pub start: i64,
    pub checkpoints: Vec<u32>,
    /// The last checkpoint is the finish line.
    pub finished: bool,
}

/// The way of a car through the checkpoints.
struct Seen<'a> {
    points: &'a [(u32, [f32; 3])],
    passed: Vec<Passed>,
}

/// The car reached an arch.
struct Passed {
    at: i64,
    gate: u16,
    /// Above where cars usually are.
    height: f32,
}

type Cells = HashMap<(i32, i32), Vec<Gate>>;

/// The players whose way the game server no longer goes on with, until the next track.
pub fn full(ways: &[Way]) -> Vec<String> {
    ways.iter().filter(|w| w.points.len() >= FULL).map(|w| w.login.clone()).collect()
}

/// For each run, the checkpoint behind each of its times, or nothing at all when
/// too few of them fit. `end` is when the ways were there, and `full` are the
/// players whose way ended before.
pub fn place(gates: &[Gate], ways: &[Way], full: &[String], end: i64, paths: &[Path]) -> Vec<Vec<u16>> {
    let cells = cells_of(gates);
    let seen = look(ways, &cells);
    let lap = lap_of(gates);
    let Some(began) = began(&seen, full, paths, end, lap) else {
        return paths.iter().map(of_nobody).collect();
    };
    let of = |path: &Path| {
        let ways = seen.get(path.login.as_str()).map_or(&[][..], Vec::as_slice);
        let found = ways.iter().map(|way| follow(path, path.start - began, way, &cells, lap, LATE));
        let best = found.min_by_key(|(cost, _)| *cost).map(|(_, gates)| gates);
        // The car was somewhere, but not where the game says: the others are wrong too.
        let fits = |gates: &Vec<u16>| gates.iter().filter(|g| **g == UNKNOWN).count() * 4 <= gates.len();
        best.filter(fits).unwrap_or_else(|| of_nobody(path))
    };
    paths.iter().map(of).collect()
}

/// The same for runs saved earlier, in a file that somebody kept: nobody knows when it was made,
/// and the start of a run is only known to the second. Only what is known from start to finish.
pub fn place_saved(gates: &[Gate], ways: &[Way], paths: &[Path]) -> Vec<Option<Vec<u16>>> {
    let cells = cells_of(gates);
    let seen = look(ways, &cells);
    let lap = lap_of(gates);
    let mut found = moments(&seen, paths, lap);
    found.sort_unstable();
    // Between two that fit as well, the last time the track was driven.
    let Some(began) = agreed(&found, SECOND + NEAR, i64::MAX / 2) else { return vec![None; paths.len()] };
    let of = |path: &Path| {
        let ways = seen.get(path.login.as_str()).map_or(&[][..], Vec::as_slice);
        let found = ways.iter().map(|way| follow(path, path.start - began, way, &cells, lap, SECOND + LATE));
        found.min_by_key(|(cost, _)| *cost).map(|(_, gates)| gates).filter(|gates| !gates.contains(&UNKNOWN))
    };
    paths.iter().map(of).collect()
}

/// Between which checkpoints this section of a route goes.
pub fn place_at(route: &[u16], section: usize) -> Option<(u16, u16)> {
    let from = section.checked_sub(1).map_or(Some(START), |before| route.get(before).copied());
    from.zip(route.get(section).copied())
}

/// Whether a run that went this way may be on the route.
pub fn begins_with(route: &[u16], way: &[u16]) -> bool {
    way.iter().zip(route).all(|(read, gate)| read == gate || *read == UNKNOWN)
}

/// Whether a run took other checkpoints than the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Leaves {
    No,
    /// Two that stand together may be taken in any order: the next one tells.
    Perhaps,
    Yes,
}

pub fn leaves(record: &[u16], run: &[u16]) -> Leaves {
    let mut apart: HashMap<u16, i32> = HashMap::new();
    let (mut unknown, mut in_a_row) = (0, 0);
    for (&expected, &taken) in record.iter().zip(run) {
        if expected == UNKNOWN || taken == UNKNOWN {
            unknown += 1;
        } else {
            *apart.entry(expected).or_default() += 1;
            *apart.entry(taken).or_default() -= 1;
        }
        let missed: i32 = apart.values().map(|n| n.max(&0)).sum();
        in_a_row = if missed > unknown { in_a_row + 1 } else { 0 };
        if in_a_row == 2 {
            return Leaves::Yes;
        }
    }
    if in_a_row == 1 { Leaves::Perhaps } else { Leaves::No }
}

/// Whether two runs can be compared at one of their checkpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alike {
    /// They are at the same place, with the same checkpoints behind them.
    pub total: bool,
    /// Both came there from the same place.
    pub section: bool,
}

/// At each of the first `count` checkpoints, as far as the ways of two runs are known. What
/// nobody knows is taken to be the same, except after they parted.
pub fn alike(a: &[u16], b: &[u16], count: usize) -> Vec<Alike> {
    let mut apart: HashMap<u16, i32> = HashMap::new();
    let mut unknown = 0;
    let mut same_before = true;
    let at = |way: &[u16], i: usize| way.get(i).copied().filter(|gate| *gate != UNKNOWN);
    (0..count)
        .map(|i| {
            let pair = at(a, i).zip(at(b, i));
            match pair {
                Some((a, b)) => {
                    *apart.entry(a).or_default() += 1;
                    *apart.entry(b).or_default() -= 1;
                }
                None => unknown += 1,
            }
            let missed: i32 = apart.values().map(|n| n.max(&0)).sum();
            // Beyond what was read, two ways that parted may have met again: nobody knows.
            let together = missed == 0 || i < a.len().min(b.len()) && missed <= unknown;
            let same = pair.map_or(together, |(a, b)| a == b);
            let same_from = std::mem::replace(&mut same_before, same);
            Alike { total: same && together, section: same && same_from }
        })
        .collect()
}

fn cells_of(gates: &[Gate]) -> Cells {
    let mut cells = Cells::new();
    for gate in gates {
        cells.entry((i32::from(gate.place[0]), i32::from(gate.place[2]))).or_default().push(*gate);
    }
    cells
}

fn look<'a>(ways: &'a [Way], cells: &Cells) -> HashMap<&'a str, Vec<Seen<'a>>> {
    let mut seen: HashMap<&str, Vec<Seen>> = HashMap::new();
    for way in ways {
        seen.entry(&way.login).or_default().push(Seen { points: &way.points, passed: passed(&way.points, cells) });
    }
    seen
}

/// The finish line ends a lap, once all the others are passed.
fn lap_of(gates: &[Gate]) -> usize {
    gates.iter().filter(|g| g.id != FINISH).count() + 1
}

fn of_nobody(path: &Path) -> Vec<u16> {
    let mut gates = vec![UNKNOWN; path.checkpoints.len()];
    if let Some(last) = gates.last_mut().filter(|_| path.finished) {
        *last = FINISH;
    }
    gates
}

/// How far the car is from the arch, along the road, and how high, when it is in this block.
fn from_arch(gate: &Gate, at: [f32; 3]) -> Option<(f32, f32)> {
    let middle = |i: usize| f32::from(gate.place[i]) * BLOCK + BLOCK / 2.0;
    let (x, z, height) = (at[0] - middle(0), at[2] - middle(2), at[1] - f32::from(gate.place[1]) * LEVEL);
    ((gate.heights[0]..gate.heights[1]).contains(&height) && x.abs() <= BLOCK / 2.0 && z.abs() <= BLOCK / 2.0)
        .then_some((if gate.turned { x } else { z }, height - gate.heights[0]))
}

fn around(cells: &Cells, at: [f32; 3]) -> &[Gate] {
    let cell = |v: f32| (v / BLOCK).floor() as i32;
    cells.get(&(cell(at[0]), cell(at[2]))).map_or(&[], Vec::as_slice)
}

/// Every time the car came within reach of an arch.
fn passed(points: &[(u32, [f32; 3])], cells: &Cells) -> Vec<Passed> {
    let mut all = Vec::new();
    for pair in points.windows(2) {
        let [(t0, a), (t1, b)] = [pair[0], pair[1]];
        if a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>() > JUMP * JUMP {
            continue;
        }
        for gate in around(cells, b) {
            let (Some((to, height)), Some((from, _))) = (from_arch(gate, b), from_arch(gate, a)) else { continue };
            // Coming nearer: on the way in, or straight through.
            if from.abs() > REACH && (to.abs() <= REACH || from.signum() != to.signum()) {
                let part = (from.abs() - REACH) / (from - to).abs().max(0.001);
                let at = i64::from(t0) + (t1.saturating_sub(t0) as f32 * part) as i64;
                all.push(Passed { at, gate: gate.id, height });
            }
        }
    }
    all
}

/// When the clock of the ways began, by the clock of Warden: what most of the
/// checkpoints agree on, among the moments that are possible.
fn began(seen: &HashMap<&str, Vec<Seen>>, full: &[String], paths: &[Path], end: i64, lap: usize) -> Option<i64> {
    let goes_on = |login: &str| !full.iter().any(|l| l == login);
    let ways = seen.iter().filter(|(login, _)| goes_on(login)).flat_map(|(_, ways)| ways);
    let last = ways.filter_map(|w| w.points.last()).map(|p| i64::from(p.0)).max()?;
    // Nobody was seen after the ways were asked for, and somebody drove at the last checkpoint.
    let driven = paths.iter().filter(|p| goes_on(&p.login) && seen.contains_key(p.login.as_str()));
    let latest = driven.filter_map(|p| Some(told(p, *p.checkpoints.last()?))).max()?;
    let guess = end - last;
    let possible = latest - last - SLACK..=guess + SLACK;
    let mut found = moments(seen, paths, lap);
    found.retain(|began| possible.contains(began));
    found.sort_unstable();
    agreed(&found, NEAR, guess)
}

/// When this checkpoint was, by the clock of Warden.
fn told(path: &Path, time: u32) -> i64 {
    path.start + i64::from(time)
}

/// When the clock of the ways began, if this checkpoint of a run was that arch: for all of them.
fn moments(seen: &HashMap<&str, Vec<Seen>>, paths: &[Path], lap: usize) -> Vec<i64> {
    let mut found = Vec::new();
    for path in paths {
        for way in seen.get(path.login.as_str()).into_iter().flatten() {
            for (at, &time) in path.checkpoints.iter().enumerate() {
                let last = path.finished && at + 1 == path.checkpoints.len();
                let ends_lap = (at + 1).is_multiple_of(lap);
                let fits = way.passed.iter().filter(|p| if p.gate == FINISH { last || ends_lap } else { !last });
                found.extend(fits.map(|p| told(path, time) - p.at));
            }
        }
    }
    found
}

/// Where most of these moments, in their order, are this near to each other: the first of them.
/// Of two as good, the one nearer to the guess.
fn agreed(found: &[i64], within: i64, guess: i64) -> Option<i64> {
    let mut best: Option<(usize, i64, i64)> = None;
    let mut last = 0;
    for (first, &began) in found.iter().enumerate() {
        while last < found.len() && found[last] - began <= within {
            last += 1;
        }
        // The earliest: news may come late, never early.
        let (count, away) = (last - first, (began - guess).abs());
        if best.is_none_or(|(c, a, _)| (count, -away) > (c, -a)) {
            best = Some((count, away, began));
        }
    }
    best.map(|(_, _, began)| began)
}

/// The checkpoints of a run on this way, and how badly they fit.
fn follow(path: &Path, start: i64, way: &Seen, cells: &Cells, in_a_lap: usize, late: i64) -> (i64, Vec<u16>) {
    let near = |time: i64, by: i64| {
        let first = way.passed.partition_point(|p| p.at < time - by);
        way.passed[first..].iter().take_while(move |p| p.at <= time + by)
    };
    // The start of a run is known as late as its checkpoints were.
    let mut shifts = vec![0];
    for time in &path.checkpoints {
        let time = start + i64::from(*time);
        shifts.extend(near(time, late).map(|p| p.at - time));
    }
    shifts.sort_unstable();
    shifts.dedup();
    let fit = |shift: i64| {
        let (mut cost, mut taken) = (0, Vec::with_capacity(path.checkpoints.len()));
        // Each counts once, or once in each lap.
        let mut lap = 0;
        for (i, time) in path.checkpoints.iter().enumerate() {
            let time = start + shift + i64::from(*time);
            if path.finished && i + 1 == path.checkpoints.len() {
                taken.push(FINISH);
                continue;
            }
            let ends_lap = (i + 1).is_multiple_of(in_a_lap);
            let free = |gate: u16| !taken[lap..].contains(&gate) && (gate != FINISH || ends_lap);
            // Checkpoints may stand on top of each other: the one just below the car.
            let worse = |p: &Passed| (p.at - time).abs() + (p.height * 4.0) as i64;
            let here = near(time, NEAR).filter(|p| free(p.gate)).min_by_key(|p| worse(p));
            let (worse, gate) = match here {
                Some(p) => (worse(p), p.gate),
                None => match standing(way.points, time, cells, free) {
                    Some(gate) => (NEAR, gate),
                    None => (NEAR * 5, UNKNOWN),
                },
            };
            cost += worse;
            taken.push(gate);
            if gate == FINISH {
                lap = taken.len();
            }
        }
        (cost, shift.abs(), taken)
    };
    let (cost, _, gates) = shifts.into_iter().map(fit).min_by_key(|f| (f.0, f.1)).unwrap();
    (cost, gates)
}

/// The checkpoint whose block the car is in, for arches that are reached in another way.
fn standing(points: &[(u32, [f32; 3])], time: i64, cells: &Cells, free: impl Fn(u16) -> bool) -> Option<u16> {
    let after = points.partition_point(|(t, _)| i64::from(*t) < time);
    let near = |p: &&(u32, [f32; 3])| (i64::from(p.0) - time).abs() <= NEAR;
    let point =
        points[after.saturating_sub(1)..].iter().take(2).filter(near).min_by_key(|p| (i64::from(p.0) - time).abs())?;
    let height = |g: &&Gate| from_arch(g, point.1).filter(|_| free(g.id)).map(|(_, height)| height);
    let found = around(cells, point.1).iter().filter(|g| height(g).is_some());
    found.min_by(|a, b| height(a).partial_cmp(&height(b)).unwrap_or(Ordering::Equal)).map(|g| g.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(id: u16, x: u16, z: u16) -> Gate {
        Gate { id, place: [x, 1, z], turned: true, heights: [-1.0, 10.0] }
    }

    /// Along the x axis, checkpoints 1 to 3 in the blocks 2, 4 and 6, the finish in 8.
    fn track() -> Vec<Gate> {
        vec![gate(1, 2, 0), gate(2, 4, 0), gate(3, 6, 0), gate(FINISH, 8, 0)]
    }

    /// Drives through these places at 40 m/s, from `at`, a point every 30 ms.
    /// Gives the points, and when each arch was reached.
    fn drive(at: u32, places: &[f32]) -> (Vec<(u32, [f32; 3])>, Vec<u32>) {
        let (mut points, mut passed) = (Vec::new(), Vec::new());
        let (mut x, mut time) = (places[0], at);
        for &to in places {
            while (x - to).abs() > 1.3 {
                points.push((time, [x, 10.0, 16.0]));
                let way = (to - x).signum() * 1.2;
                let arch = (x / 32.0).floor() * 32.0 + 16.0;
                if ((x - arch).abs() > 2.9)
                    && ((x + way - arch).abs() <= 2.9)
                    && ((x / 32.0) as u32).is_multiple_of(2)
                    && x > 64.0
                {
                    passed.push(time + 15 - at);
                }
                (x, time) = (x + way, time + 30);
            }
        }
        (points, passed)
    }

    fn path(login: &str, start: i64, checkpoints: &[u32], finished: bool) -> Path {
        Path { login: login.into(), start, checkpoints: checkpoints.to_vec(), finished }
    }

    #[test]
    fn runs_are_compared_where_their_ways_meet() {
        let tell = |a: &[u16], b: &[u16], count| -> String {
            let sign = |a: Alike| match (a.total, a.section) {
                (true, true) => '=',
                (true, false) => 't',
                (false, true) => 's',
                (false, false) => '?',
            };
            alike(a, b, count).into_iter().map(sign).collect()
        };
        let known = [1, 2, 3, 4, 5, FINISH];
        assert_eq!(tell(&known, &known, 6), "======");
        // Nothing is known, or not yet.
        assert_eq!(tell(&[], &known, 6), "======");
        assert_eq!(tell(&known, &[1, 2], 6), "======");
        // 3 comes later, then all have the same behind them.
        assert_eq!(tell(&known, &[1, 2, 4, 5, 3, FINISH], 6), "==???t");
        assert_eq!(tell(&known, &[2, 1, 3, 4, 5, FINISH], 6), "??t===");
        // The same section, with others behind them.
        assert_eq!(tell(&[1, 2, 3, 4, 5], &[6, 2, 3, 4, 1], 5), "??ss?");
        // Read until just after they parted.
        assert_eq!(tell(&known, &[1, 2, 4], 6), "==????");
        // One that could not be read tells nothing.
        assert_eq!(tell(&known, &[1, UNKNOWN, 3, 4, 5, FINISH], 6), "======");
    }

    #[test]
    fn each_time_finds_its_checkpoint() {
        // The usual way, then after a restart 3 before 2: back and forth.
        let (mut points, first) = drive(1_000, &[0.0, 280.0]);
        let (more, second) = drive(20_000, &[0.0, 120.0]);
        points.extend(more);
        let (more, third) = drive(40_000, &[0.0, 120.0]);
        points.extend(more);
        // Put back beside the last arch: nobody drove there.
        let (more, fourth) = drive(44_000, &[220.0, 180.0, 130.0]);
        points.extend(more);
        assert_eq!((first.len(), second.len(), third.len(), fourth.len()), (4, 1, 1, 2));
        let other: Vec<u32> = third.iter().copied().chain(fourth.iter().map(|t| t + 4_000)).collect();
        let ways = [Way { login: "ann".into(), points }, Way { login: "bob".into(), points: vec![] }];
        // News of the runs came 90 ms late, and once 140.
        let began = 5_000_000;
        let paths = [
            path("ann", began + 1_090, &first, true),
            path("ann", began + 20_140, &second, false),
            path("ann", began + 40_090, &other, false),
            path("bob", began, &[1_000, 2_000], true),
            path("eve", began, &[1_000], false),
        ];
        // How long ago the last point was does not matter.
        for end in [began + 50_000, began + 900_000] {
            let found = place(&track(), &ways, &[], end, &paths);
            assert_eq!(found[0], [1, 2, 3, FINISH]);
            assert_eq!(found[1], [1]);
            assert_eq!(found[2], [1, 3, 2]);
            assert_eq!(found[3], [UNKNOWN, FINISH]);
            assert_eq!(found[4], [UNKNOWN]);
        }
        assert_eq!(place(&track(), &[], &[], began, &paths[..1]), [[UNKNOWN, UNKNOWN, UNKNOWN, FINISH]]);
    }

    /// The checkpoints 1 to 6 in every second block, then the finish.
    fn longer_track() -> Vec<Gate> {
        let ids = (1..=6).chain([FINISH]);
        ids.zip(1..).map(|(id, n)| gate(id, n * 2, 0)).collect()
    }

    #[test]
    fn a_run_is_not_taken_for_an_older_one() {
        // A whole run, then one that turns back after the third checkpoint.
        let (mut points, whole) = drive(1_000, &[0.0, 470.0]);
        assert_eq!(whole.len(), 7);
        let (more, times) = drive(60_000, &[0.0, 230.0]);
        points.extend(more);
        let (more, _) = drive(70_000, &[230.0, 140.0]);
        points.extend(more);
        assert_eq!(times.len(), 3);
        let began = 5_000_000;
        // The game counted other moments than those of the last arches.
        let run = [times[0], times[1], times[2], times[2] + 1_600, times[2] + 3_200, times[2] + 4_800];
        let ways = [Way { login: "ann".into(), points }];
        let place =
            |end, run: &[u32]| place(&longer_track(), &ways, &[], end, &[path("ann", began + 60_000, run, false)]);
        // The older run fits all of them, but it was a minute earlier.
        assert_eq!(place(began + 72_300, &run), [[UNKNOWN; 6]]);
        // What fits is kept, without the finish line in the middle of the track.
        assert_eq!(place(began + 72_300, &run[..3]), [[1, 2, 3]]);
        assert_eq!(place(began + 72_300, &[run[0], run[1], run[2], run[3]]), [[1, 2, 3, UNKNOWN]]);
    }

    #[test]
    fn a_way_that_ended_tells_nothing_of_later_runs() {
        // Ann drove here so long that the game server stopped in the middle of the track.
        let (mut points, whole) = drive(0, &[0.0, 470.0]);
        let last = *points.last().unwrap();
        points.splice(0..0, vec![(0, [0.0, 10.0, 16.0]); FULL]);
        let (others, bob) = drive(100_000, &[0.0, 470.0]);
        let mut ways = vec![Way { login: "ann".into(), points }];
        assert_eq!(full(&ways), ["ann"]);
        let began = 5_000_000;
        let later = path("ann", began + 90_000, &whole, false);
        let place = |ways: &[Way], paths: &[Path]| place(&longer_track(), ways, &full(ways), began + 112_000, paths);
        assert!(last.0 < 90_000);
        assert_eq!(place(&ways, std::slice::from_ref(&later)), [[UNKNOWN; 7]]);
        // The way of another player still tells the clock, and what ann drove before.
        ways.push(Way { login: "bob".into(), points: others });
        let route = [1, 2, 3, 4, 5, 6, FINISH];
        let paths = [later, path("ann", began, &whole, true), path("bob", began + 100_000, &bob, true)];
        assert_eq!(place(&ways, &paths), [[UNKNOWN; 7], route, route]);
    }

    #[test]
    fn a_saved_run_is_found_by_its_checkpoints() {
        let (mut points, whole) = drive(1_000, &[0.0, 470.0]);
        // The way ends in the middle of another one.
        points.extend(drive(60_000, &[0.0, 230.0]).0);
        let ways = [Way { login: "ann".into(), points }, Way { login: "bob".into(), points: vec![] }];
        let began = 5_000_000;
        let place = |paths: &[Path]| place_saved(&longer_track(), &ways, paths);
        let route = Some(vec![1, 2, 3, 4, 5, 6, FINISH]);
        // Up to a second too early.
        for early in [0, 400, 999] {
            let paths = [
                path("ann", began + 1_000 - early, &whole, true),
                path("ann", began + 60_000 - early, &whole, true),
                path("bob", began + 1_000 - early, &whole, true),
            ];
            assert_eq!(place(&paths), [route.clone(), None, None]);
        }
        assert!(place(&[]).is_empty());
        // Other times: nobody drove that.
        let other: Vec<u32> = whole.iter().enumerate().map(|(i, t)| t + 900 * i as u32).collect();
        assert_eq!(place(&[path("ann", began + 1_000, &other, true)]), [None]);
    }

    #[test]
    fn nobody_finishes_in_the_middle_of_a_track() {
        // As it was read once: the finish line behind the fourth checkpoint of a long track.
        let (points, passed) = drive(0, &[0.0, 470.0]);
        let ways = [Way { login: "ann".into(), points }];
        let last = &passed[3..];
        let run: Vec<u32> = last.iter().map(|t| t - last[0] + 1_000).collect();
        let start = i64::from(last[0]) - 1_000;
        assert_eq!(
            place(&longer_track(), &ways, &[], 11_800, &[path("ann", start, &run, false)]),
            [[4, 5, 6, UNKNOWN]]
        );
        assert_eq!(place(&longer_track(), &ways, &[], 11_800, &[path("ann", start, &run, true)]), [[4, 5, 6, FINISH]]);
    }

    #[test]
    fn the_checkpoint_below_the_car_is_the_right_one() {
        let mut tower = track();
        // The same block one level lower and one higher.
        tower.insert(0, Gate { id: 8, place: [2, 0, 0], ..tower[0] });
        tower.push(Gate { id: 9, place: [2, 2, 0], ..tower[1] });
        let (points, passed) = drive(0, &[0.0, 100.0]);
        let ways = [Way { login: "ann".into(), points }];
        assert_eq!(place(&tower, &ways, &[], 3_000, &[path("ann", 0, &passed, false)]), [[1]]);
    }

    #[test]
    fn two_checkpoints_in_a_row_tell_another_route() {
        let record = [1, 2, 3, 4, 5, 6, FINISH];
        for (run, left) in [
            (&[1, 2, 3, 4][..], Leaves::No),
            (&[], Leaves::No),
            // The other way round, for two that stand together.
            (&[1, 3, 2, 4, 5], Leaves::No),
            (&[1, 2, 5], Leaves::Perhaps),
            (&[1, 2, 5, 6], Leaves::Yes),
            (&[1, 3, 4, 2], Leaves::Yes),
            (&[1, UNKNOWN, 3, 4], Leaves::No),
            (&[1, UNKNOWN, 2, 4], Leaves::No),
            (&[1, UNKNOWN, 5, 6], Leaves::Perhaps),
        ] {
            assert_eq!(leaves(&record, run), left, "{run:?}");
        }
    }

    #[test]
    fn a_checkpoint_counts_again_in_the_next_lap() {
        let (points, passed) = drive(0, &[0.0, 280.0]);
        let mut all = points.clone();
        all.extend(points.iter().map(|(t, p)| (t + 8_000, *p)));
        let times: Vec<u32> = passed.iter().copied().chain(passed.iter().map(|t| t + 8_000)).collect();
        let ways = [Way { login: "ann".into(), points: all }];
        let found = place(&track(), &ways, &[], 16_000, &[path("ann", 0, &times, true)]);
        assert_eq!(found, [[1, 2, 3, FINISH, 1, 2, 3, FINISH]]);
    }
}
