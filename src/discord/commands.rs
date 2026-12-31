//! The commands of Discord: the same as in the game, with the same checks, for
//! the owner of the bot alone. Discord hides them from the others, and Warden
//! looks at who asks each time.

use super::{LOOK_AGAIN, PRIVATE, home::Home, lines::safe, rest::Problem};
use crate::{
    game::{
        dashboard::{Origin, Question},
        text,
    },
    server::Shared,
};
use reqwest::Method;
use serde_json::{Value, json};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio::time::sleep;

/// What a command asks for, after the server.
#[derive(Clone, Copy, PartialEq)]
enum Wants {
    Track,
    Player,
    Nothing,
    /// Not even the server: it is for all of them.
    NoServer,
}

struct Command {
    name: &'static str,
    description: &'static str,
    wants: Wants,
}

const COMMANDS: [Command; 6] = [
    command("thisweek", "Changes the track of this week", Wants::Track),
    command("nextweek", "Chooses the next track of the week", Wants::Track),
    command("next", "Skips the current track", Wants::Nothing),
    command("restart", "Restarts the current track", Wants::Nothing),
    command("kick", "Kicks a player from the server", Wants::Player),
    command("relaunch", "Relaunches Warden, not the game", Wants::NoServer),
];

const fn command(name: &'static str, description: &'static str, wants: Wants) -> Command {
    Command { name, description, wants }
}

/// Discord shows no more choices than that, with no longer names.
const CHOICES: usize = 25;
const LONGEST_CHOICE: usize = 100;
/// By then, Warden has met the game servers that run.
const SOON: Duration = Duration::from_secs(5);
/// Instead of a track, with what is shown.
const AUTO: (&str, &str) = ("auto", "Chosen by Warden");
const OFF: (&str, &str) = ("off", "Off: no track of the week");
const NOT_FOUND: &str = "Track not found!";
/// Before the login of a player that was chosen.
const LOGIN: &str = "login:";
/// Of why somebody is kicked.
const LONGEST_REASON: usize = 100;
/// Before the server and the command, in the button that says yes.
const DO: &str = "do:";
/// Seconds to say yes: another track may be there later.
const TIME_TO_ANSWER: u64 = 60;

/// Key and name of the servers where a command makes sense.
fn servers(shared: &Shared, wants: Wants) -> Vec<(String, String)> {
    let names = super::names(shared);
    let of = shared.config.servers.iter().filter(|s| wants != Wants::Track || s.weekly_track);
    of.map(|s| (s.key.clone(), super::name_of(&names, &s.key))).collect()
}

