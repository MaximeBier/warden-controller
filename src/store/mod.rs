//! SQLite storage.
//!
//! Writes go through one background thread, so a slow disk never delays the
//! game. Reads use their own connection (WAL mode) and are short.

pub mod facts;
pub mod import;
mod read;
mod write;

pub use facts::{Facts, SiteRank};
pub use read::{
    ActivePlayer, ActivityFilter, Ban, Bill, KnownPlayer, MapFacts, Numbered, OnSite, OpenPrize, OutboxItem, Placing,
    Played, Prize, RanksRead, Reader, Spent, WeeklyTrack,
};
pub use write::{Live, LivePlayer, WeeklyPlace, Write, apply};

use crate::{game::rank::Rank, log::SLOW_SAVE};
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Each file brings the database one version further. Never change an old one. The last one has its
/// `back-N.sql`, for the version of Warden before.
const UPGRADES: [&str; 33] = [
    include_str!("schema.sql"),
    include_str!("upgrade-2.sql"),
    include_str!("upgrade-3.sql"),
    include_str!("upgrade-4.sql"),
    include_str!("upgrade-5.sql"),
    include_str!("upgrade-6.sql"),
    include_str!("upgrade-7.sql"),
    include_str!("upgrade-8.sql"),
    include_str!("upgrade-9.sql"),
    include_str!("upgrade-10.sql"),
    include_str!("upgrade-11.sql"),
    include_str!("upgrade-12.sql"),
    include_str!("upgrade-13.sql"),
    include_str!("upgrade-14.sql"),
    include_str!("upgrade-15.sql"),
    include_str!("upgrade-16.sql"),
    include_str!("upgrade-17.sql"),
    include_str!("upgrade-18.sql"),
    include_str!("upgrade-19.sql"),
    include_str!("upgrade-20.sql"),
    include_str!("upgrade-21.sql"),
    include_str!("upgrade-22.sql"),
    include_str!("upgrade-23.sql"),
    include_str!("upgrade-24.sql"),
    include_str!("upgrade-25.sql"),
    include_str!("upgrade-26.sql"),
    include_str!("upgrade-27.sql"),
    include_str!("upgrade-28.sql"),
    include_str!("upgrade-29.sql"),
    include_str!("upgrade-30.sql"),
    include_str!("upgrade-31.sql"),
    include_str!("upgrade-32.sql"),
    include_str!("upgrade-33.sql"),
];

pub fn pack(checkpoints: &[u32]) -> Vec<u8> {
    checkpoints.iter().flat_map(|c| c.to_le_bytes()).collect()
}

/// The checkpoints of a route.
pub fn pack_gates(gates: &[u16]) -> Vec<u8> {
    gates.iter().flat_map(|g| g.to_le_bytes()).collect()
}

pub fn unpack_gates(blob: &[u8]) -> Vec<u16> {
    blob.as_chunks().0.iter().map(|g| u16::from_le_bytes(*g)).collect()
}

pub fn unpack(blob: &[u8]) -> Vec<u32> {
    blob.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

pub(crate) fn rank_code(rank: Rank) -> Option<i64> {
    match rank {
        Rank::Friend => Some(1),
        Rank::Moderator => Some(2),
        Rank::Player | Rank::MasterAdmin => None,
    }
}

/// Opens the database for writing and creates or upgrades its tables.
pub fn open(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let mut db = Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.busy_timeout(Duration::from_secs(10))?;
    let version: usize = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    anyhow::ensure!(version <= UPGRADES.len(), "this database was written by a newer version of Warden");
    if version < UPGRADES.len() {
        let tx = db.transaction()?;
        for upgrade in &UPGRADES[version..] {
            tx.execute_batch(upgrade)?;
        }
        tx.pragma_update(None, "user_version", UPGRADES.len() as i64)?;
        tx.commit()?;
    }
    Ok(db)
}

enum Job {
    Write(Write),
    Flush(mpsc::Sender<()>),
    Backup(PathBuf),
}

/// Handle to the writer thread. Cloning is cheap.
#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    jobs: mpsc::Sender<Job>,
}

