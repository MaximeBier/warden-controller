//! The configuration file, see `warden.example.toml`.

use crate::game::{sections::Limits, text};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub database: PathBuf,
    /// Daily copies of the database go there.
    pub backups: Option<PathBuf>,
    #[serde(default = "default_backups_kept")]
    pub backups_kept: usize,
    /// Logins with every right, on every server.
    pub master_admins: Vec<String>,
    #[serde(default)]
    pub tmrpg: Tmrpg,
    /// Look on TMX for the checkpoints of the RPG records players compare with.
    #[serde(default = "yes")]
    pub tmx_replays: bool,
    /// How long `/logs` goes back. 0 keeps nothing.
    #[serde(default = "default_activity_days")]
    pub activity_days: u32,
    /// How long the public chat is kept for the dashboard. 0 keeps nothing.
    #[serde(default = "default_activity_days")]
    pub chat_days: u32,
    #[serde(default)]
    pub sections: Limits,
    /// The address of the folder with the pictures of the themes. The game of
    /// each player reads them there, without https.
    pub theme_pictures: Option<String>,
    /// The address of a square picture for the button of Warden, without https.
    pub logo: Option<String>,
    /// Of 0.29, without any effect now.
    #[serde(default, rename = "favourite_link")]
    _favourite_link: bool,
    #[serde(default)]
    pub log: Log,
    /// Without it, the dashboard only shows things.
    pub dashboard: Option<Dashboard>,
    /// Without it, nothing ever goes to Discord.
    pub discord: Option<Discord>,
    pub servers: Vec<Server>,
}

/// Lets the dashboard ask for things, through a file of this machine.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dashboard {
    pub socket: PathBuf,
}

/// Tells a Discord server what happens. Warden calls Discord, never the other way.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discord {
    /// Holds the token of the bot, and nothing else. It may come later than Warden.
    pub token_file: PathBuf,
    /// The address that invites to it. Told to players who ask.
    #[serde(default)]
    pub invite: String,
    /// The picture on the button that leads there, instead of an icon of the game.
    pub icon: Option<String>,
    /// Number of the Discord server. Otherwise the one of the owner that has the bot.
    pub guild: Option<String>,
    /// Number of the only account whose commands count. Otherwise whoever made the bot.
    pub owner: Option<String>,
    /// Members choose the servers they see, with buttons. Needs the right to manage roles.
    #[serde(default)]
    pub roles: bool,
    /// Arrivals, records and the chat call nobody's attention.
    #[serde(default)]
    pub silent: bool,
    /// Whoever sees the chat of a server writes in the game, not only the owner.
    /// Needs the right to manage roles.
    #[serde(default)]
    pub members_write: bool,
    /// A channel for the track of the week, where only the owner and
    /// Warden write, and a role that members take to be called there. Goes with `roles`.
    #[serde(default)]
    pub track_of_the_week: bool,
    /// Warden writes there when a new week begins, and mentions this role.
    #[serde(default = "yes")]
    pub announce_week: bool,
    #[serde(default = "default_discord")]
    pub api: String,
}

/// What everybody on Discord may read of a game server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shown {
    All,
    Records,
    /// Only the owner, in the hidden channel, and not the chat.
    Hidden,
}

/// The detailed log, in a file. The main events also go to the standard output.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Log {
    /// `error`, `warn`, `info`, `debug` or `trace`.
    pub level: String,
    /// `logs` next to the database when it is not set.
    pub folder: Option<PathBuf>,
    /// Size of one file.
    pub max_mb: u64,
    pub files: usize,
}

