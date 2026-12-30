//! What the page shows, read from the database of Warden. Nothing is ever
//! written there. Each page opens the database again, so that Warden may be
//! stopped, updated and started at any time.

use crate::nick;
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, functions::FunctionFlags, params_from_iter, types::Value};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::Duration,
};

pub const KINDS: [(&str, &str); 6] = [
    ("command", "Commands"),
    ("admin", "Admin"),
    ("player", "Players"),
    ("vote", "Votes"),
    ("track", "Tracks"),
    ("warden", "Warden"),
];
pub const SHOWN: usize = 100;
/// Unread messages are not counted further.
pub const UNREAD: i64 = 100;
/// Warden confirms the live state more often than that.
const STALE: i64 = 90;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub server: String,
    pub kinds: Vec<&'static str>,
    pub player: String,
    pub failed: bool,
    pub words: String,
    pub logs_before: i64,
    pub chat_before: i64,
    /// The server whose chat and tracks show.
    pub room: i64,
    /// A track or a player looked for.
    pub find: String,
    /// Tracks before the ones shown.
    pub skip: i64,
    /// The last message read in each chat.
    pub seen: HashMap<i64, i64>,
}

#[derive(Debug, PartialEq)]
pub enum State {
    Online,
    /// Warden runs but the game server does not answer.
    Unreachable,
    /// Warden itself says nothing any more, since then.
    Silent(String),
    /// This version of Warden does not tell.
    Unknown,
}

#[derive(Debug)]
pub struct Server {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub state: State,
    pub track: Option<Track>,
    /// Seconds.
    pub track_for: i64,
    /// Seconds until the track ends, when Warden says so.
    pub time_left: Option<i64>,
    pub max_players: i64,
    pub players: Vec<Player>,
    pub queue: Vec<Queued>,
}

#[derive(Debug)]
pub struct Track {
    pub name: String,
    pub author: String,
    pub checkpoints: Option<i64>,
    /// On tmrpg.com, when Warden knows it.
    pub page: Option<String>,
}

#[derive(Debug)]
pub struct Player {
    pub login: String,
    pub nickname: String,
    pub spectator: bool,
    pub checkpoint: i64,
    /// Seconds.
    pub here_for: i64,
}

#[derive(Debug)]
pub struct Queued {
    pub uid: String,
    pub track: String,
    pub by: String,
}

#[derive(Debug)]
pub struct Line {
    pub id: i64,
    pub day: String,
    pub time: String,
    /// Key of the server, empty for Warden itself.
    pub server: String,
    pub login: String,
    pub nickname: String,
    pub text: String,
    pub failure: String,
}

#[derive(Debug, Default)]
pub struct Lines {
    pub lines: Vec<Line>,
    pub more: bool,
}

/// The chat of one server.
#[derive(Debug)]
pub struct Room {
    pub server: i64,
    /// Its last message, 0 without any.
    pub newest: i64,
    pub unread: i64,
}

#[derive(Debug, Default)]
pub struct Chat {
    pub rooms: Vec<Room>,
    /// The server of the lines.
    pub room: i64,
    /// Oldest first.
    pub lines: Lines,
}

/// The tracks of one server.
#[derive(Debug, Default)]
pub struct Tracks {
    pub room: i64,
    pub tracks: Vec<Listed>,
    /// With the words looked for.
    pub count: i64,
}

#[derive(Debug)]
pub struct Listed {
    pub uid: String,
    pub name: String,
    pub author: String,
    pub now: bool,
    pub queued: bool,
}

#[derive(Debug, Default)]
pub struct People {
    pub chosen: Option<Person>,
    /// Those looked for, or the last ones seen.
    pub found: Vec<Person>,
    pub banned: Vec<Person>,
    pub muted: Vec<Person>,
    pub moderators: Vec<Person>,
    pub friends: Vec<Person>,
}

