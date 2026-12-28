//! What the page may ask of Warden. The dashboard decides nothing: it sends one
//! line to the local socket, and Warden checks the rights and does the rest.

use crate::config::Warden;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

/// Longer than what Warden itself allows for a track of TMX.
const PATIENCE: Duration = Duration::from_secs(100);
/// No answer of Warden is longer than that.
const LONGEST: u64 = 64 * 1024;

/// Of a ban: hours, or `forever`.
pub const LENGTHS: [(&str, &str); 6] =
    [("1", "1 hour"), ("3", "3 hours"), ("24", "1 day"), ("168", "1 week"), ("720", "30 days"), ("forever", "Forever")];

/// A form of the page.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Asked {
    /// Key of the server.
    pub server: String,
    pub r#do: String,
    /// The player, the track or its number on TMX.
    pub what: String,
    pub length: String,
    /// A reason, or a message.
    pub text: String,
    /// Said yes to a question of Warden.
    pub sure: String,
}

#[derive(Serialize)]
struct Request<'a> {
    server: &'a str,
    by: &'a str,
    command: &'a str,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub ok: bool,
    pub text: Vec<String>,
    pub confirm: Option<Question>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Question {
    pub question: String,
    pub warning: String,
    pub yes: String,
}

impl Answer {
    pub fn failed(why: &str) -> Self {
        Self { text: vec![why.to_owned()], ..Self::default() }
    }
}

/// The number of a track, alone or in the address of its page. Another site of
/// TMX gives other tracks the same numbers.
fn tmx_id(what: &str) -> Option<u64> {
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok();
    let what = what.trim();
    if what.bytes().all(|b| b.is_ascii_digit()) {
        return what.parse().ok();
    }
    let address = what.split_once("://").map_or(what, |(_, rest)| rest);
    let (host, path) = address.split_once('/')?;
    match host.trim_start_matches("www.") {
        "tmnf.exchange" => digits(path.split_once("trackshow/")?.1),
        "nations.tm-exchange.com" => digits(path.split_once("&id=").or(path.split_once("?id="))?.1),
        _ => None,
    }
}

/// One line, and nothing that could be taken for something else.
fn line(s: &str, most: usize) -> String {
    let clean: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.trim().chars().take(most).collect()
}

impl Asked {
    /// As typed in the game, or why it cannot be.
    fn command(&self) -> Result<String, &'static str> {
        let what = self.what.trim();
        let one_word =
            !what.is_empty() && what.len() <= 100 && !what.contains(|c: char| c.is_whitespace() || c.is_control());
        let sure = if self.sure == "1" { " confirm" } else { "" };
        let text = line(&self.text, 200);
        match self.r#do.as_str() {
            "say" if text.is_empty() => Err("Nothing was written."),
            "say" => Ok(format!("say {text}")),
            "add" => match tmx_id(what) {
                Some(id) => Ok(format!("add {id}{sure}")),
                None => Err("This is not the number or the address of a track of tmnf.exchange."),
            },
            verb @ ("next" | "relaunch") => Ok(verb.to_owned()),
            _ if !one_word => Err("This is not possible."),
            verb @ ("juke" | "drop") => Ok(format!("{verb} uid:{what}")),
            "remove" => Ok(format!("remove uid:{what}{sure}")),
            "ban" if LENGTHS.iter().any(|(length, _)| *length == self.length) => {
                Ok(format!("ban {what} {} {text}", self.length).trim_end().to_owned())
            }
            "kick" => Ok(format!("kick {what} {text}").trim_end().to_owned()),
            verb @ ("warn" | "mute" | "unmute" | "unban" | "friend" | "unfriend" | "mod" | "unmod") => {
                Ok(format!("{verb} {what}"))
            }
            _ => Err("This is not possible."),
        }
    }

    pub async fn send(&self, warden: &Warden) -> Answer {
        let command = match self.command() {
            Ok(command) => command,
            Err(why) => return Answer::failed(why),
        };
        let request = Request { server: &self.server, by: &warden.login, command: &command };
        let work = async {
            let mut stream = UnixStream::connect(&warden.socket).await?;
            let mut line = serde_json::to_vec(&request)?;
            line.push(b'\n');
            stream.write_all(&line).await?;
            let mut answer = Vec::new();
            stream.take(LONGEST).read_to_end(&mut answer).await?;
            Ok::<Answer, anyhow::Error>(serde_json::from_slice(&answer)?)
        };
        match timeout(PATIENCE, work).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(e)) => {
                eprintln!("Warden did not answer: {e:#}");
                Answer::failed("Warden does not answer. Look at the logs to know if it was done.")
            }
            Err(_) => Answer::failed("Warden takes too long. Look at the logs to know if it was done."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_given_by_number_or_address() {
        for (what, id) in [
            (" 685681 ", Some(685681)),
            ("https://tmnf.exchange/trackshow/685681", Some(685681)),
            ("tmnf.exchange/trackshow/685681?x=1", Some(685681)),
            ("https://nations.tm-exchange.com/main.aspx?action=trackshow&id=12#auto", Some(12)),
            ("https://tmuf.exchange/trackshow/685681", None),
            ("https://elsewhere.org/tmnf.exchange/trackshow/1", None),
            ("", None),
            ("12 confirm", None),
        ] {
            assert_eq!(tmx_id(what), id, "{what}");
        }
    }

    #[test]
    fn only_known_forms_become_a_command() {
        let command = |r#do: &str, what: &str, length: &str, text: &str| {
            let text = text.into();
            Asked { r#do: r#do.into(), what: what.into(), length: length.into(), text, ..Asked::default() }
                .command()
                .ok()
        };
        assert_eq!(command("ban", "bob", "24", "being\nrude ").as_deref(), Some("ban bob 24 being rude"));
        assert_eq!(command("kick", "bob", "", "").as_deref(), Some("kick bob"));
        assert_eq!(command("say", "", "", "\n hi\r\nall ").as_deref(), Some("say hi  all"));
        for (verb, what, length) in [
            ("ban", "bob", ""),
            ("ban", "bob", "24 x"),
            ("kick", "", ""),
            ("kick", "bob forever", ""),
            ("password", "x", ""),
            ("say", "", ""),
            ("", "bob", ""),
        ] {
            assert_eq!(command(verb, what, length, ""), None, "{verb} {what}");
        }
    }
}
