//! The routes of the records, that of the best run of all, and who leaves it.
//!
//! Its replay tells it, or the game server when it was driven here. Where a
//! player is costs a pause of the game: it is only asked when their times look
//! like those of other sections, or when they discover the track.

use super::{
    checkpoints::ALL_SOURCES,
    compare::Source,
    paths::{OLD, REST},
    player::Player,
    records::Record,
    replays::TmxReplay,
    route::{Leaves, Path, UNKNOWN, begins_with, leaves},
    sections::{Place, is_below},
    session::Session,
};
use crate::store::Write;
use std::collections::{BTreeSet, HashMap};

/// A crash makes a section slow too, so slow ones are asked about less often, in seconds.
const SLOW_REST: i64 = 4 * REST;

/// How a time compares with what the pace of the run lets expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pace {
    Same,
    Faster,
    Slower,
}

fn section(run: &[u32], i: usize) -> f64 {
    f64::from(run[i].saturating_sub(i.checked_sub(1).map_or(0, |i| run[i])).max(1))
}

/// How much longer than the record this run usually needs for a section.
fn usual(run: &[u32], record: &[u32]) -> f64 {
    let mut ratios: Vec<f64> = (0..run.len().min(record.len())).map(|i| section(run, i) / section(record, i)).collect();
    ratios.sort_by(f64::total_cmp);
    ratios.get(ratios.len() / 2).copied().unwrap_or(1.0)
}

/// About the last section of this run, against the same one of the record.
fn pace(run: &[u32], record: &[u32]) -> Pace {
    // Over the finish line, everybody is at the same place.
    if run.is_empty() || run.len() >= record.len() {
        return Pace::Same;
    }
    let last = run.len() - 1;
    let expected = section(record, last) * usual(&run[..last], record);
    match section(run, last) {
        t if t < expected * 0.7 && t + 1_000.0 < expected => Pace::Faster,
        t if t > expected * 1.5 && t > expected + 2_000.0 => Pace::Slower,
        _ => Pace::Same,
    }
}

fn is_whole(gates: &[u16]) -> bool {
    !gates.contains(&UNKNOWN)
}

/// The routes behind some records, on a track that has several.
pub(super) struct Routes {
    /// For each record the number of its route, from 0. None when nothing tells it.
    numbers: Vec<Option<usize>>,
    /// How many are known on this track.
    pub count: usize,
}

impl Routes {
    pub fn of(&self, record: usize) -> Option<usize> {
        self.numbers.get(record).copied().flatten()
    }

    /// Those that some of the records took, in their order.
    pub fn used(&self) -> BTreeSet<usize> {
        self.numbers.iter().copied().flatten().collect()
    }
}

impl Session {
    /// None when all known runs of this track took the same route: there is nothing to tell apart.
    /// The way of a run was read here, or its replay told it. The same times are the same run,
    /// wherever they are published.
    pub(super) fn routes_of(&mut self, source: Source) -> Option<Routes> {
        // Reads them again when they are old.
        self.drives();
        let (drives, replays) = (&self.drives.as_ref()?.2, &self.replays.routes);
        let records = self.source(source)?.all();
        let known = self.known_routes();
        if known.len() < 2 {
            return None;
        }
        let people: HashMap<&str, usize> = drives.people.iter().zip(0..).map(|((login, _), i)| (&**login, i)).collect();
        let number = |r: &Record| {
            let read = || drives.way(*people.get(&*r.login)?, &r.checkpoints);
            let way = replays.get(&r.checkpoints).filter(|gates| is_whole(gates)).cloned().or_else(read)?;
            known.iter().position(|gates| *gates == way)
        };
        Some(Routes { numbers: records.iter().map(number).collect(), count: known.len() })
    }

    /// The routes of this track, with the numbers of `/secrecs`, then those it does not have, the
    /// fastest first.
    pub(super) fn known_routes(&self) -> Vec<&[u16]> {
        let drives = self.drives.iter().filter(|(uid, ..)| *uid == self.map.uid);
        let mut known: Vec<&[u16]> = drives.flat_map(|(_, _, d)| &d.routes).map(|r| &r.gates[..]).collect();
        let published = self.replays.routes.iter().map(|(times, gates)| (times.last().copied(), &gates[..]));
        let mut others: Vec<_> = published.filter(|(_, gates)| is_whole(gates)).collect();
        others.sort_unstable();
        for (_, gates) in others {
            if !known.contains(&gates) {
                known.push(gates);
            }
        }
        known
    }

    /// The checkpoints behind a finished run, from its replay or from the game server.
    pub(super) fn way_of_run(&self, login: &str, checkpoints: &[u32]) -> Option<Vec<u16>> {
        let read = || {
            let (_, _, drives) = self.drives.as_ref().filter(|(uid, ..)| *uid == self.map.uid)?;
            drives.way(drives.people.iter().position(|(l, _)| l == login)?, checkpoints)
        };
        let replay = self.replays.routes.get(checkpoints).filter(|gates| gates.iter().any(|g| *g != UNKNOWN));
        replay.cloned().or_else(read)
    }