#[derive(Debug, Clone)]
pub struct Person {
    pub login: String,
    pub nickname: String,
    pub first_seen: String,
    pub last_seen: String,
    /// 1 friend, 2 moderator. The dashboard does not know the master admins.
    pub rank: i64,
    /// Place and points on the rankings of tmrpg.com, for the player looked at.
    pub points: Vec<(&'static str, Option<(i64, i64)>)>,
    pub ban: Option<Ban>,
    /// By whom.
    pub muted: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Ban {
    /// `None` for ever.
    pub until: Option<String>,
    pub reason: String,
    pub by: String,
}

/// A prize of the week that Warden did not pay, or perhaps not.
#[derive(Debug)]
pub struct Prize {
    /// Key and name of the server.
    pub key: String,
    pub server: String,
    /// What Warden calls it.
    pub what: String,
    /// The Monday of its week.
    pub week: String,
    pub place: i64,
    pub login: String,
    pub nickname: String,
    pub coppers: i64,
    /// It may have been paid.
    pub unclear: bool,
    pub why: String,
}

/// What the middle of the page shows instead of the logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Logs,
    Tracks,
    People,
}

#[derive(Debug)]
pub struct Page {
    pub servers: Vec<Server>,
    pub logs: Lines,
    /// `None` when this version of Warden does not keep the chat.
    pub chat: Option<Chat>,
    /// Read only for the part that shows. `None` too when this version of
    /// Warden does not tell its tracks.
    pub tracks: Option<Tracks>,
    pub people: Option<People>,
    /// To pay by hand, the oldest first.
    pub prizes: Vec<Prize>,
    /// Nickname of the player in the filter.
    pub player: String,
}

fn open(path: &Path) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
    let shown = path.to_str().context("the path of the database is not valid text")?;
    let name = shown.replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    // Without this file Warden is stopped and nothing changes the database.
    // SQLite would want to create the file, which this program may not do.
    let alone = if Path::new(&wal).exists() { "" } else { "&immutable=1" };
    let db = Connection::open_with_flags(format!("file:{name}?mode=ro{alone}"), flags)?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.create_scalar_function(
        "searchable",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |c| Ok(nick::searchable(&c.get::<String>(0)?)),
    )?;
    // One moment of the database for the whole page.
    db.execute_batch("BEGIN")?;
    Ok(db)
}

pub fn read(path: &Path, filter: &Filter, part: Part) -> Result<Page> {
    let db = open(path).context("the database of Warden cannot be opened")?;
    let player = match filter.player.as_str() {
        "" => String::new(),
        login => db
            .query_row("SELECT nickname FROM players WHERE login = ?1 COLLATE NOCASE", [login], |r| r.get(0))
            .ok()
            .filter(|name: &String| !name.is_empty())
            .unwrap_or_else(|| login.to_owned()),
    };
    let servers = servers(&db).context("the servers cannot be read")?;
    Ok(Page {
        logs: logs(&db, filter, &servers).context("the logs cannot be read")?,
        chat: if has(&db, "chat")? {
            Some(chat(&db, filter, &servers).context("the chat cannot be read")?)
        } else {
            None
        },
        tracks: if part == Part::Tracks && has(&db, "server_maps")? {
            Some(tracks(&db, filter, &servers).context("the tracks cannot be read")?)
        } else {
            None
        },
        people: if part == Part::People {
            Some(people(&db, filter).context("the players cannot be read")?)
        } else {
            None
        },
        prizes: prizes(&db, &servers).context("the prizes cannot be read")?,
        servers,
        player,
    })
}

/// Those that somebody ticked in `/chars`, on any server.
pub fn characters(path: &Path) -> Result<HashSet<char>> {
    let db = open(path).context("the database of Warden cannot be opened")?;
    if !has(&db, "settings")? {
        return Ok(HashSet::new());
    }
    let mut lists = db.prepare("SELECT value FROM settings WHERE name = 'characters'")?;
    let lists = lists.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(lists.iter().flat_map(|l| l.chars()).filter(|c| !c.is_whitespace() && !c.is_control()).collect())
}

fn has(db: &Connection, table: &str) -> Result<bool> {
    let sql = "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1";
    Ok(db.query_row(sql, [table], |r| r.get::<_, i64>(0))? > 0)
}

