//! Import of an XAseco or PyXaseco database, from a MySQL dump.
//!
//! It can be done again with a newer dump of the same database: only what is
//! missing is added, and nothing that was driven under Warden is lost.

use super::write::{save_run, server_id};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, params};
use std::collections::{HashMap, hash_map::Entry};

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub players: usize,
    pub maps: usize,
    /// New here. The others are left as they are.
    pub runs: usize,
    pub known_runs: usize,
    /// Runs whose record an admin deleted under Warden.
    pub deleted_runs: usize,
    pub records: usize,
    pub sections: usize,
    pub ratings: usize,
    pub play_time: usize,
    /// Rows that point to a missing player or map, or hold an unusable time.
    pub skipped: usize,
}

type Cell = Option<String>;

/// Rows of every `INSERT` in the dump, by table, with the column names taken
/// from `CREATE TABLE`. Column order may differ between controllers.
struct Dump<'a> {
    columns: HashMap<&'a str, Vec<&'a str>>,
    rows: HashMap<&'a str, Vec<Vec<Cell>>>,
}

fn quoted(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start().strip_prefix('`')?;
    s.split_once('`')
}

impl<'a> Dump<'a> {
    fn parse(sql: &'a str) -> Result<Self> {
        let mut dump = Self { columns: HashMap::new(), rows: HashMap::new() };
        let mut creating = None;
        let mut offset = 0;
        while offset < sql.len() {
            let rest = &sql[offset..];
            let line = rest.split_inclusive('\n').next().unwrap_or(rest);
            offset += line.len();
            if let Some(after) = line.strip_prefix("CREATE TABLE ") {
                let after = after.strip_prefix("IF NOT EXISTS ").unwrap_or(after);
                creating = quoted(after).map(|(name, _)| name);
            } else if line.starts_with(')') {
                creating = None;
            } else if let Some(table) = creating {
                if line.trim_start().starts_with('`')
                    && let Some((column, _)) = quoted(line)
                {
                    dump.columns.entry(table).or_default().push(column);
                }
            } else if let Some(after) = line.strip_prefix("INSERT INTO ") {
                let (table, tail) = quoted(after).context("INSERT without a table name")?;
                let start = tail.find("VALUES").context("INSERT without VALUES")?;
                if let Some((list, _)) = tail[..start].trim().strip_prefix('(').and_then(|s| s.split_once(')')) {
                    let names = list.split(',').map(|c| c.trim().trim_matches('`')).collect();
                    dump.columns.insert(table, names);
                }
                // Values can span lines, so read them from the whole text.
                let base = sql.len() - rest.len() + (line.len() - tail.len()) + start + "VALUES".len();
                let (rows, used) = tuples(&sql[base..]).with_context(|| format!("table {table}"))?;
                dump.rows.entry(table).or_default().extend(rows);
                offset = base + used;
                offset += sql[offset..].find('\n').map_or(sql.len() - offset, |n| n + 1);
            }
        }
        Ok(dump)
    }

    fn table(&self, name: &str) -> impl Iterator<Item = RowView<'_>> {
        let columns = self.columns.get(name).map_or(&[][..], Vec::as_slice);
        self.rows.get(name).into_iter().flatten().map(move |cells| RowView { columns, cells })
    }
}

struct RowView<'a> {
    columns: &'a [&'a str],
    cells: &'a [Cell],
}

impl RowView<'_> {
    fn text(&self, column: &str) -> &str {
        let i = self.columns.iter().position(|c| c.eq_ignore_ascii_case(column));
        i.and_then(|i| self.cells.get(i)).and_then(Option::as_deref).unwrap_or("")
    }
    fn int(&self, column: &str) -> i64 {
        self.text(column).parse().unwrap_or(0)
    }
}