impl Default for Log {
    fn default() -> Self {
        Self { level: "debug".into(), folder: None, max_mb: 10, files: 10 }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Tmrpg {
    pub url: String,
    /// Show the records of tmrpg.com.
    pub read: bool,
    /// Send the replays of personal bests.
    pub send: bool,
    /// Read the ranks of the tracks nobody played here yet, one a minute for each
    /// server. A track on several servers is read once.
    pub fill_ranks: bool,
    /// Once a day, read the latest records of the site, then the ranks of the
    /// tracks where something changed. So many others are read again too, the
    /// oldest first. Ask the owner of the site first.
    pub refresh_ranks: u32,
    /// Read the page of each player who is here, once a day at most: it has all their times. Ask
    /// the owner of the site first.
    pub player_pages: bool,
    /// With `player_pages`, also read the pages of so many of the first players of each ranking,
    /// slowly and once a week. Ask the owner of the site first.
    pub top_pages: u32,
    /// Download the replay of a record somebody compares with, for its checkpoints.
    /// Ask the owner of the site first.
    pub replays: bool,
    /// With `replays`, also read those of the other records of the track somebody plays, one every
    /// five minutes and 30 a day at most, for all servers together. Ask the owner of the site first.
    pub fill_replays: bool,
    pub replays_url: String,
    /// Hosts a replay may be uploaded to. The site chooses the address, so a
    /// surprise there must not make Warden send files elsewhere.
    pub upload_hosts: Vec<String>,
}

impl Default for Tmrpg {
    fn default() -> Self {
        Self {
            url: "https://www.tmrpg.com".into(),
            read: true,
            send: false,
            fill_ranks: false,
            refresh_ranks: 0,
            player_pages: false,
            top_pages: 0,
            replays: false,
            fill_replays: false,
            replays_url: "https://replays.tmrpg.com".into(),
            upload_hosts: vec!["tmrpg-replays.s3.eu-north-1.amazonaws.com".into()],
        }
    }
}

/// A ranking of tmrpg.com.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ranking {
    Rpg,
    Mini,
}

impl Ranking {
    /// On the site.
    pub fn key(self) -> &'static str {
        match self {
            Self::Rpg => "tmnf",
            Self::Mini => "tmnf-mini",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Rpg, Self::Mini].into_iter().find(|r| r.key().eq_ignore_ascii_case(key))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rpg => "RPG",
            Self::Mini => "Mini RPG",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Open,
    /// Strangers may only join while somebody with a rank is there.
    Members,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// Short name of the server in the database. Only change it with `old_key`.
    pub key: String,
    /// The key it had before. Everything it has goes to the new one.
    pub old_key: Option<String>,
    #[serde(default = "default_address")]
    pub address: String,
    #[serde(default = "default_user")]
    pub user: String,
    #[serde(deserialize_with = "secret")]
    pub password: Secret,
    #[serde(default)]
    pub access: Access,
    /// Where strangers may play meanwhile, with a button for each.
    #[serde(default)]
    pub join_servers: Vec<JoinServer>,
    /// The same as a text, without buttons.
    #[serde(default)]
    pub other_servers: String,
    /// Told to each player who joins, and to nobody else. Empty: nothing.
    #[serde(default)]
    pub join_message: String,
    /// Names of the server in the game, that take turns. Empty: its name never
    /// changes.
    #[serde(default)]
    pub names: Vec<String>,
    /// Minutes of each of them.
    #[serde(default = "default_name_minutes")]
    pub name_minutes: u32,
    /// What the list of the game says about the server. `{key}` is the name that
    /// an open server has now. Empty: Warden leaves it alone.
    #[serde(default)]
    pub comment: String,
    /// Of 0.26, without any effect now.
    #[serde(default, rename = "tell_names")]
    _tell_names: bool,
    #[serde(default = "yes")]
    pub hold_map: bool,
    /// Minutes a track lasts in Time Attack. Without it, a track has no end.
    #[serde(default)]
    pub time_limit: u32,
    /// Minutes that `/extend` adds.
    #[serde(default = "default_extension")]
    pub extension: u32,
    /// Choose a track of the week.
    #[serde(default = "yes")]
    pub weekly_track: bool,
    /// Key of the server whose choices this one shares: buttons of admins, modes
    /// and characters. A change on one is a change on both.
    pub settings_from: Option<String>,
    /// Coppers for the first of each week. Without it, nobody gets any.
    pub weekly_prizes: Option<WeeklyPrizes>,
    /// Players may give coppers to the game server.
    #[serde(default)]
    pub donations: bool,
    /// The number of tracks cleared before the name of a player in the chat.
    #[serde(default)]
    pub chat_prefix: bool,
    /// Without it, `all` for an open server, `hidden` for one of members.
    pub discord: Option<Shown>,
    /// Outside the game: on Discord, on the dashboard and in the statistics.
    /// Without it, the name the game server has, without its codes.
    #[serde(alias = "discord_name")]
    pub plain_name: Option<String>,
    /// Only players who finished the map once may rate it.
    #[serde(default)]
    pub vote_needs_finish: bool,
    #[serde(default = "default_match_settings")]
    pub match_settings: String,
    /// The ranking of tmrpg.com that `/avg` and `/leaderboard` show, read once a day.
    /// Ask the owner of the site first. Without it, Warden counts from the records it knows.
    pub ranking: Option<Ranking>,
    /// Send to tmrpg.com from this server. Without it, `[tmrpg] send` decides.
    pub tmrpg_send: Option<bool>,
    pub dedimania: Option<Dedimania>,
    /// Without it, ratings stay on this server.
    pub karma: Option<Karma>,
}

/// Another game server.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinServer {
    pub name: String,
    pub login: String,
}

