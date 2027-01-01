//! What the files of the game tell of checkpoints: where they stand on a
//! track, and where the cars were in a replay.

use super::replay::Bytes;
use crate::game::route::{FINISH, Gate, Way};
use anyhow::{Context, Result, bail, ensure};
use std::io::Read;

/// The blocks of a track.
const BLOCKS: u32 = 0x0304_301f;
/// The ways of the cars, in two forms.
const WAY: u32 = 0x0303_f005;
const WAY_OF_GAME: u32 = 0x0303_f006;
const GHOST_LOGIN: u32 = 0x0309_200f;
const SKIN: u32 = 0x0305_9000;
const END: u32 = 0xfaca_de01;
const NONE: u32 = u32::MAX;
/// Hours of driving of many players, and still not all the memory.
const MAX_BODY: usize = 256 * 1024 * 1024;

/// The content of a file, unpacked.
pub(super) fn body(file: &[u8]) -> Result<Vec<u8>> {
    let mut file = Bytes(file);
    ensure!(file.take(3)? == b"GBX", "this is not a file of the game");
    file.take(2)?;
    let format = file.take(4)?;
    ensure!(format[0] == b'B', "this is not a binary file");
    file.u32()?;
    let header = file.u32()?;
    file.take(header as usize)?;
    file.u32()?;
    ensure!(file.u32()? == 0, "the file needs other files");
    match format[2] {
        b'U' => Ok(file.0.to_vec()),
        b'C' => {
            let size = file.u32()? as usize;
            ensure!(size <= MAX_BODY, "the file is too large");
            let packed = file.u32()?;
            lzokay_native::decompress_all_bounded(file.take(packed as usize)?, size).context("the file is damaged")
        }
        _ => bail!("unknown compression"),
    }
}

/// Where this number is, from there on.
fn find(body: &[u8], number: u32, from: usize) -> Option<usize> {
    let mark = number.to_le_bytes();
    let mut at = from;
    loop {
        at += body.get(at..)?.iter().position(|b| *b == mark[0])?;
        if body[at..].starts_with(&mark) {
            return Some(at);
        }
        at += 1;
    }
}

/// The checkpoints and the finish lines of a track.
pub fn gates(file: &[u8]) -> Result<Vec<Gate>> {
    let body = body(file)?;
    let mut at = 0;
    // The rest is of no use, so the part is looked for by its mark.
    while let Some(found) = find(&body, BLOCKS, at) {
        if let Ok(gates) = read_blocks(Bytes(&body[found + 4..])) {
            return Ok(gates);
        }
        at = found + 1;
    }
    bail!("the blocks cannot be read")
}

/// The uid of a track.
pub fn uid(track: &[u8]) -> Result<String> {
    let body = body(track)?;
    let mut at = 0;
    while let Some(found) = find(&body, BLOCKS, at) {
        if read_blocks(Bytes(&body[found + 4..])).is_ok()
            && let Name::New(uid) = read_name(&mut Bytes(&body[found + 4..]), &mut vec![])?
        {
            return Ok(uid);
        }
        at = found + 1;
    }
    bail!("the track has no uid")
}

/// Whether a replay was made on this track: the start of the file, which is not packed, names it.
pub fn is_on(replay: &[u8], uid: &str) -> bool {
    !uid.is_empty() && replay.windows(uid.len()).any(|w| w == uid.as_bytes())
}

/// A name of a block.
enum Name {
    Nothing,
    New(String),
    /// The place of one written before, and how many were read until then.
    Old(usize, usize),
}

fn read_name(from: &mut Bytes, seen: &mut Vec<String>) -> Result<Name> {
    let id = from.u32()?;
    Ok(match (id >> 30, (id & 0x3fff_ffff) as usize) {
        (0 | 3, _) => Name::Nothing,
        (_, 0) => {
            seen.push(from.string()?);
            Name::New(seen[seen.len() - 1].clone())
        }
        (_, place) => Name::Old(place, seen.len()),
    })
}

