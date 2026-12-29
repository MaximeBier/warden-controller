//! Replay files: who drove, and when each checkpoint was passed.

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

    #[test]
    fn a_damaged_file_is_only_an_error() {
        for packed in [false, true] {
            let whole = replay_file("Uid_1", "ann", &[1000, 2500, 4000], packed);
            for length in 0..whole.len() {
                let _ = read(&whole[..length]);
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
