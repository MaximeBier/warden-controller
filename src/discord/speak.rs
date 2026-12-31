//! What is written in the channel of a chat goes to the game, as words: it is
//! never a command. Only the owner is heard, or every member with
//! `members_write`. Discord keeps out who may not write there, such as those
//! that the owner gave a timeout.

use super::{Room, home::Home, letters, lines::safe};
use crate::{game::dashboard::Origin, server::Shared};
use reqwest::Method;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::mpsc, time::Instant};

/// More would hide what players write.
const LONGEST: usize = 300;
/// A message, and an answer to another one. The others are not written by hand.
const WRITTEN: [i64; 2] = [0, 19];
/// Of one member, in this time.
const MESSAGES: usize = 5;
const TIME: Duration = Duration::from_secs(10);
/// As in Discord.
const LONGEST_NAME: usize = 32;

/// Who writes.
enum Who {
    Owner,
    /// The number, and the name shown in the game.
    Member(String, String),
}

/// When each member wrote last, and whether they know that it was too much.
#[derive(Default)]
struct Pace(HashMap<String, (VecDeque<Instant>, bool)>);

#[derive(Debug, PartialEq)]
enum Pass {
    Yes,
    /// Told once, so that the answers are not too many either.
    No {
        tell: bool,
    },
}

impl Pace {
    fn pass(&mut self, member: &str, now: Instant) -> Pass {
        let old = |at: &Instant| now.duration_since(*at) >= TIME;
        self.0.retain(|_, (times, _)| times.back().is_some_and(|at| !old(at)));
        let (times, told) = self.0.entry(member.to_owned()).or_default();
        while times.front().is_some_and(old) {
            times.pop_front();
        }
        if times.len() >= MESSAGES {
            return Pass::No { tell: !std::mem::replace(told, true) };
        }
        times.push_back(now);
        *told = false;
        Pass::Yes
    }
}

/// One message after the other, in the order they were written.
pub async fn run(shared: Arc<Shared>, home: Arc<Home>, mut messages: mpsc::UnboundedReceiver<Value>) {
    let mut pace = Pace::default();
    while let Some(message) = messages.recv().await {
        let Some((channel, server, who)) = destination(&shared, &home, &message) else { continue };
        let pass = match &who {
            Who::Owner => Pass::Yes,
            Who::Member(number, _) => pace.pass(number, Instant::now()),
        };
        let sent = match pass {
            Pass::Yes => send(&shared, server, &who, &message).await,
            Pass::No { tell: true } => Err("too many messages, wait a few seconds.".into()),
            Pass::No { tell: false } => continue,
        };
        let Err(why) = sent else { continue };
        let content = match &who {
            Who::Owner => format!("Not sent: {why}"),
            Who::Member(_, name) => format!("Not sent, {}: {why}", safe(name)),
        };
        let body = json!({ "content": content, "allowed_mentions": { "parse": [] } });
        if let Err(e) = home.rest.call(Method::POST, &format!("/channels/{channel}/messages"), Some(&body)).await {
            tracing::warn!("Discord: a message did not reach the game: {why} ({e})");
        }
    }
}

/// The channel, the key of the server it belongs to, and who wrote. Bots are not heard.
fn destination<'a>(shared: &'a Shared, home: &'a Home, message: &Value) -> Option<(&'a str, &'a str, Who)> {
    let author = &message["author"];
    let by_hand = message["type"].as_i64().is_some_and(|t| WRITTEN.contains(&t))
        && message["webhook_id"].is_null()
        && author["bot"] != true;
    if !by_hand || message["guild_id"] != home.guild.as_str() {
        return None;
    }
    let who = match author["id"].as_str()? {
        id if id == home.owner => Who::Owner,
        id if id == home.bot || !shared.config.discord.as_ref()?.members_write => return None,
        id => Who::Member(id.to_owned(), name(message)),
    };
    let (room, channel) = home.rooms.iter().find(|(_, channel)| message["channel_id"] == channel.as_str())?;
    let Room::Chat(server) = room else { return None };
    Some((channel, &shared.config.servers.get(*server)?.key, who))
}

async fn send(shared: &Shared, server: &str, who: &Who, message: &Value) -> Result<(), String> {
    let words = words(message);
    if words.is_empty() {
        return Err("only text goes to the game.".into());
    }
    if words.chars().count() > LONGEST {
        return Err(format!("{LONGEST} characters at most."));
    }
    let (by, origin, line) = match who {
        Who::Owner => {
            let by = shared.config.master_admins.first().ok_or("there is no master admin.")?;
            (by.clone(), Origin::Discord, format!("say {words}"))
        }
        Who::Member(_, name) => (name.clone(), Origin::Member, words),
    };
    let reply = shared.desks.ask(server, by, origin, line).await;
    if reply.ok { Ok(()) } else { Err(reply.text.join(" ")) }
}

/// The one that Discord shows, as far as the game can.
fn name(message: &Value) -> String {
    let author = &message["author"];
    let names = [&message["member"]["nick"], &author["global_name"], &author["username"]];
    let mut names = names.into_iter().filter_map(|n| Some(drawn(n.as_str()?))).filter(|n| !n.is_empty());
    names.next().map_or_else(|| "?".to_owned(), |n| n.chars().take(LONGEST_NAME).collect())
}

/// On one line, without what the font of the game does not have.
fn drawn(text: &str) -> String {
    let show = |c: char| match c {
        c if c.is_control() => Some(' '),
        // Pictures, and what joins them.
        '\u{10000}'.. | '\u{fe00}'..='\u{fe0f}' | '\u{20e3}' => None,
        c => (!letters::is_hidden(c)).then_some(c),
    };
    let shown: String = text.chars().filter_map(show).collect();
    shown.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a message says in the game.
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
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    drawn(&out)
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

    #[test]
    fn members_have_the_name_that_discord_shows() {
        let of = |nick: Value, global: Value| {
            name(&json!({ "member": { "nick": nick }, "author": { "global_name": global, "username": "leo_7" } }))
        };
        assert_eq!(of(json!("Léo 😀\n $f00x"), json!("Leo")), "Léo $f00x");
        assert_eq!(of(Value::Null, json!("Leo")), "Leo");
        assert_eq!(of(json!("😀"), json!("\u{3164}")), "leo_7");
        assert_eq!(of(json!("a".repeat(50)), Value::Null).len(), LONGEST_NAME);
    }

    #[test]
    fn a_member_does_not_fill_the_chat() {
        let (mut pace, start) = (Pace::default(), Instant::now());
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        for i in 0..MESSAGES as u64 {
            assert_eq!(pace.pass("7", at(i)), Pass::Yes);
        }
        assert_eq!(pace.pass("7", at(5)), Pass::No { tell: true });
        assert_eq!(pace.pass("7", at(6)), Pass::No { tell: false });
        assert_eq!(pace.pass("8", at(6)), Pass::Yes, "each one has their own");
        assert_eq!(pace.pass("7", at(10)), Pass::Yes);
        assert_eq!(pace.pass("7", at(10)), Pass::No { tell: true });
        assert_eq!(pace.pass("9", at(60)), Pass::Yes);
        assert_eq!(pace.0.len(), 1, "the others are forgotten");
    }
}