/// What Discord offers to those who may use it.
pub fn list(shared: &Shared) -> Value {
    let one = |command: &Command| {
        let servers = servers(shared, command.wants);
        let mut options = Vec::new();
        if servers.len() > 1 && command.wants != Wants::NoServer {
            let choices: Vec<_> =
                servers.iter().take(CHOICES).map(|(key, name)| json!({ "name": short(name), "value": key })).collect();
            options.push(json!({
                "type": 3, "name": "server", "description": "Which server", "required": true, "choices": choices
            }));
        }
        match command.wants {
            Wants::Track => options.push(json!({
                "type": 3, "name": "track", "description": "A part of its name, or auto",
                "required": true, "autocomplete": true
            })),
            Wants::Player => options.extend([
                json!({
                    "type": 3, "name": "player", "description": "A part of the name, or the login",
                    "required": true, "autocomplete": true
                }),
                json!({
                    "type": 3, "name": "reason", "description": "What the player reads", "max_length": LONGEST_REASON
                }),
            ]),
            Wants::Nothing | Wants::NoServer => {}
        }
        // Without a permission, only the administrators see it.
        let shown = json!({
            "name": command.name, "description": command.description, "options": options,
            "default_member_permissions": "0", "contexts": [0]
        });
        (!servers.is_empty()).then_some(shown)
    };
    COMMANDS.iter().filter_map(one).collect()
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

/// The players there with these words in their name or login.
fn players(shared: &Shared, server: &str, words: &str) -> Vec<(String, String)> {
    let Ok(reader) = shared.store.reader() else { return Vec::new() };
    let words = text::searchable(words);
    let mut found = Vec::new();
    for (login, nickname) in reader.players_there(server) {
        if login.to_lowercase() == words.trim() {
            return vec![(login.clone(), login)];
        }
        let name = text::plain(&nickname).replace("$$", "$");
        if format!("{} {}", text::searchable(&nickname), login.to_lowercase()).contains(words.trim()) {
            found.push((login.clone(), format!("{} ({login})", name.trim())));
        }
    }
    found
}

async fn answer_first(home: &Home, interaction: &Value, body: Value) -> bool {
    let of = |name: &str| interaction[name].as_str().unwrap_or_default();
    let callback = format!("/interactions/{}/{}/callback", of("id"), of("token"));
    let sent = home.rest.call(Method::POST, &callback, Some(&body)).await;
    sent.map_err(|e| tracing::warn!("Discord did not take an answer: {e}")).is_ok()
}

/// Only the owner, only at home.
fn may_ask(home: &Home, interaction: &Value) -> bool {
    interaction["guild_id"] == home.guild.as_str() && interaction["member"]["user"]["id"] == home.owner.as_str()
}

async fn refuse(home: &Home, interaction: &Value) {
    tracing::warn!("a command from Discord was refused to account {}", interaction["member"]["user"]["id"]);
    let body = json!({ "type": 4, "data": { "content": "Only the owner may do this!", "flags": PRIVATE } });
    answer_first(home, interaction, body).await;
}

/// Whether this comes for the first time.
fn is_new(home: &Home, id: &Value) -> bool {
    let id = id.as_str().unwrap_or_default().to_owned();
    home.done.lock().is_ok_and(|mut done| done.insert(id))
}

/// One use of a command, or one letter more in the name of a track or a player.
pub async fn answer(shared: Arc<Shared>, home: Arc<Home>, interaction: Value) {
    let data = &interaction["data"];
    let option = |name: &str| {
        let options = data["options"].as_array()?;
        options.iter().find(|o| o["name"] == name)?["value"].as_str().map(str::to_owned)
    };
    let command = COMMANDS.iter().find(|c| data["name"] == c.name);
    let known = command.map(|c| servers(&shared, c.wants)).unwrap_or_default();
    let server = match option("server") {
        Some(key) => known.into_iter().map(|(k, _)| k).find(|k| *k == key),
        None if command.is_some_and(|c| c.wants == Wants::NoServer) => {
            // Any one does. The others do not answer when their game is stopped.
            let open = known.iter().find(|(k, _)| shared.desks.is_open(k)).or(known.first());
            open.map(|(k, _)| k.clone())
        }
        None => Some(known).filter(|k| k.len() == 1).and_then(|mut k| k.pop()).map(|(k, _)| k),
    };
    let allowed = may_ask(&home, &interaction);

    if interaction["type"] == 4 {
        let mut choices = Vec::new();
        if let (Some(command), Some(server), true) = (command, server, allowed) {
            let choice = |before: &str, (id, name): (String, String)| json!({ "name": short(&name), "value": format!("{before}{id}") });
            if command.wants == Wants::Player {
                let there = find(&shared, players, server, option("player").unwrap_or_default()).await;
                choices.extend(there.into_iter().map(|p| choice(LOGIN, p)));
            } else {
                let track = option("track").unwrap_or_default();
                let typed = track.trim().to_lowercase();
                let words = words(command).iter().filter(|(word, _)| word.starts_with(&typed));
                choices.extend(words.map(|(word, name)| json!({ "name": name, "value": word })));
                choices.extend(find(&shared, search, server, track).await.into_iter().map(|t| choice("uid:", t)));
            }
            choices.truncate(CHOICES);
        }
        answer_first(&home, &interaction, json!({ "type": 8, "data": { "choices": choices } })).await;
        return;
    }
    if interaction["type"] != 2 {
        return;
    }
    if !allowed {
        return refuse(&home, &interaction).await;
    }
    if !is_new(&home, &interaction["id"]) {
        return;
    }
    // The answer to /relaunch leaves before Warden does.
    let _place = shared.desks.hold();
    // Discord waits three seconds for this, then much longer for the rest.
    if !answer_first(&home, &interaction, json!({ "type": 5, "data": { "flags": PRIVATE } })).await {
        return;
    }
    let (Some(command), Some(server)) = (command, server) else {
        return tell(&home, &interaction, "This command is not known any more!", None).await;
    };
    let argument = match command.wants {
        Wants::Track => track(&shared, &server, command, option("track").unwrap_or_default()).await,
        Wants::Player => player(&shared, &server, option("player").unwrap_or_default()).await.map(|login| {
            let reason = option("reason").unwrap_or_default();
            format!("{login} {}", reason.split_whitespace().collect::<Vec<_>>().join(" "))
        }),
        Wants::Nothing | Wants::NoServer => Ok(String::new()),
    };
    match argument {
        Ok(argument) => {
            run(&shared, &home, &interaction, &server, format!("{} {argument}", command.name).trim_end()).await
        }
        Err(why) => tell(&home, &interaction, why, None).await,
    }
}

/// Whether somebody pressed the button that says yes.
pub fn is_answer(interaction: &Value) -> bool {
    interaction["type"] == 3 && interaction["data"]["custom_id"].as_str().is_some_and(|b| b.starts_with(DO))
}

/// Yes to a question. It counts once, for a short time.
pub async fn confirm(shared: Arc<Shared>, home: Arc<Home>, interaction: Value) {
    if !may_ask(&home, &interaction) {
        return refuse(&home, &interaction).await;
    }
    let question = &interaction["message"]["id"];
    let new = is_new(&home, question);
    let _place = shared.desks.hold();
    // The same message, a little later.
    if !answer_first(&home, &interaction, json!({ "type": 6 })).await || !new {
        return;
    }
    let asked = interaction["data"]["custom_id"].as_str().and_then(|b| b.strip_prefix(DO)?.split_once(':'));
    let known = asked.filter(|(server, _)| shared.config.servers.iter().any(|s| s.key == *server));
    let Some((server, line)) = known else {
        return tell(&home, &interaction, "This command is not known any more!", None).await;
    };
    let late = match (made_at(question), made_at(&interaction["id"])) {
        (Some(asked), Some(answered)) => answered.saturating_sub(asked) > TIME_TO_ANSWER * 1000,
        _ => true,
    };
    if late {
        return tell(&home, &interaction, "Too late, nothing was done. Use the command again!", None).await;
    }
    run(&shared, &home, &interaction, server, line).await;
}

/// The numbers of Discord begin with a time, in milliseconds.
fn made_at(id: &Value) -> Option<u64> {
    id.as_str()?.parse::<u64>().ok().map(|id| id >> 22)
}

/// The end of the answer, or a question with its button.
async fn tell(home: &Home, interaction: &Value, text: &str, button: Option<(&str, String)>) {
    let button = button.map(
        |(name, id)| json!({ "type": 1, "components": [{ "type": 2, "style": 4, "label": name, "custom_id": id }] }),
    );
    let body = json!({
        "content": safe(text), "components": button.into_iter().collect::<Vec<_>>(),
        "allowed_mentions": { "parse": [] }
    });
    let token = interaction["token"].as_str().unwrap_or_default();
    let path = format!("/webhooks/{}/{token}/messages/@original", home.application);
    if let Err(e) = home.rest.call(Method::PATCH, &path, Some(&body)).await {
        tracing::warn!("Discord did not take the answer to a command: {e}");
    }
}

/// Has the game do it, then tells how it ended.
async fn run(shared: &Shared, home: &Home, interaction: &Value, server: &str, line: &str) {
    let Some(by) = shared.config.master_admins.first() else {
        return tell(home, interaction, "There is no master admin!", None).await;
    };
    let reply = shared.desks.ask(server, by.clone(), Origin::Discord, line.to_owned()).await;
    match reply.confirm {
        Some(Question { question, warning, yes, command }) => {
            let text = format!("{question}? {warning}");
            let everywhere = COMMANDS.iter().any(|c| c.wants == Wants::NoServer && line == c.name);
            let name = super::name_of(&super::names(shared), server);
            let text = if everywhere { text } else { format!("{name}: {text}") };
            tell(home, interaction, &text, Some((&yes, format!("{DO}{server}:{command}")))).await;
        }
        None => tell(home, interaction, &reply.text.join("\n").replace("$$", "$"), None).await,
    }
}

fn words(command: &Command) -> &'static [(&'static str, &'static str)] {
    if command.name == "thisweek" { &[AUTO, OFF] } else { &[AUTO] }
}

