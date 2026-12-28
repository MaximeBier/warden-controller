//! One-time import of an XAseco or PyXaseco database, from a MySQL dump.

use super::write::save_run;
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, params};
use std::collections::HashMap;

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub players: usize,
    pub maps: usize,
    pub runs: usize,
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

pub fn import_dump(db: &mut Connection, sql: &str) -> Result<Summary> {
    let used: i64 =
        db.query_row("SELECT (SELECT count(*) FROM runs) + (SELECT count(*) FROM players)", [], |r| r.get(0))?;
    ensure!(used == 0, "the database already holds players or runs; import into a new one");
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
            "INSERT INTO players(login, nickname, zone, last_seen, past_time) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?
        .execute(params![
            row.text("Login"),
            row.text("NickName"),
            row.text("Nation"),
            seen,
            row.int("TimePlayed")
        ])?;
        players.insert(row.int("Id"), tx.last_insert_rowid());
        sum.players += 1;
    }
    for row in dump.table("challenges") {
        tx.prepare_cached("INSERT INTO maps(uid, name, author, environment) VALUES (?1, ?2, ?3, ?4)")?.execute([
            row.text("Uid"),
            row.text("Name"),
            row.text("Author"),
            row.text("Environment"),
        ])?;
        maps.insert(row.int("Id"), tx.last_insert_rowid());
        sum.maps += 1;
    }
    let ids = |row: &RowView| Some((*maps.get(&row.int("ChallengeId"))?, *players.get(&row.int("PlayerId"))?));

    for row in dump.table("rs_times") {
        let (Some((map, player)), Ok(time @ 1..)) = (ids(&row), u32::try_from(row.int("score"))) else {
            sum.skipped += 1;
            continue;
        };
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
        if !known {
            let cps = checkpoints(row.text("Checkpoints"), time);
            save_run(&tx, map, player, None, time, &cps, datetime(row.text("Date")))?;
        }
    }
    // Section times also come from unfinished runs, which `rs_times` leaves out.
    for row in dump.table("secrecs_own") {
        let (Some((map, player)), Ok(time @ 1..)) = (ids(&row), u32::try_from(row.int("Time"))) else {
            sum.skipped += 1;
            continue;
        };
        tx.prepare_cached(
            "INSERT INTO sections VALUES (?1, ?2, ?3, ?4, NULL) ON CONFLICT DO UPDATE
             SET time = excluded.time, run_id = NULL WHERE excluded.time < time",
        )?
        .execute(params![map, row.int("Sector"), player, time])?;
    }
    for row in dump.table("rs_karma") {
        let (Some((map, player)), score @ (-3..=-1 | 1..=3)) = (ids(&row), row.int("Score")) else {
            sum.skipped += 1;
            continue;
        };
        tx.execute("INSERT OR REPLACE INTO ratings VALUES (?1, ?2, ?3)", params![map, player, score])?;
        sum.ratings += 1;
    }
    for row in dump.table("challenges_playtime") {
        let (Some((map, player)), mode @ 1..=2) = (ids(&row), row.int("Mode")) else {
            sum.skipped += 1;
            continue;
        };
        tx.execute(
            "INSERT INTO play_time VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE
             SET seconds = seconds + excluded.seconds, last_at = max(last_at, excluded.last_at)",
            params![map, player, mode, row.int("TimePlayed"), row.int("Date")],
        )?;
        sum.play_time += 1;
    }
    sum.records = tx.query_row("SELECT count(*) FROM records", [], |r| r.get(0))?;
    sum.sections = tx.query_row("SELECT count(*) FROM sections", [], |r| r.get(0))?;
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
            Summary { players: 2, maps: 2, runs: 2, records: 2, sections: 2, ratings: 0, play_time: 1, skipped: 2 }
        );
        assert!(import_dump(&mut db, DUMP).is_err(), "a second import must be refused");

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
        assert_eq!(sections, [3800, 5100], "as they were");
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
