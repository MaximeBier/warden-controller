//! TMX, the site where maps are published.

use super::refusal;
use crate::{
    game::{
        MapInfo,
        replays::{TmxMap, TmxReplay, TmxTrack},
    },
    server::{Shared, now},
    store::Write,
};
use anyhow::{Context, Result, ensure};
use reqwest::StatusCode;
use serde::{Deserialize, de::DeserializeOwned};
use std::time::Duration;
use time::{
    Date,
    macros::{date, format_description},
};

pub const URL: &str = "https://tmnf.exchange";
const MAX_SIZE: usize = 16 * 1024 * 1024;

/// Why a map cannot be added, in words for the player who asked.
#[derive(Debug)]
pub struct Refused(pub &'static str);

impl std::error::Error for Refused {}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// What to tell the player. The details are for the log.
pub fn explain(error: &anyhow::Error) -> String {
    let text = match error.downcast_ref::<Refused>() {
        Some(refused) => refused.0,
        None if error.chain().any(|e| e.is::<reqwest::Error>()) => "TMX is not responding, try again later!",
        None if format!("{error:#}").contains("already") => "Track already in server list!",
        None => "The server refused this track!",
    };
    text.into()
}

/// Between two requests of the same search.
pub const PAUSE: Duration = Duration::from_secs(2);

/// The answer to a part of an address. After a refusal, nothing is read without somebody asking.
async fn get(shared: &Shared, path: String) -> Result<Vec<u8>> {
    let mut response = shared.http.get(format!("{}/{path}", shared.tmx_url)).send().await?;
    if let Some(rest) = refusal(&response) {
        tracing::warn!("TMX refused with {}: only what players ask for during {rest} s", response.status());
        shared.store.write(Write::TmxRest { until: now() + rest });
    }
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Refused("No such track on TMX!").into());
    }
    response = response.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(part) = response.chunk().await? {
        bytes.extend_from_slice(&part);
        ensure!(bytes.len() <= MAX_SIZE, Refused("The file is too large!"));
    }
    Ok(bytes)
}

