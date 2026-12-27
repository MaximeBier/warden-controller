//! TMX, the site where maps are published.

use crate::game::MapInfo;
use anyhow::{Context, Result, ensure};
use reqwest::Client;

pub const URL: &str = "https://tmnf.exchange";
const MAX_SIZE: usize = 16 * 1024 * 1024;

/// Downloads a map file. Hidden maps work too, as long as their number is known.
pub async fn download(http: &Client, site: &str, id: i64) -> Result<(MapInfo, Vec<u8>)> {
    let response = http.get(format!("{site}/trackgbx/{id}")).send().await?;
    ensure!(response.status().is_success(), "TMX answered {}", response.status());
    let bytes = response.bytes().await?;
    ensure!(bytes.len() <= MAX_SIZE, "the file is too large");
    Ok((read_header(&bytes)?, bytes.to_vec()))
}

/// Reads the description that every map file carries in clear text.
pub fn read_header(file: &[u8]) -> Result<MapInfo> {
    ensure!(file.starts_with(b"GBX"), "this is not a map file");
    let find = |needle: &[u8]| file.windows(needle.len()).position(|w| w == needle);
    let start = find(b"<header ").context("the map has no description")?;
    let end = find(b"</header>").filter(|&e| e > start).context("the map has no description")? + 9;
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
    ensure!(kind == "challenge", "this is not a TrackMania Forever map");
    ensure!(!map.uid.is_empty() && !map.uid.contains(char::is_whitespace), "the map has no UID");
    ensure!(map.environment == "Stadium", "this map is not a Stadium map");
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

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
