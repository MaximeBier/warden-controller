//! Finds the Discord server of the owner, and makes the channels there.

use super::{
    Room, commands,
    emojis::Emojis,
    name_of, named, names,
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
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::sleep;

pub const VIEW: u64 = 1 << 10;
pub const SEND: u64 = 1 << 11;
const MANAGE_CHANNELS: u64 = 1 << 4;
const MANAGE_ROLES: u64 = 1 << 28;
pub const CATEGORY: &str = "category";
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
    pub bot: String,
    pub guild: String,
    pub owner: String,
    pub rooms: BTreeMap<Room, String>,
    /// What is written in the channels can be read.
    pub reads: bool,
    /// The role that shows the channels of each server, by its key.
    pub roles: Mutex<BTreeMap<String, String>>,
    /// The role of those who are called for the track of the week.
    pub week: Mutex<Option<String>>,
    pub emojis: Mutex<Arc<Emojis>>,
    /// The commands and the questions that had their answer: Discord may tell of
    /// one twice.
    pub done: Mutex<HashSet<String>>,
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
        if !known.roles.contains_key(&server.key)
            && let Some(role) = known.roles.remove(old)
        {
            known.roles.insert(server.key.clone(), role);
        }
    }
}

/// Categories that got the key because the name of the server was not known yet.
/// Those that somebody renamed stay as they are.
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
    }
    better
}

/// The channels made before. Whoever renames or moves them changes nothing here.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Known {
    guild: String,
    pub channels: BTreeMap<String, String>,
    /// By the key of their server.
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
    /// The message with the buttons.
    #[serde(default)]
    pub buttons: Option<String>,
    /// Whether members write in the chats.
    #[serde(default)]
    pub written: bool,
    /// The role of the track of the week.
    #[serde(default)]
    pub week: Option<String>,
    /// Whether only those with a role see the channels of a server.
    #[serde(default)]
    pub closed: bool,
}

impl Known {
    pub fn path(database: &Path) -> PathBuf {
        database.with_file_name("discord.json")
    }

    pub fn load(path: &Path) -> Result<Self, Trouble> {
        let read = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        read.map_err(setup)
    }

    pub fn save(&self, path: &Path) -> Result<(), Trouble> {
        let part = path.with_extension("json.part");
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| setup(e.into()))?;
        std::fs::write(&part, bytes)
            .and_then(|()| std::fs::rename(&part, path))
            .with_context(|| format!("cannot write {}", path.display()))
            .map_err(setup)
    }
}

fn setup(e: anyhow::Error) -> Trouble {
    Trouble::Setup(format!("{e:#}"))
}

/// Whether a list of Discord does not have this number.
pub fn missing(list: &Value, id: &str) -> bool {
    !list.as_array().into_iter().flatten().any(|x| x["id"] == id)
}

/// Numbers come as text. Anything else never becomes a part of an address.
pub fn id(value: &Value) -> Result<String, Problem> {
    let id = value.as_str().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
    id.map(str::to_owned).ok_or_else(|| Problem::Down("an answer without its number".into()))
}

/// The page that adds the bot, or gives it the rights it does not have yet.
pub fn invitation(application: &str, roles: bool) -> String {
    let permissions = VIEW | SEND | MANAGE_CHANNELS | if roles { MANAGE_ROLES } else { 0 };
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
    let mut known = Known::load(&path)?;
    let guild = guild(&rest, config, &owner, &known.guild).await?;
    let guild = guild.ok_or_else(|| Trouble::NotInvited(invitation(&application, config.roles)))?;
    if known.guild != guild {
        known = Known { guild: guild.clone(), ..Known::default() };
    }
    share_out(&mut known, servers);
    take_new_keys(&mut known, servers);
    // Otherwise each start would make them again.
    known.save(&path)?;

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
            "topic": room.topic(config.members_write),
            "parent_id": known.channels.get(&category),
            "permission_overwrites": permissions(room, &guild, &bot, &owner),
        });
        make(&rest, &guild, &key, &channel, &mut known, &path).await?;
    }
    let rooms = rooms.into_iter().filter_map(|r| Some((r, known.channels.get(&name(r))?.clone()))).collect();

    let home = Home {
        rest,
        application,
        bot,
        guild,
        owner,
        rooms,
        reads,
        roles: Mutex::default(),
        week: Mutex::default(),
        emojis: Mutex::default(),
        done: Mutex::default(),
    };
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
    known.save(path)
}
