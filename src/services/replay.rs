//! Replay files: who drove, and when each checkpoint was passed.

use super::gbx;
use crate::game::route::{self, Gate, Path, UNKNOWN};
use anyhow::{Context, Result, bail, ensure};

/// Forever writes the older of the two numbers.
const FILE_KINDS: [u32; 2] = [0x2407_e000, REPLAY];
const REPLAY: u32 = 0x0309_3000;
const GHOST_CHECKPOINTS: u32 = 0x0309_200b;
/// Marks a part of the file that readers may skip.
const SKIP: u32 = 0x534b_4950;
/// Far above any real replay, so a broken file cannot fill the memory.
const MAX_BODY: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    pub uid: String,
    pub login: String,
    pub time: u32,
    /// Cumulative times, finish included. Empty when the file does not hold them.
    pub checkpoints: Vec<u32>,
}

/// Reads the little-endian values of a file, one after the other.
pub(super) struct Bytes<'a>(pub(super) &'a [u8]);

impl<'a> Bytes<'a> {
    pub(super) fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n).context("the file is cut")?;
        self.0 = rest;
        Ok(part)
    }

    pub(super) fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
    }

    pub(super) fn string_bytes(&mut self) -> Result<&'a [u8]> {
        let length = self.u32()? as usize;
        self.take(length)
    }

    pub(super) fn string(&mut self) -> Result<String> {
        Ok(String::from_utf8_lossy(self.string_bytes()?).into_owned())
    }

    /// An identifier: a new text, one seen before, or a number.
    fn id(&mut self, seen: &mut Vec<String>) -> Result<String> {
        let id = self.u32()?;
        let known = (id & 0x3fff_ffff) as usize;
        match (id >> 30, known) {
            (0 | 3, _) => Ok(String::new()),
            (_, 0) => {
                seen.push(self.string()?);
                Ok(seen[seen.len() - 1].clone())
            }
            _ => seen.get(known - 1).cloned().context("unknown identifier"),
        }
    }
}

/// Reads a TrackMania Forever replay.
pub fn read(file: &[u8]) -> Result<Replay> {
    let mut file = Bytes(file);
    ensure!(file.take(3)? == b"GBX", "this is not a replay");
    file.take(2)?;
    let format = file.take(4)?;
    ensure!(format[0] == b'B', "this replay is not a binary file");
    ensure!(FILE_KINDS.contains(&file.u32()?), "this is not a replay");

    let mut header = Bytes(file.u32().and_then(|n| file.take(n as usize))?);
    let parts = (0..header.u32()?.min(16)).map(|_| Ok((header.u32()?, header.u32()?))).collect::<Result<Vec<_>>>()?;
    let mut summary = None;
    for (id, size) in parts {
        let part = header.take((size & 0x7fff_ffff) as usize)?;
        if id == REPLAY {
            summary = Some(part);
        }
    }
    let mut summary = Bytes(summary.context("the replay has no description")?);
    ensure!(summary.u32()? >= 6, "the replay does not name its driver");
    summary.u32()?;
    let mut seen = Vec::new();
    let uid = summary.id(&mut seen)?;
    summary.id(&mut seen)?;
    summary.id(&mut seen)?;
    let time = summary.u32()?;
    summary.string()?;
    let login = summary.string()?;

    file.u32()?;
    ensure!(file.u32()? == 0, "the replay needs other files");
    let unpacked;
    let body = match format[2] {
        b'U' => file.0,
        b'C' => {
            let size = file.u32()? as usize;
            ensure!(size <= MAX_BODY, "the replay is too large");
            let packed = file.u32().and_then(|n| file.take(n as usize))?;
            unpacked = lzokay_native::decompress_all_bounded(packed, size).context("the replay is damaged")?;
            &unpacked[..]
        }
        _ => bail!("unknown compression"),
    };
    Ok(Replay { checkpoints: checkpoints(body, time), uid, login, time })
}

/// The checkpoints of the track behind the times of this run. Empty when the
/// file does not tell where the car was.
pub fn order(file: &[u8], run: &Replay, gates: &[Gate]) -> Vec<u16> {
    let mut ways = match gbx::ways(file) {
        Ok(ways) => ways,
        Err(e) => {
            tracing::info!("the way of {} in {} on {} is not known: {e:#}", run.login, run.time, run.uid);
            return vec![];
        }
    };
    if ways.len() > 1 {
        ways.retain(|w| w.login.eq_ignore_ascii_case(&run.login));
    }
    let Some(way) = ways.first() else { return vec![] };
    let path = Path { login: way.login.clone(), start: 0, checkpoints: run.checkpoints.clone(), finished: true };
    // The clock of this way begins with the run.
    let end = way.points.last().map_or(0, |p| i64::from(p.0));
    let order = route::place(gates, &ways, &[], end, &[path]).pop().unwrap_or_default();
    // Most are not known: the car was not where the game says.
    if order.iter().filter(|g| **g == UNKNOWN).count() * 4 > order.len() { vec![] } else { order }
}

