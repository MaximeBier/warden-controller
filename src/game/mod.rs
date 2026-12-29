//! The rules of the server, without any input or output.

pub mod activity;
mod arrange;
mod averages;
mod buttons;
mod character_families;
mod characters;
mod chatlog;
mod checkpoints;
mod commands;
mod compare;
pub mod dashboard;
#[cfg(test)]
mod docs;
mod donate;
mod door;
mod film;
mod hud;
mod ignore;
pub mod karma;
mod limit;
mod menu;
pub mod mode;
mod news;
mod prefix;
pub mod rank;
pub mod records;
pub mod replays;
pub mod run;
pub mod sections;
mod session;
mod stat_pages;
mod stats;
pub mod text;
mod tracks;
pub mod vote;
mod week;
mod welcome;
mod windows;

pub use hud::ServerDetails;
pub use news::News;
pub use session::{Action, BillResult, Input, Session, Settings, TmxResult};

use crate::{config::Ranking, rpc::Value};
use records::Record;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapInfo {
    pub uid: String,
    pub name: String,
    pub author: String,
    pub environment: String,
    /// Path of the file, relative to the tracks folder of the game server.
    pub file: String,
    pub author_time: Option<u32>,
    /// Finish included. The game server gives it only once the map is loaded.
    pub checkpoints: Option<u32>,
    /// Zero for a map without laps.
    pub laps: u32,
    pub mood: String,
}

impl MapInfo {
    /// Whether its name and author hold all these words.
    fn matches(&self, words: &str) -> bool {
        let haystack = format!("{} {}", text::searchable(&self.name), self.author.to_lowercase());
        text::searchable(words).split_whitespace().all(|w| haystack.contains(w))
    }
}

impl MapInfo {
    pub fn from_value(v: &Value) -> Self {
        let positive = |key: &str| u32::try_from(v.get(key).int()).ok().filter(|&n| n > 0);
        Self {
            uid: v.get("UId").str().to_owned(),
            name: v.get("Name").str().to_owned(),
            author: v.get("Author").str().to_owned(),
            environment: v.get("Environnement").str().to_owned(),
            file: v.get("FileName").str().to_owned(),
            author_time: positive("AuthorTime"),
            checkpoints: positive("NbCheckpoints"),
            laps: if v.get("LapRace").bool() { positive("NbLaps").unwrap_or(0) } else { 0 },
            mood: v.get("Mood").str().to_owned(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerInfo {
    pub login: String,
    pub nickname: String,
    /// `World|France|…`
    pub zone: String,
    pub ladder: i64,
    pub spectator: bool,
    /// Number the game server gives to the player while they are here.
    pub id: i64,
    /// The `id` of the player this spectator watches.
    pub watching: Option<i64>,
    /// The game server keeps them among the spectators. Only known at the start.
    pub locked: bool,
}

/// Reads `SpectatorStatus`: is it a spectator, and of whom?
pub fn spectator_status(status: i64) -> (bool, Option<i64>) {
    (status % 10 != 0, Some(status / 10_000).filter(|&id| id > 0 && id != 255))
}

impl PlayerInfo {
    /// Reads the answer of `GetDetailedPlayerInfo`.
    pub fn from_detailed(v: &Value) -> Self {
        let world = v.get("LadderStats").get("PlayerRankings").at(0);
        Self {
            login: v.get("Login").str().to_owned(),
            nickname: v.get("NickName").str().to_owned(),
            zone: v.get("Path").str().to_owned(),
            ladder: world.get("Ranking").int(),
            spectator: v.get("IsSpectator").bool(),
            id: v.get("PlayerId").int(),
            watching: None,
            locked: false,
        }
    }
}

/// The car and the avatar of a player, from `GetDetailedPlayerInfo`. The game
/// of everybody else loads them when the player arrives, so a freeze at that
/// moment can be compared with them.
pub fn looks(v: &Value) -> String {
    let file = |pack: &Value| match pack.get("FileName").str() {
        "" => "none".to_owned(),
        name => name.to_owned(),
    };
    let skins = v.get("Skins").items();
    let car = skins
        .iter()
        .find(|s| s.get("Environnement").str() == "Stadium")
        .map_or("none".into(), |s| file(s.get("PackDesc")));
    format!("car {car}, avatar {}", file(v.get("Avatar")))
}

/// One line of the ranking the game server keeps for the current map.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerTime {
    pub login: String,
    pub nickname: String,
    pub time: u32,
    pub checkpoints: Vec<u32>,
}

impl ServerTime {
    pub fn list(v: &Value) -> Vec<Self> {
        v.items()
            .iter()
            .filter_map(|r| {
                Some(Self {
                    login: r.get("Login").str().to_owned(),
                    nickname: r.get("NickName").str().to_owned(),
                    time: u32::try_from(r.get("BestTime").int()).ok().filter(|&t| t > 0)?,
                    checkpoints: r
                        .get("BestCheckpoints")
                        .items()
                        .iter()
                        .filter_map(|c| u32::try_from(c.int()).ok())
                        .collect(),
                })
            })
            .collect()
    }
}

/// Records of a map on another service.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoteRecords {
    pub records: Vec<Record>,
    /// Difficulty on tmrpg.com.
    pub stars: Option<i64>,
    /// The part of tmrpg.com with the map.
    pub part: Option<Ranking>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Remote {
    Rpg,
    Dedimania,
}

impl Remote {
    pub fn name(self) -> &'static str {
        match self {
            Remote::Rpg => "RPG",
            Remote::Dedimania => "Dedimania",
        }
    }

    /// Name of the service in the outbox.
    pub fn key(self) -> &'static str {
        match self {
            Remote::Rpg => "tmrpg",
            Remote::Dedimania => "dedimania",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_name_the_stadium_car_and_the_avatar() {
        let members =
            |m: &[(&str, Value)]| Value::Struct(m.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect());
        let pack = |name: &str| members(&[("FileName", name.into()), ("Checksum", "".into())]);
        let skin =
            |environment: &str, name: &str| members(&[("Environnement", environment.into()), ("PackDesc", pack(name))]);
        let skins = Value::Array(vec![skin("Speed", "a.zip"), skin("Stadium", "b.zip")]);
        let player = members(&[("Skins", skins), ("Avatar", pack(""))]);
        assert_eq!(looks(&player), "car b.zip, avatar none");
        assert_eq!(looks(&members(&[])), "car none, avatar none");
    }
}
