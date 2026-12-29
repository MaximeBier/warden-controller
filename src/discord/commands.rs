//! `/thisweek` and `/nextweek` in Discord: the same as in the game, with the
//! same checks, for the owner of the bot alone.

use super::{LOOK_AGAIN, home::Home, lines::safe, rest::Problem};
use crate::{
    game::{dashboard::Origin, text},
    server::Shared,
};
use reqwest::Method;
use serde_json::{Value, json};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio::time::sleep;

const COMMANDS: [(&str, &str); 2] =
    [("thisweek", "Changes the track of this week"), ("nextweek", "Chooses the next track of the week")];
/// Discord shows no more choices than that, with no longer names.
const CHOICES: usize = 25;
const LONGEST_CHOICE: usize = 100;
/// By then, Warden has met the game servers that run.
const SOON: Duration = Duration::from_secs(5);
/// Only the one who asked reads the answer.
const PRIVATE: u64 = 1 << 6;
/// Instead of a track, with what is shown.
const AUTO: (&str, &str) = ("auto", "Chosen by Warden");
const OFF: (&str, &str) = ("off", "Off: no track of the week");
const NOT_FOUND: &str = "Track not found!";

/// Key and name of the servers with a track of the week.
fn servers(shared: &Shared) -> Vec<(String, String)> {
    let names = super::names(shared);
    let weekly = shared.config.servers.iter().filter(|s| s.weekly_track);
    weekly.map(|s| (s.key.clone(), super::name_of(&names, &s.key))).collect()
}

/// What Discord offers to those who may use it.
pub fn list(shared: &Shared) -> Value {
    let servers = servers(shared);
    let mut options = Vec::new();
    if servers.len() > 1 {
        let choices: Vec<_> =
            servers.iter().take(CHOICES).map(|(key, name)| json!({ "name": short(name), "value": key })).collect();
        options.push(json!({
            "type": 3, "name": "server", "description": "Which server", "required": true, "choices": choices
        }));
    }
    options.push(json!({
        "type": 3, "name": "track", "description": "A part of its name, or auto", "required": true, "autocomplete": true
    }));
    let command = |(name, description)| {
        // Without a permission, only the administrators see it.
        json!({
            "name": name, "description": description, "options": options,
            "default_member_permissions": "0", "contexts": [0]
        })
    };
    if servers.is_empty() { json!([]) } else { COMMANDS.into_iter().map(command).collect() }
}

pub async fn offer(home: &Home, commands: &Value) -> Result<(), Problem> {
    let path = format!("/applications/{}/guilds/{}/commands", home.application, home.guild);
    home.rest.call(Method::PUT, &path, Some(commands)).await.map(|_| ())
}

/// The names of the servers are only known once Warden has met them, and may change.
pub async fn keep(shared: &Shared, home: &Home) -> Infallible {
    // What was offered at the start may already be old: once more does no harm.
    let mut offered = Value::Null;
    let mut wait = SOON;
    loop {
        sleep(wait).await;
        wait = LOOK_AGAIN;
        let commands = list(shared);
        if commands != offered {
            match offer(home, &commands).await {
                Ok(()) => offered = commands,
                Err(e) => tracing::warn!("Discord did not take the commands: {e}"),
            }
        }
    }
}

fn short(name: &str) -> String {
    if name.chars().count() <= LONGEST_CHOICE {
        return name.to_owned();
    }
    name.chars().take(LONGEST_CHOICE - 1).chain(['…']).collect()
}

/// The tracks with these words, those that begin with them first.
fn search(shared: &Shared, server: &str, words: &str) -> Vec<(String, String)> {
    let Ok(reader) = shared.store.reader() else { return Vec::new() };
    let words = text::searchable(words);
    let mut found: Vec<(u8, String, String)> = Vec::new();
    for (uid, name, author) in reader.server_tracks(server) {
        let place = text::searchable(&name);
        let place = place.trim();
        let all = format!("{place} {}", author.to_lowercase());
        if words.split_whitespace().all(|w| all.contains(w)) {
            let order = if place == words.trim() { 0 } else { 2 - u8::from(place.starts_with(words.trim())) };
            found.push((order, uid, format!("{} ({author})", text::plain(&name).replace("$$", "$").trim())));
        }
    }
    found.sort_by_key(|(order, ..)| *order);
    found.into_iter().map(|(_, uid, name)| (uid, name)).collect()
}