fn servers(db: &Connection) -> Result<Vec<Server>> {
    let live = has(db, "live_servers")? && has(db, "live_players")?;
    let mut known = db.prepare("SELECT id, key FROM servers ORDER BY id")?;
    let known =
        known.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, String)>>>()?;
    let mut servers = Vec::new();
    for (id, key) in known {
        let mut server = Server {
            id,
            name: key.clone(),
            key,
            state: State::Unknown,
            track: None,
            track_for: 0,
            time_left: None,
            max_players: 0,
            players: Vec::new(),
            queue: queue(db, id)?,
        };
        if live {
            read_live(db, id, &mut server)?;
        }
        servers.push(server);
    }
    Ok(servers)
}

fn read_live(db: &Connection, id: i64, server: &mut Server) -> Result<()> {
    let mut sql = db.prepare(
        "SELECT l.name, l.connected, l.max_players, unixepoch() - l.map_since, unixepoch() - l.updated_at,
            strftime('%d/%m %H:%M', l.updated_at, 'unixepoch', 'localtime'), l.map_uid, m.name, m.author, m.checkpoints
         FROM live_servers l LEFT JOIN maps m ON m.uid = l.map_uid WHERE l.server_id = ?1",
    )?;
    let mut rows = sql.query([id])?;
    let Some(r) = rows.next()? else { return Ok(()) };
    let name: String = r.get(0)?;
    if !nick::plain(&name).trim().is_empty() {
        server.name = name;
    }
    server.max_players = r.get(2)?;
    server.state = if r.get::<_, i64>(4)? > STALE {
        State::Silent(r.get(5)?)
    } else if r.get(1)? {
        State::Online
    } else {
        State::Unreachable
    };
    if server.state != State::Online {
        return Ok(());
    }
    let uid: String = r.get(6)?;
    if !uid.is_empty() {
        server.track_for = r.get(3)?;
        server.time_left = time_left(db, id, &uid)?;
        let page = track_page(db, id, &uid)?;
        server.track = Some(Track {
            name: r.get::<_, Option<String>>(7)?.filter(|n| !n.is_empty()).unwrap_or(uid),
            author: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
            checkpoints: r.get(9)?,
            page,
        });
    }
    let mut sql = db.prepare(
        "SELECT p.login, p.nickname, p.spectator, unixepoch() - p.joined_at, coalesce(length(r.checkpoints) / 4, 0)
         FROM live_players p
         LEFT JOIN live_servers s ON s.server_id = p.server_id
         LEFT JOIN live_runs r ON r.server_id = p.server_id AND r.login = p.login AND r.map_uid = s.map_uid
         WHERE p.server_id = ?1 ORDER BY p.spectator, 5 DESC, p.joined_at",
    )?;
    let players = sql.query_map([id], |r| {
        Ok(Player {
            login: r.get(0)?,
            nickname: r.get(1)?,
            spectator: r.get(2)?,
            here_for: r.get(3)?,
            checkpoint: r.get(4)?,
        })
    })?;
    server.players = players.collect::<rusqlite::Result<_>>()?;
    Ok(())
}

/// Warden keeps the page of a track with the track it is for.
fn track_page(db: &Connection, id: i64, uid: &str) -> Result<Option<String>> {
    if !has(db, "settings")? {
        return Ok(None);
    }
    let sql = "SELECT value FROM settings WHERE server_id = ?1 AND name = 'track page'";
    let kept = db.query_row(sql, [id], |r| r.get::<_, String>(0)).optional()?;
    let page = kept.and_then(|value| {
        let (of, page) = value.split_once(' ')?;
        (of == uid && page.starts_with("http://tmrpg.com/")).then(|| page.to_owned())
    });
    Ok(page)
}