/// Downloads a map file. Hidden maps work too, as long as their number is known.
pub async fn download(shared: &Shared, id: i64) -> Result<(MapInfo, Vec<u8>)> {
    let bytes = get(shared, format!("trackgbx/{id}")).await?;
    Ok((read_header(&bytes)?, bytes))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Page<T> {
    results: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Track {
    track_id: i64,
    awards: Option<i64>,
    updated_at: Option<String>,
    /// When the first version was sent.
    uploaded_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    replay_id: i64,
    replay_time: i64,
    user: Option<User>,
    /// The version of the track it was driven on: when that one was sent.
    track_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct User {
    name: Option<String>,
}

async fn search<T: DeserializeOwned>(shared: &Shared, path: String) -> Result<Vec<T>> {
    let page: Page<T> = serde_json::from_slice(&get(shared, path).await?).context("unreadable answer of TMX")?;
    Ok(page.results)
}

/// The map on TMX and the best replay of each player there. The list has replays sent before the
/// track was changed too, by those who sent none since: most of them are of another track.
pub async fn map(shared: &Shared, uid: &str) -> Result<TmxMap> {
    ensure!(uid.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'), "unusual map UID");
    let tracks: Vec<Track> =
        search(shared, format!("api/tracks?fields=TrackId,Awards,UpdatedAt,UploadedAt&uid={uid}")).await?;
    let Some(track) = tracks.first() else { return Ok(TmxMap::default()) };
    tokio::time::sleep(PAUSE).await;
    let id = track.track_id;
    let path = format!("api/replays?fields=ReplayId,ReplayTime,User.Name,TrackAt&trackId={id}&best=1&count=100");
    let rows: Vec<Row> = search(shared, path).await?;
    let is_older = |r: &Row| r.track_at.is_some() && track.updated_at.is_some() && r.track_at != track.updated_at;
    let read = |r: Row| {
        let driver = r.user.and_then(|u| u.name).unwrap_or_else(|| "?".into());
        Some(TmxReplay { id: r.replay_id, time: u32::try_from(r.replay_time).ok()?, driver })
    };
    let (older, rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(is_older);
    let list = |rows: Vec<Row>| rows.into_iter().filter_map(read).collect();
    let awards = track.awards.unwrap_or_default();
    let released = track.uploaded_at.as_deref().and_then(day);
    Ok(TmxMap { track: Some(TmxTrack { id, awards, released }), replays: list(rows), older: list(older) })
}

/// The day of `2021-06-25T14:58:25`, since 1970. An empty date is the year 1 there.
fn day(at: &str) -> Option<i64> {
    let date = Date::parse(at.get(..10)?, format_description!("[year]-[month]-[day]")).ok()?;
    Some((date - date!(1970 - 01 - 01)).whole_days()).filter(|&days| days > 0)
}

pub async fn replay(shared: &Shared, id: i64) -> Result<Vec<u8>> {
    get(shared, format!("recordgbx/{id}")).await
}

/// Reads the description that every map file carries in clear text.
pub fn read_header(file: &[u8]) -> Result<MapInfo> {
    ensure!(file.starts_with(b"GBX"), Refused("This is not a track file!"));
    let find = |needle: &[u8]| file.windows(needle.len()).position(|w| w == needle);
    let start = find(b"<header ").ok_or(Refused("The track file is damaged!"))?;
    let end = find(b"</header>").filter(|&e| e > start).ok_or(Refused("The track file is damaged!"))? + 9;
    let text = String::from_utf8_lossy(&file[start..end]);

    let mut map = MapInfo::default();
    let mut kind = String::new();
    let mut reader = quick_xml::Reader::from_str(&text);
    loop {
        use quick_xml::events::Event;
        match reader.read_event()? {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let get = |name: &str| -> String {
                    let value = e.try_get_attribute(name).ok().flatten();
                    value.and_then(|a| a.unescape_value().ok()).map(|v| v.into_owned()).unwrap_or_default()
                };
                match e.name().as_ref() {
                    b"header" => kind = get("type"),
                    b"ident" => (map.uid, map.name, map.author) = (get("uid"), get("name"), get("author")),
                    b"desc" => map.environment = get("envir"),
                    b"times" => map.author_time = get("authortime").parse().ok().filter(|&t| t > 0),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    ensure!(kind == "challenge", Refused("This is not a TrackMania Forever track!"));
    ensure!(!map.uid.is_empty() && !map.uid.contains(char::is_whitespace), Refused("The track file is damaged!"));
    ensure!(map.environment == "Stadium", Refused("This is not a Stadium track!"));
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_of_a_track_is_read() {
        assert_eq!(day("1970-01-02T23:59:59"), Some(1));
        assert_eq!(day("2021-06-25T14:58:25.17"), Some(18_803));
        for nothing in ["", "0001-01-01T00:00:00", "2021-13-01T00:00:00", "yesterday", "aaaaaaaaa\u{e9}"] {
            assert_eq!(day(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn header_is_read() {
        let file = |envir: &str| {
            let mut f = b"GBX\x06\0BUCR\0\0\x04\x03".to_vec();
            f.extend(format!(r#"<header type="challenge" version="TMr.6.0.0"><ident uid="Uid_1" name="$f00A &amp; B" author="bob"/><desc envir="{envir}" mood="Day"/><times bronze="1" authortime="61230"/></header>"#).bytes());
            f.extend([0xff, 0]);
            f
        };
        let map = read_header(&file("Stadium")).unwrap();
        assert_eq!((map.uid.as_str(), map.name.as_str(), map.author_time), ("Uid_1", "$f00A & B", Some(61230)));
        assert!(read_header(&file("Island")).is_err());
        assert!(read_header(b"<html>").is_err());
        assert!(read_header(b"GBX nothing").is_err());
    }
}
