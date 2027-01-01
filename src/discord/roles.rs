//! Each member chooses the game servers whose channels they see, with one button
//! for each. The bot makes a role for each server, which gives no right by
//! itself, and gives or takes no other role but the one of the track of the week,
//! for those who want to be called. The rights to write in the chats are here too.

use super::{
    LOOK_AGAIN, PRIVATE, Room, SILENT, Said, announce,
    home::{CATEGORY, Home, Known, SEND, Trouble, VIEW, id, invitation, missing},
    lines::safe,
    named, names,
    rest::Problem,
};
use crate::{config::Shown, server::Shared};
use reqwest::Method;
use serde_json::{Value, json};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio::time::sleep;

/// By then, Warden has met the game servers that run.
const SOON: Duration = Duration::from_secs(5);
/// The channel with the buttons.
pub const DOORS: &str = "roles";
const TEXT: &str = "**Choose what you see here**\n\
    Press a button to see the channels of a server: who joins, new records and the game chat. \
    Press it again to hide them.\n\n\
    ⚠️ **These channels are very busy.** To keep them quiet, right-click the category of the server, \
    or hold it on a phone, then choose **Mute Category**.";
/// After it, when members write in the chats.
const TALK: &str = "\n\n💬 What you write in the chat channel of a server goes to the game.";
/// The channel where the owner tells the track of the week, and its role.
pub const WEEK: &str = "track-of-the-week";
pub const WEEK_ROLE: &str = "Track of the Week";
/// The button that gives this role, or takes it back.
const CALL_ME: &str = "call:week";
/// Before the key of a server, in a button.
const SEE: &str = "see:";
/// Discord shows five rows of five, with no longer names. The last one is for
/// the track of the week.
const BUTTONS: usize = 20;
const ROW: usize = 5;
const LONGEST: usize = 80;
/// To open threads, public or private, and to write in them. Otherwise, whoever
/// may not write in a channel still does in its threads.
const THREADS: u64 = 1 << 35 | 1 << 36 | 1 << 38;
/// To call everybody at once, which no chat with the game needs.
const CALL_EVERYBODY: u64 = 1 << 17;
/// Of a permission in a channel.
const ROLE: u64 = 0;
const MEMBER: u64 = 1;

/// Key and name of the servers with channels. Those without a name yet come later.
fn servers(shared: &Shared) -> Vec<(String, String)> {
    let names = names(shared);
    let shown = shared.config.servers.iter().filter(|s| s.shown_on_discord() != Shown::Hidden);
    let all = shown.filter_map(|s| Some((s.key.clone(), names.get(&s.key)?.chars().take(LONGEST).collect())));
    all.take(BUTTONS).collect()
}

/// Makes what is missing, now and when the right to do it comes. Without
/// `roles`, everybody sees all channels again.
pub async fn keep(shared: &Shared, home: &Home) -> Infallible {
    let wanted = shared.config.discord.as_ref().is_some_and(|d| d.roles);
    let mut done = None;
    let mut said = Said::default();
    let (mut written, mut said_of_chats) = (false, Said::default());
    let (mut weekly, mut said_of_week) = (!tells_week(shared), Said::default());
    let mut wait = SOON;
    loop {
        sleep(wait).await;
        wait = LOOK_AGAIN;
        if !written {
            match write(shared, home).await {
                Ok(()) => written = true,
                Err(Trouble::Problem(e)) => said_of_chats.warn(format!(
                    "the right to write in the chats is not changed: {e}. The bot needs to manage roles, allowed with {}",
                    invitation(&home.application, true)
                )),
                Err(Trouble::Setup(why) | Trouble::NotInvited(why)) => said_of_chats.warn(why),
            }
        }
        if !weekly {
            match week(shared, home).await {
                Ok(()) => weekly = true,
                Err(Trouble::Problem(e)) => said_of_week.warn(format!(
                    "the channel or the role of the track of the week is not ready: {e}. The bot needs to manage roles, allowed with {}",
                    invitation(&home.application, true)
                )),
                Err(Trouble::Setup(why) | Trouble::NotInvited(why)) => said_of_week.warn(why),
            }
        }
        let servers = if wanted { servers(shared) } else { Vec::new() };
        // The buttons change when the one of the track of the week comes.
        if done.as_ref() == Some(&(servers.clone(), weekly)) || wanted && servers.is_empty() {
            continue;
        }
        let end = if wanted { close(shared, home, &servers).await } else { open(shared, home).await };
        match end {
            Ok(()) => done = Some((servers, weekly)),
            Err(Trouble::Problem(e)) => said.warn(format!("the choice of channels is not ready: {e}")),
            Err(Trouble::Setup(why) | Trouble::NotInvited(why)) => said.warn(why),
        }
    }
}