/// Reads `(…),(…);` and returns the rows and the number of bytes read.
fn tuples(s: &str) -> Result<(Vec<Vec<Cell>>, usize)> {
    let mut rows = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            ';' => return Ok((rows, i + 1)),
            '(' => {
                let mut row = Vec::new();
                let mut cell = String::new();
                let mut is_text = false;
                loop {
                    let (_, c) = chars.next().context("the dump is cut short")?;
                    match c {
                        '\'' => {
                            is_text = true;
                            loop {
                                let (_, c) = chars.next().context("the dump is cut short")?;
                                match c {
                                    '\\' => {
                                        let (_, e) = chars.next().context("the dump is cut short")?;
                                        cell.push(match e {
                                            'n' => '\n',
                                            'r' => '\r',
                                            't' => '\t',
                                            '0' => '\0',
                                            'Z' => '\u{1a}',
                                            other => other,
                                        });
                                    }
                                    '\'' if chars.peek().is_some_and(|&(_, n)| n == '\'') => {
                                        chars.next();
                                        cell.push('\'');
                                    }
                                    '\'' => break,
                                    other => cell.push(other),
                                }
                            }
                        }
                        ',' | ')' => {
                            let value = std::mem::take(&mut cell);
                            row.push((is_text || !value.eq_ignore_ascii_case("null")).then_some(value));
                            is_text = false;
                            if c == ')' {
                                break;
                            }
                        }
                        c if c.is_whitespace() => {}
                        c => cell.push(c),
                    }
                }
                rows.push(row);
            }
            _ => {}
        }
    }
    bail!("the dump is cut short")
}

/// `YYYY-MM-DD HH:MM:SS` as Unix seconds. XAseco stores server local time
/// without a zone, so this can be off by a few hours.
fn datetime(s: &str) -> i64 {
    let format = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    time::PrimitiveDateTime::parse(s, format).map_or(0, |d| d.assume_utc().unix_timestamp().max(0))
}

/// Usable cumulative times: never decreasing, and the last one is the finish.
fn checkpoints(list: &str, time: u32) -> Vec<u32> {
    let parsed: Option<Vec<u32>> = list.split(',').map(|c| c.trim().parse().ok()).collect();
    parsed.filter(|c| c.is_sorted() && c.last() == Some(&time)).unwrap_or_default()
}

/// The best time of a player in each section, over their whole runs.
fn best_sections(db: &Connection, map: i64, player: i64) -> Result<Vec<u32>> {
    let mut best: Vec<u32> = Vec::new();
    let mut runs = db.prepare_cached("SELECT checkpoints FROM runs WHERE map_id = ?1 AND player_id = ?2")?;
    let mut rows = runs.query([map, player])?;
    while let Some(row) = rows.next()? {
        let mut before = 0;
        for (i, at) in super::unpack(&row.get::<_, Vec<u8>>(0)?).into_iter().enumerate() {
            let time = at.saturating_sub(before);
            before = at;
            match best.get_mut(i) {
                Some(known) => *known = time.min(*known),
                None => best.push(time),
            }
        }
    }
    Ok(best)
}

