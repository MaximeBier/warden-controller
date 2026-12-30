//! Keeps the ranks of tmrpg.com fresh with few requests: once a day the site
//! tells which tracks have a new record among the first ten, and those are read
//! again. The others follow slowly, the oldest first.

use super::tmrpg;
use crate::{
    config::Ranking,
    game::{Remote, records::Leaderboard, text},
    log::timed,
    server::{Shared, now},
    store::{RanksRead, Write},
};
use anyhow::{Context, Result};
use serde_json::Value;
use std::{
    collections::{HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};
use tokio::time::sleep;

const DAY: i64 = 24 * 3600;
/// Between two requests.
const PAUSE: Duration = Duration::from_secs(60);
/// More maps of the same name than this say nothing.
const ALIKE: usize = 3;

/// A map of the site, with its latest record.
#[derive(Debug, Clone, PartialEq)]
struct Change {
    tmx_id: Option<i64>,
    name: String,
    at: i64,
}

pub async fn keep(shared: Arc<Shared>) {
    keep_every(shared, PAUSE).await;
}

pub async fn keep_every(shared: Arc<Shared>, pause: Duration) {
    let mut games: Vec<Ranking> = shared.config.servers.iter().filter_map(|s| s.ranking).collect();
    games.sort_unstable();
    games.dedup();
    let (each_day, read) = (i64::from(shared.config.tmrpg.refresh_ranks), shared.config.tmrpg.read);
    let Ok(store) = shared.store.reader() else { return };
    if each_day == 0 || !read {
        return;
    }
    let mut changed: VecDeque<String> = VecDeque::new();
    // Tomorrow, or after a relaunch, they get another chance.
    let mut failed: HashSet<String> = HashSet::new();
    // A relaunch must not make it go faster.
    let mut last = now();
    loop {
        // The players come first.
        sleep(pause).await;
        if store.site_rest() > now() {
            continue;
        }
        if let Some(&game) = games.iter().find(|&&g| now() - store.activity_asked(g) >= DAY) {
            shared.store.write(Write::ActivityAsked { game, at: now() });
            failed.clear();
            match timed("reading the latest records of tmrpg.com".into(), latest(&shared, game)).await {
                Ok(changes) => {
                    let (found, unknown) = to_read(&changes, &store.ranks_read());
                    tracing::info!(
                        "latest {} records of tmrpg.com: {} tracks, {} to read again, {unknown} not here",
                        game.name(),
                        changes.len(),
                        found.len()
                    );
                    changed.extend(found.into_iter().filter(|uid| !changed.contains(uid)).collect::<Vec<_>>());
                }
                Err(e) => tracing::warn!("the latest {} records of tmrpg.com are not known: {e:#}", game.name()),
            }
            continue;
        }
        let uid = match changed.pop_front() {
            Some(uid) => uid,
            None if now() - last < DAY / each_day => continue,
            None => {
                last = now();
                let Some(uid) = store.oldest_ranks().into_iter().find(|uid| !failed.contains(uid)) else { continue };
                uid
            }
        };
        let reading = tmrpg::records(&shared, &uid);
        match timed("reading RPG ranks again".into(), reading).await {
            Ok(found) => {
                shared.store.write(Write::MapOnRpg { uid: uid.clone(), known: found.is_some() });
                let Some(found) = found else { continue };
                if let Some(stars @ 1..) = found.stars {
                    shared.store.write(Write::MapStars { uid: uid.clone(), stars });
                }
                let mut board = Leaderboard::new(found.records);
                board.catch_up(store.sent_times(Remote::Rpg.key(), &uid, now() - tmrpg::SLOWEST_UPDATE));
                let logins: Vec<_> = board.all().iter().map(|r| r.login.clone()).collect();
                tracing::debug!("RPG ranks of {uid} read again: {} players", logins.len());
                shared.store.write(Write::RpgRanks { uid, logins });
            }
            Err(e) => {
                tracing::warn!("RPG ranks of {uid} stay as they were: {e:#}");
                failed.insert(uid);
                // The site may be in trouble. What changed is still on its next list.
                changed.clear();
                last = now();
            }
        }
    }
}

async fn latest(shared: &Shared, game: Ranking) -> Result<Vec<Change>> {
    let address = format!("{}/activity/maps?game={}", shared.config.tmrpg.url, game.key());
    let answer = tmrpg::get(shared, address).await?.error_for_status()?.bytes().await?;
    parse(&answer)
}

/// One change for each map, with its latest date.
fn parse(answer: &[u8]) -> Result<Vec<Change>> {
    let answer: Value = serde_json::from_slice(answer)?;
    let rows = answer["events"].as_array().context("not a list of records")?;
    let mut changes: Vec<Change> = Vec::new();
    for row in rows {
        let name = row["map_name"].as_str().context("a record without the name of its map")?.to_owned();
        let at = whole(&row["timestamp"]).context("a record without its date")?;
        let tmx_id = whole(&row["map_id"]);
        match changes.iter_mut().find(|c| c.tmx_id == tmx_id && c.name == name) {
            Some(c) => c.at = c.at.max(at),
            None => changes.push(Change { tmx_id, name, at }),
        }
    }
    Ok(changes)
}

/// Written as a number or as a text.
fn whole(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_f64().map(|n| n as i64)).or_else(|| value.as_str()?.trim().parse().ok())
}

