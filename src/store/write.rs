use super::read::{Bill, WeeklyTrack, why_not_paid};
use super::{pack, pack_gates, rank_code};
use crate::{
    config::Ranking,
    game::{
        MapInfo,
        activity::Kind,
        rank::Rank,
        replay_queue::ReplaySite,
        replays::{TmxReplay, TmxTrack},
    },
    services::ranking::Ranked,
};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashSet;

/// A change to save. Players and maps are named by login and UID, so callers
/// never wait for database identifiers.
/// A server as it is now, for the dashboard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Live {
    pub name: String,
    pub map: String,
    pub map_since: i64,
    pub max_players: i64,
    pub players: Vec<LivePlayer>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LivePlayer {
    pub login: String,
    pub nickname: String,
    pub joined_at: i64,
    pub spectator: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeeklyPlace {
    pub login: String,
    pub time: u32,
    /// To be paid.
    pub coppers: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Write {
    Map(MapInfo),
    /// Logins and times on tmrpg.com, best first, and the part of the site with the map.
    RpgRanks {
        uid: String,
        records: Vec<(String, u32)>,
        part: Option<Ranking>,
    },
    /// A better record, driven here since the ranks were read.
    RpgRecord {
        uid: String,
        login: String,
        time: u32,
    },
    /// tmrpg.com has the replay of this record.
    SiteReplay {
        uid: String,
        login: String,
        time: u32,
    },
    /// Everybody on a ranking of tmrpg.com, best first.
    Ranking {
        game: Ranking,
        players: Vec<Ranked>,
    },
    /// A better record on one track, until the ranking is read again.
    RankingMoved {
        game: Ranking,
        login: String,
        rank: usize,
        /// None on a track they had not finished.
        before: Option<usize>,
        /// Those who lost one place.
        passed: Vec<String>,
    },
    /// Written before the site answers.
    PageAsked {
        game: Ranking,
        login: String,
        at: i64,
    },
    /// What the page of a player on tmrpg.com says: map, rank and time of those they finished, and
    /// the world records.
    Page {
        game: Ranking,
        login: String,
        at: i64,
        times: Vec<(String, u32, u32)>,
        records: Vec<(String, u32)>,
    },
    RankingAsked {
        game: Ranking,
        at: i64,
    },
    /// Nothing is read from tmrpg.com in the background until then.
    SiteRest {
        until: i64,
    },
    /// Written before the site answers.
    ReplayAsked {
        site: ReplaySite,
        uid: String,
        login: String,
        time: u32,
        at: i64,
    },
    ReplayAnswered {
        site: ReplaySite,
        uid: String,
        login: String,
        time: u32,
        /// Whether the site has it.
        found: bool,
    },
    /// Nothing is read from TMX without somebody asking until then.
    TmxRest {
        until: i64,
    },
    ActivityAsked {
        game: Ranking,
        at: i64,
    },
    /// The numbers of maps on TMX, for those whose number is not known.
    TmxNumbers(Vec<(String, i64)>),
    MapOnRpg {
        uid: String,
        known: bool,
    },
    MapStars {
        uid: String,
        stars: i64,
    },
    MapTmxId {
        uid: String,
        tmx_id: i64,
    },
    Player {
        login: String,
        nickname: String,
        zone: String,
        at: i64,
    },
    Run {
        server: String,
        uid: String,
        login: String,
        time: u32,
        checkpoints: Vec<u32>,
        at: i64,
    },
    DeleteRecord {
        uid: String,
        login: String,
    },
    LiveRun {
        server: String,
        login: String,
        uid: String,
        checkpoints: Vec<u32>,
    },
    /// A run that ended before the finish line.
    Attempt {
        server: String,
        login: String,
        uid: String,
        checkpoints: Vec<u32>,
        at: i64,
    },
    /// Between which checkpoints of the track these times were driven: section,
    /// time, from and to.
    SectionPlaces {
        uid: String,
        login: String,
        sections: Vec<(usize, u32, u16, u16)>,
    },
    /// A finished run took the checkpoints in this order.
    Route {
        uid: String,
        gates: Vec<u16>,
        time: u32,
    },
    /// Only runs that begin after this count for the sections of a map, 0 for all.
    SectionsSince {
        uid: String,
        at: i64,
    },
    /// A moderator keeps a section time, or not.
    SectionChoice {
        uid: String,
        login: String,
        section: usize,
        time: u32,
        kept: bool,
        by: String,
        at: i64,
    },
    ClearLiveRun {
        server: String,
        login: String,
    },
    Queue {
        server: String,
        entries: Vec<(String, String)>,
    },
    WeeklyTrack {
        server: String,
        track: WeeklyTrack,
    },
    /// This week has no track any more.
    NoWeeklyTrack {
        server: String,
        week: i64,
    },
    /// The first of a week that is over.
    WeeklyPlaces {
        server: String,
        week: i64,
        places: Vec<WeeklyPlace>,
    },
    PrizeState {
        server: String,
        week: i64,
        place: usize,
        state: &'static str,
        /// Why somebody has to look at it, else empty.
        why: String,
    },
    /// A player was asked for coppers.
    Bill {
        server: String,
        bill: Bill,
    },
    /// The game said how it ended. A paid one becomes a donation, once.
    BillEnded {
        server: String,
        id: i64,
        paid: bool,
        at: i64,
    },
    /// All the tracks of a server.
    ServerMaps {
        server: String,
        uids: Vec<String>,
    },
    Rank {
        login: String,
        rank: Rank,
        by: String,
        at: i64,
    },
    /// Another account of the player who has this main one. None: of nobody else any more.
    Account {
        login: String,
        main: Option<String>,
        by: String,
        at: i64,
    },
    Ban {
        login: String,
        until: Option<i64>,
        reason: String,
        by: String,
        at: i64,
    },
    Unban {
        login: String,
    },
    Mute {
        login: String,
        by: String,
        at: i64,
    },
    Unmute {
        login: String,
    },
    PlayTime {
        uid: String,
        login: String,
        spectating: bool,
        seconds: i64,
        at: i64,
    },
    Chat {
        server: String,
        login: String,
        text: String,
        at: i64,
    },
    ForgetChat {
        before: i64,
    },
    /// Takes the place of what was known of this server.
    Live {
        server: String,
        live: Live,
        at: i64,
    },
    /// Warden and this game server do not talk to each other any more, or not yet.
    NotLive {
        server: String,
        at: i64,
    },
    /// Goes on with the visit that began then.
    Visit {
        server: String,
        login: String,
        joined_at: i64,
        spectating: bool,
        seconds: i64,
        at: i64,
    },
    Setting {
        server: String,
        name: String,
        value: String,
    },
    /// The same for every server.
    SharedSetting {
        name: String,
        value: String,
    },
    Preference {
        login: String,
        name: String,
        value: String,
    },
    ReplayTimes {
        uid: String,
        login: String,
        time: u32,
        checkpoints: Vec<u32>,
        /// The checkpoints of the track behind these times. Empty when they are not known.
        gates: Vec<u16>,
        at: i64,
    },
    /// The best run of a map took its checkpoints in this order. None: its replay did not tell.
    RecordRoute {
        uid: String,
        time: u32,
        gates: Vec<u16>,
        at: i64,
    },
    RoundsRead {
        uid: String,
        at: i64,
    },
    Tmx {
        uid: String,
        track: Option<TmxTrack>,
        replays: Vec<TmxReplay>,
        at: i64,
    },
    Rating {
        uid: String,
        login: String,
        value: i64,
    },
    Deliver {
        server: String,
        service: String,
        subject: String,
        payload: String,
        at: i64,
    },
    Delivered {
        id: i64,
    },
    /// Without a server, it is about Warden itself.
    Activity {
        server: Option<String>,
        at: i64,
        kind: Kind,
        login: String,
        text: String,
        failure: String,
    },
    ForgetActivity {
        before: i64,
    },
    DeliveryFailed {
        id: i64,
        error: String,
        not_before: i64,
        give_up: bool,
    },
}

pub(super) fn server_id(db: &Connection, key: &str) -> Result<i64> {
    db.prepare_cached("INSERT OR IGNORE INTO servers(key) VALUES (?1)")?.execute([key])?;
    Ok(db.prepare_cached("SELECT id FROM servers WHERE key = ?1")?.query_row([key], |r| r.get(0))?)
}

pub(super) fn player_id(db: &Connection, login: &str) -> Result<i64> {
    db.prepare_cached("INSERT OR IGNORE INTO players(login, nickname) VALUES (?1, ?1)")?.execute([login])?;
    Ok(db.prepare_cached("SELECT id FROM players WHERE login = ?1")?.query_row([login], |r| r.get(0))?)
}

pub(super) fn map_id(db: &Connection, uid: &str) -> Result<i64> {
    db.prepare_cached("SELECT id FROM maps WHERE uid = ?1")?
        .query_row([uid], |r| r.get(0))
        .optional()?
        .with_context(|| format!("unknown map {uid}"))
}

pub fn apply(db: &Connection, write: &Write) -> Result<()> {
    match write {
        Write::Map(m) => {
            db.prepare_cached(
                "INSERT INTO maps(uid, name, author, environment, author_time, checkpoints)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(uid) DO UPDATE SET name = excluded.name, author = excluded.author,
                   environment = excluded.environment,
                   author_time = coalesce(excluded.author_time, author_time),
                   checkpoints = coalesce(excluded.checkpoints, checkpoints)",
            )?
            .execute(params![m.uid, m.name, m.author, m.environment, m.author_time, m.checkpoints])?;
        }
        Write::Setting { server, name, value } => {
            let ids = params![server_id(db, server)?, name, value];
            db.execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2, ?3)", ids)?;
        }
        Write::SharedSetting { name, value } => {
            db.execute("INSERT OR REPLACE INTO settings SELECT id, ?1, ?2 FROM servers", params![name, value])?;
        }
        Write::RpgRanks { uid, records, part } => {
            let map = map_id(db, uid)?;
            db.execute(
                "UPDATE maps SET ranks_at = unixepoch(), part = coalesce(?2, part), listed_record = NULL WHERE id = ?1",
                params![map, part.map(Ranking::key)],
            )?;
            db.execute("DELETE FROM rpg_ranks WHERE map_id = ?1", [map])?;
            let mut insert = db.prepare_cached("INSERT OR IGNORE INTO rpg_ranks VALUES (?1, ?2, ?3, ?4)")?;
            for ((login, time), rank) in records.iter().zip(1i64..) {
                insert.execute(params![map, login, rank, time])?;
            }
        }
        // `ranks_at` stays: records made elsewhere since then are still to be read.
        Write::RpgRecord { uid, login, time } => {
            let map = map_id(db, uid)?;
            let known = db
                .prepare_cached("SELECT rank, time FROM rpg_ranks WHERE map_id = ?1 AND login = ?2")?
                .query_row(params![map, login], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<u32>>(1)?)))
                .optional()?;
            if known.is_some_and(|(_, own)| own.is_some_and(|own| own <= *time)) {
                return Ok(());
            }
            let before = known.map_or(i64::MAX, |(rank, _)| rank);
            let rank: i64 = db.query_row(
                "SELECT count(*) + 1 FROM rpg_ranks WHERE map_id = ?1 AND login <> ?2 AND time <= ?3",
                params![map, login, time],
                |r| r.get(0),
            )?;
            db.execute(
                "UPDATE rpg_ranks SET rank = rank + 1 WHERE map_id = ?1 AND rank >= ?2 AND rank < ?3",
                params![map, rank, before],
            )?;
            db.execute("INSERT OR REPLACE INTO rpg_ranks VALUES (?1, ?2, ?3, ?4)", params![map, login, rank, time])?;
        }
        Write::SiteReplay { uid, login, time } => {
            db.execute(
                "INSERT OR IGNORE INTO site_replays VALUES (?1, ?2, ?3)",
                params![map_id(db, uid)?, login, time],
            )?;
        }
        Write::Ranking { game, players } => {
            db.execute("DELETE FROM site_ranking WHERE game = ?1", [game.key()])?;
            let mut insert =
                db.prepare_cached("INSERT INTO site_ranking VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")?;
            for (p, place) in players.iter().zip(1i64..) {
                let [first, second, third] = p.medals.map_or([None; 3], |m| m.map(Some));
                insert.execute(params![
                    game.key(),
                    place,
                    p.login,
                    p.nickname,
                    p.points,
                    p.average,
                    p.finished,
                    first,
                    second,
                    third
                ])?;
            }
        }
        Write::RankingMoved { game, login, rank, before, passed } => {
            let (places, more) = (*rank as i64 - before.unwrap_or(0) as i64, i64::from(before.is_none()));
            db.execute(
                "UPDATE site_ranking SET average = (average * finished + ?3) / (finished + ?4), finished = finished + ?4
                 WHERE game = ?1 AND login = ?2 AND finished + ?4 > 0",
                params![game.key(), login, places, more],
            )?;
            let mut lose = db.prepare_cached(
                "UPDATE site_ranking SET average = average + 1.0 / finished
                 WHERE game = ?1 AND login = ?2 AND finished > 0",
            )?;
            for login in passed {
                lose.execute(params![game.key(), login])?;
            }
            // The player leaves one place for another, and those passed go down by one.
            let mut medals = db.prepare_cached(
                "UPDATE site_ranking SET first = max(first + (?3 = 1) - (?4 = 1), 0),
                 second = max(second + (?3 = 2) - (?4 = 2), 0), third = max(third + (?3 = 3) - (?4 = 3), 0)
                 WHERE game = ?1 AND login = ?2",
            )?;
            let down = passed.iter().zip(*rank..).map(|(login, was)| (login, was + 1, was));
            for (login, now, was) in [(login, *rank, before.unwrap_or(0))].into_iter().chain(down) {
                if now.min(was) <= 3 {
                    medals.execute(params![game.key(), login, now as i64, was as i64])?;
                }
            }
        }
        Write::PageAsked { game, login, at } => {
            db.execute(
                "INSERT INTO site_pages(game, login, asked_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT DO UPDATE SET asked_at = excluded.asked_at",
                params![game.key(), login, at],
            )?;
        }
        Write::Page { game, login, at, times, records } => {
            let mut listed =
                db.prepare_cached("UPDATE maps SET listed_record = ?2, part = coalesce(part, ?3) WHERE uid = ?1")?;
            for (uid, record) in records {
                listed.execute(params![uid, record, game.key()])?;
            }
            // A better time was driven here, and the site does not show it yet.
            let mut insert = db.prepare_cached(
                "INSERT INTO rpg_ranks SELECT id, ?2, ?3, ?4 FROM maps WHERE uid = ?1
                 ON CONFLICT DO UPDATE SET rank = excluded.rank, time = excluded.time
                     WHERE time IS NULL OR excluded.time <= time",
            )?;
            for (uid, rank, time) in times {
                insert.execute(params![uid, login, rank, time])?;
            }
            db.execute(
                "INSERT INTO site_pages VALUES (?1, ?2, ?3, ?3)
                 ON CONFLICT DO UPDATE SET read_at = excluded.read_at",
                params![game.key(), login, at],
            )?;
        }
        Write::RankingAsked { game, at } => {
            db.execute("INSERT OR REPLACE INTO site_ranking_asked VALUES (?1, ?2)", params![game.key(), at])?;
        }
        Write::SiteRest { until } => {
            db.execute(
                "INSERT OR REPLACE INTO site_rest VALUES (1, max(?1, ifnull((SELECT until FROM site_rest), 0)))",
                [until],
            )?;
        }
        Write::ReplayAsked { site, uid, login, time, at } => {
            db.execute(
                "INSERT OR REPLACE INTO replays_asked VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![map_id(db, uid)?, site.name(), login, time, at],
            )?;
        }
        Write::ReplayAnswered { site, uid, login, time, found } => {
            db.execute(
                "UPDATE replays_asked SET answered = ?5 WHERE map_id = ?1 AND site = ?2 AND login = ?3 AND time = ?4",
                params![map_id(db, uid)?, site.name(), login, time, if *found { 1 } else { 2 }],
            )?;
        }
        Write::TmxRest { until } => {
            db.execute(
                "INSERT OR REPLACE INTO tmx_rest VALUES (1, max(?1, ifnull((SELECT until FROM tmx_rest), 0)))",
                [until],
            )?;
        }
        Write::ActivityAsked { game, at } => {
            db.execute("INSERT OR REPLACE INTO site_activity_asked VALUES (?1, ?2)", params![game.key(), at])?;
        }
        Write::TmxNumbers(numbers) => {
            let mut update = db.prepare_cached("UPDATE maps SET tmx_id = ?2 WHERE uid = ?1 AND tmx_id IS NULL")?;
            for (uid, number) in numbers {
                update.execute(params![uid, number])?;
            }
        }
        Write::MapOnRpg { uid, known } => {
            db.execute("UPDATE maps SET on_tmrpg = ?2 WHERE uid = ?1", params![uid, known])?;
        }
        Write::MapStars { uid, stars } => {
            db.execute("UPDATE maps SET stars = ?2 WHERE uid = ?1", params![uid, stars])?;
        }
        Write::MapTmxId { uid, tmx_id } => {
            db.execute("UPDATE maps SET tmx_id = ?2 WHERE uid = ?1", params![uid, tmx_id])?;
        }
        Write::Player { login, nickname, zone, at } => {
            db.prepare_cached(
                "INSERT INTO players(login, nickname, zone, first_seen, last_seen) VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT(login) DO UPDATE SET nickname = excluded.nickname, last_seen = excluded.last_seen,
                   zone = CASE excluded.zone WHEN '' THEN zone ELSE excluded.zone END,
                   first_seen = CASE first_seen WHEN 0 THEN excluded.first_seen ELSE first_seen END",
            )?
            .execute(params![login, nickname, zone, at])?;
        }
        Write::Run { server, uid, login, time, checkpoints, at } => {
            let server = server_id(db, server)?;
            save_run(db, map_id(db, uid)?, player_id(db, login)?, Some(server), *time, checkpoints, *at)?;
        }
        Write::DeleteRecord { uid, login } => {
            // All runs go, otherwise the next best one would come back as the record.
            let ids = params![map_id(db, uid)?, player_id(db, login)?];
            db.execute("DELETE FROM records WHERE map_id = ?1 AND player_id = ?2", ids)?;
            db.execute("DELETE FROM sections WHERE map_id = ?1 AND player_id = ?2", ids)?;
            db.execute("DELETE FROM section_places WHERE map_id = ?1 AND player_id = ?2", ids)?;
            db.execute("DELETE FROM runs WHERE map_id = ?1 AND player_id = ?2", ids)?;
            db.execute("DELETE FROM attempts WHERE map_id = ?1 AND player_id = ?2", ids)?;
        }
        Write::LiveRun { server, login, uid, checkpoints } => {
            db.prepare_cached("INSERT OR REPLACE INTO live_runs VALUES (?1, ?2, ?3, ?4)")?.execute(params![
                server_id(db, server)?,
                login,
                uid,
                pack(checkpoints)
            ])?;
        }
        Write::Attempt { server, login, uid, checkpoints, at } => {
            db.prepare_cached(
                "INSERT INTO attempts(map_id, player_id, server_id, ended_at, checkpoints) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![
                map_id(db, uid)?,
                player_id(db, login)?,
                server_id(db, server)?,
                at,
                pack(checkpoints)
            ])?;
        }
        Write::SectionPlaces { uid, login, sections } => {
            let (map, player) = (map_id(db, uid)?, player_id(db, login)?);
            let mut insert =
                db.prepare_cached("INSERT OR REPLACE INTO section_places VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for (section, time, from, to) in sections {
                insert.execute(params![map, player, *section as i64, time, from, to])?;
            }
        }
        Write::Route { uid, gates, time } => {
            let gates = pack_gates(gates);
            db.prepare_cached(
                "INSERT INTO routes(map_id, gates, time, number)
                 VALUES (?1, ?2, ?3, (SELECT coalesce(max(number), 0) + 1 FROM routes WHERE map_id = ?1))
                 ON CONFLICT DO UPDATE SET time = min(time, excluded.time)",
            )?
            .execute(params![map_id(db, uid)?, gates, time])?;
        }
        Write::SectionsSince { uid, at } => {
            db.execute("UPDATE maps SET sections_since = ?2 WHERE id = ?1", params![map_id(db, uid)?, at])?;
        }
        Write::SectionChoice { uid, login, section, time, kept, by, at } => {
            db.prepare_cached("INSERT OR REPLACE INTO section_choices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
                .execute(params![map_id(db, uid)?, player_id(db, login)?, *section as i64, time, kept, by, at])?;
        }
        Write::ClearLiveRun { server, login } => {
            db.prepare_cached("DELETE FROM live_runs WHERE server_id = ?1 AND login = ?2")?
                .execute(params![server_id(db, server)?, login])?;
        }
        Write::Queue { server, entries } => {
            let server = server_id(db, server)?;
            db.execute("DELETE FROM queue WHERE server_id = ?1", [server])?;
            let mut insert = db.prepare_cached("INSERT INTO queue VALUES (?1, ?2, ?3, ?4)")?;
            for (i, (uid, login)) in entries.iter().enumerate() {
                insert.execute(params![server, i as i64, uid, login])?;
            }
        }
        Write::WeeklyTrack { server, track } => {
            let ids = (server_id(db, server)?, map_id(db, &track.uid)?);
            db.execute("INSERT OR REPLACE INTO weekly_tracks VALUES (?1, ?2, ?3)", params![ids.0, track.week, ids.1])?;
        }
        Write::NoWeeklyTrack { server, week } => {
            let server = server_id(db, server)?;
            db.execute("DELETE FROM weekly_tracks WHERE server_id = ?1 AND week = ?2", params![server, week])?;
        }
        Write::WeeklyPlaces { server, week, places } => {
            let server = server_id(db, server)?;
            for (i, p) in places.iter().enumerate() {
                // Those of a week are written once: a prize that was sent stays so.
                db.execute(
                    "INSERT OR IGNORE INTO weekly_places VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        server,
                        week,
                        i as i64 + 1,
                        player_id(db, &p.login)?,
                        p.time,
                        p.coppers,
                        p.coppers.map(|_| "due")
                    ],
                )?;
            }
        }
        Write::PrizeState { server, week, place, state, why } => {
            let server = server_id(db, server)?;
            // Never back: neither what was paid, nor what was left to somebody, is due again.
            // One that was left may be sent with `/pay`, without a clear answer.
            let changed = db.execute(
                "UPDATE weekly_places SET state = ?4 WHERE server_id = ?1 AND week = ?2 AND place = ?3
                   AND (state = ?4 OR state = 'due' AND ?4 <> 'paid' OR state = 'sent' AND ?4 <> 'due'
                       OR state = 'failed' AND ?4 IN ('sent', 'paid'))",
                params![server, week, *place as i64, state],
            )?;
            let name = why_not_paid(*week, *place);
            if changed > 0 && !why.is_empty() {
                db.execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2, ?3)", params![server, name, why])?;
            } else if changed > 0 {
                db.execute("DELETE FROM settings WHERE server_id = ?1 AND name = ?2", params![server, name])?;
            }
        }
        Write::Bill { server, bill } => {
            // The same number again is from before the game server restarted.
            db.execute(
                "INSERT OR REPLACE INTO bills(server_id, bill, player_id, coppers, at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![server_id(db, server)?, bill.id, player_id(db, &bill.login)?, bill.coppers, bill.at],
            )?;
        }
        Write::BillEnded { server, id, paid, at } => {
            let server = server_id(db, server)?;
            if *paid {
                db.execute(
                    "INSERT INTO donations(server_id, player_id, coppers, at)
                     SELECT server_id, player_id, coppers, ?3 FROM bills WHERE server_id = ?1 AND bill = ?2",
                    params![server, id, at],
                )?;
            }
            db.execute("DELETE FROM bills WHERE server_id = ?1 AND bill = ?2", params![server, id])?;
        }
        Write::ServerMaps { server, uids } => {
            let server = server_id(db, server)?;
            let mut known = db.prepare_cached("SELECT uid FROM server_maps WHERE server_id = ?1")?;
            let mut gone: HashSet<String> =
                known.query_map([server], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for uid in uids {
                if !gone.remove(uid) {
                    db.prepare_cached("INSERT OR IGNORE INTO server_maps VALUES (?1, ?2)")?
                        .execute(params![server, uid])?;
                }
            }
            for uid in gone {
                db.prepare_cached("DELETE FROM server_maps WHERE server_id = ?1 AND uid = ?2")?
                    .execute(params![server, uid])?;
            }
        }
        Write::Rank { login, rank, by, at } => match rank_code(*rank) {
            Some(code) => {
                db.execute("INSERT OR REPLACE INTO ranks VALUES (?1, ?2, ?3, ?4)", params![login, code, by, at])?;
            }
            None => {
                db.execute("DELETE FROM ranks WHERE login = ?1", [login])?;
            }
        },
        Write::Account { login, main: Some(main), by, at } => {
            // It may never have come here.
            db.execute(
                "INSERT OR IGNORE INTO players(login, nickname) VALUES (?1,
                 coalesce((SELECT nickname FROM site_ranking WHERE login = ?1 AND nickname <> '' LIMIT 1), ?1))",
                [main],
            )?;
            db.execute("INSERT OR REPLACE INTO accounts VALUES (?1, ?2, ?3, ?4)", params![login, main, by, at])?;
        }
        Write::Account { login, main: None, .. } => {
            db.execute("DELETE FROM accounts WHERE login = ?1", [login])?;
        }
        Write::Ban { login, until, reason, by, at } => {
            db.execute(
                "INSERT OR REPLACE INTO bans VALUES (?1, ?2, ?3, ?4, ?5)",
                params![login, until, reason, by, at],
            )?;
        }
        Write::Unban { login } => {
            db.execute("DELETE FROM bans WHERE login = ?1", [login])?;
            db.execute("UPDATE shared_blacklist SET allowed = 1 WHERE login = ?1", [login])?;
        }
        Write::Mute { login, by, at } => {
            db.execute("INSERT OR REPLACE INTO mutes VALUES (?1, ?2, ?3)", params![login, by, at])?;
        }
        Write::Activity { server, at, kind, login, text, failure } => {
            let server = server.as_ref().map(|key| server_id(db, key)).transpose()?;
            db.prepare_cached(
                "INSERT INTO activity(server_id, at, kind, login, text, failure) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?
            .execute(params![server, at, kind.key(), login, text, failure])?;
        }
        Write::ForgetActivity { before } => {
            db.execute("DELETE FROM activity WHERE at < ?1", [before])?;
        }
        Write::Unmute { login } => {
            db.execute("DELETE FROM mutes WHERE login = ?1", [login])?;
        }
        Write::Chat { server, login, text, at } => {
            db.prepare_cached("INSERT INTO chat(server_id, at, login, text) VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![server_id(db, server)?, at, login, text])?;
        }
        Write::ForgetChat { before } => {
            db.execute("DELETE FROM chat WHERE at < ?1", [before])?;
        }
        Write::Live { server, live, at } => {
            let server = server_id(db, server)?;
            // Its name is not known in the first seconds: the one before stays until then.
            db.prepare_cached(
                "INSERT OR REPLACE INTO live_servers VALUES (?1,
                 coalesce(nullif(?2, ''), (SELECT name FROM live_servers WHERE server_id = ?1), ''), 1, ?3, ?4, ?5, ?6)",
            )?
                .execute(params![server, live.name, live.map, live.map_since, live.max_players, at])?;
            db.prepare_cached("DELETE FROM live_players WHERE server_id = ?1")?.execute([server])?;
            for p in &live.players {
                db.prepare_cached("INSERT INTO live_players VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![
                    server,
                    p.login,
                    p.nickname,
                    p.joined_at,
                    p.spectator
                ])?;
            }
        }
        Write::NotLive { server, at } => {
            let server = server_id(db, server)?;
            db.execute("UPDATE live_servers SET connected = 0, updated_at = ?2 WHERE server_id = ?1", [server, *at])?;
            db.execute("DELETE FROM live_players WHERE server_id = ?1", [server])?;
        }
        Write::Visit { server, login, joined_at, spectating, seconds, at } => {
            let (driving, watching) = if *spectating { (0, *seconds) } else { (*seconds, 0) };
            db.prepare_cached(
                "INSERT INTO visits(server_id, player_id, joined_at, left_at, driving, watching)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT DO UPDATE SET left_at = excluded.left_at,
                 driving = driving + excluded.driving, watching = watching + excluded.watching",
            )?
            .execute(params![
                server_id(db, server)?,
                player_id(db, login)?,
                joined_at,
                at,
                driving,
                watching
            ])?;
        }
        Write::PlayTime { uid, login, spectating, seconds, at } => {
            db.prepare_cached(
                "INSERT INTO play_time VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE
                 SET seconds = seconds + excluded.seconds, last_at = excluded.last_at",
            )?
            .execute(params![
                map_id(db, uid)?,
                player_id(db, login)?,
                1 + i64::from(*spectating),
                seconds,
                at
            ])?;
        }
        Write::Preference { login, name, value } => {
            db.execute("INSERT OR REPLACE INTO preferences VALUES (?1, ?2, ?3)", params![login, name, value])?;
        }
        Write::ReplayTimes { uid, login, time, checkpoints, gates, at } => {
            db.execute(
                "INSERT OR REPLACE INTO replay_times VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![map_id(db, uid)?, login, time, pack(checkpoints), at, pack_gates(gates)],
            )?;
        }
        Write::RecordRoute { uid, time, gates, at } => {
            db.execute(
                "INSERT OR REPLACE INTO record_routes VALUES (?1, ?2, ?3, ?4)",
                params![map_id(db, uid)?, time, pack_gates(gates), at],
            )?;
        }
        Write::RoundsRead { uid, at } => {
            db.execute("INSERT OR REPLACE INTO rounds_read VALUES (?1, ?2)", params![map_id(db, uid)?, at])?;
        }
        Write::Tmx { uid, track, replays, at } => {
            let time = replays.iter().map(|r| r.time).min();
            let map = map_id(db, uid)?;
            let awards = track.map(|t| t.awards);
            let released = track.and_then(|t| t.released);
            db.execute(
                "INSERT OR REPLACE INTO tmx_best(map_id, time, checked_at, awards, released) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![map, time, at, awards, released],
            )?;
            if let Some(track) = track {
                db.execute("UPDATE maps SET tmx_id = ?2 WHERE id = ?1", params![map, track.id])?;
            }
            db.execute("DELETE FROM tmx_replays WHERE map_id = ?1", [map])?;
            let mut insert = db.prepare_cached("INSERT OR IGNORE INTO tmx_replays VALUES (?1, ?2, ?3, ?4)")?;
            for replay in replays {
                insert.execute(params![map, replay.id, replay.time, replay.driver])?;
            }
        }
        Write::Rating { uid, login, value } => {
            let ids = params![map_id(db, uid)?, player_id(db, login)?, value];
            db.execute("INSERT OR REPLACE INTO ratings VALUES (?1, ?2, ?3)", ids)?;
        }
        Write::Deliver { server, service, subject, payload, at } => {
            if better_one_waits(db, server, service, subject, payload)? {
                return Ok(());
            }
            // Replacing gives a new id, so a delivery already under way cannot
            // mark the newer one as done.
            db.execute(
                "INSERT OR REPLACE INTO outbox(server_id, service, subject, payload, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![server_id(db, server)?, service, subject, payload, at],
            )?;
        }
        Write::Delivered { id } => {
            db.execute("DELETE FROM outbox WHERE id = ?1", [id])?;
        }
        Write::DeliveryFailed { id, error, not_before, give_up } => {
            db.execute(
                "UPDATE outbox SET attempts = attempts + 1, last_error = ?2, not_before = ?3, given_up = ?4
                 WHERE id = ?1",
                params![id, error, not_before, give_up],
            )?;
        }
    }
    Ok(())
}