pub fn import_dump(db: &mut Connection, sql: &str) -> Result<Summary> {
    let dump = Dump::parse(sql)?;
    ensure!(
        dump.rows.contains_key("players") && dump.rows.contains_key("challenges"),
        "this is not an XAseco database dump"
    );

    let mut sum = Summary::default();
    let tx = db.transaction()?;
    let (mut players, mut maps) = (HashMap::new(), HashMap::new());

    for row in dump.table("players") {
        let seen = datetime(row.text("UpdatedAt"));
        tx.prepare_cached(
            "INSERT INTO players(login, nickname, zone, last_seen, past_time) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(login) DO UPDATE SET
                 nickname = CASE WHEN excluded.last_seen > last_seen THEN excluded.nickname ELSE nickname END,
                 last_seen = max(last_seen, excluded.last_seen), past_time = max(past_time, excluded.past_time)",
        )?
        .execute(params![
            row.text("Login"),
            row.text("NickName"),
            row.text("Nation"),
            seen,
            row.int("TimePlayed")
        ])?;
        let id = tx.query_row("SELECT id FROM players WHERE login = ?1", [row.text("Login")], |r| r.get(0))?;
        players.insert(row.int("Id"), id);
        sum.players += 1;
    }
    for row in dump.table("challenges") {
        tx.prepare_cached("INSERT OR IGNORE INTO maps(uid, name, author, environment) VALUES (?1, ?2, ?3, ?4)")?
            .execute([row.text("Uid"), row.text("Name"), row.text("Author"), row.text("Environment")])?;
        let id = tx.query_row("SELECT id FROM maps WHERE uid = ?1", [row.text("Uid")], |r| r.get(0))?;
        maps.insert(row.int("Id"), id);
        sum.maps += 1;
    }
    let ids = |row: &RowView| Some((*maps.get(&row.int("ChallengeId"))?, *players.get(&row.int("PlayerId"))?));

    // The best time an admin deleted under Warden: slower ones went with it.
    let deleted: HashMap<(i64, i64), u32> = tx
        .prepare(
            "SELECT m.id, p.id, CAST(f.value AS INTEGER) FROM preferences f JOIN players p ON p.login = f.login
             JOIN maps m ON f.name = 'deleted:' || m.uid",
        )?
        .query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let is_deleted = |map, player, time| deleted.get(&(map, player)).is_some_and(|&t| time >= t);

    for row in dump.table("rs_times") {
        let (Some((map, player)), Ok(time @ 1..)) = (ids(&row), u32::try_from(row.int("score"))) else {
            sum.skipped += 1;
            continue;
        };
        if is_deleted(map, player, time) {
            sum.deleted_runs += 1;
            continue;
        }
        let known: bool = tx
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM runs WHERE map_id = ?1 AND player_id = ?2 AND time = ?3 AND finished_at = ?4)",
            )?
            .query_row(params![map, player, time, row.int("date")], |r| r.get(0))?;
        if known {
            sum.known_runs += 1;
            continue;
        }
        let cps = checkpoints(row.text("checkpoints"), time);
        save_run(&tx, map, player, None, time, &cps, row.int("date"))?;
        sum.runs += 1;
    }
    for row in dump.table("records") {
        let (Some((map, player)), Ok(time @ 1..)) = (ids(&row), u32::try_from(row.int("Score"))) else {
            sum.skipped += 1;
            continue;
        };
        let known: bool = tx
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM records WHERE map_id = ?1 AND player_id = ?2 AND time <= ?3)",
            )?
            .query_row(params![map, player, time], |r| r.get(0))?;
        if !known && !is_deleted(map, player, time) {
            let cps = checkpoints(row.text("Checkpoints"), time);
            save_run(&tx, map, player, None, time, &cps, datetime(row.text("Date")))?;
        }
    }
    // Section times also come from unfinished runs, which `rs_times` leaves out.
    // Those of whole runs are read from the runs, and do not stay here too.
    let mut from_runs: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
    for row in dump.table("secrecs_own") {
        let (Some((map, player)), Ok(time @ 1..)) = (ids(&row), u32::try_from(row.int("Time"))) else {
            sum.skipped += 1;
            continue;
        };
        let best = match from_runs.entry((map, player)) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(best_sections(&tx, map, player)?),
        };
        let sector = row.int("Sector");
        let best = usize::try_from(sector).ok().and_then(|s| best.get(s));
        if best.is_some_and(|&best| best <= time) {
            tx.prepare_cached(
                "DELETE FROM sections WHERE map_id = ?1 AND section = ?2 AND player_id = ?3 AND time >= ?4",
            )?
            .execute(params![map, sector, player, best])?;
            continue;
        }
        tx.prepare_cached(
            "INSERT INTO sections VALUES (?1, ?2, ?3, ?4, NULL) ON CONFLICT DO UPDATE
             SET time = excluded.time, run_id = NULL WHERE excluded.time < time",
        )?
        .execute(params![map, sector, player, time])?;
    }
    for row in dump.table("rs_karma") {
        let (Some((map, player)), score @ (-3..=-1 | 1..=3)) = (ids(&row), row.int("Score")) else {
            sum.skipped += 1;
            continue;
        };
        tx.execute("INSERT OR IGNORE INTO ratings VALUES (?1, ?2, ?3)", params![map, player, score])?;
        sum.ratings += 1;
    }
    let mut times: HashMap<(i64, i64, i64), (i64, i64)> = HashMap::new();
    for row in dump.table("challenges_playtime") {
        let (Some((map, player)), mode @ 1..=2) = (ids(&row), row.int("Mode")) else {
            sum.skipped += 1;
            continue;
        };
        let time = times.entry((map, player, mode)).or_default();
        *time = (time.0 + row.int("TimePlayed"), time.1.max(row.int("Date")));
        sum.play_time += 1;
    }
    // The dump holds totals, which may be here already: the longest one is kept.
    for ((map, player, mode), (seconds, last_at)) in times {
        tx.prepare_cached(
            "INSERT INTO play_time VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE
             SET seconds = max(seconds, excluded.seconds), last_at = max(last_at, excluded.last_at)",
        )?
        .execute(params![map, player, mode, seconds, last_at])?;
    }
    sum.records = tx.query_row("SELECT count(*) FROM records", [], |r| r.get(0))?;
    sum.sections = tx.query_row("SELECT count(*) FROM sections", [], |r| r.get(0))?;
    tx.commit()?;
    Ok(sum)
}

