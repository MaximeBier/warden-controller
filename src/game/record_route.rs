//! The routes of the records, that of the best run of all, and who leaves it.
//!
//! Its replay tells it, or the game server when it was driven here. Where a
//! player is costs a pause of the game: it is only asked when their times look
//! like those of other sections.

use super::{
    checkpoints::ALL_SOURCES,
    compare::Source,
    paths::{OLD, REST},
    records::Record,
    replays::TmxReplay,
    route::{Leaves, Path, UNKNOWN, begins_with, leaves, place_at},
    sections::is_below,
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
        let whole = |gates: &[u16]| !gates.contains(&UNKNOWN);
        // The numbers of `/secrecs`, where the one of the record is the first as soon as somebody
        // finishes here. Then those it does not have, the fastest first.
        let mut known: Vec<&[u16]> = drives.routes.iter().map(|r| &r.gates[..]).collect();
        if known.is_empty() {
            known.extend(drives.record().filter(|gates| whole(gates)));
        }
        let before = drives.all_routes().iter().map(|r| (r.time, &r.gates[..]));
        let published = replays.iter().map(|(times, gates)| (times.last().copied(), &gates[..]));
        let mut others: Vec<_> = before.chain(published).filter(|(_, gates)| whole(gates)).collect();
        others.sort_unstable();
        for (_, gates) in others {
            if !known.contains(&gates) {
                known.push(gates);
            }
        }
        if known.len() < 2 {
            return None;
        }
        let people: HashMap<&str, usize> = drives.people.iter().zip(0..).map(|((login, _), i)| (&**login, i)).collect();
        let number = |r: &Record| {
            let read = || drives.way(*people.get(&*r.login)?, &r.checkpoints);
            let way = replays.get(&r.checkpoints).filter(|gates| whole(gates)).cloned().or_else(read)?;
            known.iter().position(|gates| *gates == way)
        };
        Some(Routes { numbers: records.iter().map(number).collect(), count: known.len() })
    }

    /// The checkpoints behind a finished run, from its replay or from the game server.
    pub(super) fn way_of_run(&self, login: &str, checkpoints: &[u32]) -> Option<Vec<u16>> {
        let read = || {
            let (_, _, drives) = self.drives.as_ref().filter(|(uid, ..)| *uid == self.map.uid)?;
            drives.way(drives.people.iter().position(|(l, _)| l == login)?, checkpoints)
        };
        let replay = self.replays.routes.get(checkpoints).filter(|gates| !gates.is_empty());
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
        let mut way = self.paths.way(login)?.to_vec();
        let drives = self.drives.as_ref().filter(|(uid, ..)| *uid == self.map.uid).map(|(_, _, drives)| drives)?;
        let known = drives.all_routes().iter().map(|r| &r.gates[..]).chain(drives.record());
        let mut routes: Vec<&[u16]> = known.filter(|r| begins_with(r, &way)).collect();
        routes.sort_unstable();
        routes.dedup();
        if let [route] = routes[..] {
            way.extend(route.iter().skip(way.len()));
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

    /// What the best run needed between these two checkpoints, when this is its section too.
    pub(super) fn record_section(&mut self, section: usize, place: (u16, u16)) -> Option<u32> {
        let same = place_at(self.drives().record()?, section) == Some(place);
        let times = self.record_run().filter(|_| same)?;
        Some(times.get(section)? - section.checked_sub(1).map_or(0, |before| times[before]))
    }

    /// Whether a section, the next one of this run, may be told as it is: the player may just as well
    /// be on a route nobody knows. Then it is slower than the one of the record, for the pace of
    /// the run, or another one since the way was last read was not like the record.
    pub(super) fn is_like_record(&mut self, login: &str, number: usize, time: u32, place: (u16, u16)) -> bool {
        let Some(of_record) = self.record_section(number, place) else { return true };
        let read = self.paths.way(login).map_or(0, <[u16]>::len);
        let mut same = Vec::new();
        for i in read..number {
            if let [place] = self.places_left(login, i)[..]
                && self.record_section(i, place).is_some()
            {
                same.push(i);
            }
        }
        let (Some(player), Some(record)) = (self.players.get(login), self.record_run()) else { return true };
        let run = player.run.checkpoints();
        let run = &run[..number.min(run.len())];
        if same.into_iter().any(|i| i < run.len() && pace(&run[..=i], record) != Pace::Same) {
            return false;
        }
        let expected = f64::from(of_record) * usual(run, record).max(1.0);
        !is_below(expected as u32, time, self.settings.section_limits.hide)
    }

    /// The replay of TMX that tells this route, when nothing else does.
    pub(super) fn replay_of_record(&mut self) -> Option<TmxReplay> {
        let time = self.record_time().filter(|_| self.settings.section_limits.warn > 0 && self.gates().is_some())?;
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

    /// After a checkpoint: asks where the cars are when this one seems to be elsewhere.
    pub(super) fn look_for_other_route(&mut self, login: &str) {
        if self.settings.section_limits.warn == 0 || self.paths.off_record.contains(login) || !self.may_ask_now() {
            return;
        }
        if !self.paths.may_tell(login) {
            return;
        }
        let Some(run) = self.players.get(login).map(|p| &p.run).filter(|r| r.is_trusted()) else { return };
        let Some(pace) = self.record_run().map(|record| pace(run.checkpoints(), record)) else { return };
        let perhaps = self.paths.perhaps_off.contains(login);
        let rested = self.now >= self.paths.asked_at + SLOW_REST;
        if (perhaps || pace == Pace::Faster || pace == Pace::Slower && rested) && self.record_route().is_some() {
            tracing::debug!("{login} may not be on the route of the record");
            self.look_at_paths();
        }
    }

    /// The same when it does not look like the record they compare with. Without several routes,
    /// there is none to tell apart.
    pub(super) fn look_for_route_of_reference(&mut self, login: &str) {
        if self.now < self.paths.asked_at + REST || !self.may_ask_now() || !self.paths.may_tell(login) {
            return;
        }
        let drives = self.drives();
        let known = drives.all_routes().iter().map(|r| &r.gates[..]).chain(drives.record());
        if known.collect::<BTreeSet<_>>().len() < 2 {
            return;
        }
        let Some(player) = self.players.get(login).filter(|p| p.run.is_trusted()) else { return };
        let run = player.run.checkpoints();
        let Some(reference) = player.reference.as_ref().filter(|r| !r.checkpoints.is_empty()) else { return };
        if self.way_of_run(&reference.login, &reference.checkpoints).is_none() {
            return;
        }
        let parted = self.gaps(reference, login, run).iter().any(|gap| gap.total.is_none());
        let odd = match pace(run, &reference.checkpoints) {
            Pace::Same => false,
            Pace::Faster => true,
            Pace::Slower => self.now >= self.paths.asked_at + SLOW_REST,
        };
        if odd && !parted {
            tracing::debug!("{login} may not be on the route of {}", reference.label);
            self.look_at_paths();
        }
    }

    /// Once for each run, to the player alone.
    pub(super) fn tell_who_left(&mut self, runs: Vec<(&Path, &Vec<u16>)>) {
        if self.settings.section_limits.warn == 0 || runs.is_empty() {
            return;
        }
        let Some(record) = self.record_route() else { return };
        for (path, gates) in runs {
            let login = &path.login;
            // Not about a run that ended long ago, or when another one began meanwhile.
            let last = path.start + i64::from(path.checkpoints.last().copied().unwrap_or(0));
            let same_run = match self.paths.start_of(login) {
                Some(start) => !path.finished && (start - path.start).abs() < 1_000,
                None => path.finished && self.clock() - last < OLD && self.players.contains_key(login),
            };
            if !same_run {
                continue;
            }
            self.paths.perhaps_off.remove(login);
            match leaves(&record, gates) {
                Leaves::No => continue,
                Leaves::Perhaps => {
                    self.paths.perhaps_off.insert(login.clone());
                    continue;
                }
                Leaves::Yes => {}
            }
            if self.paths.off_record.insert(login.clone()) {
                tracing::info!("{login} is told that they left the route of the record: {gates:?}");
                self.tell(login, "You left the route of the world record.");
            }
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