/// They come from the account of the game server.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeeklyPrizes {
    /// For the first, the second and the third.
    pub coppers: Vec<u32>,
    /// Never more than this for one week, without the fees.
    pub weekly_limit: u32,
}

impl Server {
    pub fn sends_rpg(&self, tmrpg: &Tmrpg) -> bool {
        self.tmrpg_send.unwrap_or(tmrpg.send)
    }

    pub fn tells_players(&self) -> bool {
        let told = |d: &Dedimania| d.send && d.tell_players.unwrap_or(self.access == Access::Open);
        self.dedimania.as_ref().is_some_and(told)
    }

    pub fn shown_on_discord(&self) -> Shown {
        self.discord.unwrap_or(match self.access {
            Access::Open => Shown::All,
            Access::Members => Shown::Hidden,
        })
    }
}

/// Ratings shared with other servers. The service receives the login and name
/// of the server, the maps, and the login of each voter with the vote.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Karma {
    /// Any service with the protocol of ManiaKarma.
    pub url: String,
    /// Three-letter country code.
    pub nation: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dedimania {
    #[serde(default = "default_dedimania")]
    pub url: String,
    pub login: String,
    #[serde(deserialize_with = "secret")]
    pub password: Secret,
    /// Three-letter country code.
    pub nation: String,
    /// Send times too, not only read records. Needs the consent of Dedimania.
    #[serde(default)]
    pub send: bool,
    /// Send a new first record without waiting for the end of the map.
    #[serde(default = "yes")]
    pub send_during_map: bool,
    /// Tell who comes and leaves: Dedimania shows the last server of each player. Without it, only
    /// an open server does, and never without `send`.
    pub tell_players: Option<bool>,
}

/// A password that never shows up in logs.
#[derive(Clone, PartialEq)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

/// `env:NAME` reads the environment, anything else is the password itself.
fn secret<'de, D: Deserializer<'de>>(d: D) -> Result<Secret, D::Error> {
    let text = String::deserialize(d)?;
    match text.strip_prefix("env:") {
        None => Ok(Secret(text)),
        Some(name) => std::env::var(name)
            .map(Secret)
            .map_err(|_| serde::de::Error::custom(format!("environment variable {name} is not set"))),
    }
}

fn yes() -> bool {
    true
}
fn default_backups_kept() -> usize {
    14
}
fn default_activity_days() -> u32 {
    30
}
fn default_address() -> String {
    "127.0.0.1:5000".into()
}
fn default_user() -> String {
    "SuperAdmin".into()
}
fn default_discord() -> String {
    "https://discord.com/api/v10".into()
}
fn default_extension() -> u32 {
    30
}