#[derive(Debug, Default, PartialEq)]
pub struct Visits {
    pub players: usize,
    pub visits: i64,
    /// Players of the dump that are not in this database.
    pub unknown: usize,
}

/// How often everybody came to this server before Warden, counted by the
/// Records Eyepiece plugin. These are totals: the highest one is kept, so doing
/// it again adds nothing.
pub fn import_visits(db: &mut Connection, sql: &str, server: &str) -> Result<Visits> {
    let dump = Dump::parse(sql)?;
    let counted = dump.columns.get("players_extra").is_some_and(|c| c.contains(&"visits"));
    ensure!(counted, "this dump has no visits");
    let logins: HashMap<i64, String> =
        dump.table("players").map(|r| (r.int("Id"), r.text("Login").to_owned())).collect();
    let mut sum = Visits::default();
    let tx = db.transaction()?;
    let server = server_id(&tx, server)?;
    for row in dump.table("players_extra") {
        let visits = row.int("visits");
        let Some(login) = logins.get(&row.int("playerID")).filter(|_| visits > 0) else { continue };
        let changed = tx
            .prepare_cached(
                "INSERT INTO visits_before SELECT ?1, id, ?3 FROM players WHERE login = ?2
                 ON CONFLICT DO UPDATE SET visits = max(visits, excluded.visits)",
            )?
            .execute(params![server, login, visits])?;
        if changed == 0 {
            sum.unknown += 1;
        } else {
            sum.players += 1;
            sum.visits += visits;
        }
    }
    tx.commit()?;
    Ok(sum)
}

/// Reads logins from a shared blacklist file. The known one is not always
/// valid XML, so this only looks for the login tags.
pub fn blacklist_logins(text: &str) -> Vec<String> {
    let mut logins: Vec<String> = text
        .split("<login>")
        .skip(1)
        .filter_map(|s| s.split_once("</login>"))
        .map(|(login, _)| login.trim().to_owned())
        .filter(|l| !l.is_empty() && l.len() <= 50 && !l.contains(['<', '>', ' ']))
        .collect();
    logins.sort();
    logins.dedup();
    logins
}

