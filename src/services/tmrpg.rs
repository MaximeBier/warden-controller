//! tmrpg.com: records of RPG maps, and replays of new personal bests.

use super::{Failure, replay};
use crate::{
    config::Ranking,
    game::{RemoteRecords, records::Record, replays::SiteRun, route::Gate},
    server::{Shared, now},
    store::Write,
};
use anyhow::{Context, Result, ensure};
use reqwest::{Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};
use time::{OffsetDateTime, format_description::well_known::Rfc2822};

const DAY: i64 = 24 * 3600;

/// A replay waiting to be sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    pub file: PathBuf,
    pub uid: String,
    pub login: String,
    pub time: u32,
}

#[derive(Deserialize)]
struct Answer {
    game: Option<String>,
    challenge_uid: Option<String>,
    stars: Option<i64>,
    records: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    login: String,
    nickname_raw: Option<String>,
    best_score: i64,
}

/// Asks the site for something.
pub async fn get(shared: &Shared, address: String) -> reqwest::Result<Response> {
    Ok(heed(shared, shared.http.get(address).send().await?))
}

/// When the site refuses, Warden reads nothing from it in the background for a
/// day, or for as long as the site says.
fn heed(shared: &Shared, response: Response) -> Response {
    if matches!(response.status(), StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS) {
        let after = response.headers().get("retry-after").and_then(|h| h.to_str().ok());
        let rest = rest(after, now());
        tracing::warn!("tmrpg.com refused with {}: no more reading in the background for {rest} s", response.status());
        shared.store.write(Write::SiteRest { until: now() + rest });
    }
    response
}

/// `Retry-After` is in seconds or a date.
fn rest(after: Option<&str>, now: i64) -> i64 {
    let date = |s: &str| Some(OffsetDateTime::parse(s, &Rfc2822).ok()?.unix_timestamp() - now);
    let asked = after.and_then(|s| s.trim().parse().ok().or_else(|| date(s.trim())));
    asked.unwrap_or(0).clamp(DAY, 30 * DAY)
}

/// Records of a map. A map the site does not know gives `None`.
pub async fn records(shared: &Shared, uid: &str) -> Result<Option<RemoteRecords>> {
    ensure!(uid.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'), "unusual map UID");
    let url = format!("{}/api/pyxaseco/maps/{uid}/records", shared.config.tmrpg.url);
    let response = get(shared, url).await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    parse(&response.error_for_status()?.bytes().await?, uid)
}

fn parse(body: &[u8], uid: &str) -> Result<Option<RemoteRecords>> {
    let answer: Option<Answer> = serde_json::from_slice(body)?;
    let Some(answer) = answer else { return Ok(None) };
    ensure!(answer.challenge_uid.is_none_or(|u| u == uid), "the site answered for another map");
    if answer.records.is_empty() && answer.stars.is_none() {
        return Ok(None);
    }
    let records = answer
        .records
        .into_iter()
        .filter_map(|r| {
            Some(Record {
                nickname: r.nickname_raw.filter(|n| !n.is_empty()).unwrap_or_else(|| r.login.clone()),
                login: r.login,
                time: u32::try_from(r.best_score).ok().filter(|&t| t > 0)?,
                set_at: 0,
                checkpoints: Vec::new(),
            })
        })
        .collect();
    let part = answer.game.as_deref().and_then(Ranking::from_key);
    Ok(Some(RemoteRecords { records, stars: answer.stars, part }))
}

/// Where the site has a replay from, a part of the name of its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upload {
    Tmx,
    /// Sent to the site.
    Tmrpg,
}

impl Upload {
    const ALL: [Self; 2] = [Self::Tmx, Self::Tmrpg];

    fn name(self) -> &'static str {
        match self {
            Self::Tmx => "tmx",
            Self::Tmrpg => "tmrpg",
        }
    }
}

const MAX_REPLAY: usize = 16 * 1024 * 1024;

fn replay_file(site: &str, uid: &str, login: &str, time: u32, from: Upload) -> Option<Url> {
    let mut file = Url::parse(site).ok()?;
    file.path_segments_mut().ok()?.pop_if_empty().push(uid).push(&format!("{login}_{time}_{}.Replay.Gbx", from.name()));
    Some(file)
}

