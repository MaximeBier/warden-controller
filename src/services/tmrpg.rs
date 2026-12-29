//! tmrpg.com: records of RPG maps, and replays of new personal bests.

use super::{Failure, replay};
use crate::{
    config::Tmrpg,
    game::{RemoteRecords, records::Record},
};
use anyhow::{Context, Result, ensure};
use reqwest::{Client, StatusCode, Url, header::HeaderMap};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
use tokio::{
    sync::Mutex,
    time::{Instant, sleep_until},
};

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

/// Records of a map. A map the site does not know gives `None`.
pub async fn records(http: &Client, config: &Tmrpg, uid: &str) -> Result<Option<RemoteRecords>> {
    ensure!(uid.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'), "unusual map UID");
    let url = format!("{}/api/pyxaseco/maps/{uid}/records", config.url);
    let response = http.get(url).send().await?;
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
    Ok(Some(RemoteRecords { records, stars: answer.stars }))
}

/// Where the site has a replay from, a part of the name of its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Upload {
    Tmx,
    /// Sent to the site.
    Tmrpg,
}

impl Upload {
    const ALL: [Self; 2] = [Self::Tmx, Self::Tmrpg];

    pub fn name(self) -> &'static str {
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
/// knowing it, both files are tried. None when the site does not have it.
pub async fn checkpoints(
    http: &Client,
    config: &Tmrpg,
    uid: &str,
    login: &str,
    time: u32,
    from: Option<Upload>,
) -> Result<Option<(Upload, Vec<u32>)>> {
    for from in Upload::ALL.into_iter().filter(|&f| from.is_none_or(|only| f == only)) {
        let file = replay_file(&config.replays_url, uid, login, time, from).context("replays_url is wrong")?;
        let mut response = http.get(file).send().await?;
        // It refuses what it does not have.
        if matches!(response.status(), StatusCode::FORBIDDEN | StatusCode::NOT_FOUND) {
            continue;
        }
        response = response.error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(part) = response.chunk().await? {
            bytes.extend_from_slice(&part);
            ensure!(bytes.len() <= MAX_REPLAY, "the replay is too large");
        }
        match tokio::task::spawn_blocking(move || replay::read(&bytes)).await? {
            Ok(r) if r.uid == uid && r.time == time && r.login.eq_ignore_ascii_case(login) => {
                let count = r.checkpoints.len();
                tracing::info!(
                    "replay of {login} in {time} on {uid} from tmrpg.com ({}): {count} checkpoints",
                    from.name()
                );
                if count > 0 {
                    return Ok(Some((from, r.checkpoints)));
                }
            }
            Ok(r) => tracing::warn!(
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

/// Whether the site has a file, from the first lines of its answer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    There,
    Absent,
    /// It does not want to be asked. To be left alone, for all servers.
    Unwelcome,
}

/// The files are in a store that answers 403 for what it does not have, with its
/// own number. Any other refusal protects the site.
fn look_of(status: StatusCode, headers: &HeaderMap) -> Option<Look> {
    match status {
        s if s.is_success() => Some(Look::There),
        StatusCode::NOT_FOUND => Some(Look::Absent),
        StatusCode::FORBIDDEN if headers.contains_key("x-amz-request-id") => Some(Look::Absent),
        StatusCode::SERVICE_UNAVAILABLE => Some(Look::Unwelcome),
        s if s.is_client_error() => Some(Look::Unwelcome),
        _ => None,
    }
}

/// One question at a time for all servers, and the time between two.
static LOOKING: Mutex<Option<Instant>> = Mutex::const_new(None);
const BETWEEN_LOOKS: Duration = Duration::from_secs(1);
const LEFT_ALONE: Duration = Duration::from_secs(24 * 3600);

/// Whether the site has this replay, without downloading it.
pub async fn look(http: &Client, config: &Tmrpg, uid: &str, login: &str, time: u32, from: Upload) -> Result<Look> {
    let file = replay_file(&config.replays_url, uid, login, time, from).context("replays_url is wrong")?;
    let mut not_before = LOOKING.lock().await;
    if let Some(next) = *not_before {
        if next > Instant::now() + BETWEEN_LOOKS {
            return Ok(Look::Unwelcome);
        }
        sleep_until(next).await;
    }
    let answer = http.head(file).send().await;
    *not_before = Some(Instant::now() + BETWEEN_LOOKS);
    let answer = answer?;
    let look = look_of(answer.status(), answer.headers());
    if look == Some(Look::Unwelcome) {
        *not_before = Some(Instant::now() + LEFT_ALONE);
        tracing::warn!(
            "tmrpg.com refuses to say which replays it has: {} {:?}. Not asked again for a day",
            answer.status(),
            answer.headers()
        );
    }
    look.with_context(|| format!("tmrpg.com answers {}", answer.status()))
}

/// The page that plays the replay of a record. Without knowing where it is from,
/// the page tries both files. Nothing is asked here.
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

pub async fn send(http: &Client, config: &Tmrpg, delivery: &Delivery) -> Result<(), Failure> {
    // The map may have been driven while the site did not answer.
    match records(http, config, &delivery.uid).await {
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
    fn an_absent_file_is_no_refusal() {
        let look = |status: u16, header: &'static str, value: &'static str| {
            let headers = HeaderMap::from_iter([(header.parse().unwrap(), value.parse().unwrap())]);
            look_of(StatusCode::from_u16(status).unwrap(), &headers)
        };
        assert_eq!(look(200, "content-type", "binary/octet-stream"), Some(Look::There));
        assert_eq!(look(403, "x-amz-request-id", "A1"), Some(Look::Absent));
        assert_eq!(look(404, "content-type", "text/html"), Some(Look::Absent));
        assert_eq!(look(403, "content-type", "text/html"), Some(Look::Unwelcome));
        assert_eq!(look(403, "cf-mitigated", "challenge"), Some(Look::Unwelcome));
        assert_eq!(look(429, "retry-after", "5"), Some(Look::Unwelcome));
        assert_eq!(look(405, "allow", "GET"), Some(Look::Unwelcome));
        assert_eq!(look(503, "server", "x"), Some(Look::Unwelcome));
        assert_eq!(look(500, "server", "x"), None);
    }

    #[test]
    fn answers_are_read() {
        let body = br#"{"game":"TMNF","challenge_uid":"abc","stars":4,"type":1,"records":[
            {"login":"x","nickname_raw":"$f00X","best_score":61000,"challenge_uid":"abc"},
            {"login":"y","nickname_raw":null,"best_score":0,"challenge_uid":"abc"}]}"#;
        let r = parse(body, "abc").unwrap().unwrap();
        assert_eq!((r.stars, r.records.len(), r.records[0].time), (Some(4), 1, 61000));
        assert!(parse(body, "other").is_err());
        assert!(parse(b"<html>", "abc").is_err());
        assert_eq!(parse(b"null", "abc").unwrap(), None);
    }
}