fn read_blocks(mut from: Bytes) -> Result<Vec<Gate>> {
    let mut seen = Vec::new();
    for _ in 0..3 {
        read_name(&mut from, &mut seen)?;
    }
    from.string()?;
    for _ in 0..3 {
        read_name(&mut from, &mut seen)?;
    }
    for _ in 0..3 {
        ensure!((1..=4096).contains(&from.u32()?), "this is not a size");
    }
    from.u32()?;
    ensure!(from.u32()? < 10, "unknown version");
    let count = from.u32()?;
    ensure!(count < 1_000_000, "too many blocks");
    let mut blocks = Vec::new();
    let mut read = 0;
    while read < count {
        let name = read_name(&mut from, &mut seen)?;
        let place = from.take(4)?;
        let flags = from.u32()?;
        // Empty places are not counted.
        if flags == NONE {
            continue;
        }
        if flags & 0x8000 != 0 {
            read_name(&mut from, &mut seen)?;
            skip_skin(&mut from)?;
        }
        ensure!(flags & 0x10_0000 == 0, "a block of another game");
        blocks.push((name, place[0], [place[1], place[2], place[3]].map(u16::from)));
        read += 1;
    }
    // Names of the parts before are not read. How many there are shows by the
    // last places that are used.
    let missing = |name: &Name| if let Name::Old(place, count) = name { place.saturating_sub(*count) } else { 0 };
    let before = blocks.iter().map(|(name, ..)| missing(name)).max().unwrap_or_default();
    let mut gates = Vec::new();
    let mut next = 1;
    for (name, turn, place) in &blocks {
        let name = match name {
            Name::Nothing => continue,
            Name::New(name) => name,
            Name::Old(at, _) => match at.checked_sub(before + 1).and_then(|i| seen.get(i)) {
                Some(name) => name,
                None => continue,
            },
        };
        let id = if name.contains("Checkpoint") {
            next += 1;
            next - 1
        } else if name.contains("Finish") {
            FINISH
        } else {
            continue;
        };
        gates.push(Gate { id, place: *place, turned: turn % 2 == 1, heights: heights(name) });
    }
    Ok(gates)
}

/// Where cars go through, seen in replays: platforms are one level higher than
/// roads, slopes and rings leave more room.
fn heights(name: &str) -> [f32; 2] {
    let slope = ["Up", "Down", "Left", "Right"].iter().any(|s| name.ends_with(s));
    match (name.contains("Platform"), slope) {
        (true, false) => [7.0, 17.0],
        (true, true) => [7.0, 27.0],
        _ if name.contains("Ring") => [-1.0, 25.0],
        (false, true) => [-1.0, 18.0],
        // Some dirt roads stand on a bank.
        _ if name.contains("High") => [-1.0, 18.0],
        _ => [-1.0, 10.0],
    }
}

/// The picture on a block.
fn skip_skin(from: &mut Bytes) -> Result<()> {
    let index = from.u32()?;
    let mut next = Bytes(from.0);
    if index == NONE || next.u32()? != SKIN {
        return Ok(());
    }
    from.u32()?;
    loop {
        let part = from.u32()?;
        if part == END {
            return Ok(());
        }
        from.string()?;
        match part {
            SKIN => drop(from.string()?),
            _ if part & !3 == SKIN && part & 3 < 3 => {
                for _ in 0..part & 3 {
                    let version = from.take(1)?[0];
                    if version >= 3 {
                        from.take(32)?;
                    }
                    if !from.string()?.is_empty() && version >= 1 {
                        from.string()?;
                    }
                }
            }
            _ => bail!("unknown part of a block"),
        }
    }
}

/// The way of each player in a replay. The ghosts that a track brings may have no player: they
/// are left out.
pub fn ways(file: &[u8]) -> Result<Vec<Way>> {
    let body = body(file)?;
    // Each with where it begins and ends.
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = next_way(&body, at) {
        let mut from = Bytes(&body[start + 4..]);
        if body[start..].starts_with(&WAY_OF_GAME.to_le_bytes()) {
            from.u32()?;
        }
        let Ok(way) = read_way(&mut from) else {
            at = start + 1;
            continue;
        };
        at = body.len() - from.0.len();
        found.push((start, at, way));
    }
    let starts: Vec<usize> = found.iter().map(|(start, ..)| *start).chain([body.len()]).collect();
    let count = found.len();
    let mut ways = Vec::with_capacity(count);
    for ((_, end, way), until) in found.into_iter().zip(starts.into_iter().skip(1)) {
        // The login stands before the way of the next player: beyond, it is another one's.
        let login = find(&body[..until], GHOST_LOGIN, end).and_then(|i| Bytes(&body[i + 4..until]).string().ok());
        if let Some(login) = login {
            ways.push(Way { login, ..way });
        }
    }
    ensure!(count == 0 || !ways.is_empty(), "{count} ways without a player");
    if ways.len() < count {
        tracing::debug!("{} of {count} ways have no player", count - ways.len());
    }
    Ok(ways)
}

fn next_way(body: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    // Both marks begin alike but for the first byte.
    let end = &WAY.to_le_bytes()[1..];
    loop {
        at += body.get(at + 1..)?.windows(3).position(|w| w == end)?;
        if [WAY, WAY_OF_GAME].iter().any(|m| m.to_le_bytes()[0] == body[at]) {
            return Some(at);
        }
        at += 1;
    }
}

