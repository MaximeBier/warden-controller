//! A replay of the whole track, saved from the game server by hand: the routes of the runs in it that
//! Warden could not read during the game.

use super::gbx;
use crate::{
    game::{
        route::{FINISH, Path, place_saved},
        sections::{Route, sections_between},
        text,
    },
    store::{Reader, Write, apply},
};
use anyhow::{Context, Result, ensure};
use rusqlite::Connection;

/// More than anybody drives before the track changes.
const RUNS: usize = 500;

/// A run whose way is in the file, from start to finish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub login: String,
    pub checkpoints: Vec<u32>,
    pub gates: Vec<u16>,
}

/// The uid of the track, and the runs found, the oldest first.
pub fn find(db: &Reader, replay: &[u8], track: &[u8]) -> Result<(String, Vec<Found>)> {
    let uid = gbx::uid(track).context("the track")?;
    ensure!(gbx::is_on(replay, &uid), "the replay is not from this track");
    let gates = gbx::gates(track).context("the track")?;
    let ways = gbx::ways(replay).context("the replay")?;
    let mut runs = db.last_runs(&uid, RUNS);
    runs.retain(|(login, ..)| ways.iter().any(|w| w.login == *login));
    let path = |(login, ended, checkpoints): (String, i64, Vec<u32>)| {
        let start = ended * 1000 - i64::from(checkpoints.last().copied().unwrap_or(0));
        Path { login, start, checkpoints, finished: true }
    };
    let paths: Vec<Path> = runs.into_iter().map(path).collect();
    let places = place_saved(&gates, &ways, &paths);
    let found = paths.into_iter().zip(places);
    let found = found
        .filter_map(|(Path { login, checkpoints, .. }, gates)| gates.map(|gates| Found { login, checkpoints, gates }));
    Ok((uid, found.collect()))
}

/// As if Warden had read them during the game. No time changes.
pub fn save(db: &mut Connection, uid: &str, found: &[Found]) -> Result<()> {
    let tx = db.transaction()?;
    for Found { login, checkpoints, gates } in found {
        let sections = sections_between(checkpoints, gates);
        apply(&tx, &Write::SectionPlaces { uid: uid.to_owned(), login: login.clone(), sections })?;
        let time = checkpoints.last().copied().unwrap_or(0);
        apply(&tx, &Write::Route { uid: uid.to_owned(), gates: gates.clone(), time })?;
    }
    Ok(tx.commit()?)
}

