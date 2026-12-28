//! Finds the Discord server of the owner, and makes the channels there.

use super::{
    Room, commands, name_of, named, names,
    rest::{Problem, Rest},
    with_key,
};
use crate::{
    config::{self, Shown},
    server::Shared,
};
use anyhow::{Context, Result};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::sleep;

const VIEW: u64 = 1 << 10;
const SEND: u64 = 1 << 11;
const MANAGE_CHANNELS: u64 = 1 << 4;
const CATEGORY: &str = "category";
/// Seconds to wait for the name of a new server.
const MEETING: usize = 15;
/// Of a channel, for Discord.
const LONGEST_NAME: usize = 100;
/// Whether the bot may read messages, given by the page of the bot. The second
/// one is for small bots, which may take it by themselves.
const READS: [u64; 2] = [1 << 18, 1 << 19];

/// Where the bot is at home, and who it listens to.
pub struct Home {
    pub rest: Rest,
    pub application: String,
    pub guild: String,
    pub owner: String,
    pub rooms: BTreeMap<Room, String>,
    /// What is written in the channels can be read.
    pub reads: bool,
}

pub const CANNOT_READ: &str =
    "writing in the game from there needs \"Message Content Intent\" on the page of the bot, then a restart of Warden";

#[derive(Debug)]
pub enum Trouble {
    Problem(Problem),
    /// The bot is in no server of its owner. This page adds it.
    NotInvited(String),
    /// Something to change on this machine or in the configuration.
    Setup(String),
}

impl From<Problem> for Trouble {
    fn from(problem: Problem) -> Self {
        Trouble::Problem(problem)
    }
}

/// Before each server had its own channels, one of each kind stood for all.
/// They now belong to the first server that shows something.
fn share_out(known: &mut Known, servers: &[config::Server]) {
    let first = servers.iter().find(|s| s.shown_on_discord() != Shown::Hidden);
    let Some(first) = first.filter(|_| ["joins", "records"].iter().any(|k| known.channels.contains_key(*k))) else {
        return;
    };
    for kind in [CATEGORY, "joins", "records"] {
        if let Some(channel) = known.channels.remove(kind) {
            known.channels.entry(named(kind, first)).or_insert(channel);
        }
    }
}

/// A server has another key now: its channels stay the same ones.
fn take_new_keys(known: &mut Known, servers: &[config::Server]) {
    for server in servers {
        let Some(old) = &server.old_key else { continue };
        for kind in [CATEGORY, "joins", "records", "chat"] {
            let key = named(kind, server);
            if !known.channels.contains_key(&key)
                && let Some(channel) = known.channels.remove(&with_key(kind, old))
            {
                known.channels.insert(key, channel);
            }
        }
    }
}

/// Channels that still have a name with the old key, and categories that got
/// the key because the name of the server was not known yet. Those that somebody
/// renamed stay as they are.
fn better_names(
    known: &Known,
    servers: &[config::Server],
    names: &HashMap<String, String>,
    there: &Value,
) -> Vec<(String, String)> {
    let now = |id: &str| there.as_array()?.iter().find(|c| c["id"] == id)?["name"].as_str();
    let mut better = Vec::new();
    for server in servers {
        let old = server.old_key.as_deref();
        let category = known.channels.get(&named(CATEGORY, server));
        if let Some((id, name)) = category.zip(names.get(&server.key))
            && now(id).is_some_and(|n| n != name && (n == server.key || Some(n) == old))
        {
            better.push((id.clone(), name.chars().take(LONGEST_NAME).collect()));
        }
        for kind in ["joins", "records", "chat"] {
            let name = named(kind, server);
            if let Some(id) = known.channels.get(&name)
                && old.is_some_and(|old| now(id) == Some(with_key(kind, old).as_str()))
            {
                better.push((id.clone(), name));
            }
        }
    }
    better
}

/// The channels made before. Whoever renames or moves them changes nothing here.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Known {
    guild: String,
    channels: BTreeMap<String, String>,
}

impl Known {
    fn path(database: &Path) -> PathBuf {
        database.with_file_name("discord.json")
    }

    fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    fn save(&self, path: &Path) -> Result<()> {
        let part = path.with_extension("json.part");
        std::fs::write(&part, serde_json::to_vec_pretty(self)?)
            .and_then(|()| std::fs::rename(&part, path))
            .with_context(|| format!("cannot write {}", path.display()))
    }
}

/// Numbers come as text. Anything else never becomes a part of an address.
fn id(value: &Value) -> Result<String, Problem> {
    let id = value.as_str().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
    id.map(str::to_owned).ok_or_else(|| Problem::Down("an answer without its number".into()))
}

fn invitation(application: &str) -> String {
    let permissions = VIEW | SEND | MANAGE_CHANNELS;
    format!(
        "https://discord.com/oauth2/authorize?client_id={application}&scope=bot+applications.commands&permissions={permissions}"
    )
}