/// Without its login.
fn read_way(from: &mut Bytes) -> Result<Way> {
    let size = from.u32()? as usize;
    ensure!(size <= MAX_BODY, "too large");
    let packed = from.u32()? as usize;
    let mut whole = Vec::new();
    flate2::read::ZlibDecoder::new(from.take(packed)?).take(size as u64).read_to_end(&mut whole)?;
    ensure!(whole.len() == size, "the way is cut");
    let mut from = Bytes(&whole);
    from.u32()?;
    let (steady, _, period, _) = (from.u32()?, from.u32()?, from.u32()?, from.u32()?);
    let states = from.string_bytes()?;
    let count = from.u32()? as usize;
    ensure!(count <= size, "too many points");
    let mut places = Vec::with_capacity(count);
    if count > 0 {
        from.u32()?;
        places.push(0);
    }
    if count > 1 {
        let step = from.u32()?;
        let mut place = 0_usize;
        if step == NONE {
            ensure!(from.u32()? as usize == count - 1, "unexpected number of points");
        }
        for _ in 1..count {
            place += if step == NONE { from.u32()? } else { step } as usize;
            places.push(place);
        }
    }
    let times: Vec<u32> = if steady == 0 {
        ensure!(from.u32()? as usize == count, "unexpected number of times");
        (0..count).map(|_| from.u32()).collect::<Result<_>>()?
    } else {
        (0..count as u32).map(|i| i.saturating_mul(period)).collect()
    };
    let short = places.get(1).is_some_and(|p| *p == 17);
    let points = times
        .into_iter()
        .zip(places)
        .map(|(time, place)| {
            let mut state = Bytes(states.get(place..).context("the way is cut")?);
            Ok((time, if short { near(&mut state)? } else { far(&mut state)? }))
        })
        .collect::<Result<_>>()?;
    Ok(Way { login: String::new(), points, detailed: !short })
}

fn far(from: &mut Bytes) -> Result<[f32; 3]> {
    let mut one = || from.u32().map(f32::from_bits);
    Ok([one()?, one()?, one()?])
}

/// The short form: steps of 2 mm around the middle.
fn near(from: &mut Bytes) -> Result<[f32; 3]> {
    let mut one = || {
        let b = from.take(3)?;
        let steps = i32::from(b[0]) << 16 | i32::from(b[2]) << 8 | i32::from(b[1]);
        anyhow::Ok((steps - 0x80_0000) as f32 / 500.0)
    };
    Ok([one()?, one()?, one()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    include!("../../tests/support/gbx.rs");

    #[test]
    fn checkpoints_of_a_track() {
        let gate = |id, place, turned, heights| Gate { id, place, turned, heights };
        let expected = [
            gate(1, [10, 2, 20], true, [-1.0, 10.0]),
            gate(2, [11, 3, 21], false, [-1.0, 10.0]),
            gate(3, [12, 4, 22], false, [7.0, 27.0]),
            gate(FINISH, [13, 5, 23], true, [-1.0, 10.0]),
        ];
        assert_eq!(gates(&track_file()).unwrap(), expected);
    }

    #[test]
    fn ways_of_two_players() {
        let points = vec![(0, [100.0, 20.0, 300.0]), (30, [101.0, 20.0, 300.0]), (90, [102.0, 20.0, 300.0])];
        let ways = ways(&ways_file(&[way_of("ann", &points, 61), way_of("bob", &points, 17)])).unwrap();
        let expected = [("ann", true), ("bob", false)].map(|(login, detailed)| Way {
            login: login.into(),
            points: points.clone(),
            detailed,
        });
        assert_eq!(ways, expected);
    }

    #[test]
    fn a_way_without_a_player_leaves_the_others_as_they_are() {
        let points = [(0, [100.0; 3]), (30, [101.0; 3])];
        let way = |login| way_of(login, &points, 17);
        // The login is the last part, after its mark and its length.
        let nobody = way("ann")[..way("").len() - 8].to_vec();
        let players = |list: &[Vec<u8>]| -> Option<Vec<String>> {
            Some(ways(&ways_file(list)).ok()?.into_iter().map(|w| w.login).collect())
        };
        for list in [
            [nobody.clone(), way("ann"), way("bob")],
            [way("ann"), nobody.clone(), way("bob")],
            [way("ann"), way("bob"), nobody.clone()],
        ] {
            assert_eq!(players(&list).unwrap(), ["ann", "bob"]);
        }
        assert_eq!(players(&[nobody.clone(), nobody]), None, "nothing is known");
        assert_eq!(players(&[]).unwrap(), [""; 0]);
        // What only looks like the beginning of a way does not hide the login.
        let mut odd = way("ann");
        odd.splice(way("ann").len() - 11..way("ann").len() - 11, WAY.to_le_bytes());
        assert_eq!(players(&[odd, way("bob")]).unwrap(), ["ann", "bob"]);
    }

    #[test]
    fn a_damaged_file_is_only_an_error() {
        let replay = ways_file(&[way_of("ann", &[(0, [100.0; 3]), (30, [101.0; 3])], 17)]);
        for whole in [track_file(), replay] {
            for i in 0..whole.len() {
                let mut wrong = whole.clone();
                wrong[i] ^= 0xff;
                for file in [&whole[..i], &wrong[..]] {
                    let _ = (gates(file), ways(file));
                }
            }
        }
    }
}