/// Waits when Discord asks for it: there are many small requests in a row.
async fn call(home: &Home, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Problem> {
    let mut tries = 0;
    loop {
        match home.rest.call(method.clone(), path, body).await {
            Err(Problem::Wait(time)) if tries < 5 => {
                tries += 1;
                sleep(time).await;
            }
            answer => return answer.map(|(value, _)| value),
        }
    }
}

/// What everybody may do. The bot has it too, and may only deny what it has.
fn everybody(roles: &Value, guild: &str) -> u64 {
    let role = roles.as_array().into_iter().flatten().find(|r| r["id"] == guild);
    role.and_then(|r| r["permissions"].as_str()?.parse().ok()).unwrap_or(0)
}

/// With `members_write`, whoever sees a chat writes in it. Who sees it does not
/// change. Otherwise only the owner writes, as before.
async fn write(shared: &Shared, home: &Home) -> Result<(), Trouble> {
    let open = shared.config.discord.as_ref().is_some_and(|d| d.members_write);
    let path = Known::path(&shared.config.database);
    let mut known = Known::load(&path)?;
    if !open && !known.written {
        return Ok(());
    }
    let guild = &home.guild;
    let roles = home.rest.get(&format!("/guilds/{guild}/roles")).await?;
    let call_everybody = everybody(&roles, guild) & CALL_EVERYBODY;
    let there = home.rest.get(&format!("/guilds/{guild}/channels")).await?;
    // Known first, to be able to go back.
    known.written = true;
    known.save(&path)?;
    for (room, channel) in home.rooms.iter().filter(|(room, _)| matches!(room, Room::Chat(_))) {
        if open {
            match allow(home, &there, channel, guild, ROLE, SEND, call_everybody).await {
                Err(Problem::Refused(403, _)) => allow(home, &there, channel, guild, ROLE, SEND, 0).await?,
                done => done?,
            }
        } else {
            allow(home, &there, channel, guild, ROLE, 0, SEND).await?;
        }
        // Unless somebody wrote another one.
        let now = there.as_array().into_iter().flatten().find(|c| c["id"] == channel.as_str());
        if now.is_some_and(|c| c["topic"] == room.topic(!open)) {
            let topic = json!({ "topic": room.topic(open) });
            call(home, Method::PATCH, &format!("/channels/{channel}"), Some(&topic)).await?;
        }
    }
    known.written = open;
    known.save(&path)?;
    tracing::info!("{} from Discord in the game", if open { "every member writes" } else { "only the owner writes" });
    Ok(())
}

fn tells_week(shared: &Shared) -> bool {
    shared.config.discord.as_ref().is_some_and(|d| d.track_of_the_week)
}

/// Finds or makes the channel and the role of the track of the week. What
/// somebody changes there later stays, but members never mention the role.
async fn week(shared: &Shared, home: &Home) -> Result<(), Trouble> {
    let path = Known::path(&shared.config.database);
    let mut known = Known::load(&path)?;
    let guild = &home.guild;

    let roles = home.rest.get(&format!("/guilds/{guild}/roles")).await?;
    let everybody = everybody(&roles, guild);
    if known.week.as_ref().is_none_or(|role| missing(&roles, role)) {
        let role = match theirs(home, &roles, everybody).await? {
            Some(role) => role,
            None => {
                let role = json!({ "name": WEEK_ROLE, "permissions": "0", "mentionable": false });
                id(&call(home, Method::POST, &format!("/guilds/{guild}/roles"), Some(&role)).await?["id"])?
            }
        };
        known.week = Some(role);
        known.save(&path)?;
    } else if let Some(role) = &known.week {
        // It was for a moment, when Warden stopped.
        let loud = |r: &Value| r["id"] == role.as_str() && r["mentionable"] == true;
        if roles.as_array().into_iter().flatten().any(loud) {
            let body = json!({ "mentionable": false });
            call(home, Method::PATCH, &format!("/guilds/{guild}/roles/{role}"), Some(&body)).await?;
        }
    }
    if everybody & CALL_EVERYBODY != 0 {
        tracing::warn!(
            "Discord: every member may call the role {WEEK_ROLE}, as @everyone may mention all roles in this server"
        );
    }

    let there = home.rest.get(&format!("/guilds/{guild}/channels")).await?;
    if known.channels.get(WEEK).is_none_or(|c| missing(&there, c)) {
        let threads = everybody & THREADS;
        // Written by hand, or made by a Warden that forgot it.
        let same = |c: &&Value| c["name"] == WEEK && [0, 5].iter().any(|kind| c["type"] == *kind);
        let channel = match there.as_array().into_iter().flatten().find(same) {
            Some(channel) => {
                let channel = id(&channel["id"])?;
                allow(home, &there, &channel, &home.owner, MEMBER, VIEW | SEND, 0).await?;
                match allow(home, &there, &channel, guild, ROLE, VIEW, SEND | threads).await {
                    Err(Problem::Refused(403, _)) => allow(home, &there, &channel, guild, ROLE, VIEW, SEND).await?,
                    done => done?,
                }
                channel
            }
            None => {
                let channel = json!({
                    "name": WEEK,
                    "type": 0,
                    "topic": "The track of each week, and who won the last one.",
                    "position": 1,
                    "permission_overwrites": [
                        { "id": home.owner, "type": MEMBER, "allow": (VIEW | SEND).to_string() },
                        { "id": home.bot, "type": MEMBER, "allow": (VIEW | SEND).to_string() },
                        { "id": guild, "type": ROLE, "allow": VIEW.to_string(), "deny": (SEND | threads).to_string() },
                    ],
                });
                id(&call(home, Method::POST, &format!("/guilds/{guild}/channels"), Some(&channel)).await?["id"])?
            }
        };
        known.channels.insert(WEEK.to_owned(), channel);
        known.save(&path)?;
    }
    if let Some(channel) = known.channels.get(WEEK).filter(|_| announce::wanted(shared)) {
        allow(home, &there, channel, &home.bot, MEMBER, VIEW | SEND, 0).await?;
    }
    Ok(())
}

/// The role with this name that is there already, when the bot can give it and
/// it gives no right that members do not have.
async fn theirs(home: &Home, roles: &Value, everybody: u64) -> Result<Option<String>, Problem> {
    let same = |r: &&Value| r["name"].as_str().is_some_and(|n| n.trim().eq_ignore_ascii_case(WEEK_ROLE));
    let Some(role) = roles.as_array().into_iter().flatten().find(same) else { return Ok(None) };
    let rights = role["permissions"].as_str().and_then(|p| p.parse::<u64>().ok());
    if role["managed"] == true || rights.is_none_or(|r| r & !everybody != 0) {
        tracing::warn!("Discord: the role {WEEK_ROLE} that is there gives other rights, Warden makes its own");
        return Ok(None);
    }
    let role = id(&role["id"])?;
    let own = format!("/guilds/{}/members/{}/roles/{role}", home.guild, home.bot);
    match call(home, Method::PUT, &own, None).await {
        Err(Problem::Refused(403, _)) => {
            tracing::warn!("Discord: the bot may not give the role {WEEK_ROLE} that is there, Warden makes its own");
            return Ok(None);
        }
        done => done?,
    };
    call(home, Method::DELETE, &own, None).await?;
    let quiet = json!({ "permissions": "0", "mentionable": false });
    call(home, Method::PATCH, &format!("/guilds/{}/roles/{role}", home.guild), Some(&quiet)).await?;
    Ok(Some(role))
}

/// Only those with the role of a server see its channels.
async fn close(shared: &Shared, home: &Home, servers: &[(String, String)]) -> Result<(), Trouble> {
    let path = Known::path(&shared.config.database);
    let mut known = Known::load(&path)?;
    let guild = &home.guild;

    // First of all, because it needs the right that may be missing.
    let there = home.rest.get(&format!("/guilds/{guild}/roles")).await?;
    known.roles.retain(|_, role| !missing(&there, role));
    let threads = everybody(&there, guild) & THREADS;
    for (key, name) in servers {
        if !known.roles.contains_key(key) {
            let role = json!({ "name": name, "permissions": "0" });
            let made = match call(home, Method::POST, &format!("/guilds/{guild}/roles"), Some(&role)).await {
                Err(Problem::Refused(403, _)) => {
                    return Err(Trouble::Setup(format!(
                        "the choice of channels needs the right to manage roles. Allow it with {}",
                        invitation(&home.application, true)
                    )));
                }
                made => made?,
            };
            known.roles.insert(key.clone(), id(&made["id"])?);
            known.save(&path)?;
        }
    }
    // Nothing is hidden before the bot has given such a role, to itself.
    if !known.closed {
        for role in known.roles.values() {
            let path = format!("/guilds/{guild}/members/{}/roles/{role}", home.bot);
            call(home, Method::PUT, &path, None).await?;
            call(home, Method::DELETE, &path, None).await?;
        }
    }

    // The buttons, before anything is hidden.
    let there = home.rest.get(&format!("/guilds/{guild}/channels")).await?;
    let doors = match known.channels.get(DOORS).filter(|c| !missing(&there, c)) {
        Some(channel) => channel.clone(),
        None => {
            let channel = json!({
                "name": DOORS,
                "type": 0,
                "topic": "Choose the servers you see here.",
                "position": 0,
                "permission_overwrites": [
                    { "id": home.bot, "type": MEMBER, "allow": (VIEW | SEND).to_string() },
                    { "id": guild, "type": ROLE, "allow": VIEW.to_string(), "deny": (SEND | threads).to_string() },
                ],
            });
            let made = call(home, Method::POST, &format!("/guilds/{guild}/channels"), Some(&channel)).await?;
            let channel = id(&made["id"])?;
            known.channels.insert(DOORS.to_owned(), channel.clone());
            known.buttons = None;
            known.save(&path)?;
            channel
        }
    };
    let week = known.week.as_ref().and_then(|_| known.channels.get(WEEK)).filter(|_| tells_week(shared));
    let message = message(servers, shared.config.discord.as_ref().is_some_and(|d| d.members_write), week);
    let messages = format!("/channels/{doors}/messages");
    let kept = match &known.buttons {
        Some(old) => match call(home, Method::PATCH, &format!("{messages}/{old}"), Some(&message)).await {
            Ok(_) => true,
            Err(Problem::Refused(404, _)) => false,
            Err(e) => return Err(e.into()),
        },
        None => false,
    };
    if !kept {
        let made = call(home, Method::POST, &messages, Some(&message)).await?;
        known.buttons = Some(id(&made["id"])?);
    }
    known.closed = true;
    known.save(&path)?;
    if let Ok(mut roles) = home.roles.lock() {
        roles.clone_from(&known.roles);
    }
    if let Ok(mut role) = home.week.lock() {
        *role = known.week.clone().filter(|_| tells_week(shared));
    }

    for (key, _) in servers {
        // The bot only changes in a channel the rights it has in its category,
        // which may have taken those of the threads from everybody.
        let (category, rooms) = channels(shared, home, &known, key);
        if let Some(category) = &category {
            allow(home, &there, category, &home.bot, MEMBER, VIEW | SEND | threads, 0).await?;
        }
        // Whoever may see it comes before nobody does.
        for channel in &rooms {
            allow(home, &there, channel, &home.bot, MEMBER, VIEW | SEND, 0).await?;
            allow(home, &there, channel, &known.roles[key], ROLE, VIEW, 0).await?;
            match allow(home, &there, channel, guild, ROLE, 0, VIEW | threads).await {
                // Hidden channels matter more than closed threads.
                Err(Problem::Refused(403, _)) => allow(home, &there, channel, guild, ROLE, 0, VIEW).await?,
                done => done?,
            }
        }
        if let Some(category) = &category {
            allow(home, &there, category, &known.roles[key], ROLE, VIEW, 0).await?;
            allow(home, &there, category, guild, ROLE, 0, VIEW).await?;
        }
    }
    tracing::info!("the members of Discord choose the servers they see");
    Ok(())
}

/// As before: everybody sees the channels. The roles and the buttons stay.
async fn open(shared: &Shared, home: &Home) -> Result<(), Trouble> {
    let path = Known::path(&shared.config.database);
    let mut known = Known::load(&path)?;
    if !known.closed {
        return Ok(());
    }
    let there = home.rest.get(&format!("/guilds/{}/channels", home.guild)).await?;
    for server in shared.config.servers.iter().filter(|s| s.shown_on_discord() != Shown::Hidden) {
        let (category, rooms) = channels(shared, home, &known, &server.key);
        for channel in category.iter().chain(&rooms) {
            allow(home, &there, channel, &home.guild, ROLE, VIEW, 0).await?;
        }
    }
    known.closed = false;
    known.save(&path)?;
    tracing::info!("everybody on Discord sees all servers again");
    Ok(())
}

/// The category of a server, and what is in it.
fn channels(shared: &Shared, home: &Home, known: &Known, key: &str) -> (Option<String>, Vec<String>) {
    let servers = &shared.config.servers;
    let category = servers.iter().find(|s| s.key == key).and_then(|s| known.channels.get(&named(CATEGORY, s)));
    let of = |room: &Room| room.server(servers).is_some_and(|s| s.key == key);
    let rooms = home.rooms.iter().filter(|(room, _)| of(room)).map(|(_, channel)| channel);
    (category.cloned(), rooms.cloned().collect())
}

/// Changes these rights of somebody in a channel, and leaves their others.
async fn allow(
    home: &Home,
    there: &Value,
    channel: &str,
    who: &str,
    kind: u64,
    yes: u64,
    no: u64,
) -> Result<(), Problem> {
    let find = |list: &Value, id: &str| list.as_array()?.iter().find(|x| x["id"] == id).cloned();
    let Some(channel_now) = find(there, channel) else { return Ok(()) };
    let now = find(&channel_now["permission_overwrites"], who).unwrap_or_default();
    let rights = |name: &str| now[name].as_str().and_then(|r| r.parse::<u64>().ok()).unwrap_or(0);
    let (allowed, denied) = (rights("allow"), rights("deny"));
    let then = (allowed & !no | yes, denied & !yes | no);
    if then == (allowed, denied) {
        return Ok(());
    }
    let body = json!({ "type": kind, "allow": then.0.to_string(), "deny": then.1.to_string() });
    match call(home, Method::PUT, &format!("/channels/{channel}/permissions/{who}"), Some(&body)).await {
        Err(Problem::Refused(status, why)) => {
            let name = channel_now["name"].as_str().unwrap_or(channel);
            Err(Problem::Refused(status, format!("{why}, for the rights in {name}")))
        }
        done => done.map(|_| ()),
    }
}

/// `week` is the channel of the track of the week.
fn message(servers: &[(String, String)], talk: bool, week: Option<&String>) -> Value {
    let button = |(key, name): &(String, String)| json!({ "type": 2, "style": 2, "label": name, "custom_id": format!("{SEE}{key}") });
    let row = |row: &[(String, String)]| json!({ "type": 1, "components": row.iter().map(button).collect::<Vec<_>>() });
    let mut rows: Vec<_> = servers.chunks(ROW).map(row).collect();
    let mut text = format!("{TEXT}{}", if talk { TALK } else { "" });
    if let Some(channel) = week {
        text += &format!(
            "\n\n🔔 **{WEEK_ROLE}**: press its button to be mentioned in <#{channel}> when there is a new track. \
             Press it again to stop. Everybody sees that channel."
        );
        let button =
            json!({ "type": 2, "style": 2, "label": WEEK_ROLE, "custom_id": CALL_ME, "emoji": { "name": "🔔" } });
        rows.push(json!({ "type": 1, "components": [button] }));
    }
    json!({
        "content": text,
        "components": rows,
        "allowed_mentions": { "parse": [] },
        "flags": SILENT,
    })
}

/// Somebody pressed a button: they see the channels of this server, or no longer.
pub async fn press(shared: Arc<Shared>, home: Arc<Home>, interaction: Value) {
    let (Some(number), Some(token)) = (interaction["id"].as_str(), interaction["token"].as_str()) else { return };
    // Discord waits three seconds for this, then much longer for the rest.
    let body = json!({ "type": 5, "data": { "flags": PRIVATE } });
    if let Err(e) = home.rest.call(Method::POST, &format!("/interactions/{number}/{token}/callback"), Some(&body)).await
    {
        return tracing::warn!("Discord did not take an answer: {e}");
    }
    let text = choose(&shared, &home, &interaction).await;
    let body = json!({ "content": text, "allowed_mentions": { "parse": [] } });
    let path = format!("/webhooks/{}/{token}/messages/@original", home.application);
    if let Err(e) = home.rest.call(Method::PATCH, &path, Some(&body)).await {
        tracing::warn!("Discord did not take the answer to a button: {e}");
    }
}

async fn choose(shared: &Shared, home: &Home, interaction: &Value) -> String {
    if !shared.config.discord.as_ref().is_some_and(|d| d.roles) {
        return "Everybody sees all channels now.".into();
    }
    if interaction["guild_id"] != home.guild.as_str() {
        return "Not possible here!".into();
    }
    let member = &interaction["member"];
    let button = interaction["data"]["custom_id"].as_str().unwrap_or_default();
    let key = button.strip_prefix(SEE).unwrap_or_default();
    // The name of the server, or none for the track of the week.
    let (server, role) = if button == CALL_ME {
        (None, home.week.lock().ok().and_then(|role| role.clone()))
    } else {
        let server = servers(shared).into_iter().find(|(k, _)| k == key).map(|(_, name)| name);
        let role = home.roles.lock().ok().and_then(|roles| roles.get(key).cloned()).filter(|_| server.is_some());
        (server, role)
    };
    let (Some(role), Ok(user)) = (role, id(&member["user"]["id"])) else {
        return "Not ready yet, try again in a minute!".into();
    };
    let has = member["roles"].as_array().is_some_and(|roles| roles.iter().any(|r| *r == role));
    let method = if has { Method::DELETE } else { Method::PUT };
    let path = format!("/guilds/{}/members/{user}/roles/{role}", home.guild);
    if let Err(e) = call(home, method, &path, None).await {
        tracing::warn!("Discord: a role was not changed: {e}");
        return "That did not work, try again later!".into();
    }
    match server.map(|name| safe(&name)) {
        Some(name) => {
            tracing::info!("a member of Discord now {} the channels of {key}", if has { "hides" } else { "sees" });
            if has {
                format!("The channels of **{name}** are hidden now.")
            } else {
                format!("You now see the channels of **{name}**. They are very busy: mute them if it gets too much.")
            }
        }
        None if has => format!("You are not mentioned any more for the **{WEEK_ROLE}**."),
        None => format!("You will be mentioned for each **{WEEK_ROLE}**. Press the button again to stop."),
    }
}