/// Whether the waiting delivery is a faster run of the same player, not deleted since. What is not
/// a time, such as a vote, is always replaced.
fn better_one_waits(db: &Connection, server: &str, service: &str, subject: &str, payload: &str) -> Result<bool> {
    let read = |text: &str| -> Option<(String, String, i64)> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        let word = |name: &str| Some(value[name].as_str()?.to_owned());
        Some((word("uid")?, word("login")?, value["time"].as_i64()?))
    };
    let Some((.., new)) = read(payload) else { return Ok(false) };
    let waiting: Option<String> = db
        .query_row(
            "SELECT o.payload FROM outbox o JOIN servers s ON s.id = o.server_id
             WHERE s.key = ?1 AND o.service = ?2 AND o.subject = ?3 AND o.given_up = 0",
            [server, service, subject],
            |r| r.get(0),
        )
        .optional()?;
    let Some((uid, login, time)) = waiting.as_deref().and_then(read).filter(|(.., time)| *time < new) else {
        return Ok(false);
    };
    let driven =
        "SELECT EXISTS (SELECT 1 FROM runs r JOIN maps m ON m.id = r.map_id JOIN players p ON p.id = r.player_id
                  WHERE m.uid = ?1 AND p.login = ?2 AND r.time = ?3)";
    Ok(db.query_row(driven, params![uid, login, time], |r| r.get(0))?)
}

/// Saves a finished run, then updates the player's record.
pub(super) fn save_run(
    db: &Connection,
    map: i64,
    player: i64,
    server: Option<i64>,
    time: u32,
    checkpoints: &[u32],
    at: i64,
) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO runs(map_id, player_id, server_id, time, finished_at, checkpoints) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![map, player, server, time, at, pack(checkpoints)])?;
    let run = db.last_insert_rowid();
    db.prepare_cached(
        "INSERT INTO records VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE
         SET run_id = excluded.run_id, time = excluded.time, set_at = excluded.set_at
         WHERE excluded.time < time",
    )?
    .execute(params![map, player, run, time, at])?;
    Ok(())
}
