//! tmrpg.com: records of RPG maps, and replays of new personal bests.

use super::Failure;
use crate::{
    config::Tmrpg,
    game::{RemoteRecords, records::Record},
};
use anyhow::{Result, ensure};
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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

/// The page that plays the replay of a record. Its file has one of two names,
/// and the page leaves out the one that does not exist. Nothing is asked here.
pub fn viewer(uid: &str, login: &str, time: u32) -> Option<String> {
    // The game only opens addresses in http.
    let mut page = Url::parse("http://tmviewer.achepta.com/").ok()?;
    for from in ["tmx", "tmrpg"] {
        let mut file = Url::parse("https://replays.tmrpg.com/").ok()?;
        file.path_segments_mut().ok()?.push(uid).push(&format!("{login}_{time}_{from}.Replay.Gbx"));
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