    /// Those of the run a player is in, or just ended. Its way is read now and then: beyond that,
    /// it goes on like the only known route that begins so.
    pub(super) fn way_of(&self, login: &str, run: &[u32]) -> Option<Vec<u16>> {
        if let Some(way) = self.way_of_run(login, run) {
            return Some(way);
        }
        let player = self.players.get(login)?;
        let last = player.before.as_ref().map(|(_, run)| &run[..]);
        if player.progress() != run && last != Some(run) {
            return None;
        }
        let mut way = self.paths.last_course(login)?.way.clone();
        let (_, _, drives) = self.drives.as_ref().filter(|(uid, ..)| *uid == self.map.uid)?;
        let mut routes = drives.routes.iter().filter(|r| begins_with(&r.gates, &way));
        if let (Some(route), None) = (routes.next(), routes.next()) {
            way.extend(route.gates.iter().skip(way.len()));
        }
        Some(way)
    }

    /// None when no time is known elsewhere: the best one here is no world record.
    pub(super) fn record_time(&self) -> Option<u32> {
        let best = |s| Some(self.source(s)?.best()?.time);
        let elsewhere = ALL_SOURCES.into_iter().filter(|s| *s != Source::Local).filter_map(best).min()?;
        Some(best(Source::Local).map_or(elsewhere, |here| here.min(elsewhere)))
    }

    /// The checkpoints of the best run in their order, when they are known.
    fn record_route(&mut self) -> Option<Vec<u16>> {
        self.drives().record().map(<[u16]>::to_vec)
    }

    /// The times of the best run, when they are known.
    fn record_run(&self) -> Option<&[u32]> {
        let time = self.record_time()?;
        let boards = ALL_SOURCES.into_iter().filter_map(|s| self.source(s));
        let mut records = boards.flat_map(|b| b.all()).filter(|r| r.time == time && self.has_times(r));
        records.next().map(|r| &r.checkpoints[..])
    }

    /// What the best run needed for this section, when it is on its route.
    fn record_section(&mut self, place: Place) -> Option<u32> {
        let of_record = self.drives().begins_with_record() && place.route == 0;
        let times = self.record_run().filter(|_| of_record)?;
        Some(times.get(place.section)? - place.section.checked_sub(1).map_or(0, |before| times[before]))
    }

    /// Whether the player may just as well be on a route nobody knows, when the next section of
    /// their run beats the best time of these places. It is much faster than the best one or than
    /// the record, or slower than the record for the pace of the run, or another one since the way
    /// was last read was not like the record. The last two only matter when their way can be read.
    pub(super) fn is_doubtful(
        &mut self,
        login: &str,
        (number, time): (usize, u32),
        (places, best): (&[Place], u32),
        readable: bool,
    ) -> bool {
        let of_record = if let [place] = places { self.record_section(*place) } else { None };
        // The first runs after a reset are slow: a time like the one of the record is no surprise.
        let expected = of_record.map_or(best, |record| record.min(best));
        let hide = self.settings.section_limits.hide;
        if is_below(time, expected, hide) {
            return true;
        }
        let Some(of_record) = of_record.filter(|_| readable) else { return false };
        let way = self.paths.last_course(login).map_or_else(Vec::new, |c| c.way.clone());
        let mut same = Vec::new();
        for i in way.len()..number {
            if let [place] = self.drives().places_left(&way, i)[..]
                && self.record_section(place).is_some()
            {
                same.push(i);
            }
        }
        let (Some(player), Some(record)) = (self.players.get(login), self.record_run()) else { return false };
        let run = player.run.checkpoints();
        let run = &run[..number.min(run.len())];
        if same.into_iter().any(|i| i < run.len() && pace(&run[..=i], record) != Pace::Same) {
            return true;
        }
        let expected = f64::from(of_record) * usual(run, record).max(1.0);
        is_below(expected as u32, time, hide)
    }

    /// The replay of TMX that tells this route, when nothing else does.
    pub(super) fn replay_of_record(&mut self) -> Option<TmxReplay> {
        let time = self.record_time().filter(|_| self.gates().is_some())?;
        // Asked for on this track, even if TMX did not answer, or read already, even if it did not tell.
        if self.replays.route_asked == Some(time)
            || self.replays.route.as_ref().is_some_and(|(of, _)| *of == time)
            || self.drives().route_in(time).is_some()
        {
            return None;
        }
        self.replays.list()?.iter().find(|r| r.time == time).cloned()
    }

    /// From a replay in this time. Without checkpoints, it is not read again soon.
    pub(super) fn keep_record_route(&mut self, uid: &str, time: u32, gates: &[u16]) {
        let better = self.replays.route.as_ref().is_none_or(|(of, known)| *of != time || known.is_empty());
        if uid != self.map.uid || self.record_time() != Some(time) || !better {
            return;
        }
        tracing::info!("the route of the record on {uid}, in {time}: {gates:?}");
        self.replays.route = Some((time, gates.to_vec()));
        self.save(Write::RecordRoute { uid: uid.into(), time, gates: gates.to_vec(), at: self.now });
    }