/// Bytes.
const MOST_NAME: usize = 75;

fn default_name_minutes() -> u32 {
    20
}

fn default_match_settings() -> String {
    "MatchSettings/warden.txt".into()
}
fn default_dedimania() -> String {
    "http://dedimania.net:8002/Dedimania".into()
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("in {}", path.display()))
    }

    /// With the ranking of tmrpg.com each has.
    pub fn open_servers(&self) -> Vec<(String, Option<Ranking>)> {
        let open = self.servers.iter().filter(|s| s.access == Access::Open);
        open.map(|s| (s.key.clone(), s.ranking.filter(|_| self.tmrpg.read))).collect()
    }

    /// Whether another server has the same choices as this one.
    pub fn shares_settings(&self, server: &Server) -> bool {
        server.settings_from.is_some() || self.servers.iter().any(|s| s.settings_from.as_ref() == Some(&server.key))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text)?;
        ensure!(!config.servers.is_empty(), "at least one [[servers]] section is needed");
        let mut keys: Vec<_> = config.servers.iter().map(|s| s.key.as_str()).collect();
        keys.sort_unstable();
        keys.dedup();
        ensure!(keys.len() == config.servers.len(), "two servers have the same key");
        let alone = config.discord.as_ref().is_some_and(|d| d.track_of_the_week && !d.roles);
        ensure!(!alone, "[discord] track_of_the_week needs roles = true, for its button");
        ensure!(config.sections.hide <= 100, "[sections] needs hide <= 100");
        let http = config.theme_pictures.as_ref().is_none_or(|a| a.starts_with("http://"));
        ensure!(http, "theme_pictures starts with http://, the game cannot read https");
        let http = config.logo.as_ref().is_none_or(|a| a.starts_with("http://"));
        ensure!(http, "logo starts with http://, the game cannot read https");
        let icon = config.discord.as_ref().and_then(|d| d.icon.as_ref());
        ensure!(
            icon.is_none_or(|a| a.starts_with("http://")),
            "icon in [discord] starts with http://, the game cannot read https"
        );
        let short = config.servers.iter().flat_map(|s| &s.names).all(|n| n.len() <= MOST_NAME);
        ensure!(short, "the game cuts a name of a server after {MOST_NAME} bytes, its codes included");
        ensure!(keys.iter().all(|k| !k.is_empty()), "a server has an empty key");
        let open: Vec<_> = config.open_servers().into_iter().map(|(key, _)| key).collect();
        for server in &config.servers {
            let known = |key: &str| open.iter().find(|o| *o == key).map(String::as_str);
            let filled = text::filled(&server.comment, known).is_some();
            ensure!(filled, "comment of {} has {{a key}} that no open server has", server.key);
        }
        let mut old: Vec<_> = config.servers.iter().filter_map(|s| s.old_key.as_deref()).collect();
        ensure!(old.iter().all(|k| !k.is_empty() && !keys.contains(k)), "an old_key is still the key of a server");
        old.sort_unstable();
        ensure!(old.windows(2).all(|two| two[0] != two[1]), "two servers have the same old_key");
        for server in &config.servers {
            let Some(from) = &server.settings_from else { continue };
            let found = config.servers.iter().find(|s| s.key == *from && s.key != server.key);
            let own = found.is_some_and(|s| s.settings_from.is_none());
            ensure!(own, "settings_from of {} needs the key of another server that has its own settings", server.key);
        }
        for prizes in config.servers.iter().filter_map(|s| s.weekly_prizes.as_ref()) {
            ensure!((1..=3).contains(&prizes.coppers.len()), "weekly_prizes needs one to three amounts of coppers");
            let sum: u64 = prizes.coppers.iter().copied().map(u64::from).sum();
            ensure!(sum <= u64::from(prizes.weekly_limit), "weekly_prizes: {sum} coppers are above weekly_limit");
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_is_valid() {
        let config = Config::parse(include_str!("../warden.example.toml")).unwrap();
        assert_eq!(config.servers.len(), 1);
        assert!(!config.tmrpg.send);
        assert!(config.servers[0].dedimania.is_none());
        assert!(!format!("{config:?}").contains("change me"));
    }

    #[test]
    fn prizes_stay_below_their_limit() {
        let with = |prizes: &str| {
            Config::parse(&format!(
                "database = \"w.db\"\nmaster_admins = []\n[[servers]]\nkey = \"a\"\npassword = \"x\"\n{prizes}"
            ))
        };
        assert!(with("").unwrap().servers[0].weekly_prizes.is_none());
        assert!(with("tell_names = true").is_ok(), "a setting of 0.26");
        let old = "favourite_link = true\ndatabase = \"w.db\"\nmaster_admins = []\n[[servers]]\nkey = \"a\"\npassword = \"x\"";
        assert!(Config::parse(old).is_ok(), "a setting of 0.29");
        assert!(with("weekly_prizes = { coppers = [1000, 500], weekly_limit = 1500 }").is_ok());
        assert!(with("weekly_prizes = { coppers = [1000, 500], weekly_limit = 1499 }").is_err());
        assert!(with("weekly_prizes = { coppers = [1000] }").is_err());
    }

    #[test]
    fn a_comment_only_names_open_servers() {
        let with = |comment: &str| {
            let server = |key: &str, more: &str| format!("[[servers]]\nkey = \"{key}\"\npassword = \"x\"\n{more}\n");
            let (a, b) = (server("a", &format!("comment = \"{comment}\"")), server("b", "access = \"members\""));
            Config::parse(&format!("database = \"w.db\"\nmaster_admins = []\n{a}{b}"))
        };
        assert!(with("maps of {a}, {").is_ok());
        assert!(with("{b}").is_err() && with("{c}").is_err());
    }

    #[test]
    fn each_server_may_choose_what_it_sends_to_tmrpg() {
        let start = "database = \"w.db\"\nmaster_admins = []\n";
        let server = |key: &str, more: &str| format!("[[servers]]\nkey = \"{key}\"\npassword = \"x\"\n{more}\n");
        for all in [true, false] {
            let text = format!(
                "{start}[tmrpg]\nsend = {all}\n{}{}{}",
                server("a", ""),
                server("b", "tmrpg_send = true"),
                server("c", "tmrpg_send = false")
            );
            let config = Config::parse(&text).unwrap();
            let sends: Vec<_> = config.servers.iter().map(|s| s.sends_rpg(&config.tmrpg)).collect();
            assert_eq!(sends, [all, true, false]);
        }
    }

    #[test]
    fn a_private_server_stays_hidden_on_discord() {
        let shown = |more: &str| {
            let text =
                format!("database = \"w.db\"\nmaster_admins = []\n[[servers]]\nkey = \"a\"\npassword = \"x\"\n{more}");
            Config::parse(&text).unwrap().servers[0].shown_on_discord()
        };
        assert_eq!(shown(""), Shown::All);
        assert_eq!(shown("access = \"members\""), Shown::Hidden);
        assert_eq!(shown("access = \"members\"\ndiscord = \"records\""), Shown::Records);
    }

    #[test]
    fn mistakes_are_reported() {
        let server = "[[servers]]\nkey = \"a\"\npassword = \"x\"\n";
        let start = "database = \"w.db\"\nmaster_admins = []\n";
        assert!(Config::parse(&format!("{start}{server}")).is_ok());
        assert!(Config::parse(&format!("{start}{server}{server}")).is_err());
        assert!(Config::parse(&format!("{start}{server}acces = \"open\"\n")).is_err());
        assert!(Config::parse(&format!("{start}[sections]\nhide = 101\n{server}")).is_err());
        assert!(Config::parse(start).is_err());
    }
}