pub async fn find(shared: &Shared, config: &config::Discord, rest: Rest) -> Result<Home, Trouble> {
    let application = rest.get("/applications/@me").await?;
    let bot = id(&rest.get("/users/@me").await?["id"])?;
    let owner = match (&config.owner, &application["team"]) {
        (Some(owner), _) => owner.clone(),
        (None, Value::Null) => id(&application["owner"]["id"])?,
        (None, team) => id(&team["owner_user_id"])?,
    };
    let servers = &shared.config.servers;
    let rooms = Room::all(servers);
    let reads = rooms.iter().any(|r| matches!(r, Room::Chat(_))) && may_read(&rest, &application).await?;
    let application = id(&application["id"])?;

    let path = Known::path(&shared.config.database);
    let setup = |e: anyhow::Error| Trouble::Setup(format!("{e:#}"));
    let mut known = Known::load(&path).map_err(setup)?;
    let guild = guild(&rest, config, &owner, &known.guild).await?;
    let guild = guild.ok_or_else(|| Trouble::NotInvited(invitation(&application)))?;
    if known.guild != guild {
        known = Known { guild: guild.clone(), channels: BTreeMap::new() };
    }
    share_out(&mut known, servers);
    take_new_keys(&mut known, servers);
    // Otherwise each start would make them again.
    known.save(&path).map_err(setup)?;

    let there = rest.get(&format!("/guilds/{guild}/channels")).await?;
    let mut known_names = names(shared);
    for (id, name) in better_names(&known, servers, &known_names, &there) {
        match rest.call(Method::PATCH, &format!("/channels/{id}"), Some(&json!({ "name": name }))).await {
            Ok(_) => tracing::info!("a Discord channel is now {name}"),
            Err(e) => tracing::warn!("a Discord channel could not become {name}: {e}"),
        }
    }
    let there: HashSet<&str> = there.as_array().into_iter().flatten().filter_map(|c| c["id"].as_str()).collect();
    known.channels.retain(|_, channel| there.contains(channel.as_str()));
    let name = |room: Room| room.name(servers);
    for &room in &rooms {
        let key = name(room);
        if known.channels.contains_key(&key) {
            continue;
        }
        let server = room.server(servers);
        let category = server.map_or_else(|| CATEGORY.to_owned(), |s| named(CATEGORY, s));
        if !known.channels.contains_key(&category) {
            // A server that is new here has no name before Warden has met it.
            for _ in 0..MEETING {
                if server.is_none_or(|s| known_names.contains_key(&s.key)) {
                    break;
                }
                sleep(Duration::from_secs(1)).await;
                known_names = names(shared);
            }
            let shown = server.map_or_else(|| "Warden".to_owned(), |s| name_of(&known_names, &s.key));
            let shown: String = shown.chars().take(LONGEST_NAME).collect();
            make(&rest, &guild, &category, &json!({ "name": shown, "type": 4 }), &mut known, &path).await?;
        }
        let channel = json!({
            "name": key,
            "type": 0,
            "topic": room.topic(),
            "parent_id": known.channels.get(&category),
            "permission_overwrites": permissions(room, &guild, &bot, &owner),
        });
        make(&rest, &guild, &key, &channel, &mut known, &path).await?;
    }
    let rooms = rooms.into_iter().filter_map(|r| Some((r, known.channels.get(&name(r))?.clone()))).collect();

    let home = Home { rest, application, guild, owner, rooms, reads };
    commands::offer(&home, &commands::list(shared)).await?;
    Ok(home)
}

/// Asks for the right to read messages when the bot does not have it yet.
/// Without it, only that does not work.
async fn may_read(rest: &Rest, application: &Value) -> Result<bool, Problem> {
    let flags = application["flags"].as_u64().unwrap_or(0);
    if READS.iter().any(|f| flags & f != 0) {
        return Ok(true);
    }
    let body = json!({ "flags": flags | READS[1] });
    match rest.call(Method::PATCH, "/applications/@me", Some(&body)).await {
        Ok((now, _)) if now["flags"].as_u64().is_some_and(|f| f & READS[1] != 0) => Ok(true),
        Ok(_) | Err(Problem::Refused(..)) => {
            tracing::warn!("Discord: {CANNOT_READ}");
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// Only a server of the owner, whoever else adds the bot to theirs.
async fn guild(rest: &Rest, config: &config::Discord, owner: &str, before: &str) -> Result<Option<String>, Problem> {
    let list = rest.get("/users/@me/guilds").await?;
    let mut guilds: Vec<String> = list.as_array().into_iter().flatten().filter_map(|g| id(&g["id"]).ok()).collect();
    if let Some(chosen) = &config.guild {
        return Ok(guilds.into_iter().find(|g| g == chosen));
    }
    guilds.sort_by_key(|g| g != before);
    for guild in guilds {
        if rest.get(&format!("/guilds/{guild}")).await?["owner_id"] == owner {
            return Ok(Some(guild));
        }
    }
    Ok(None)
}

/// Everybody reads, only the bot writes, and the owner in the chats. The hidden
/// one is for the owner alone.
fn permissions(room: Room, guild: &str, bot: &str, owner: &str) -> Value {
    let (role, member) = (0, 1);
    let mut list = vec![json!({ "id": bot, "type": member, "allow": (VIEW | SEND).to_string() })];
    if room == Room::Logs {
        list.push(json!({ "id": guild, "type": role, "deny": VIEW.to_string() }));
        list.push(json!({ "id": owner, "type": member, "allow": VIEW.to_string() }));
    } else {
        list.push(json!({ "id": guild, "type": role, "deny": SEND.to_string() }));
        if matches!(room, Room::Chat(_)) {
            list.push(json!({ "id": owner, "type": member, "allow": (VIEW | SEND).to_string() }));
        }
    }
    Value::Array(list)
}

async fn make(
    rest: &Rest,
    guild: &str,
    key: &str,
    channel: &Value,
    known: &mut Known,
    path: &Path,
) -> Result<(), Trouble> {
    let (made, _) = rest.call(Method::POST, &format!("/guilds/{guild}/channels"), Some(channel)).await?;
    known.channels.insert(key.to_owned(), id(&made["id"])?);
    known.save(path).map_err(|e| Trouble::Setup(format!("{e:#}")))
}