/// Warden keeps the end of a track with the track it is for.
fn time_left(db: &Connection, id: i64, uid: &str) -> Result<Option<i64>> {
    if !has(db, "settings")? {
        return Ok(None);
    }
    let sql = "SELECT value, unixepoch() FROM settings WHERE server_id = ?1 AND name = 'track ends'";
    let kept = db.query_row(sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional()?;
    let left = kept.and_then(|(value, now)| {
        let (at, _) = value.split_once(' ').filter(|(_, of)| *of == uid)?;
        Some(at.parse::<i64>().ok()? - now)
    });
    Ok(left.filter(|left| *left > 0))
}

/// Warden says why in a setting. Without it, the game has not answered yet.
fn prizes(db: &Connection, servers: &[Server]) -> Result<Vec<Prize>> {
    if !has(db, "weekly_places")? {
        return Ok(Vec::new());
    }
    let mut sql = db.prepare(
        "SELECT w.server_id, w.week || '-' || w.place, strftime('%d/%m/%Y', w.week * 86400, 'unixepoch'), w.place,
            p.login, p.nickname, w.coppers, w.state = 'sent', t.value
         FROM weekly_places w JOIN players p ON p.id = w.player_id
         JOIN settings t ON t.server_id = w.server_id AND t.name = 'prize ' || w.week || ' ' || w.place
         WHERE w.state IN ('sent', 'failed') ORDER BY w.week, w.server_id, w.place",
    )?;
    let prizes = sql.query_map([], |r| {
        let id: i64 = r.get(0)?;
        let server = servers.iter().find(|s| s.id == id);
        Ok(Prize {
            key: server.map_or_else(String::new, |s| s.key.clone()),
            server: server.map_or_else(String::new, |s| s.name.clone()),
            what: r.get(1)?,
            week: r.get(2)?,
            place: r.get(3)?,
            login: r.get(4)?,
            nickname: r.get(5)?,
            coppers: r.get(6)?,
            unclear: r.get(7)?,
            why: r.get(8)?,
        })
    })?;
    Ok(prizes.collect::<rusqlite::Result<_>>()?)
}

fn queue(db: &Connection, id: i64) -> Result<Vec<Queued>> {
    let mut sql = db.prepare(
        "SELECT coalesce(nullif(m.name, ''), q.uid), coalesce(nullif(p.nickname, ''), q.login), q.uid
         FROM queue q LEFT JOIN maps m ON m.uid = q.uid LEFT JOIN players p ON p.login = q.login
         WHERE q.server_id = ?1 ORDER BY q.position",
    )?;
    let queue = sql.query_map([id], |r| Ok(Queued { track: r.get(0)?, by: r.get(1)?, uid: r.get(2)? }))?;
    Ok(queue.collect::<rusqlite::Result<_>>()?)
}

/// A query being written, with its values apart from its text.
struct Query {
    sql: String,
    values: Vec<Value>,
}

impl Query {
    fn and(&mut self, condition: &str, value: impl Into<Value>) {
        self.values.push(value.into());
        self.sql += &format!(" AND {}", condition.replace("??", &format!("?{}", self.values.len())));
    }

    /// The conditions shared by the logs and the chat.
    fn common(&mut self, filter: &Filter, before: i64, text: &str) {
        if !filter.player.is_empty() {
            self.and("a.login = ?? COLLATE NOCASE", filter.player.clone());
        }
        if before > 0 {
            self.and("a.id < ??", before);
        }
        for word in filter.words.split_whitespace() {
            let everything =
                format!("instr(searchable({text} || '$z ' || a.login || ' ' || coalesce(p.nickname, '')), ??) > 0");
            self.and(&everything, word.to_lowercase());
        }
    }

    fn run(mut self, db: &Connection) -> Result<Lines> {
        self.sql += &format!(" ORDER BY a.id DESC LIMIT {}", SHOWN + 1);
        let mut sql = db.prepare(&self.sql)?;
        let lines = sql.query_map(params_from_iter(self.values), |r| {
            Ok(Line {
                id: r.get(0)?,
                day: r.get(1)?,
                time: r.get(2)?,
                server: r.get(3)?,
                login: r.get(4)?,
                nickname: r.get(5)?,
                text: r.get(6)?,
                failure: r.get(7)?,
            })
        })?;
        let mut lines = lines.collect::<rusqlite::Result<Vec<_>>>()?;
        let more = lines.len() > SHOWN;
        lines.truncate(SHOWN);
        Ok(Lines { lines, more })
    }
}

fn select(table: &str, failure: &str) -> String {
    format!(
        "SELECT a.id, strftime('%d/%m/%Y', a.at, 'unixepoch', 'localtime'), strftime('%H:%M:%S', a.at, 'unixepoch', 'localtime'),
            coalesce(s.key, ''), a.login, coalesce(p.nickname, ''), a.text, {failure}
         FROM {table} a LEFT JOIN players p ON p.login = a.login LEFT JOIN servers s ON s.id = a.server_id WHERE 1"
    )
}

/// The same choices as `/logs` in the game.
fn logs(db: &Connection, filter: &Filter, servers: &[Server]) -> Result<Lines> {
    let mut query = Query { sql: select("activity", "a.failure"), values: Vec::new() };
    // An old address may name a server that has another key now.
    if servers.iter().any(|s| s.key == filter.server) {
        query.and("(a.server_id IS NULL OR s.key = ??)", filter.server.clone());
    }
    if !filter.kinds.is_empty() {
        // Only the keys of `KINDS` come here.
        let kinds: Vec<_> = filter.kinds.iter().map(|k| format!("'{k}'")).collect();
        query.sql += &format!(" AND (a.kind IN ({})", kinds.join(","));
        // Commands are those of admins and votes too.
        query.sql += if filter.kinds.contains(&"command") { " OR a.text LIKE '/%')" } else { ")" };
    }
    if filter.failed {
        query.sql += " AND a.failure <> ''";
    }
    query.common(filter, filter.logs_before, "a.text || ' ' || a.failure");
    query.run(db)
}

fn chat(db: &Connection, filter: &Filter, servers: &[Server]) -> Result<Chat> {
    let mut rooms = Vec::new();
    for server in servers {
        let newest =
            db.query_row("SELECT coalesce(max(id), 0) FROM chat WHERE server_id = ?1", [server.id], |r| r.get(0))?;
        // Nothing is new on the first visit.
        let unread = match filter.seen.get(&server.id) {
            Some(seen) => db.query_row(
                "SELECT count(*) FROM (SELECT 1 FROM chat WHERE server_id = ?1 AND id > ?2 LIMIT ?3)",
                [server.id, *seen, UNREAD],
                |r| r.get(0),
            )?,
            None => 0,
        };
        rooms.push(Room { server: server.id, newest, unread });
    }
    let room = room(filter, servers);
    let mut query = Query { sql: select("chat", "''"), values: Vec::new() };
    query.and("a.server_id = ??", room);
    query.common(filter, filter.chat_before, "a.text");
    let mut lines = query.run(db)?;
    lines.lines.reverse();
    Ok(Chat { rooms, room, lines })
}

fn room(filter: &Filter, servers: &[Server]) -> i64 {
    servers.iter().find(|s| s.id == filter.room).or(servers.first()).map_or(0, |s| s.id)
}

/// `AND` this text holds all the words. They come after the first values.
fn holds(text: &str, words: &str, values: &mut Vec<Value>) -> String {
    let mut sql = String::new();
    for word in words.split_whitespace() {
        values.push(word.to_lowercase().into());
        sql += &format!(" AND instr(searchable({text}), ?{}) > 0", values.len());
    }
    sql
}

fn tracks(db: &Connection, filter: &Filter, servers: &[Server]) -> Result<Tracks> {
    let room = room(filter, servers);
    let mut values: Vec<Value> = vec![room.into()];
    let words = holds("m.name || '$z ' || m.author", &filter.find, &mut values);
    let from = format!("FROM server_maps s JOIN maps m ON m.uid = s.uid WHERE s.server_id = ?1{words}");
    let count = db.query_row(&format!("SELECT count(*) {from}"), params_from_iter(&values), |r| r.get(0))?;
    let mut sql = db.prepare(&format!(
        "SELECT s.uid, coalesce(nullif(m.name, ''), s.uid), m.author,
            EXISTS (SELECT 1 FROM live_servers l WHERE l.server_id = ?1 AND l.map_uid = s.uid),
            EXISTS (SELECT 1 FROM queue q WHERE q.server_id = ?1 AND q.uid = s.uid)
         {from} ORDER BY searchable(m.name), s.uid LIMIT {SHOWN} OFFSET {}",
        filter.skip.max(0)
    ))?;
    let tracks = sql.query_map(params_from_iter(&values), |r| {
        Ok(Listed { uid: r.get(0)?, name: r.get(1)?, author: r.get(2)?, now: r.get(3)?, queued: r.get(4)? })
    })?;
    Ok(Tracks { room, tracks: tracks.collect::<rusqlite::Result<_>>()?, count })
}

/// Everybody with something to tell about, known by the game or not.
fn persons(db: &Connection, condition: &str, values: &[Value], order: &str) -> Result<Vec<Person>> {
    let mut sql = db.prepare(&format!(
        "SELECT o.login, coalesce(p.nickname, ''),
            CASE WHEN p.first_seen > 0 THEN strftime('%d/%m/%Y', p.first_seen, 'unixepoch', 'localtime') ELSE '' END,
            CASE WHEN p.last_seen > 0 THEN strftime('%d/%m/%Y %H:%M', p.last_seen, 'unixepoch', 'localtime') ELSE '' END,
            coalesce(r.rank, 0), b.login IS NOT NULL, strftime('%d/%m/%Y %H:%M', b.until, 'unixepoch', 'localtime'),
            coalesce(b.reason, ''), coalesce(b.banned_by, ''), m.muted_by
         FROM (SELECT login FROM players UNION SELECT login FROM ranks UNION SELECT login FROM bans UNION SELECT login FROM mutes) o
         LEFT JOIN players p ON p.login = o.login
         LEFT JOIN ranks r ON r.login = o.login
         LEFT JOIN bans b ON b.login = o.login AND (b.until IS NULL OR b.until > unixepoch())
         LEFT JOIN mutes m ON m.login = o.login
         WHERE {condition} ORDER BY {order} LIMIT {SHOWN}"
    ))?;
    let persons = sql.query_map(params_from_iter(values), |r| {
        let ban = Ban { until: r.get(6)?, reason: r.get(7)?, by: r.get(8)? };
        Ok(Person {
            login: r.get(0)?,
            nickname: r.get(1)?,
            first_seen: r.get(2)?,
            last_seen: r.get(3)?,
            rank: r.get(4)?,
            points: Vec::new(),
            ban: r.get::<_, bool>(5)?.then_some(ban),
            muted: r.get(9)?,
        })
    })?;
    Ok(persons.collect::<rusqlite::Result<_>>()?)
}

/// Nothing with a Warden older than the rankings.
fn points(db: &Connection, login: &str) -> Vec<(&'static str, Option<(i64, i64)>)> {
    let Ok(mut sql) = db.prepare("SELECT place, points FROM site_ranking WHERE game = ?1 AND login = ?2") else {
        return Vec::new();
    };
    let mut there = |game: &str| sql.query_row([game, login], |r| Ok((r.get(0)?, r.get(1)?))).ok();
    vec![("RPG points", there("tmnf")), ("Mini RPG points", there("tmnf-mini"))]
}

fn people(db: &Connection, filter: &Filter) -> Result<People> {
    let mut words = Vec::new();
    let found = holds("coalesce(p.nickname, '') || '$z ' || o.login", &filter.find, &mut words);
    let chosen = if filter.player.is_empty() {
        None
    } else {
        persons(db, "o.login = ?1 COLLATE NOCASE", &[filter.player.clone().into()], "o.login")?.into_iter().next().map(
            |mut p| {
                p.points = points(db, &p.login);
                p
            },
        )
    };
    let names = "coalesce(nullif(p.nickname, ''), o.login)";
    let by_name = format!("searchable({names})");
    Ok(People {
        chosen,
        found: persons(db, &format!("p.login IS NOT NULL{found}"), &words, "p.last_seen DESC, p.id DESC")?,
        banned: persons(db, "b.login IS NOT NULL", &[], "b.banned_at DESC")?,
        muted: persons(db, "m.login IS NOT NULL", &[], "m.muted_at DESC")?,
        moderators: persons(db, "r.rank = 2", &[], &by_name)?,
        friends: persons(db, "r.rank = 1", &[], &by_name)?,
    })
}