/// The maps whose ranks are older than their latest record, and how many of the
/// changed ones are not here.
fn to_read(changes: &[Change], maps: &[RanksRead]) -> (Vec<String>, usize) {
    let mut found = Vec::new();
    let mut unknown = 0;
    for change in changes {
        let mut here: Vec<&RanksRead> =
            maps.iter().filter(|m| m.tmx_id.is_some() && m.tmx_id == change.tmx_id).collect();
        if here.is_empty() {
            let name = bare(&change.name);
            here = maps.iter().filter(|m| m.tmx_id.is_none() && !name.is_empty() && bare(&m.name) == name).collect();
        }
        if here.is_empty() || here.len() > ALIKE {
            unknown += 1;
            tracing::debug!("a record on {} ({:?}), which is not here", change.name, change.tmx_id);
        } else {
            found.extend(here.iter().filter(|m| m.at < change.at).map(|m| m.uid.clone()));
        }
    }
    (found, unknown)
}

/// `Polaris [RPG]` on the site may be `$f00Polaris` in the game.
fn bare(name: &str) -> String {
    let name = text::searchable(name);
    let words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !["rpg", "mrpg"].contains(w));
    words.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_since_is_read_again() {
        let row = |id: &str, name: &str, at: i64| format!(r#"{{"map_id":{id},"map_name":"{name}","timestamp":{at}}}"#);
        let rows = [
            row("70001", "One", 500),
            row("70001", "One", 900),
            row("\"70002\"", "Two", 500),
            row("70003", "Polaris [RPG]", 500),
            row("70004", "Elsewhere", 500),
        ];
        let changes = parse(format!(r#"{{"events":[{}]}}"#, rows.join(",")).as_bytes()).unwrap();
        assert_eq!((changes.len(), changes[0].at), (4, 900));
        let map = |uid: &str, name: &str, tmx_id, at| RanksRead { uid: uid.into(), name: name.into(), tmx_id, at };
        let maps = [
            map("a", "Another name", Some(70001), 600),
            map("b", "Two", Some(70002), 600),
            map("c", "$f00Polaris", None, 0),
            map("d", "Polaris", Some(5), 0),
        ];
        assert_eq!(to_read(&changes, &maps), (vec!["a".to_owned(), "c".into()], 1));
        assert!(parse(b"{}").is_err() && parse(br#"{"events":[{"map_id":1}]}"#).is_err());
    }
}