/// Checkpoints of a record, from its replay and where that is from. Without
/// knowing it, both files are tried. With the checkpoints of the track, also the
/// order it took them in. None when the site does not have it.
pub async fn checkpoints(
    shared: &Shared,
    uid: &str,
    login: &str,
    time: u32,
    from: Option<Upload>,
    gates: Option<Arc<Vec<Gate>>>,
) -> Result<Option<SiteRun>> {
    for from in Upload::ALL.into_iter().filter(|&f| from.is_none_or(|only| f == only)) {
        let file =
            replay_file(&shared.config.tmrpg.replays_url, uid, login, time, from).context("replays_url is wrong")?;
        let mut response = shared.http.get(file).send().await?;
        // It refuses what it does not have.
        if matches!(response.status(), StatusCode::FORBIDDEN | StatusCode::NOT_FOUND) {
            continue;
        }
        response = heed(shared, response).error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(part) = response.chunk().await? {
            bytes.extend_from_slice(&part);
            ensure!(bytes.len() <= MAX_REPLAY, "the replay is too large");
        }
        let gates = gates.clone();
        let read = move || {
            let run = replay::read(&bytes)?;
            let order = gates.map(|g| replay::order(&bytes, &run, &g)).unwrap_or_default();
            anyhow::Ok((run, order))
        };
        match tokio::task::spawn_blocking(read).await? {
            Ok((r, order)) if r.uid == uid && r.time == time && r.login.eq_ignore_ascii_case(login) => {
                let count = r.checkpoints.len();
                tracing::info!(
                    "replay of {login} in {time} on {uid} from tmrpg.com ({}): {count} checkpoints",
                    from.name()
                );
                if count > 0 {
                    return Ok(Some((from, r.checkpoints, order)));
                }
            }
            Ok((r, _)) => tracing::warn!(
                "the replay of {login} in {time} on {uid} from tmrpg.com ({}) is of {} in {} on {}",
                from.name(),
                r.login,
                r.time,
                r.uid
            ),
            Err(e) => tracing::warn!("a replay of tmrpg.com cannot be read: {e:#}"),
        }
    }
    Ok(None)
}

/// The page that plays the replay of a record. Without knowing which file the
/// site has, the page tries both. Nothing is asked here.
pub fn viewer(uid: &str, login: &str, time: u32, from: Option<Upload>) -> Option<String> {
    // The game only opens addresses in http.
    let mut page = Url::parse("http://tmviewer.achepta.com/").ok()?;
    for from in Upload::ALL.into_iter().filter(|&f| from.is_none_or(|only| f == only)) {
        let file = replay_file("https://replays.tmrpg.com", uid, login, time, from)?;
        page.query_pairs_mut().append_pair("replay", file.as_str());
    }
    Some(page.into())
}

#[derive(Deserialize)]
struct UploadUrl {
    url: String,
}

pub async fn send(shared: &Shared, delivery: &Delivery) -> Result<(), Failure> {
    let (http, config) = (&shared.http, &shared.config.tmrpg);
    // The map may have been driven while the site did not answer.
    match records(shared, &delivery.uid).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(Failure::Final("the site does not know this map".into())),
        Err(e) => return Err(Failure::Retry(e.to_string())),
    }
    let replay = match tokio::fs::read(&delivery.file).await {
        Ok(bytes) if bytes.starts_with(b"GBX") => bytes,
        Ok(_) => return Err(Failure::Final("the saved replay is not valid".into())),
        Err(e) => return Err(Failure::Final(format!("the replay file cannot be read: {e}"))),
    };
    let response = http.post(format!("{}/createReplayUrl", config.url)).header("content-length", 0).send().await?;
    let response = heed(shared, response);
    let answer: UploadUrl = response.error_for_status()?.json().await?;
    let url = Url::parse(&answer.url).map_err(|_| Failure::Retry("the site gave no usable address".into()))?;
    let known = url.host_str().is_some_and(|h| config.upload_hosts.iter().any(|a| a == h));
    if !known {
        return Err(Failure::Retry(format!(
            "upload to {} is not allowed",
            url.host_str().unwrap_or("an unknown host")
        )));
    }
    http.put(url).header("content-type", "application/octet-stream").body(replay).send().await?.error_for_status()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_lasts_a_day_or_longer() {
        assert_eq!([None, Some("60"), Some("soon")].map(|s| rest(s, 0)), [DAY; 3]);
        assert_eq!(rest(Some("172800"), 0), 2 * DAY);
        assert_eq!(rest(Some("Sun, 04 Jan 1970 00:00:00 GMT"), 0), 3 * DAY);
        assert_eq!(rest(Some("99999999999"), 0), 30 * DAY);
    }

    #[test]
    fn answers_are_read() {
        let body = br#"{"game":"TMNF","challenge_uid":"abc","stars":4,"type":1,"records":[
            {"login":"x","nickname_raw":"$f00X","best_score":61000,"challenge_uid":"abc"},
            {"login":"y","nickname_raw":null,"best_score":0,"challenge_uid":"abc"}]}"#;
        let r = parse(body, "abc").unwrap().unwrap();
        assert_eq!((r.stars, r.records.len(), r.records[0].time), (Some(4), 1, 61000));
        assert_eq!(r.part, Some(Ranking::Rpg));
        let mini = br#"{"game":"tmnf-mini","stars":6,"type":0,"records":[]}"#;
        assert_eq!(parse(mini, "abc").unwrap().unwrap().part, Some(Ranking::Mini));
        assert!(parse(body, "other").is_err());
        assert!(parse(b"<html>", "abc").is_err());
        assert_eq!(parse(b"null", "abc").unwrap(), None);
    }
}