impl Store {
    pub fn start(path: &Path) -> Result<(Self, JoinHandle<()>)> {
        let mut db = open(path)?;
        let (jobs, queue) = mpsc::channel::<Job>();
        let thread = std::thread::Builder::new().name("store".into()).spawn(move || {
            while let Ok(first) = queue.recv() {
                run_batch(&mut db, std::iter::once(first).chain(queue.try_iter().take(500)));
            }
        })?;
        Ok((Self { path: path.to_owned(), jobs }, thread))
    }

    pub fn write(&self, write: Write) {
        if self.jobs.send(Job::Write(write)).is_err() {
            tracing::error!("the storage thread stopped, a change was lost");
        }
    }

    /// Waits until everything queued so far is on disk.
    pub fn flush(&self) {
        let (tx, rx) = mpsc::channel();
        if self.jobs.send(Job::Flush(tx)).is_ok() {
            let _ = rx.recv();
        }
    }

    /// The same, and it stays there even if the power goes out right after:
    /// SQLite alone may lose the last moments then. Never the file of the
    /// database itself: closing it would take the locks of SQLite away.
    pub fn flush_for_good(&self) -> std::io::Result<()> {
        self.flush();
        let mut wal = self.path.as_os_str().to_owned();
        wal.push("-wal");
        std::fs::File::open(wal)?.sync_all()
    }

    pub fn backup(&self, to: PathBuf) {
        let _ = self.jobs.send(Job::Backup(to));
    }

    pub fn reader(&self) -> Result<Reader> {
        read(&self.path)
    }
}

/// Opens the database for reading only: its version stays as it is.
pub fn read(path: &Path) -> Result<Reader> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(Duration::from_secs(5))?;
    Ok(Reader::new(db))
}

