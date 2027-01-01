use super::{unpack, unpack_gates};
use crate::{
    config::Ranking,
    game::{
        accounts::Accounts,
        rank::Rank,
        records::Record,
        replay_queue::ReplaySite,
        replays::{TmxReplay, TmxTrack},
        sections::{Choice, Driven, Drives},
    },
    log::SLOW_READ,
    services::ranking::Ranked,
};
use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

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
    pub created_at: i64,
}

/// Seconds on a map.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spent {
    pub driving: i64,
    pub watching: i64,
}

impl std::ops::AddAssign for Spent {
    fn add_assign(&mut self, other: Self) {
        self.driving += other.driving;
        self.watching += other.watching;
    }
}

/// The rank of a player on a map.
#[derive(Debug, Clone, PartialEq)]
pub struct Placing {
    pub uid: String,
    pub login: String,
    pub nickname: String,
    pub rank: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivePlayer {
    pub login: String,
    pub nickname: String,
    pub spent: Spent,
}

/// Time spent on a map, by one player or by all.
#[derive(Debug, Clone, PartialEq)]
pub struct Played {
    pub uid: String,
    pub name: String,
    pub spent: Spent,
    pub players: i64,
    pub last_at: i64,
}

/// What the database knows of a map of the server.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapFacts {
    pub author_time: Option<u32>,
    pub stars: Option<i64>,
    /// From 0 to 100, with the votes of this server.
    pub karma: Option<i64>,
    /// When somebody last drove on it.
    pub last_at: Option<i64>,
    /// tmrpg.com was asked for its records.
    pub rpg_read: bool,
    /// Its number on TMX is known.
    pub numbered: bool,
}

/// A map tmrpg.com has, and how far a player is on it.
#[derive(Debug, Clone, PartialEq)]
pub struct OnSite {
    pub uid: String,
    pub part: Option<Ranking>,
    /// The best time there, or the last one known where ranks were read before times were kept.
    pub record: Option<u32>,
    pub rank: Option<usize>,
    /// Not known there either.
    pub time: Option<u32>,
    /// The best time of the player that is known here, on all their accounts.
    pub driven: Option<u32>,
}

/// A map of tmrpg.com.
#[derive(Debug, Clone, PartialEq)]
pub struct Numbered {
    pub uid: String,
    pub name: String,
    pub tmx_id: Option<i64>,
}

/// When the ranks of a map on tmrpg.com were read, 0 if nobody knows.
#[derive(Debug, Clone, PartialEq)]
pub struct RanksRead {
    pub uid: String,
    pub name: String,
    pub tmx_id: Option<i64>,
    pub at: i64,
}

/// The accounts of the player who has the login `?1`.
const OF_PLAYER: &str = "(SELECT id FROM players WHERE login IN (
    SELECT ?1 UNION SELECT main FROM accounts WHERE login = ?1
    UNION SELECT login FROM accounts WHERE main IN (SELECT ?1 UNION SELECT main FROM accounts WHERE login = ?1)))";

/// Something `/logs` shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub id: i64,
    /// In the time of this machine.
    pub day: String,
    pub time: String,
    pub login: String,
    pub nickname: String,
    pub text: String,
    /// Empty when it worked.
    pub failure: String,
}

/// Empty values let everything through.
pub struct ActivityFilter<'a> {
    pub kinds: &'a [&'static str],
    pub player: &'a str,
    pub failed: bool,
    pub words: &'a str,
    pub before: i64,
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

type KeptPlacings = (i64, Arc<Vec<Placing>>);

pub struct Reader {
    db: Connection,
    /// Local and of tmrpg.com, with the version of the database they are from: one page asks a few times.
    placings: [RefCell<Option<KeptPlacings>>; 2],
}

/// The track of one week on a server.
#[derive(Debug, Clone, PartialEq)]
pub struct WeeklyTrack {
    /// Its Monday, in days since 1970 on the clock of this machine.
    pub week: i64,
    pub uid: String,
    pub name: String,
    /// Login and time, once the week is over.
    pub winner: Option<(String, u32)>,
}

/// Coppers a player was asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Bill {
    /// Number the game server gave to it, until it restarts.
    pub id: i64,
    pub login: String,
    pub coppers: u32,
    pub at: i64,
}

/// Coppers for one of the first of a week.
#[derive(Debug, Clone, PartialEq)]
pub struct Prize {
    pub week: i64,
    pub place: usize,
    pub login: String,
    pub coppers: u32,
}

/// A prize that did not leave, or perhaps not: somebody has to look at it.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenPrize {
    pub prize: Prize,
    /// It may have been paid.
    pub unclear: bool,
    /// Empty when Warden stopped before it knew.
    pub why: String,
}

/// The setting that says why a prize was not paid. The dashboard reads it too.
pub(super) fn why_not_paid(week: i64, place: usize) -> String {
    format!("prize {week} {place}")
}

impl Reader {
    pub(super) fn new(db: Connection) -> Self {
        Self { db, placings: Default::default() }
    }

    pub(super) fn list<T>(&self, sql: &str, args: impl rusqlite::Params, f: impl FnMut(&Row) -> Result<T>) -> Vec<T> {
        let start = Instant::now();
        let rows = || -> Result<Vec<T>> { self.db.prepare_cached(sql)?.query_map(args, f)?.collect() };
        let rows = rows().unwrap_or_else(|e| {
            tracing::error!("could not read the database: {e}");
            Vec::new()
        });
        note(sql, start);
        rows
    }

    pub(super) fn one<T>(
        &self,
        sql: &str,
        args: impl rusqlite::Params,
        f: impl FnOnce(&Row) -> Result<T>,
    ) -> Option<T> {
        let start = Instant::now();
        let row = || self.db.prepare_cached(sql)?.query_row(args, f).optional();
        let row = row().unwrap_or_else(|e| {
            tracing::error!("could not read the database: {e}");
            None
        });
        note(sql, start);
        row
    }

    pub fn accounts(&self) -> Accounts {
        Accounts::new(self.list("SELECT login, main FROM accounts", [], |r| Ok((r.get(0)?, r.get(1)?))))
    }