/// For the log, when a replay has no times of checkpoints: what stands where they are expected.
/// Nothing about the player.
pub fn describe_times(file: &[u8]) -> String {
    let body = match gbx::body(file) {
        Ok(body) => body,
        Err(e) => return format!("{e:#}"),
    };
    let mark = GHOST_CHECKPOINTS.to_le_bytes();
    let parts = (0..body.len().saturating_sub(mark.len())).filter(|&i| body[i..].starts_with(&mark)).take(5);
    let words: Vec<String> = parts
        .map(|i| {
            let mut rest = Bytes(&body[i + mark.len()..]);
            let mut next = || rest.u32().map_or_else(|_| "-".to_owned(), |n| n.to_string());
            // Skip mark, size, count, then a time and a score for each.
            let first: Vec<String> = (0..9).map(|_| next()).collect();
            format!("[{}]", first.join(" "))
        })
        .collect();
    if words.is_empty() { "no such part".into() } else { words.join(" ") }
}

/// The rest of the file is of no use here, so the part is looked for by its
/// mark. The time tells whether it is the right one.
fn checkpoints(body: &[u8], time: u32) -> Vec<u32> {
    let mark: Vec<u8> = [GHOST_CHECKPOINTS, SKIP].iter().flat_map(|v| v.to_le_bytes()).collect();
    let read = |start: usize| -> Result<Vec<u32>> {
        let mut rest = Bytes(&body[start + mark.len()..]);
        let mut part = Bytes(rest.u32().and_then(|n| rest.take(n as usize))?);
        // Each time comes with a stunt score.
        let count = part.u32()? as usize;
        ensure!(part.0.len() == count * 8, "unexpected size");
        (0..count).map(|_| part.u32().and_then(|time| part.u32().map(|_| time))).collect()
    };
    (0..body.len().saturating_sub(mark.len()))
        .filter(|&i| body[i..].starts_with(&mark))
        .filter_map(|i| read(i).ok())
        .find(|times| times.last() == Some(&time) && times.is_sorted())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    include!("../../tests/support/replay.rs");

    #[test]
    fn driver_and_checkpoints_are_read() {
        for packed in [false, true] {
            let replay = read(&replay_file("Uid_1", "ann", &[1000, 2500, 4000], packed)).unwrap();
            assert_eq!((replay.uid.as_str(), replay.login.as_str(), replay.time), ("Uid_1", "ann", 4000));
            assert_eq!(replay.checkpoints, [1000, 2500, 4000]);
        }
    }

    #[allow(dead_code)]
    mod gbx_files {
        include!("../../tests/support/gbx.rs");
    }

    #[test]
    fn the_order_of_the_checkpoints_comes_from_the_way_of_the_car() {
        let gate = |id, x| Gate { id, place: [x, 1, 0], turned: true, heights: [-1.0, 10.0] };
        let gates = [gate(1, 4), gate(2, 2), gate(route::FINISH, 6)];
        // 40 m/s along the x axis, a point every 100 ms.
        let points: Vec<_> = (0..60).map(|i| (i * 100, [i as f32 * 4.0, 10.0, 16.0])).collect();
        let whole = |login: &str, checkpoints: &[u32], ways: &[&str]| {
            let mut file = replay_file("Uid_1", login, checkpoints, false);
            ways.iter().for_each(|w| file.extend(gbx_files::way_of(w, &points, 17)));
            let run = read(&file).unwrap();
            order(&file, &run, &gates)
        };
        let times = [1_930, 3_530, 5_130];
        assert_eq!(whole("ann", &times, &["ann"]), [2, 1, route::FINISH]);
        // The way may be under another account, unless there are several.
        assert_eq!(whole("ann", &times, &["bob"]), [2, 1, route::FINISH]);
        assert_eq!(whole("ann", &times, &["bob", "ann"]), [2, 1, route::FINISH]);
        assert_eq!(whole("ann", &times, &["bob", "cid"]), [0_u16; 0]);
        // No way, or one that does not fit.
        assert_eq!(whole("ann", &times, &[]), [0_u16; 0]);
        assert_eq!(whole("ann", &[2_600, 2_900, 4_300], &["ann"]), [0_u16; 0]);
    }

    #[test]
    fn what_stands_in_place_of_the_times_is_told() {
        let file = replay_file("Uid_1", "ann", &[1000, 4000], true);
        // The skip mark, the size, the count, then the times and their scores. What follows is another part.
        let told = describe_times(&file);
        assert!(told.starts_with("[1397442896 20 2 5 0 4010 0 ") && told.contains("] [1397442896 20 2 1000 0 4000 0 "));
        assert!(!told.contains("ann"));
        assert_eq!(describe_times(&gbx_files::ways_file(&[])), "no such part");
        assert!(!describe_times(b"no").is_empty());
    }

    #[test]
    fn a_damaged_file_is_only_an_error() {
        for packed in [false, true] {
            let whole = replay_file("Uid_1", "ann", &[1000, 2500, 4000], packed);
            for length in 0..whole.len() {
                let _ = (read(&whole[..length]), describe_times(&whole[..length]));
            }
            for i in 0..whole.len() {
                let mut wrong = whole.clone();
                wrong[i] ^= 0xff;
                let _ = read(&wrong);
            }
        }
        assert!(read(b"<html>").is_err());
    }
}
