use super::unpack;
use crate::{
    game::{rank::Rank, records::Record},
    log::SLOW_READ,
};
use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use std::{collections::HashMap, time::Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Ban {
    pub login: String,
    pub until: Option<i64>,
    pub reason: String,
    pub by: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KnownPlayer {
    pub login: String,
    pub nickname: String,
    pub last_seen: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutboxItem {
    pub id: i64,
    pub payload: String,
    pub attempts: u32,
}

/// Reads happen in the main loop, so a slow one delays everything.
fn note(sql: &str, start: Instant) {
    let time = start.elapsed();
    if time >= SLOW_READ {
        tracing::warn!("slow: reading the database took {} ms: {sql}", time.as_millis());
    } else {
        tracing::trace!("read in {} us: {sql}", time.as_micros());
    }
}

pub struct Reader {
    db: Connection,
}

impl Reader {
    pub(super) fn new(db: Connection) -> Self {
        Self { db }
    }

    fn list<T>(&self, sql: &str, args: impl rusqlite::Params, f: impl FnMut(&Row) -> Result<T>) -> Vec<T> {
        let start = Instant::now();
        let rows = || -> Result<Vec<T>> { self.db.prepare_cached(sql)?.query_map(args, f)?.collect() };
        let rows = rows().unwrap_or_else(|e| {
            tracing::error!("could not read the database: {e}");
            Vec::new()
        });
        note(sql, start);
        rows
    }

    fn one<T>(&self, sql: &str, args: impl rusqlite::Params, f: impl FnOnce(&Row) -> Result<T>) -> Option<T> {
        let start = Instant::now();
        let row = || self.db.prepare_cached(sql)?.query_row(args, f).optional();
        let row = row().unwrap_or_else(|e| {
            tracing::error!("could not read the database: {e}");
            None
        });
        note(sql, start);
        row
    }

    /// All records of a map, best first. Equal times keep the oldest first.
    pub fn records(&self, uid: &str) -> Vec<Record> {
        self.list(
            "SELECT p.login, p.nickname, r.time, r.set_at, u.checkpoints FROM maps m
             JOIN records r ON r.map_id = m.id JOIN players p ON p.id = r.player_id JOIN runs u ON u.id = r.run_id
             WHERE m.uid = ?1 ORDER BY r.time, r.set_at, r.player_id",
            [uid],
            |r| {
                Ok(Record {
                    login: r.get(0)?,
                    nickname: r.get(1)?,
                    time: r.get(2)?,
                    set_at: r.get(3)?,
                    checkpoints: unpack(&r.get::<_, Vec<u8>>(4)?),
                })
            },
        )
    }

    /// The player's best time and local rank on every map, by map UID.
    pub fn player_records(&self, login: &str) -> HashMap<String, (u32, u32)> {
        self.list(
            "SELECT m.uid, r.time,
                    1 + (SELECT count(*) FROM records o WHERE o.map_id = r.map_id AND (o.time, o.set_at) < (r.time, r.set_at))
             FROM players p JOIN records r ON r.player_id = p.id JOIN maps m ON m.id = r.map_id WHERE p.login = ?1",
            [login],
            |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))),
        )
        .into_iter()
        .collect()
    }

    pub fn ranks(&self) -> HashMap<String, Rank> {
        self.list("SELECT login, rank FROM ranks", [], |r| {
            let rank = if r.get::<_, i64>(1)? == 2 { Rank::Moderator } else { Rank::Friend };
            Ok((r.get(0)?, rank))
        })
        .into_iter()
        .collect()
    }

    pub fn bans(&self, now: i64) -> Vec<Ban> {
        self.list(
            "SELECT login, until, reason, banned_by FROM bans WHERE until IS NULL OR until > ?1 ORDER BY banned_at DESC",
            [now],
            |r| Ok(Ban { login: r.get(0)?, until: r.get(1)?, reason: r.get(2)?, by: r.get(3)? }),
        )
    }

    pub fn mutes(&self) -> Vec<String> {
        self.list("SELECT login FROM mutes ORDER BY login", [], |r| r.get(0))
    }

    pub fn on_shared_blacklist(&self, login: &str) -> bool {
        self.one("SELECT 1 FROM shared_blacklist WHERE login = ?1 AND allowed = 0", [login], |_| Ok(())).is_some()
    }

    pub fn player(&self, login: &str) -> Option<KnownPlayer> {
        self.one("SELECT login, nickname, last_seen FROM players WHERE login = ?1", [login], |r| {
            Ok(KnownPlayer { login: r.get(0)?, nickname: r.get(1)?, last_seen: r.get(2)? })
        })
    }

    pub fn preferences(&self, login: &str) -> HashMap<String, String> {
        self.list("SELECT name, value FROM preferences WHERE login = ?1", [login], |r| Ok((r.get(0)?, r.get(1)?)))
            .into_iter()
            .collect()
    }

    pub fn queue(&self, server: &str) -> Vec<(String, String)> {
        self.list(
            "SELECT q.uid, q.login FROM queue q JOIN servers s ON s.id = q.server_id WHERE s.key = ?1 ORDER BY q.position",
            [server],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    pub fn live_run(&self, server: &str, login: &str, uid: &str) -> Option<Vec<u32>> {
        self.one(
            "SELECT l.checkpoints FROM live_runs l JOIN servers s ON s.id = l.server_id
             WHERE s.key = ?1 AND l.login = ?2 AND l.map_uid = ?3",
            [server, login, uid],
            |r| Ok(unpack(&r.get::<_, Vec<u8>>(0)?)),
        )
    }

    /// What each player thinks of a map, from -3 to 3.
    pub fn ratings(&self, uid: &str) -> Vec<(String, i64)> {
        self.list(
            "SELECT p.login, r.score FROM ratings r JOIN maps m ON m.id = r.map_id JOIN players p ON p.id = r.player_id
             WHERE m.uid = ?1",
            [uid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Players seen so far.
    pub fn visitors(&self) -> usize {
        let count: Option<i64> = self.one("SELECT count(*) FROM players", [], |r| r.get(0));
        count.map_or(0, |n| n as usize)
    }

    /// The time of day where the server is, and its distance to UTC in seconds.
    pub fn local_time(&self, at: i64) -> Option<(String, i64)> {
        self.one(
            "SELECT strftime('%H:%M', ?1, 'unixepoch', 'localtime'),
             CAST(strftime('%s', ?1, 'unixepoch', 'localtime') AS INTEGER) - ?1",
            params![at],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// The time of day of these moments, where the server is.
    pub fn clock(&self, at: &[i64]) -> Vec<String> {
        let one = |&at: &i64| {
            self.one("SELECT strftime('%H:%M:%S', ?1, 'unixepoch', 'localtime')", params![at], |r| r.get(0))
        };
        at.iter().map(|at| one(at).unwrap_or_default()).collect()
    }

    /// Checkpoints read from the replays of TMX, by login and time. They are
    /// empty when TMX did not have them, which counts only after `since`.
    pub fn replay_times(&self, uid: &str, since: i64) -> Vec<((String, u32), Vec<u32>)> {
        self.list(
            "SELECT r.login, r.time, r.checkpoints FROM replay_times r JOIN maps m ON m.id = r.map_id
             WHERE m.uid = ?1 AND (r.checkpoints <> x'' OR r.checked_at > ?2)",
            params![uid, since],
            |r| Ok(((r.get(0)?, r.get(1)?), unpack(&r.get::<_, Vec<u8>>(2)?))),
        )
    }

    /// The best time on TMX, if any, and when it was asked for.
    pub fn tmx_best(&self, uid: &str) -> Option<(Option<u32>, i64)> {
        self.list(
            "SELECT b.time, b.checked_at FROM tmx_best b JOIN maps m ON m.id = b.map_id WHERE m.uid = ?1",
            params![uid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .pop()
    }

    /// Deliveries that may be tried now, oldest first.
    pub fn deliveries(&self, server: &str, service: &str, now: i64) -> Vec<OutboxItem> {
        self.list(
            "SELECT o.id, o.payload, o.attempts FROM outbox o JOIN servers s ON s.id = o.server_id
             WHERE s.key = ?1 AND o.service = ?2 AND o.given_up = 0 AND o.not_before <= ?3 ORDER BY o.id LIMIT 100",
            params![server, service, now],
            |r| Ok(OutboxItem { id: r.get(0)?, payload: r.get(1)?, attempts: r.get(2)? }),
        )
    }

    /// Deliveries still waiting, and those given up.
    pub fn outbox_counts(&self, service: &str) -> (i64, i64) {
        self.one(
            "SELECT count(*) FILTER (WHERE given_up = 0), count(*) FILTER (WHERE given_up = 1) FROM outbox WHERE service = ?1",
            [service],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_default()
    }
}