    /// Whether tmrpg.com has a player with this login.
    pub fn on_site(&self, login: &str) -> bool {
        let sql = "SELECT 1 WHERE EXISTS (SELECT 1 FROM site_ranking WHERE login = ?1)
                   OR EXISTS (SELECT 1 FROM rpg_ranks WHERE login = ?1)";
        self.one(sql, [login], |_| Ok(())).is_some()
    }

    /// The best record of each player on a map, best first. Equal times keep the oldest first.
    pub fn records(&self, uid: &str) -> Vec<Record> {
        self.list(
            "SELECT p.login, p.nickname, r.time, r.set_at, u.checkpoints FROM maps m
             JOIN best_records r ON r.map_id = m.id JOIN players p ON p.id = r.player_id JOIN runs u ON u.id = r.run_id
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
            &format!(
                "SELECT m.uid, r.time, 1 + (SELECT count(*) FROM best_records o
                    WHERE o.map_id = r.map_id AND (o.time, o.set_at) < (r.time, r.set_at))
                 FROM best_records r JOIN maps m ON m.id = r.map_id WHERE r.player_id IN {OF_PLAYER}"
            ),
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

    /// Who is muted, and by whom.
    pub fn mutes(&self) -> Vec<(String, String)> {
        self.list("SELECT login, muted_by FROM mutes ORDER BY login", [], |r| Ok((r.get(0)?, r.get(1)?)))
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

    /// Something the admins chose in the game.
    /// The latest events first. Commands are those of admins and votes too.
    pub fn activity(&self, server: &str, filter: &ActivityFilter, limit: usize) -> Vec<Event> {
        let mut sql = "SELECT a.id, strftime('%d/%m/%Y', a.at, 'unixepoch', 'localtime'),
                strftime('%H:%M:%S', a.at, 'unixepoch', 'localtime'), a.login, coalesce(p.nickname, ''), a.text, a.failure
             FROM activity a LEFT JOIN players p ON p.login = a.login
             WHERE (a.server_id IS NULL OR a.server_id = (SELECT id FROM servers WHERE key = ?1))"
            .to_owned();
        let mut args = vec![server.to_owned()];
        if !filter.kinds.is_empty() {
            let kinds: Vec<_> = filter.kinds.iter().map(|k| format!("'{k}'")).collect();
            sql += &format!(" AND (a.kind IN ({})", kinds.join(","));
            sql += if filter.kinds.contains(&"command") { " OR a.text LIKE '/%')" } else { ")" };
        }
        if !filter.player.is_empty() {
            args.push(filter.player.to_owned());
            sql += &format!(" AND a.login = ?{} COLLATE NOCASE", args.len());
        }
        if filter.failed {
            sql += " AND a.failure <> ''";
        }
        if filter.before > 0 {
            sql += &format!(" AND a.id < {}", filter.before);
        }
        for word in filter.words.split_whitespace() {
            args.push(word.to_owned());
            sql += &format!(" AND instr(lower(a.text || ' ' || a.login || ' ' || a.failure), ?{}) > 0", args.len());
        }
        sql += &format!(" ORDER BY a.id DESC LIMIT {limit}");
        self.list(&sql, rusqlite::params_from_iter(args), |r| {
            Ok(Event {
                id: r.get(0)?,
                day: r.get(1)?,
                time: r.get(2)?,
                login: r.get(3)?,
                nickname: r.get(4)?,
                text: r.get(5)?,
                failure: r.get(6)?,
            })
        })
    }

    /// Those with events, the most active first: login, nickname and events.
    pub fn activity_players(&self, server: &str) -> Vec<(String, String, i64)> {
        self.list(
            "SELECT a.login, coalesce(p.nickname, ''), a.n FROM (
                SELECT login, count(*) AS n FROM activity
                WHERE login <> '' AND server_id = (SELECT id FROM servers WHERE key = ?1)
                GROUP BY login ORDER BY n DESC LIMIT 200
             ) a LEFT JOIN players p ON p.login = a.login ORDER BY a.n DESC",
            [server],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    /// When the oldest event kept happened.
    pub fn activity_since(&self) -> Option<String> {
        let sql = "SELECT strftime('%d/%m/%Y %H:%M', min(at), 'unixepoch', 'localtime') FROM activity";
        self.one(sql, [], |r| r.get(0)).flatten()
    }

    pub fn setting(&self, server: &str, name: &str) -> Option<String> {
        self.one(
            "SELECT t.value FROM settings t JOIN servers s ON s.id = t.server_id WHERE s.key = ?1 AND t.name = ?2",
            [server, name],
            |r| r.get(0),
        )
    }

    /// The tracks of a server: UID, name and author.
    pub fn server_tracks(&self, server: &str) -> Vec<(String, String, String)> {
        self.list(
            "SELECT m.uid, m.name, m.author FROM server_maps l JOIN servers s ON s.id = l.server_id
             JOIN maps m ON m.uid = l.uid WHERE s.key = ?1 ORDER BY m.name",
            [server],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    /// Login and nickname of who is on a server now.
    pub fn players_there(&self, server: &str) -> Vec<(String, String)> {
        let sql = "SELECT p.login, p.nickname FROM live_players p JOIN servers s ON s.id = p.server_id
                   WHERE s.key = ?1 ORDER BY p.joined_at, p.login";
        self.list(sql, [server], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// The names of the servers in the game, by key.
    pub fn server_names(&self) -> HashMap<String, String> {
        let sql = "SELECT s.key, l.name FROM live_servers l JOIN servers s ON s.id = l.server_id";
        self.list(sql, [], |r| Ok((r.get(0)?, r.get(1)?))).into_iter().collect()
    }

    /// The tracks a server has now.
    pub fn uids_of(&self, server: &str) -> HashSet<String> {
        let sql = "SELECT m.uid FROM server_maps m JOIN servers s ON s.id = m.server_id WHERE s.key = ?1";
        self.list(sql, [server], |r| r.get(0)).into_iter().collect()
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
        let sql = "SELECT count(*) FROM players WHERE login NOT IN (SELECT login FROM accounts)";
        let count: Option<i64> = self.one(sql, [], |r| r.get(0));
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

    /// Checkpoints found on TMX or in Rounds at Dedimania, by login and time. They are
    /// empty when TMX did not have them, which counts only after `since`. What a replay of TMX
    /// does not tell will never be there.
    pub fn replay_times(&self, uid: &str, since: i64) -> Vec<((String, u32), Vec<u32>)> {
        self.list(
            "SELECT r.login, r.time, r.checkpoints FROM replay_times r JOIN maps m ON m.id = r.map_id
             WHERE m.uid = ?1 AND (r.checkpoints <> x'' OR r.login LIKE '#%' OR r.checked_at > ?2)",
            params![uid, since],
            |r| Ok(((r.get(0)?, r.get(1)?), unpack(&r.get::<_, Vec<u8>>(2)?))),
        )
    }

    /// The times of the runs whose replay told the order of their checkpoints, and this order.
    pub fn replay_routes(&self, uid: &str) -> Vec<(Vec<u32>, Vec<u16>)> {
        self.list(
            "SELECT r.checkpoints, r.gates FROM replay_times r JOIN maps m ON m.id = r.map_id
             WHERE m.uid = ?1 AND r.gates <> x''",
            [uid],
            |r| Ok((unpack(&r.get::<_, Vec<u8>>(0)?), unpack_gates(&r.get::<_, Vec<u8>>(1)?))),
        )
    }

    /// The time of the best run and the order of its checkpoints. None were found
    /// when they are empty, which counts only after `since`.
    pub fn record_route(&self, uid: &str, since: i64) -> Option<(u32, Vec<u16>)> {
        self.one(
            "SELECT r.time, r.gates FROM record_routes r JOIN maps m ON m.id = r.map_id
             WHERE m.uid = ?1 AND (r.gates <> x'' OR r.read_at > ?2)",
            params![uid, since],
            |r| Ok((r.get(0)?, unpack_gates(&r.get::<_, Vec<u8>>(1)?))),
        )
    }

    /// The records whose replay is known to be on tmrpg.com.
    pub fn site_replays(&self, uid: &str) -> Vec<(String, u32)> {
        let sql = "SELECT r.login, r.time FROM site_replays r JOIN maps m ON m.id = r.map_id WHERE m.uid = ?1";
        self.list(sql, [uid], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// The best time of each player driven here on a map that is on its way to this service: it
    /// waits, or tmrpg.com has it from a run since `since` and may not show it yet.
    pub fn sent_times(&self, service: &str, uid: &str, since: i64) -> Vec<Record> {
        self.list(
            "WITH sent(login, time, since) AS (
                SELECT json_extract(payload, '$.login'), json_extract(payload, '$.time'), 0 FROM outbox
                WHERE service = ?1 AND given_up = 0 AND json_extract(payload, '$.uid') = ?2
                UNION ALL
                SELECT s.login, s.time, ?3 FROM site_replays s JOIN maps m ON m.id = s.map_id
                WHERE ?1 = 'tmrpg' AND m.uid = ?2
             )
             SELECT p.login, p.nickname, min(r.time), r.finished_at, r.checkpoints FROM sent s
             JOIN players p ON p.login = s.login
             JOIN runs r ON r.map_id = (SELECT id FROM maps WHERE uid = ?2) AND r.player_id = p.id AND r.time = s.time
             WHERE r.finished_at >= s.since GROUP BY p.id",
            params![service, uid, since],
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

    /// Whether tmrpg.com has this map, when that is known.
    pub fn on_tmrpg(&self, uid: &str) -> Option<bool> {
        self.one("SELECT on_tmrpg FROM maps WHERE uid = ?1", [uid], |r| r.get(0)).flatten()
    }

    /// When its records in Rounds were read at Dedimania, 0 for never.
    pub fn rounds_read_at(&self, uid: &str) -> i64 {
        let sql = "SELECT r.read_at FROM rounds_read r JOIN maps m ON m.id = r.map_id WHERE m.uid = ?1";
        self.one(sql, [uid], |r| r.get(0)).unwrap_or(0)
    }

    /// What TMX says of a map: the map there, its best time, and when it was asked.
    pub fn tmx(&self, uid: &str) -> Option<(Option<TmxTrack>, Option<u32>, i64)> {
        self.one(
            "SELECT m.tmx_id, b.awards, b.time, b.checked_at, b.released FROM tmx_best b JOIN maps m ON m.id = b.map_id
             WHERE m.uid = ?1",
            [uid],
            |r| {
                let (id, awards): (Option<i64>, Option<i64>) = (r.get(0)?, r.get(1)?);
                let released = r.get(4)?;
                let track = id.zip(awards).map(|(id, awards)| TmxTrack { id, awards, released });
                Ok((track, r.get(2)?, r.get(3)?))
            },
        )
    }

    /// The replays of a map TMX listed last time.
    pub fn tmx_replays(&self, uid: &str) -> Vec<TmxReplay> {
        self.list(
            "SELECT r.id, r.time, r.driver FROM tmx_replays r JOIN maps m ON m.id = r.map_id
             WHERE m.uid = ?1 ORDER BY r.time, r.id",
            [uid],
            |r| Ok(TmxReplay { id: r.get(0)?, time: r.get(1)?, driver: r.get(2)? }),
        )
    }

    /// The rank of a player on tmrpg.com, by map UID, as last seen.
    pub fn maps_with_ranks(&self) -> HashSet<String> {
        let sql = "SELECT uid FROM maps m WHERE on_tmrpg = 0 OR ranks_at > 0
                 OR (SELECT count(*) FROM rpg_ranks r WHERE r.map_id = m.id) > 1";
        self.list(sql, [], |r| r.get(0)).into_iter().collect()
    }

    pub fn rpg_ranks(&self, login: &str) -> HashMap<String, usize> {
        self.list(
            &format!(
                "SELECT m.uid, min(r.rank) FROM rpg_ranks r JOIN maps m ON m.id = r.map_id
                 WHERE r.login IN (SELECT ?1 UNION SELECT login FROM players WHERE id IN {OF_PLAYER}) GROUP BY m.id"
            ),
            [login],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)),
        )
        .into_iter()
        .collect()
    }

    /// Every map of tmrpg.com, for the player with this main account. One with several accounts there
    /// has a line for each, the best last. Finding each record takes time: without `records`, only
    /// those that tell whether the player cleared the track.
    pub fn site_times(&self, main: &str, records: bool) -> Vec<OnSite> {
        self.list(
            "WITH logins(login) AS (SELECT ?1 UNION SELECT login FROM accounts WHERE main = ?1),
                  driven(map_id, time) AS (
                      SELECT map_id, min(time) FROM (
                          SELECT map_id, time FROM records
                          WHERE player_id IN (SELECT id FROM players WHERE login IN logins)
                          UNION ALL SELECT r.map_id, s.time FROM rpg_ranks r JOIN site_replays s USING (map_id, login)
                          WHERE r.login IN logins
                          UNION ALL SELECT r.map_id, s.time FROM rpg_ranks r JOIN replay_times s USING (map_id, login)
                          WHERE r.login IN logins
                      ) GROUP BY map_id)
             SELECT m.uid, m.part,
                    CASE WHEN ?2 OR r.rank IS NOT NULL OR d.time IS NOT NULL
                         THEN (SELECT min(time) FROM (
                             SELECT b.time FROM rpg_ranks b WHERE b.map_id = m.id AND b.rank = 1
                             UNION ALL SELECT m.listed_record)) END,
                    r.rank, r.time, d.time FROM maps m LEFT JOIN driven d ON d.map_id = m.id
             LEFT JOIN rpg_ranks r ON r.map_id = m.id
                  AND r.login IN logins
             WHERE m.on_tmrpg = 1 ORDER BY r.rank DESC",
            params![main, records],
            |r| {
                Ok(OnSite {
                    uid: r.get(0)?,
                    part: r.get::<_, Option<String>>(1)?.as_deref().and_then(Ranking::from_key),
                    record: r.get(2)?,
                    rank: r.get::<_, Option<i64>>(3)?.map(|rank| rank as usize),
                    time: r.get(4)?,
                    driven: r.get(5)?,
                })
            },
        )
    }

    /// UIDs of the maps this player drove on.
    pub fn maps_driven(&self, login: &str) -> HashSet<String> {
        self.list(
            &format!(
                "SELECT m.uid FROM play_time t JOIN maps m ON m.id = t.map_id
                 WHERE t.mode = 1 AND t.player_id IN {OF_PLAYER}"
            ),
            [login],
            |r| r.get(0),
        )
        .into_iter()
        .collect()
    }

    /// By map UID.
    pub fn map_facts(&self) -> HashMap<String, MapFacts> {
        self.list(
            "SELECT m.uid, m.author_time, m.stars,
                    (SELECT CAST(round(avg(50 + 20 * r.score - 10 * sign(r.score))) AS INTEGER) FROM ratings r
                     WHERE r.map_id = m.id),
                    (SELECT max(t.last_at) FROM play_time t WHERE t.map_id = m.id AND t.mode = 1),
                    m.on_tmrpg IS 0 OR EXISTS (SELECT 1 FROM rpg_ranks g WHERE g.map_id = m.id),
                    m.tmx_id IS NOT NULL
             FROM maps m",
            [],
            |r| {
                let (author_time, stars, karma, last_at) = (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
                Ok((
                    r.get(0)?,
                    MapFacts { author_time, stars, karma, last_at, rpg_read: r.get(5)?, numbered: r.get(6)? },
                ))
            },
        )
        .into_iter()
        .collect()
    }

    /// When a visit that is not over yet began.
    pub fn visit(&self, server: &str, login: &str, since: i64) -> Option<i64> {
        self.one(
            "SELECT v.joined_at FROM visits v JOIN players p ON p.id = v.player_id JOIN servers s ON s.id = v.server_id
             WHERE s.key = ?1 AND p.login = ?2 AND v.left_at >= ?3 ORDER BY v.joined_at DESC LIMIT 1",
            params![server, login, since],
            |r| r.get(0),
        )
    }

    /// Seconds each player drove on a track since then, rather too many than too
    /// few, and when that was last saved.
    pub fn driven_since(&self, server: &str, uid: &str, since: i64) -> Vec<(String, i64, i64)> {
        self.list(
            "SELECT p.login, sum(min(v.driving, v.left_at - max(v.joined_at, ?3), coalesce(t.seconds, 0))), max(v.left_at)
             FROM visits v JOIN servers s ON s.id = v.server_id JOIN players p ON p.id = v.player_id
             LEFT JOIN maps m ON m.uid = ?2
             LEFT JOIN play_time t ON t.map_id = m.id AND t.player_id = v.player_id AND t.mode = 1
             WHERE s.key = ?1 AND v.left_at > ?3 GROUP BY v.player_id",
            params![server, uid, since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    /// Everybody who spent time here.
    /// On the tracks of a server, or on all.
    pub fn active_players(&self, server: Option<&str>) -> Vec<ActivePlayer> {
        self.list(
            "SELECT p.login, p.nickname, sum(t.seconds) FILTER (WHERE t.mode = 1), sum(t.seconds) FILTER (WHERE t.mode = 2)
             FROM play_time t JOIN players p ON p.id = t.player_id JOIN maps m ON m.id = t.map_id
             WHERE ?1 IS NULL OR m.uid IN (SELECT uid FROM server_maps WHERE server_id = (SELECT id FROM servers WHERE key = ?1))
             GROUP BY p.id",
            [server],
            |r| {
                let seconds = |i| r.get::<_, Option<i64>>(i).map(Option::unwrap_or_default);
                let spent = Spent { driving: seconds(2)?, watching: seconds(3)? };
                Ok(ActivePlayer { login: r.get(0)?, nickname: r.get(1)?, spent })
            },
        )
    }

    /// How many times one player or everybody, by account, came to a server or to all, and
    /// when the last one under Warden began.
    pub fn visits(&self, login: Option<&str>, server: Option<&str>) -> HashMap<String, (usize, i64)> {
        self.list(
            &format!(
                "SELECT p.login, sum(v.visits), max(v.joined_at)
                 FROM (SELECT server_id, player_id, 1 AS visits, joined_at FROM visits
                       UNION ALL SELECT server_id, player_id, visits, 0 FROM visits_before) v
                 JOIN players p ON p.id = v.player_id
                 WHERE (?1 IS NULL OR p.id IN {OF_PLAYER})
                   AND (?2 IS NULL OR v.server_id = (SELECT id FROM servers WHERE key = ?2))
                 GROUP BY p.id"
            ),
            [login, server],
            |r| Ok((r.get(0)?, (r.get::<_, i64>(1)? as usize, r.get(2)?))),
        )
        .into_iter()
        .collect()
    }

    /// The maps one player or everybody drove on most, of a server or of all.
    pub fn maps_played(&self, login: Option<&str>, server: Option<&str>, limit: usize) -> Vec<Played> {
        self.list(
            &format!(
                "SELECT m.uid, m.name, coalesce(sum(t.seconds) FILTER (WHERE t.mode = 1), 0) AS driving,
                        coalesce(sum(t.seconds) FILTER (WHERE t.mode = 2), 0) AS watching,
                        count(*) FILTER (WHERE t.mode = 1), max(t.last_at)
                 FROM play_time t JOIN maps m ON m.id = t.map_id
                 WHERE (?1 IS NULL OR t.player_id IN {OF_PLAYER}) AND (?3 IS NULL
                        OR m.uid IN (SELECT uid FROM server_maps WHERE server_id = (SELECT id FROM servers WHERE key = ?3)))
                 GROUP BY m.id ORDER BY driving DESC, watching DESC LIMIT ?2"
            ),
            params![login, i64::try_from(limit).unwrap_or(i64::MAX), server],
            |r| {
                Ok(Played {
                    uid: r.get(0)?,
                    name: r.get(1)?,
                    spent: Spent { driving: r.get(2)?, watching: r.get(3)? },
                    players: r.get(4)?,
                    last_at: r.get(5)?,
                })
            },
        )
    }

    /// The last tracks of the week on a server, the newest first.
    pub fn weekly_tracks(&self, server: &str, limit: usize) -> Vec<WeeklyTrack> {
        self.list(
            "SELECT w.week, m.uid, m.name, p.login, f.time FROM weekly_tracks w JOIN servers s ON s.id = w.server_id
             JOIN maps m ON m.id = w.map_id
             LEFT JOIN weekly_places f ON f.server_id = w.server_id AND f.week = w.week AND f.place = 1
             LEFT JOIN players p ON p.id = f.player_id
             WHERE s.key = ?1 ORDER BY w.week DESC LIMIT ?2",
            params![server, limit as i64],
            |r| {
                let winner = r.get::<_, Option<String>>(3)?.zip(r.get(4)?);
                Ok(WeeklyTrack { week: r.get(0)?, uid: r.get(1)?, name: r.get(2)?, winner })
            },
        )
    }

    /// The first ones of a week that is over, by their nickname, with their time.
    pub fn weekly_places(&self, server: &str, week: i64) -> Vec<(String, u32)> {
        self.list(
            "SELECT p.nickname, w.time FROM weekly_places w JOIN players p ON p.id = w.player_id
             JOIN servers s ON s.id = w.server_id WHERE s.key = ?1 AND w.week = ?2 ORDER BY w.place",
            params![server, week],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// The number of a map on TMX, whether tmrpg.com has it, and in which ranking.
    pub fn numbers(&self, uid: &str) -> Option<(i64, bool, Option<Ranking>)> {
        let sql = "SELECT tmx_id, on_tmrpg IS 1, part FROM maps WHERE uid = ?1 AND tmx_id > 0";
        self.one(sql, [uid], |r| {
            let part = r.get::<_, Option<String>>(2)?.as_deref().and_then(Ranking::from_key);
            Ok((r.get(0)?, r.get(1)?, part))
        })
    }

    /// How often each player was first, second and third of a week, the best first.
    pub fn weekly_podiums(&self, server: &str) -> Vec<(String, [usize; 3])> {
        self.list(
            "SELECT p.login, sum(w.place = 1), sum(w.place = 2), sum(w.place = 3)
             FROM weekly_places w JOIN players p ON p.id = w.player_id JOIN servers s ON s.id = w.server_id
             WHERE s.key = ?1 GROUP BY p.id ORDER BY 2 DESC, 3 DESC, 4 DESC, min(w.week)",
            params![server],
            |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?, r.get(3)?])),
        )
    }

    /// The oldest prize that nobody tried to pay yet.
    pub fn due_prize(&self, server: &str) -> Option<Prize> {
        self.one(
            "SELECT w.week, w.place, p.login, w.coppers FROM weekly_places w JOIN players p ON p.id = w.player_id
             JOIN servers s ON s.id = w.server_id
             WHERE s.key = ?1 AND w.state = 'due' AND w.coppers > 0 ORDER BY w.week, w.place LIMIT 1",
            params![server],
            |r| Ok(Prize { week: r.get(0)?, place: r.get(1)?, login: r.get(2)?, coppers: r.get(3)? }),
        )
    }

    /// The prizes that somebody has to pay by hand, or to look at, the oldest first.
    pub fn open_prizes(&self, server: &str) -> Vec<OpenPrize> {
        let found = self.list(
            "SELECT w.week, w.place, p.login, w.coppers, w.state = 'sent' FROM weekly_places w
             JOIN players p ON p.id = w.player_id JOIN servers s ON s.id = w.server_id
             WHERE s.key = ?1 AND w.state IN ('sent', 'failed') AND w.coppers > 0 ORDER BY w.week, w.place",
            params![server],
            |r| {
                let prize = Prize { week: r.get(0)?, place: r.get(1)?, login: r.get(2)?, coppers: r.get(3)? };
                Ok(OpenPrize { prize, unclear: r.get(4)?, why: String::new() })
            },
        );
        let why = |p: &Prize| self.setting(server, &why_not_paid(p.week, p.place)).unwrap_or_default();
        found.into_iter().map(|open| OpenPrize { why: why(&open.prize), ..open }).collect()
    }

    pub fn prize_state(&self, server: &str, week: i64, place: usize) -> Option<String> {
        self.one(
            "SELECT w.state FROM weekly_places w JOIN servers s ON s.id = w.server_id
             WHERE s.key = ?1 AND w.week = ?2 AND w.place = ?3",
            params![server, week, place as i64],
            |r| r.get::<_, Option<String>>(0),
        )?
    }

    /// Coppers that left, or may have left, for the prizes of a week.
    pub fn prizes_sent(&self, server: &str, week: i64) -> u32 {
        let sum = self.one(
            "SELECT total(w.coppers) FROM weekly_places w JOIN servers s ON s.id = w.server_id
             WHERE s.key = ?1 AND w.week = ?2 AND w.state IN ('sent', 'paid')",
            params![server, week],
            |r| r.get::<_, f64>(0),
        );
        // Without an answer, nothing may be sent.
        sum.map_or(u32::MAX, |n| n as u32)
    }

    /// Bills since then whose end is not known.
    pub fn open_bills(&self, server: &str, since: i64) -> Vec<Bill> {
        self.list(
            "SELECT b.bill, p.login, b.coppers, b.at FROM bills b JOIN players p ON p.id = b.player_id
             JOIN servers s ON s.id = b.server_id WHERE s.key = ?1 AND b.at > ?2 ORDER BY b.at",
            params![server, since],
            |r| Ok(Bill { id: r.get(0)?, login: r.get(1)?, coppers: r.get(2)?, at: r.get(3)? }),
        )
    }

    /// Who gave the most coppers, to any of the servers.
    pub fn donators(&self, limit: usize) -> Vec<(String, i64)> {
        self.list(
            "SELECT p.login, sum(d.coppers) FROM donations d JOIN players p ON p.id = d.player_id
             GROUP BY p.id ORDER BY 2 DESC, min(d.at) LIMIT ?1",
            params![limit as i64],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// The best time of each player on a map in the week of this Monday, the fastest first.
    pub fn weekly_times(&self, uid: &str, monday: i64) -> Vec<Record> {
        self.list(
            // With the same time, the first who drove it is before the other.
            "SELECT p.login, p.nickname, b.time, b.finished_at FROM (
                 SELECT player_id, time, finished_at,
                     row_number() OVER (PARTITION BY player_id ORDER BY time, finished_at) AS n
                 FROM runs WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)
                   AND CAST(strftime('%s', finished_at, 'unixepoch', 'localtime') AS INTEGER)
                       BETWEEN ?2 * 86400 AND (?2 + 7) * 86400 - 1
             ) b JOIN players p ON p.id = b.player_id WHERE b.n = 1 ORDER BY 3, 4, p.id",
            params![uid, monday],
            |r| {
                Ok(Record {
                    login: r.get(0)?,
                    nickname: r.get(1)?,
                    time: r.get(2)?,
                    set_at: r.get(3)?,
                    checkpoints: Vec::new(),
                })
            },
        )
    }

    /// The ranks of all players on all maps, the best of their accounts. On tmrpg.com, only of those who came here.
    pub fn placings(&self, rpg: bool) -> Arc<Vec<Placing>> {
        // Another one after each change by the thread that writes.
        let version = self.one("PRAGMA data_version", [], |r| r.get(0)).unwrap_or(-1);
        let mut kept = self.placings[usize::from(rpg)].borrow_mut();
        if let Some((_, placings)) = kept.as_ref().filter(|(of, _)| *of == version && version >= 0) {
            return placings.clone();
        }
        let placings = Arc::new(self.read_placings(rpg));
        *kept = Some((version, placings.clone()));
        placings
    }

    fn read_placings(&self, rpg: bool) -> Vec<Placing> {
        let sql = if rpg {
            // Most of those ranked never came here: starts from the few who did.
            "SELECT m.uid, p.login, p.nickname, r.rank FROM players p
             CROSS JOIN rpg_ranks r ON r.login = p.login JOIN maps m ON m.id = r.map_id"
        } else {
            "SELECT m.uid, p.login, p.nickname,
                    row_number() OVER (PARTITION BY r.map_id ORDER BY r.time, r.set_at, r.player_id)
             FROM best_records r JOIN players p ON p.id = r.player_id JOIN maps m ON m.id = r.map_id"
        };
        let mut placings = self.list(sql, [], |r| {
            let rank = r.get::<_, i64>(3)?.max(1) as usize;
            Ok(Placing { uid: r.get(0)?, login: r.get(1)?, nickname: r.get(2)?, rank })
        });
        let accounts = self.accounts();
        if !accounts.is_empty() {
            for p in &mut placings {
                let main = accounts.main(&p.login);
                if main != p.login {
                    (p.nickname, p.login) = (self.player(main).map_or(p.nickname.clone(), |m| m.nickname), main.into());
                }
            }
            // On tmrpg.com, each account has its place.
            placings.sort_by_key(|p| p.rank);
            let mut seen = HashSet::new();
            placings.retain(|p| seen.insert((p.uid.clone(), p.login.clone())));
        }
        placings
    }

    /// Everybody on a ranking of tmrpg.com, best first.
    pub fn ranking(&self, game: Ranking) -> Vec<Ranked> {
        let sql = "SELECT login, nickname, points, average, finished, first, second, third FROM site_ranking
                   WHERE game = ?1 ORDER BY place";
        self.list(sql, [game.key()], |r| {
            Ok(Ranked {
                login: r.get(0)?,
                nickname: r.get(1)?,
                points: r.get(2)?,
                average: r.get(3)?,
                finished: r.get(4)?,
                medals: match (r.get(5)?, r.get(6)?, r.get(7)?) {
                    (Some(first), Some(second), Some(third)) => Some([first, second, third]),
                    _ => None,
                },
            })
        })
    }

    pub fn has_ranking(&self, game: Ranking) -> bool {
        self.one("SELECT 1 FROM site_ranking WHERE game = ?1 LIMIT 1", [game.key()], |_| Ok(())).is_some()
    }

    /// Place and points of a player on it.
    pub fn ranked(&self, game: Ranking, login: &str) -> Option<(i64, i64)> {
        let sql = format!(
            "SELECT place, points FROM site_ranking WHERE game = ?2
             AND login IN (SELECT ?1 UNION SELECT login FROM players WHERE id IN {OF_PLAYER}) ORDER BY place"
        );
        self.one(&sql, [login, game.key()], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// When it was last asked for.
    pub fn ranking_asked(&self, game: Ranking) -> i64 {
        self.one("SELECT at FROM site_ranking_asked WHERE game = ?1", [game.key()], |r| r.get(0)).unwrap_or(0)
    }

    /// Until when tmrpg.com is left alone in the background, after a refusal.
    pub fn site_rest(&self) -> i64 {
        self.one("SELECT until FROM site_rest", [], |r| r.get(0)).unwrap_or(0)
    }

    /// Until when TMX is only asked for what somebody wants, after a refusal.
    pub fn tmx_rest(&self) -> i64 {
        self.one("SELECT until FROM tmx_rest", [], |r| r.get(0)).unwrap_or(0)
    }

    /// The replays of this map that a site told about, and those asked for since then, with
    /// whether it answered.
    pub fn replays_asked(&self, uid: &str, since: i64) -> Vec<((ReplaySite, String, u32), bool)> {
        let sql = "SELECT a.site, a.login, a.time, a.answered FROM replays_asked a JOIN maps m ON m.id = a.map_id
                   WHERE m.uid = ?1 AND (a.answered OR a.at > ?2)";
        let read = |r: &Row| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?));
        let asked = self.list(sql, params![uid, since], read).into_iter();
        asked.filter_map(|(site, login, time, told)| Some(((ReplaySite::named(&site)?, login, time), told))).collect()
    }

    /// How many replays were asked for since then on all servers, and when the last one was.
    pub fn replays_asked_since(&self, site: ReplaySite, since: i64) -> (usize, i64) {
        let sql = "SELECT count(*), ifnull(max(at), 0) FROM replays_asked WHERE site = ?1 AND at > ?2";
        self.one(sql, params![site.name(), since], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or_default()
    }

    /// When the last replay was asked for, if a site had none of the last `count` asked for since then.
    pub fn replays_missing(&self, site: ReplaySite, count: usize, since: i64) -> Option<i64> {
        let sql = "SELECT max(at) FROM (SELECT at, answered FROM replays_asked
                   WHERE site = ?1 AND at > ?2 AND answered <> 0 ORDER BY at DESC LIMIT ?3)
                   HAVING count(*) = ?3 AND min(answered) = 2";
        self.one(sql, params![site.name(), since, count as i64], |r| r.get(0))
    }

    pub fn activity_asked(&self, game: Ranking) -> i64 {
        self.one("SELECT at FROM site_activity_asked WHERE game = ?1", [game.key()], |r| r.get(0)).unwrap_or(0)
    }

    /// Every map, with when its ranks were read.
    pub fn ranks_read(&self) -> Vec<RanksRead> {
        self.list("SELECT uid, name, tmx_id, coalesce(ranks_at, 0) FROM maps", [], |r| {
            Ok(RanksRead { uid: r.get(0)?, name: r.get(1)?, tmx_id: r.get(2)?, at: r.get(3)? })
        })
    }

    /// Where the ranks were read the longest ago. With one star only the first ten
    /// places count, which the latest records already tell.
    pub fn oldest_ranks(&self) -> Vec<String> {
        let sql = "SELECT uid FROM maps WHERE on_tmrpg = 1 AND stars IS NOT 1 ORDER BY ranks_at, id LIMIT 50";
        self.list(sql, [], |r| r.get(0))
    }

    /// Every map of tmrpg.com, with its number on TMX.
    pub fn numbered_maps(&self) -> Vec<Numbered> {
        self.list("SELECT uid, name, tmx_id FROM maps WHERE on_tmrpg = 1", [], |r| {
            Ok(Numbered { uid: r.get(0)?, name: r.get(1)?, tmx_id: r.get(2)? })
        })
    }

    /// When the page of a player on tmrpg.com was last asked for.
    pub fn page_asked(&self, game: Ranking, login: &str) -> i64 {
        let sql = "SELECT asked_at FROM site_pages WHERE game = ?1 AND login = ?2";
        self.one(sql, [game.key(), login], |r| r.get(0)).unwrap_or(0)
    }

    /// The next of the `top` first players of these rankings whose page was not read since then, and not
    /// asked for since `tried`.
    pub fn next_top_page(&self, games: &[Ranking], top: u32, since: i64, tried: i64) -> Option<(Ranking, String)> {
        let next = |&game: &Ranking| {
            self.one(
                "SELECT coalesce(p.read_at, 0), r.place, r.login FROM site_ranking r
                 LEFT JOIN site_pages p ON p.game = r.game AND p.login = r.login
                 WHERE r.game = ?1 AND r.place <= ?2 AND coalesce(p.read_at, 0) < ?3 AND coalesce(p.asked_at, 0) < ?4
                 ORDER BY 1, 2 LIMIT 1",
                params![game.key(), top, since, tried],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, game, r.get::<_, String>(2)?)),
            )
        };
        games.iter().filter_map(next).min().map(|(_, _, game, login)| (game, login))
    }

    pub fn pages_asked_since(&self, since: i64) -> usize {
        let sql = "SELECT count(*) FROM site_pages WHERE asked_at > ?1";
        self.one(sql, [since], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize
    }

    /// How many maps a player finished, and how often in all.
    pub fn finishes(&self, login: &str, server: Option<&str>) -> (i64, i64) {
        self.one(
            &format!(
                "SELECT count(DISTINCT map_id), count(*) FROM runs WHERE player_id IN {OF_PLAYER}
                 AND (?2 IS NULL OR map_id IN (SELECT m.id FROM server_maps s JOIN maps m ON m.uid = s.uid
                                               WHERE s.server_id = (SELECT id FROM servers WHERE key = ?2)))"
            ),
            params![login, server],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_default()
    }

    /// Seconds everybody spent on a map, and when somebody last drove on it.
    pub fn time_on_map(&self, uid: &str) -> (Spent, Option<i64>) {
        self.one(
            "SELECT coalesce(sum(t.seconds) FILTER (WHERE t.mode = 1), 0),
                    coalesce(sum(t.seconds) FILTER (WHERE t.mode = 2), 0), max(t.last_at) FILTER (WHERE t.mode = 1)
             FROM play_time t JOIN maps m ON m.id = t.map_id WHERE m.uid = ?1",
            [uid],
            |r| Ok((Spent { driving: r.get(0)?, watching: r.get(1)? }, r.get(2)?)),
        )
        .unwrap_or_default()
    }

    /// Seconds this player spent on a map, and how often they finished it.
    pub fn player_on_map(&self, uid: &str, login: &str) -> (Spent, i64) {
        self.one(
            &format!(
                "SELECT (SELECT coalesce(sum(seconds), 0) FROM play_time WHERE map_id = m.id AND player_id IN {OF_PLAYER} AND mode = 1),
                        (SELECT coalesce(sum(seconds), 0) FROM play_time WHERE map_id = m.id AND player_id IN {OF_PLAYER} AND mode = 2),
                        (SELECT count(*) FROM runs WHERE map_id = m.id AND player_id IN {OF_PLAYER})
                 FROM maps m WHERE m.uid = ?2"
            ),
            [login, uid],
            |r| Ok((Spent { driving: r.get(0)?, watching: r.get(1)? }, r.get(2)?)),
        )
        .unwrap_or_default()
    }

    /// The last finished runs on a map, oldest first: who, when it ended, and its checkpoints.
    pub fn last_runs(&self, uid: &str, count: usize) -> Vec<(String, i64, Vec<u32>)> {
        let mut runs = self.list(
            "SELECT p.login, r.finished_at, r.checkpoints FROM runs r JOIN players p ON p.id = r.player_id
             WHERE r.map_id = (SELECT id FROM maps WHERE uid = ?1) AND r.checkpoints <> x''
             ORDER BY r.finished_at DESC, r.id DESC LIMIT ?2",
            params![uid, count as i64],
            |r| Ok((r.get(0)?, r.get(1)?, unpack(&r.get::<_, Vec<u8>>(2)?))),
        );
        runs.reverse();
        runs
    }

    /// Everything known about the sections of a map.
    pub fn drives(&self, uid: &str) -> Drives {
        let mut places = HashMap::new();
        let mut drives = Drives::default();
        let people = self.list(
            "SELECT id, login, nickname FROM players WHERE id IN (
                SELECT player_id FROM runs WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)
                UNION SELECT player_id FROM attempts WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)
                UNION SELECT player_id FROM sections WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)
             ) ORDER BY id",
            [uid],
            |r| Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?))),
        );
        for (id, person) in people {
            places.insert(id, drives.people.len());
            drives.people.push(person);
        }
        let who = |id: i64| places.get(&id).copied();
        drives.runs = self
            .list(
                "SELECT player_id, finished_at, checkpoints FROM runs
                 WHERE map_id = (SELECT id FROM maps WHERE uid = ?1) AND checkpoints <> x''
                 UNION ALL SELECT player_id, ended_at, checkpoints FROM attempts
                 WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)",
                [uid],
                |r| Ok((r.get(0)?, r.get(1)?, unpack(&r.get::<_, Vec<u8>>(2)?))),
            )
            .into_iter()
            .filter_map(|(id, at, checkpoints)| Some(Driven { who: who(id)?, at, checkpoints }))
            .collect();
        let times = |sql| {
            self.list(sql, [uid], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as usize, r.get(2)?, r.get(3)?)))
                .into_iter()
                .filter_map(|(id, section, time, choice): (_, _, u32, i64)| Some((who(id)?, section, time, choice)))
        };
        drives.alone = times(
            "SELECT player_id, section, time, 1 FROM sections WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)",
        )
        .map(|(who, section, time, _)| (section, time, who))
        .collect();
        drives.choices = times(
            "SELECT player_id, section, time, kept + 2 * (decided_by = login) FROM section_choices
             JOIN players ON id = player_id WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)",
        )
        .map(|(who, section, time, choice)| {
            ((who, section, time), Choice { kept: choice & 1 == 1, own: choice & 2 == 2 })
        })
        .collect();
        drives.places = self
            .list(
                "SELECT player_id, section, time, from_gate, to_gate FROM section_places
                 WHERE map_id = (SELECT id FROM maps WHERE uid = ?1)",
                [uid],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as usize, r.get(2)?, (r.get(3)?, r.get(4)?))),
            )
            .into_iter()
            .filter_map(|(id, section, time, place)| Some(((who(id)?, section, time), place)))
            .collect();
        drives.since =
            self.one("SELECT sections_since FROM maps WHERE uid = ?1", [uid], |r| r.get(0)).unwrap_or_default();
        let routes: Vec<(Vec<u8>, u32)> = self.list(
            "SELECT gates, time FROM routes WHERE map_id = (SELECT id FROM maps WHERE uid = ?1) ORDER BY number",
            [uid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        );
        for (gates, time) in routes {
            drives.know_route(&unpack_gates(&gates), time);
        }
        drives
    }

    /// Deliveries that may be tried now, oldest first.
    pub fn deliveries(&self, server: &str, service: &str, now: i64) -> Vec<OutboxItem> {
        self.list(
            "SELECT o.id, o.payload, o.attempts, o.created_at FROM outbox o JOIN servers s ON s.id = o.server_id
             WHERE s.key = ?1 AND o.service = ?2 AND o.given_up = 0 AND o.not_before <= ?3 ORDER BY o.id LIMIT 100",
            params![server, service, now],
            |r| Ok(OutboxItem { id: r.get(0)?, payload: r.get(1)?, attempts: r.get(2)?, created_at: r.get(3)? }),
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