/// Groups waiting writes in one transaction. A failing write is logged and
/// undone alone, the others are kept.
fn run_batch(db: &mut Connection, jobs: impl Iterator<Item = Job>) {
    let start = Instant::now();
    let mut saved = 0;
    let mut flushed = Vec::new();
    let mut backups = Vec::new();
    let result = (|| -> Result<()> {
        let mut tx = db.transaction()?;
        for job in jobs {
            match job {
                Job::Write(write) => {
                    saved += 1;
                    let point = tx.savepoint()?;
                    match apply(&point, &write) {
                        Ok(()) => point.commit()?,
                        Err(e) => tracing::error!("could not save {write:?}: {e:#}"),
                    }
                }
                Job::Flush(done) => flushed.push(done),
                Job::Backup(to) => backups.push(to),
            }
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(e) = result {
        tracing::error!("could not save changes: {e:#}");
    }
    if saved > 0 {
        crate::log::took(&format!("saving {saved} changes"), start, SLOW_SAVE);
    }
    for done in flushed {
        let _ = done.send(());
    }
    for to in backups {
        match backup(db, &to) {
            Ok(()) => tracing::info!("database saved to {}", to.display()),
            Err(e) => tracing::error!("backup failed: {e:#}"),
        }
    }
}

/// Writes a complete copy next to the target, then moves it in place.
fn backup(db: &Connection, to: &Path) -> Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = to.with_extension("part");
    let _ = std::fs::remove_file(&part);
    db.backup(rusqlite::DatabaseName::Main, &part, None)?;
    std::fs::rename(&part, to)?;
    Ok(())
}

/// Everything else in the database points to the number of the server.
pub fn rename_server(path: &Path, old: &str, new: &str) -> Result<()> {
    let db = open(path)?;
    let known = |key: &str| db.query_row("SELECT count(*) FROM servers WHERE key = ?1", [key], |r| r.get::<_, i64>(0));
    if known(old)? == 0 {
        return Ok(());
    }
    anyhow::ensure!(known(new)? == 0, "{old} cannot become {new}: the database already has a server {new}");
    db.execute("UPDATE servers SET key = ?2 WHERE key = ?1", [old, new])?;
    tracing::info!("server {old} is now {new}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_keeps_everything_under_its_new_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.db");
        let key = || Store::start(&path).unwrap().0.reader().unwrap().setting("new", "a");
        let (store, _) = Store::start(&path).unwrap();
        store.write(Write::Setting { server: "old".into(), name: "a".into(), value: "b".into() });
        store.flush();
        // The second time there is nothing left to do.
        for _ in 0..2 {
            rename_server(&path, "old", "new").unwrap();
            assert_eq!(key().as_deref(), Some("b"));
        }
        store.write(Write::Setting { server: "old".into(), name: "a".into(), value: "c".into() });
        store.flush();
        assert!(rename_server(&path, "old", "new").is_err(), "two servers never become one");
        assert_eq!(key().as_deref(), Some("b"));
    }

    #[test]
    fn buttons_that_skipped_at_once_still_do() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.db");
        let old = Connection::open(&path).unwrap();
        for upgrade in &UPGRADES[..9] {
            old.execute_batch(upgrade).unwrap();
        }
        old.execute_batch(
            "PRAGMA user_version = 9; INSERT INTO servers(key) VALUES ('s');
             INSERT INTO settings VALUES (1, 'admin buttons', '0 2 1 skip' || char(10) || '1 3 1 skipper' || char(10) || '2 4 1 admin skip');",
        )
        .unwrap();
        drop(old);
        let db = open(&path).unwrap();
        let value: String = db.query_row("SELECT value FROM settings", [], |r| r.get(0)).unwrap();
        assert_eq!(value, "0 2 1 admin next\n1 3 1 skipper\n2 4 1 admin next");
    }

    #[test]
    fn the_routes_known_before_get_a_number_by_their_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.db");
        let old = Connection::open(&path).unwrap();
        for upgrade in &UPGRADES[..25] {
            old.execute_batch(upgrade).unwrap();
        }
        old.execute_batch(
            "PRAGMA user_version = 25; INSERT INTO maps(uid) VALUES ('a'), ('b');
             INSERT INTO routes VALUES (1, x'01', 300, NULL), (1, x'02', 200, 200), (1, x'03', 200, 200), (2, x'01', 100, 100);",
        )
        .unwrap();
        drop(old);
        let db = open(&path).unwrap();
        let mut rows = db.prepare("SELECT map_id, hex(gates), number FROM routes ORDER BY map_id, number").unwrap();
        let read = |r: &rusqlite::Row| Ok((r.get(0)?, r.get(1)?, r.get(2)?));
        let numbers: Vec<(i64, String, i64)> = rows.query_map([], read).unwrap().map(Result::unwrap).collect();
        let of = |map, gates: &str, number| (map, gates.to_owned(), number);
        assert_eq!(numbers, [of(1, "02", 1), of(1, "03", 2), of(1, "01", 3), of(2, "01", 1)]);
    }

    #[test]
    fn the_last_upgrade_can_be_undone() {
        let last = UPGRADES.len();
        let schema = |db: &Connection| -> Vec<(String, String)> {
            let mut all =
                db.prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name").unwrap();
            let words = |sql: String| sql.split_whitespace().collect::<Vec<_>>().join(" ");
            all.query_map([], |r| Ok((r.get(0)?, words(r.get(1)?)))).unwrap().map(Result::unwrap).collect()
        };
        let db = Connection::open_in_memory().unwrap();
        for upgrade in &UPGRADES[..last - 1] {
            db.execute_batch(upgrade).unwrap();
        }
        let before = schema(&db);
        db.execute_batch(UPGRADES[last - 1]).unwrap();
        let file = format!("{}/src/store/back-{last}.sql", env!("CARGO_MANIFEST_DIR"));
        db.execute_batch(&std::fs::read_to_string(file).expect("the last upgrade needs its way back")).unwrap();
        assert_eq!(schema(&db), before);
        let version: usize = db.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, last - 1);
    }

    #[test]
    fn an_older_database_is_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.db");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(UPGRADES[0]).unwrap();
        old.execute_batch("PRAGMA user_version = 1; INSERT INTO maps(uid) VALUES ('kept')").unwrap();
        drop(old);
        for _ in 0..2 {
            let db = open(&path).unwrap();
            let count = |table: &str| -> i64 {
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
            };
            assert_eq!((count("maps"), count("replay_times")), (1, 0));
        }
    }
}