/// One line for each run, with the number of its route in /secrecs.
pub fn describe(found: &[Found], routes: &[Route]) -> Vec<String> {
    let line = |f: &Found| {
        let route = routes.iter().position(|r| r.gates == f.gates);
        let route = route.map_or_else(|| "a new route".to_owned(), |i| format!("route {}", i + 1));
        let gate = |g: &u16| if *g == FINISH { "finish".to_owned() } else { g.to_string() };
        let gates: Vec<String> = f.gates.iter().map(gate).collect();
        let time = text::time(f.checkpoints.last().copied().unwrap_or(0));
        format!("{} {time}: {route} ({})", f.login, gates.join(" "))
    };
    found.iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::MapInfo, store};

    include!("../../tests/support/gbx.rs");

    /// The middle of each checkpoint of the small track, and of its finish line.
    const PLACES: [[f32; 3]; 4] =
        [[336.0, 18.0, 656.0], [368.0, 26.0, 688.0], [400.0, 45.0, 720.0], [432.0, 42.0, 752.0]];

    /// Drives at 40 m/s through these checkpoints, a point every 30 ms. Gives the times too.
    fn drive(at: u32, order: &[usize]) -> (Vec<(u32, [f32; 3])>, Vec<u32>) {
        let mut here = [280.0, 18.0, 600.0];
        let (mut time, mut points, mut times) = (at, Vec::new(), Vec::new());
        for &next in order {
            let to = PLACES[next - 1];
            let from = here;
            let away: f32 = (0..3).map(|i| (to[i] - from[i]).powi(2)).sum::<f32>().sqrt();
            let steps = (away / 1.2).ceil();
            for step in 1..=steps as u32 {
                here = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * step as f32 / steps);
                time += 30;
                points.push((time, here));
            }
            times.push(time - at);
        }
        // Some more metres after the line.
        for _ in 0..5 {
            here[0] += 1.2;
            time += 30;
            points.push((time, here));
        }
        (points, times)
    }

    #[test]
    fn routes_come_from_a_replay_saved_by_hand() {
        const BEGAN: i64 = 1_700_000_000_400;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("warden.db");
        let mut db = store::open(&path).unwrap();
        apply(&db, &Write::Map(MapInfo { uid: "uid".into(), ..MapInfo::default() })).unwrap();
        let run = |login: &str, at: i64, checkpoints: &[u32]| {
            let time = *checkpoints.last().unwrap();
            // News comes a little late, and only the second is saved.
            let at = (at + i64::from(time) + 60) / 1000;
            let (server, uid) = ("rpg".into(), "uid".into());
            let run = Write::Run { server, uid, login: login.into(), time, checkpoints: checkpoints.to_vec(), at };
            apply(&db, &run).unwrap();
        };
        let (mut points, first) = drive(5_000, &[1, 2, 3, 4]);
        let (more, second) = drive(60_800, &[2, 1, 3, 4]);
        points.extend(more);
        let (others, third) = drive(90_300, &[2, 1, 3, 4]);
        // The same times on another day, and a run after the file was saved.
        run("ann", BEGAN - 86_400_000, &first);
        run("ann", BEGAN + 5_000, &first);
        run("ann", BEGAN + 60_800, &second);
        run("bob", BEGAN + 90_300, &third);
        run("bob", BEGAN + 200_000, &first);
        run("cid", BEGAN + 90_300, &third);

        let ways = ways_file(&[way_of("ann", &points, 61), way_of("bob", &others, 17)]);
        // As the game does it, the header comes before the packed part.
        let replay = with_header(&ways, br#"<header type="replay"><challenge uid="uid"/></header>"#);
        let reader = store::read(&path).unwrap();
        let (uid, found) = find(&reader, &replay, &track_file()).unwrap();
        let expected = [
            ("ann", &first, [1, 2, 3, FINISH]),
            ("ann", &second, [2, 1, 3, FINISH]),
            ("bob", &third, [2, 1, 3, FINISH]),
        ];
        let expected = expected.map(|(login, times, gates)| Found {
            login: login.into(),
            checkpoints: times.clone(),
            gates: gates.to_vec(),
        });
        assert_eq!((uid.as_str(), &found[..]), ("uid", &expected[..]));
        // Nothing is saved yet.
        assert!(reader.drives("uid").routes.is_empty());
        assert!(describe(&found, &[])[1].ends_with(": a new route (2 1 3 finish)"));

        // Twice changes nothing.
        for _ in 0..2 {
            save(&mut db, &uid, &found).unwrap();
        }
        let drives = reader.drives("uid");
        let routes: Vec<_> = drives.routes.iter().map(|r| r.gates.clone()).collect();
        assert_eq!(routes, [expected[0].gates.clone(), expected[1].gates.clone()]);
        assert!(describe(&found, &drives.routes)[2].contains(": route 2 (2 1 3 finish)"));
        assert_eq!(drives.runs.len(), 6);
        let ann = drives.people.iter().position(|p| p.0 == "ann").unwrap();
        assert_eq!(drives.places[&(ann, 1, second[1] - second[0])], (2, 1));

        // From another track.
        assert!(find(&reader, &ways, &track_file()).is_err());
    }

    fn with_header(file: &[u8], header: &[u8]) -> Vec<u8> {
        // The size of the header stands after the marks and the kind of the file.
        let at = 9 + 4;
        let size = (header.len() as u32).to_le_bytes();
        [&file[..at], &size, header, &file[at + 4..]].concat()
    }
}