    /// Whether it helps to read the way of the run this player is in.
    fn driver_to_read(&self, login: &str) -> Option<&Player> {
        let asks = self.may_ask_now() && self.paths.may_tell(login);
        self.players.get(login).filter(|p| asks && p.run.is_trusted())
    }

    /// After a checkpoint: whether this one seems to be elsewhere than on the route of the record.
    /// The times of those who discover the track tell nothing, so their way is always read, once two
    /// checkpoints may differ.
    pub(super) fn seems_off_record(&mut self, login: &str) -> bool {
        let left = self.paths.last_course(login).map_or(Leaves::Yes, |c| c.left);
        if self.settings.section_limits.warn == 0 || left == Leaves::Yes || self.record_route().is_none() {
            return false;
        }
        let Some((player, record)) = self.driver_to_read(login).zip(self.record_run()) else { return false };
        let discovers = self.discovers(login) && player.run.checkpoints().len() > 1;
        left == Leaves::Perhaps || discovers || self.is_odd(player, record)
    }

    /// Whether this player never finished here, nor anywhere known.
    fn discovers(&self, login: &str) -> bool {
        self.personal_best(login).is_none()
    }

    /// The same for the record they compare with. Without several routes, there is none to tell apart.
    pub(super) fn seems_off_reference(&mut self, login: &str) -> bool {
        if self.now < self.paths.asked_at + REST || self.drives().routes.len() < 2 {
            return false;
        }
        let Some(player) = self.driver_to_read(login) else { return false };
        let Some(reference) = player.reference.as_ref().filter(|r| !r.checkpoints.is_empty()) else { return false };
        self.way_of_run(&reference.login, &reference.checkpoints).is_some()
            && self.is_odd(player, &reference.checkpoints)
            && self.gaps(reference, login, player.run.checkpoints()).iter().all(|gap| gap.total.is_some())
    }

    /// Whether the last section of this run looks like another one than in these times.
    fn is_odd(&self, player: &Player, times: &[u32]) -> bool {
        match pace(player.run.checkpoints(), times) {
            Pace::Same => false,
            Pace::Faster => true,
            Pace::Slower => self.now >= self.paths.asked_at + SLOW_REST,
        }
    }

    /// The way of this run was read. Once for each, to the player alone. Who discovers the track may
    /// be lost, but not on a route that led somebody to the finish, here or in a replay. They are told once for each place.
    pub(super) fn tell_if_left(&mut self, path: &Path) {
        if self.settings.section_limits.warn == 0 {
            return;
        }
        let Some(record) = self.record_route() else { return };
        let discovers = self.discovers(&path.login);
        let known = if discovers { self.known_routes() } else { vec![] };
        let routes: Vec<Vec<u16>> = known.into_iter().map(<[u16]>::to_vec).collect();
        // Not about a run that ended long ago, or when another one began meanwhile.
        let last = path.start + i64::from(path.checkpoints.last().copied().unwrap_or(0));
        let news = path.finished && self.clock() - last < OLD && self.players.contains_key(&path.login);
        let current = self.paths.last_course(&path.login).map(|c| (c.start, c.over));
        let Some(course) = self.paths.course_of(path) else { return };
        if current != Some((course.start, course.over)) || course.over != path.finished || course.over && !news {
            return;
        }
        if course.left != Leaves::Yes {
            let way = course.way.clone();
            let of_all = routes.iter().chain([&record]).map(|route| leaves(route, &way));
            course.left = of_all.min().unwrap_or(Leaves::No);
            if course.left != Leaves::Yes {
                return;
            }
            let parted = way.iter().zip(&record).position(|(a, b)| a != b && ![*a, *b].contains(&UNKNOWN));
            if discovers && !self.paths.warned.insert((path.login.clone(), parted.unwrap_or_default())) {
                return;
            }
            tracing::info!("{} is told that they left the route of the record: {way:?}", path.login);
            let words = if discovers {
                "You may have missed a checkpoint: you left the route of the world record."
            } else {
                "You left the route of the world record."
            };
            self.tell(&path.login, words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_other_sections_do_not_fit() {
        let record = [9_000, 16_000, 21_000, 31_000, 35_000, 60_000];
        assert_eq!(pace(&[10_000], &record), Pace::Same);
        assert_eq!(pace(&[4_000], &record), Pace::Faster);
        // Slow everywhere is only slow.
        assert_eq!(pace(&[18_000, 32_000, 42_000, 62_000], &record), Pace::Same);
        assert_eq!(pace(&[18_000, 32_000, 42_000, 50_000], &record), Pace::Faster);
        assert_eq!(pace(&[9_100, 16_200, 28_000], &record), Pace::Slower);
        // A small mistake, the finish line, or nothing at all.
        assert_eq!(pace(&[9_100, 16_200, 23_000], &record), Pace::Same);
        assert_eq!(pace(&[9_100, 16_200, 21_000, 31_000, 35_000, 36_000], &record), Pace::Same);
        assert_eq!(pace(&[], &record), Pace::Same);
    }
}
