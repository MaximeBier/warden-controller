//! What the owner writes in the channel of a chat goes to the game, as words:
//! it is never a command, and nobody else is heard.

use super::{Room, home::Home};
use crate::{game::dashboard::Origin, server::Shared};
use reqwest::Method;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::mpsc;

/// More would hide what players write.
const LONGEST: usize = 300;
/// A message, and an answer to another one. The others are not written by hand.
const WRITTEN: [i64; 2] = [0, 19];

/// One message after the other, in the order they were written.
pub async fn run(shared: Arc<Shared>, home: Arc<Home>, mut messages: mpsc::UnboundedReceiver<Value>) {
    while let Some(message) = messages.recv().await {
        let Some((channel, server)) = destination(&shared, &home, &message) else { continue };
        let Err(why) = send(&shared, server, &message).await else { continue };
        let body = json!({ "content": format!("Not sent: {why}"), "allowed_mentions": { "parse": [] } });
        if let Err(e) = home.rest.call(Method::POST, &format!("/channels/{channel}/messages"), Some(&body)).await {
            tracing::warn!("Discord: a message did not reach the game: {why} ({e})");
        }
    }
}

/// The channel, and the key of the server it belongs to. The bot itself is not the owner.
fn destination<'a>(shared: &'a Shared, home: &'a Home, message: &Value) -> Option<(&'a str, &'a str)> {
    let by_hand = message["type"].as_i64().is_some_and(|t| WRITTEN.contains(&t)) && message["webhook_id"].is_null();
    if !by_hand || message["author"]["id"] != home.owner.as_str() || message["guild_id"] != home.guild.as_str() {
        return None;
    }
    let (room, channel) = home.rooms.iter().find(|(_, channel)| message["channel_id"] == channel.as_str())?;
    let Room::Chat(server) = room else { return None };
    Some((channel, &shared.config.servers.get(*server)?.key))
}

async fn send(shared: &Shared, server: &str, message: &Value) -> Result<(), String> {
    let words = words(message);
    if words.is_empty() {
        return Err("only text goes to the game.".into());
    }
    if words.chars().count() > LONGEST {
        return Err(format!("{LONGEST} characters at most."));
    }
    let by = shared.config.master_admins.first().ok_or("there is no master admin.")?;
    let reply = shared.desks.ask(server, by.clone(), Origin::Discord, format!("say {words}")).await;
    if reply.ok { Ok(()) } else { Err(reply.text.join(" ")) }
}

/// On one line, without what the font of the game does not have.
fn words(message: &Value) -> String {
    let mut out = String::new();
    let mut rest = message["content"].as_str().unwrap_or_default();
    while let Some(c) = rest.chars().next() {
        let mark = rest.strip_prefix('<').and_then(|r| r.split_once('>'));
        if let Some((name, after)) = mark.and_then(|(mark, after)| Some((named(mark, message)?, after))) {
            out.push_str(&name);
            rest = after;
            continue;
        }
        match c {
            c if c.is_control() => out.push(' '),
            // Pictures, and what joins them.
            '\u{10000}'.. | '\u{fe00}'..='\u{fe0f}' | '\u{20e3}' => {}
            '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' => {}
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What stands between `<` and `>` for Discord: numbers, which say nothing in the game.
fn named(mark: &str, message: &Value) -> Option<String> {
    let is_id = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    if let Some(id) = mark.strip_prefix('@').map(|id| id.trim_start_matches('!')).filter(|id| is_id(id)) {
        let who = message["mentions"].as_array()?.iter().find(|u| u["id"] == id)?;
        let name = who["global_name"].as_str().or(who["username"].as_str())?;
        return Some(format!("@{name}"));
    }
    let (name, id) = mark.strip_prefix('a').unwrap_or(mark).strip_prefix(':')?.split_once(':')?;
    is_id(id).then(|| format!(":{name}:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_go_to_the_game() {
        let of = |content: &str| {
            words(&json!({ "content": content, "mentions": [{ "id": "7", "username": "leo", "global_name": null }] }))
        };
        assert_eq!(of("  gg\n  <@7>, nice 😀 run ❤\u{fe0f} "), "gg @leo, nice run ❤");
        assert_eq!(of("<:pog:12> <a:dance:3> a < b > c <@99>"), ":pog: :dance: a < b > c <@99>");
        assert_eq!(of("été <3 $f00"), "été <3 $f00");
        assert_eq!(of("😀😀"), "");
    }
}