type Search = fn(&Shared, &str, &str) -> Vec<(String, String)>;

async fn find(shared: &Arc<Shared>, search: Search, server: String, words: String) -> Vec<(String, String)> {
    let shared = shared.clone();
    tokio::task::spawn_blocking(move || search(&shared, &server, &words)).await.unwrap_or_default()
}

/// The track that was chosen, or the only one with these words.
async fn track(shared: &Arc<Shared>, server: &str, command: &Command, typed: String) -> Result<String, &'static str> {
    if let Some((word, _)) = words(command).iter().find(|(word, _)| typed.trim().eq_ignore_ascii_case(word)) {
        return Ok((*word).to_owned());
    }
    if typed.starts_with("uid:") {
        return Ok(typed);
    }
    // Sent before a choice was made.
    match &find(shared, search, server.to_owned(), typed).await[..] {
        [] => Err(NOT_FOUND),
        [(uid, _)] => Ok(format!("uid:{uid}")),
        [..] => Err("Several tracks have these words. Choose one in the list!"),
    }
}

/// The login of the player that was chosen, or of the only one with this name.
async fn player(shared: &Arc<Shared>, server: &str, typed: String) -> Result<String, &'static str> {
    if let Some(login) = typed.strip_prefix(LOGIN).filter(|l| !l.is_empty() && !l.contains(char::is_whitespace)) {
        return Ok(login.to_owned());
    }
    if typed.trim().is_empty() {
        return Err("Choose a player!");
    }
    match &find(shared, players, server.to_owned(), typed).await[..] {
        [] => Err("This player is not on the server!"),
        [(login, _)] => Ok(login.clone()),
        [..] => Err("Several players have this name. Choose one in the list!"),
    }
}