/// One use of a command, or one letter more in the name of a track.
pub async fn answer(shared: Arc<Shared>, home: Arc<Home>, interaction: Value) {
    let (Some(id), Some(token)) = (interaction["id"].as_str(), interaction["token"].as_str()) else { return };
    let callback = format!("/interactions/{id}/{token}/callback");
    let respond = async |body: Value| {
        let sent = home.rest.call(Method::POST, &callback, Some(&body)).await;
        sent.map_err(|e| tracing::warn!("Discord did not take an answer: {e}")).is_ok()
    };
    let data = &interaction["data"];
    let option = |name: &str| {
        let options = data["options"].as_array()?;
        options.iter().find(|o| o["name"] == name)?["value"].as_str().map(str::to_owned)
    };
    let command = COMMANDS.iter().map(|(name, _)| *name).find(|name| data["name"] == *name);
    let user = &interaction["member"]["user"]["id"];
    let allowed = interaction["guild_id"] == home.guild.as_str() && *user == home.owner.as_str();
    let known = servers(&shared);
    let server = match option("server") {
        Some(key) => known.into_iter().map(|(k, _)| k).find(|k| *k == key),
        None => known.into_iter().map(|(k, _)| k).next(),
    };
    let track = option("track").unwrap_or_default();

    if interaction["type"] == 4 {
        let choice = |(uid, name): &(String, String)| json!({ "name": short(name), "value": format!("uid:{uid}") });
        let mut choices = Vec::new();
        if let Some(server) = server.filter(|_| allowed) {
            let typed = track.trim().to_lowercase();
            let words = words(command).iter().filter(|(word, _)| word.starts_with(&typed));
            choices.extend(words.map(|(word, name)| json!({ "name": name, "value": word })));
            choices.extend(find(&shared, server, track).await.iter().map(choice));
            choices.truncate(CHOICES);
        }
        respond(json!({ "type": 8, "data": { "choices": choices } })).await;
        return;
    }
    if interaction["type"] != 2 {
        return;
    }
    if !allowed {
        tracing::warn!("a command from Discord was refused to account {user}");
        respond(json!({ "type": 4, "data": { "content": "Only the owner may do this!", "flags": PRIVATE } })).await;
        return;
    }
    // Discord waits three seconds for this, then much longer for the rest.
    if !respond(json!({ "type": 5, "data": { "flags": PRIVATE } })).await {
        return;
    }
    let text = match (command, server) {
        (Some(command), Some(server)) => run(&shared, server, command, track).await,
        _ => "This command is not known any more!".into(),
    };
    let body = json!({ "content": safe(&text), "allowed_mentions": { "parse": [] } });
    let path = format!("/webhooks/{}/{token}/messages/@original", home.application);
    if let Err(e) = home.rest.call(Method::PATCH, &path, Some(&body)).await {
        tracing::warn!("Discord did not take the answer to a command: {e}");
    }
}

fn words(command: Option<&str>) -> &'static [(&'static str, &'static str)] {
    if command == Some("thisweek") { &[AUTO, OFF] } else { &[AUTO] }
}

async fn find(shared: &Arc<Shared>, server: String, words: String) -> Vec<(String, String)> {
    let shared = shared.clone();
    tokio::task::spawn_blocking(move || search(&shared, &server, &words)).await.unwrap_or_default()
}

async fn run(shared: &Arc<Shared>, server: String, command: &str, track: String) -> String {
    let word = words(Some(command)).iter().find(|(word, _)| track.trim().eq_ignore_ascii_case(word));
    let choice = match word {
        Some((word, _)) => (*word).to_owned(),
        None if track.starts_with("uid:") => track,
        // Sent before a choice was made.
        None => match &find(shared, server.clone(), track).await[..] {
            [] => return NOT_FOUND.into(),
            [(uid, _)] => format!("uid:{uid}"),
            [..] => return "Several tracks have these words. Choose one in the list!".into(),
        },
    };
    let Some(by) = shared.config.master_admins.first() else { return "There is no master admin!".into() };
    let line = format!("{command} {choice}");
    let reply = shared.desks.ask(&server, by.clone(), Origin::Discord, line).await;
    reply.text.join("\n").replace("$$", "$")
}
