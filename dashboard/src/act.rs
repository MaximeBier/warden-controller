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

/// What the command line proposes. Warden decides what it takes.
pub const COMMANDS: [(&str, &str); 28] = [
    ("/extend", "More time on this track"),
    ("/timeleft", "<time>, like 45, 1h30 or 90s"),
    ("/timelimit", "<minutes> [extension], for every track"),
    ("/skip", "Next track, without a vote"),
    ("/previous", "Back to the previous track"),
    ("/replay", "Play this track again next"),
    ("/restart", "Restart this track"),
    ("/pass", "Accept the vote"),
    ("/cancel", "Stop the vote"),
    ("/list", "[words], tracks with their numbers"),
    ("/juke", "<number or name>"),
    ("/clearqueue", "Empty the queue"),
    ("/add", "<TMX id>"),
    ("/shuffle", "Put the tracks in a random order"),
    ("/players", "Who is online"),
    ("/warn", "<login>"),
    ("/kick", "<login> [reason]"),
    ("/mute", "<login>"),
    ("/ban", "<login> <hours|forever> [reason]"),
    ("/bans", "Who is banned"),
    ("/mod", "<login>"),
    ("/ranks", "Friends and moderators"),
    ("/link", "<login> <main login>, two accounts of one player"),
    ("/accounts", "Linked accounts"),
    ("/delrec", "<rank>, a local record of this track"),
    ("/maxplayers", "<number>"),
    ("/names", "[minutes|off], how often the server names change"),
    ("/say", "<message>"),
];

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
    /// A reason, a message, a time or a whole command.
    pub text: String,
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
    /// What to ask for instead, to say yes.
    pub command: String,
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
        let text = line(&self.text, 200);
        match self.r#do.as_str() {
            "say" | "run" | "timeleft" if text.is_empty() => Err("Write something first."),
            // Typed like in the game, or the answer to a question.
            "run" => Ok(text),
            verb @ ("say" | "timeleft") => Ok(format!("{verb} {text}")),
            "add" => match tmx_id(what) {
                Some(id) => Ok(format!("add {id}")),
                None => Err("This is not a track number or link from tmnf.exchange."),
            },
            verb @ ("extend" | "relaunch") => Ok(verb.to_owned()),
            // The page has asked before.
            verb @ ("next" | "restart") => Ok(format!("{verb} confirm")),
            _ if !one_word => Err("This is not possible."),
            // Its week and its place.
            "prize" => match what.split_once('-') {
                Some((week, place)) if [week, place].iter().all(|n| n.parse::<u32>().is_ok()) => {
                    Ok(format!("prizes paid {week} {place}"))
                }
                _ => Err("This is not possible."),
            },
            verb @ ("juke" | "drop") => Ok(format!("{verb} uid:{what}")),
            "remove" => Ok(format!("remove uid:{what}")),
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
                Answer::failed("Warden does not answer. Check the logs to see if it was done.")
            }
            Err(_) => Answer::failed("Warden takes too long. Check the logs to see if it was done."),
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
        assert_eq!(command("run", "", "", " /extend\n").as_deref(), Some("/extend"));
        assert_eq!(command("timeleft", "", "", "1h30").as_deref(), Some("timeleft 1h30"));
        assert_eq!(command("restart", "", "", "").as_deref(), Some("restart confirm"));
        assert_eq!(command("prize", "20815-1", "", "").as_deref(), Some("prizes paid 20815 1"));
        for (verb, what, length) in [
            ("prize", "20815", ""),
            ("prize", "20815-x", ""),
            ("run", "", ""),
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