/// Replaces the shared blacklist, keeps the exceptions, and returns the
/// players already known to this database that it would block.
pub fn import_blacklist(db: &mut Connection, logins: &[String]) -> Result<Vec<String>> {
    let tx = db.transaction()?;
    tx.execute("DELETE FROM shared_blacklist WHERE allowed = 0", [])?;
    for login in logins {
        tx.prepare_cached("INSERT OR IGNORE INTO shared_blacklist(login) VALUES (?1)")?.execute([login])?;
    }
    let known = tx
        .prepare(
            "SELECT p.login FROM players p JOIN shared_blacklist b ON b.login = p.login AND b.allowed = 0
                  WHERE p.login NOT IN (SELECT login FROM ranks) ORDER BY p.login",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    tx.commit()?;
    Ok(known)
}

/// Reads lines of `uid;stars` from tmrpg.com and gives them to the maps already
/// known. Stars may be empty, and other columns may follow.
/// Returns the lines understood and the maps changed.
pub fn import_stars(db: &mut Connection, text: &str) -> Result<(usize, usize)> {
    let tx = db.transaction()?;
    let (mut lines, mut maps) = (0, 0);
    let read = |line: &str| -> Option<(String, Option<i64>)> {
        let mut fields = line.trim().trim_start_matches('\u{feff}').split(';').map(str::trim);
        let (uid, stars) = (fields.next()?.to_owned(), fields.next()?);
        if stars.is_empty() {
            return Some((uid, None));
        }
        stars.parse().ok().filter(|n| (1..=100).contains(n)).map(|n| (uid, Some(n)))
    };
    for (uid, stars) in text.lines().filter_map(read) {
        lines += 1;
        maps += tx
            .prepare_cached("UPDATE maps SET stars = coalesce(?2, stars), on_tmrpg = 1 WHERE uid = ?1")?
            .execute(params![uid, stars])?;
    }
    tx.commit()?;
    Ok((lines, maps))
}

/// Reads lines of `uid;number`, the numbers on TMX, for the maps already known whose number is not.
/// The pages of the players on tmrpg.com can be read again then. Returns how many lines and how many maps
/// that is.
pub fn import_numbers(db: &mut Connection, text: &str) -> Result<(usize, usize)> {
    let tx = db.transaction()?;
    let (mut lines, mut maps) = (0, 0);
    let read = |line: &str| -> Option<(String, i64)> {
        let (uid, number) = line.trim().trim_start_matches('\u{feff}').split_once(';')?;
        Some((uid.trim().to_owned(), number.trim().parse().ok().filter(|&n| n > 0)?))
    };
    for (uid, number) in text.lines().filter_map(read) {
        lines += 1;
        maps += tx
            .prepare_cached("UPDATE maps SET tmx_id = ?2 WHERE uid = ?1 AND tmx_id IS NULL")?
            .execute(params![uid, number])?;
    }
    if maps > 0 {
        // The pages read today had times on these maps.
        tx.execute("UPDATE site_pages SET asked_at = 0", [])?;
    }
    tx.commit()?;
    Ok((lines, maps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn stars_go_to_the_maps_already_known() {
        let mut db = crate::store::open(Path::new(":memory:")).unwrap();
        db.execute("INSERT INTO maps(uid) VALUES ('a'), ('b')", []).unwrap();
        let text = "\u{feff}uid;stars;kind;tmx\r\na;3;rpg;12\r\nb;;mini;\r\nc;2\r\n";
        assert_eq!(import_stars(&mut db, text).unwrap(), (3, 2));
        let stars: i64 = db.query_row("SELECT stars FROM maps WHERE uid = 'a'", [], |r| r.get(0)).unwrap();
        assert_eq!(stars, 3);
    }

    #[test]
    fn numbers_go_to_the_maps_without_one() {
        let mut db = crate::store::open(Path::new(":memory:")).unwrap();
        db.execute("INSERT INTO maps(uid, tmx_id) VALUES ('a', NULL), ('b', 5)", []).unwrap();
        db.execute("INSERT INTO site_pages VALUES ('tmnf', 'ann', 9, 9)", []).unwrap();
        let text = "\u{feff}uid;tmx\r\na;12\r\nb;13\r\nc;14\r\nd;\r\n";
        assert_eq!(import_numbers(&mut db, text).unwrap(), (3, 1));
        let numbers = db.query_row("SELECT min(tmx_id), max(tmx_id) FROM maps", [], |r| Ok((r.get(0)?, r.get(1)?)));
        assert_eq!(numbers.unwrap(), (5, 12));
        let asked = |db: &Connection| db.query_row("SELECT asked_at FROM site_pages", [], |r| r.get::<_, i64>(0));
        assert_eq!(asked(&db), Ok(0));
        // The second time, nothing is new.
        db.execute("UPDATE site_pages SET asked_at = 9", []).unwrap();
        assert_eq!((import_numbers(&mut db, text).unwrap(), asked(&db)), ((3, 0), Ok(9)));
    }

    const DUMP: &str = r"-- made-up data
CREATE TABLE `challenges` (
  `Id` mediumint NOT NULL,
  `Uid` varchar(27) NOT NULL,
  `Name` varchar(100) NOT NULL,
  `Author` varchar(30) NOT NULL,
  `Environment` varchar(10) NOT NULL,
  PRIMARY KEY (`Id`)
) ENGINE=MyISAM;
INSERT INTO `challenges` VALUES (7,'uid_a','$f00It\'s (a); \\ map','bob','Stadium'),(8,'uid_b','B','bob','Stadium');
CREATE TABLE `players` (
  `Id` mediumint NOT NULL,
  `Login` varchar(50) NOT NULL,
  `NickName` varchar(100) NOT NULL,
  `Nation` varchar(3) NOT NULL,
  `UpdatedAt` datetime NOT NULL,
  `TimePlayed` int NOT NULL
);
INSERT INTO `players` VALUES (3,'ann','$0f0Änn','FRA','2025-07-29 17:10:30',60),(4,'ben','Ben',NULL,'0001-01-01 01:01:01',0);
CREATE TABLE `records` (
  `Id` int NOT NULL,
  `ChallengeId` mediumint NOT NULL,
  `PlayerId` mediumint NOT NULL,
  `Score` int NOT NULL,
  `Date` datetime NOT NULL,
  `Checkpoints` mediumtext NOT NULL
);
INSERT INTO `records` VALUES (1,7,3,9000,'2025-07-29 17:10:30','4000,9000'),(2,8,4,5000,'2025-07-29 17:10:30','bad');
CREATE TABLE `rs_times` (
  `ID` int NOT NULL,
  `challengeID` mediumint NOT NULL,
  `playerID` mediumint NOT NULL,
  `score` int NOT NULL,
  `date` int NOT NULL,
  `checkpoints` mediumtext NOT NULL
);
INSERT INTO `rs_times` VALUES (1,7,3,9500,1000,'3900,9500'),(2,7,3,9000,2000,'4000,9000'),(3,99,3,1,1,'1');
CREATE TABLE `secrecs_own` (
  `Id` int NOT NULL,
  `ChallengeId` int NOT NULL,
  `Sector` int NOT NULL,
  `PlayerId` int NOT NULL,
  `Time` int NOT NULL
);
INSERT INTO `secrecs_own` VALUES (1,7,0,3,3800),(2,7,1,3,5100);
CREATE TABLE `challenges_playtime` (
  `Id` int NOT NULL,
  `PlayerId` mediumint NOT NULL,
  `ChallengeId` mediumint NOT NULL,
  `TimePlayed` mediumint NOT NULL,
  `Date` int DEFAULT NULL,
  `Mode` tinyint(1) DEFAULT NULL
);
INSERT INTO `challenges_playtime` VALUES (1,3,7,100,5,1),(2,0,0,9,5,1);
";

    #[test]
    fn dump_is_imported() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = super::super::open(&dir.path().join("w.db")).unwrap();
        let sum = import_dump(&mut db, DUMP).unwrap();
        assert_eq!(
            sum,
            Summary {
                players: 2,
                maps: 2,
                runs: 2,
                records: 2,
                sections: 1,
                play_time: 1,
                skipped: 2,
                ..Summary::default()
            }
        );

        let (store, _) = super::super::Store::start(&dir.path().join("w.db")).unwrap();
        let reader = store.reader().unwrap();
        let a = reader.records("uid_a");
        assert_eq!((a[0].time, a[0].checkpoints.clone(), a[0].set_at), (9000, vec![4000, 9000], 2000));
        assert_eq!(a[0].nickname, "$0f0Änn");
        let b = reader.records("uid_b");
        assert!(b[0].checkpoints.is_empty(), "unreadable checkpoints are dropped, the time is kept");
        let name: String = db.query_row("SELECT name FROM maps WHERE uid = 'uid_a'", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "$f00It's (a); \\ map");
        let sections: Vec<u32> = db
            .prepare("SELECT time FROM sections ORDER BY section")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(sections, [3800], "a whole run was faster in the other one");
    }

    #[test]
    fn a_newer_dump_only_adds_what_is_missing() {
        let mut db = crate::store::open(Path::new(":memory:")).unwrap();
        let everything = |db: &Connection| -> Vec<String> {
            let all = "SELECT 'run ' || map_id || player_id || time || finished_at || hex(checkpoints) FROM runs
                 UNION ALL SELECT 'record ' || map_id || player_id || time || set_at FROM records
                 UNION ALL SELECT 'section ' || map_id || section || player_id || time FROM sections
                 UNION ALL SELECT 'time ' || map_id || player_id || mode || seconds || last_at FROM play_time
                 UNION ALL SELECT 'player ' || id || login || nickname || last_seen || past_time FROM players
                 UNION ALL SELECT 'map ' || id || uid FROM maps ORDER BY 1";
            db.prepare(all).unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        import_dump(&mut db, DUMP).unwrap();
        let before = everything(&db);
        let again = import_dump(&mut db, DUMP).unwrap();
        assert_eq!((again.runs, again.known_runs, again.records), (0, 2, 2));
        assert_eq!(everything(&db), before);

        // Left there by an older Warden.
        db.execute("INSERT INTO sections VALUES (1, 1, 1, 5100, NULL)", []).unwrap();
        import_dump(&mut db, DUMP).unwrap();
        assert_eq!(everything(&db), before);

        // A faster and a slower run under Warden, another server, then a newer dump.
        let id = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        let (map, ann) =
            (id("SELECT id FROM maps WHERE uid = 'uid_a'"), id("SELECT id FROM players WHERE login = 'ann'"));
        save_run(&db, map, ann, None, 8_900, &[3_950, 8_900], 5_000).unwrap();
        let newer = DUMP
            .replace("(3,99,3,1,1,'1')", "(3,7,3,8800,6000,'3800,8800'),(4,7,4,9100,6100,'4000,9100')")
            .replace("(1,3,7,100,5,1)", "(1,3,7,160,9,1)")
            .replace("'$0f0Änn','FRA','2025-07-29", "'$00fAnn','FRA','2026-07-29");
        let sum = import_dump(&mut db, &newer).unwrap();
        assert_eq!((sum.runs, sum.known_runs, sum.records), (2, 2, 3));
        let one = |sql: &str| db.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(
            one("SELECT group_concat(time) FROM (SELECT time FROM runs WHERE map_id = 1 ORDER BY time)"),
            "8800,8900,9000,9100,9500"
        );
        assert_eq!(one("SELECT time || ' ' || set_at FROM records WHERE map_id = 1 AND player_id = 1"), "8800 6000");
        assert_eq!(one("SELECT seconds || ' ' || last_at FROM play_time"), "160 9");
        assert_eq!(one("SELECT nickname FROM players WHERE login = 'ann'"), "$00fAnn");
        let good: i64 = db
            .query_row("SELECT count(*) FROM records r JOIN runs u ON u.id = r.run_id AND u.time = r.time", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(good, 3);

        // What an admin deleted does not come back.
        db.execute_batch(
            "DELETE FROM records WHERE player_id = 1; DELETE FROM runs WHERE player_id = 1;
             INSERT INTO preferences VALUES ('ann', 'deleted:uid_a', '8800');",
        )
        .unwrap();
        let sum = import_dump(&mut db, &newer).unwrap();
        assert_eq!((sum.runs, sum.deleted_runs, sum.records), (0, 3, 2));
    }

    #[test]
    fn visits_before_warden_are_counted_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.db");
        let mut db = super::super::open(&path).unwrap();
        assert!(import_visits(&mut db, DUMP, "own").is_err(), "nobody counted them");
        let extra = "CREATE TABLE `players_extra` (
  `playerID` mediumint NOT NULL,
  `cps` smallint NOT NULL,
  `visits` mediumint unsigned NOT NULL
);
INSERT INTO `players_extra` VALUES (3,-1,12),(4,-1,0),(5,-1,7),(99,-1,2);
";
        let dump = DUMP.replace("(4,'ben'", "(5,'cleo','Cleo','FRA','2025-07-29 17:10:30',0),(4,'ben'") + extra;
        // The players come with the rest of the dump.
        import_dump(&mut db, DUMP).unwrap();
        for _ in 0..2 {
            let sum = import_visits(&mut db, &dump, "own").unwrap();
            assert_eq!(sum, Visits { players: 1, visits: 12, unknown: 1 });
        }
        let (store, _) = super::super::Store::start(&path).unwrap();
        let visits = |server| store.reader().unwrap().visits(None, server);
        assert_eq!(visits(Some("own")), HashMap::from([("ann".to_owned(), (12, 0))]));
        assert_eq!(visits(None), visits(Some("own")));
        assert!(visits(Some("other")).is_empty());
        // An older dump takes nothing away, a newer one replaces the number.
        for (count, kept) in [(5, 12), (20, 20)] {
            import_visits(&mut db, &dump.replace("(3,-1,12)", &format!("(3,-1,{count})")), "own").unwrap();
            assert_eq!(visits(None)["ann"].0, kept);
        }
    }

    #[test]
    fn cut_dump_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = super::super::open(&dir.path().join("w.db")).unwrap();
        let cut = &DUMP[..DUMP.find("(8,'uid_b'").unwrap() + 8];
        assert!(import_dump(&mut db, cut).is_err());
    }

    #[test]
    fn blacklist_keeps_exceptions_and_reports_known_players() {
        let mut db = super::super::open(Path::new(":memory:")).unwrap();
        db.execute_batch(
            "INSERT INTO players(login) VALUES ('known'), ('friend'); INSERT INTO ranks VALUES ('friend', 1, 'x', 0)",
        )
        .unwrap();
        let logins = blacklist_logins(
            "ed>\n<player><login>known</login></player><login>friend</login><login>a b</login><login>cu",
        );
        assert_eq!(logins, ["friend", "known"]);
        assert_eq!(import_blacklist(&mut db, &logins).unwrap(), ["known"]);
        db.execute("UPDATE shared_blacklist SET allowed = 1 WHERE login = 'known'", []).unwrap();
        assert!(import_blacklist(&mut db, &logins).unwrap().is_empty());
    }
}
