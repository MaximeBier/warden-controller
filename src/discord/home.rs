//! Finds the Discord server of the owner, and makes the channels there.

use super::{
    Room, commands,
    rest::{Problem, Rest},
};
use crate::{config, server::Shared};
use anyhow::{Context, Result};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

const VIEW: u64 = 1 << 10;
const SEND: u64 = 1 << 11;
const MANAGE_CHANNELS: u64 = 1 << 4;
const CATEGORY: &str = "category";

/// Where the bot is at home, and who it listens to.
pub struct Home {
    pub rest: Rest,
    pub application: String,
    pub guild: String,
    pub owner: String,
    pub rooms: BTreeMap<Room, String>,
}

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
    let application = id(&application["id"])?;

    let path = Known::path(&shared.config.database);
    let setup = |e: anyhow::Error| Trouble::Setup(format!("{e:#}"));
    let mut known = Known::load(&path).map_err(setup)?;
    let guild = guild(&rest, config, &owner, &known.guild).await?;
    let guild = guild.ok_or_else(|| Trouble::NotInvited(invitation(&application)))?;
    if known.guild != guild {
        known = Known { guild: guild.clone(), channels: BTreeMap::new() };
    }
    // Otherwise each start would make them again.
    known.save(&path).map_err(setup)?;

    let there = rest.get(&format!("/guilds/{guild}/channels")).await?;
    let there: HashSet<&str> = there.as_array().into_iter().flatten().filter_map(|c| c["id"].as_str()).collect();
    known.channels.retain(|_, channel| there.contains(channel.as_str()));
    if Room::ALL.iter().any(|r| !known.channels.contains_key(r.key())) && !known.channels.contains_key(CATEGORY) {
        let category = json!({ "name": "Warden", "type": 4 });
        make(&rest, &guild, CATEGORY, &category, &mut known, &path).await?;
    }
    for room in Room::ALL {
        if known.channels.contains_key(room.key()) {
            continue;
        }
        let channel = json!({
            "name": room.key(),
            "type": 0,
            "topic": room.topic(),
            "parent_id": known.channels.get(CATEGORY),
            "permission_overwrites": permissions(room, &guild, &bot, &owner),
        });
        make(&rest, &guild, room.key(), &channel, &mut known, &path).await?;
    }
    let rooms = Room::ALL.into_iter().filter_map(|r| Some((r, known.channels.get(r.key())?.clone()))).collect();

    let commands = commands::list(shared);
    rest.call(Method::PUT, &format!("/applications/{application}/guilds/{guild}/commands"), Some(&commands)).await?;
    Ok(Home { rest, application, guild, owner, rooms })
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

/// Everybody reads, only the bot writes. The hidden one is for the owner alone.
fn permissions(room: Room, guild: &str, bot: &str, owner: &str) -> Value {
    let (role, member) = (0, 1);
    let mut list = vec![json!({ "id": bot, "type": member, "allow": (VIEW | SEND).to_string() })];
    if room == Room::Logs {
        list.push(json!({ "id": guild, "type": role, "deny": VIEW.to_string() }));
        list.push(json!({ "id": owner, "type": member, "allow": VIEW.to_string() }));
    } else {
        list.push(json!({ "id": guild, "type": role, "deny": SEND.to_string() }));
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
