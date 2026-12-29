//! The left side of the screen: numbers of the server, clock, name of the
//! server, and where everybody is on the map.
//!
//! The same for all, so it is worked out once and sent again only after a change.

use super::{
    mode::Mode,
    rank::Rank,
    session::{Action, Player, Session},
    text::{
        self,
        color::{HIGHLIGHT, MESSAGE},
    },
};
use crate::{
    store::Write,
    ui::{Clock, Live, LiveRow, Panel, Slot, Tiles, TimeLeft, View, action},
};

const LIVE_ROWS: usize = 250;
/// The setting with the minutes of each name, and whether master admins are told.
const NAMES: &str = "names";
const TOLD: &str = "tell";
/// A day.
const MOST_MINUTES: u32 = 1440;

/// Panels each player may add or take away, with `/w`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Extra {
    Tiles,
    Live,
    ServerName,
    /// While watching somebody.
    Sectors,
    /// While driving.
    OwnSectors,
}

impl Extra {
    pub const ALL: [Self; 5] = [Self::Tiles, Self::Live, Self::ServerName, Self::Sectors, Self::OwnSectors];

    /// What follows `/w`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Tiles => "tiles",
            Self::Live => "live",
            Self::ServerName => "server",
            Self::Sectors => "sectors",
            Self::OwnSectors => "mysectors",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Tiles => "Server tiles",
            Self::Live => "Checkpoints Live",
            Self::ServerName => "Server name",
            Self::Sectors => "Sectors Live, spectating",
            Self::OwnSectors => "Sectors Live, driving",
        }
    }

    pub fn preference(self) -> &'static str {
        match self {
            Self::Tiles => "panel tiles",
            Self::Live => "panel live",
            Self::ServerName => "panel server",
            Self::Sectors => "panel sectors",
            Self::OwnSectors => "panel own sectors",
        }
    }

    /// Whether a player who never chose sees it.
    pub fn by_default(self) -> bool {
        matches!(self, Self::Live | Self::Sectors)
    }

    fn slots(self) -> &'static [Slot] {
        match self {
            Self::Tiles => &[Slot::Tiles, Slot::Clock],
            Self::Live => &[Slot::Live],
            Self::ServerName => &[Slot::ServerName],
            Self::Sectors | Self::OwnSectors => &[Slot::Sectors],
        }
    }
}

/// What the game server says about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerDetails {
    pub name: String,
    pub max_players: i64,
    pub max_spectators: i64,
    /// Of the track being played.
    pub mode: Mode,
}

#[derive(Default)]
pub(super) struct Hud {
    pub server: ServerDetails,
    /// Players seen so far, on all servers of this Warden.
    pub visitors: usize,
    tiles: Option<Tiles>,
    clock: Option<Clock>,
    /// The minute and the beat of the clock.
    clock_at: (i64, i64),
    /// The time left as everybody sees it.
    time_left: Option<TimeLeft>,
    /// When it ends, when somebody looks at the time.
    ends: Option<i64>,
    timed: bool,
    live: (Option<u32>, Vec<LiveRow>),
    live_at: i64,
}

impl Hud {
    pub fn new(visitors: usize) -> Self {
        Self { visitors, ..Self::default() }
    }
}

impl Session {
    pub(super) fn server_details(&mut self, details: ServerDetails) {
        self.hud.server = details;
        for login in self.logins() {
            self.show_server_name(&login);
        }
    }

    /// One written by an admin stays until the next turn.
    pub(super) fn change_name(&mut self) {
        let minutes = i64::from(self.settings.name_minutes);
        // Not before the game told its name.
        if minutes == 0 || self.settings.names.is_empty() || self.hud.server.name.is_empty() {
            return;
        }
        let turn = self.now / (60 * minutes);
        if turn == self.name_turn {
            return;
        }
        self.name_turn = turn;
        let names = &self.settings.names;
        let (step, steps) = (turn.unsigned_abs() as usize % names.len(), names.len());
        let name = names[step].clone();
        if name == self.hud.server.name {
            return;
        }
        tracing::debug!("new name of the server: {name}");
        self.call("SetServerName", vec![name.as_str().into()]);
        if self.settings.tell_names {
            let mut admins = self.logins();
            admins.retain(|l| self.rank_of(l) == Rank::MasterAdmin);
            for login in admins {
                self.tell(&login, format!("Server name {}/{steps}: {name}$z$s{MESSAGE}.", step + 1));
            }
        }
        self.server_details(ServerDetails { name, ..self.hud.server.clone() });
    }

    /// What was chosen on any server, instead of the settings file.
    pub(super) fn read_names(&mut self) {
        let Some(saved) = self.store.setting(&self.settings.key, NAMES) else { return };
        let (minutes, told) = saved.split_once(' ').unwrap_or((&saved, ""));
        if let Ok(minutes) = minutes.parse() {
            (self.settings.name_minutes, self.settings.tell_names) = (minutes, told == TOLD);
        }
    }

    /// `/names`
    pub(super) fn choose_names(&mut self, login: &str, arguments: &str) {
        if self.settings.names.is_empty() {
            return self.refuse(login, "This server has a single name!");
        }
        let old = (self.settings.name_minutes, self.settings.tell_names);
        let (minutes, told) = match &*arguments.trim().to_lowercase() {
            "" => old,
            "off" => (0, old.1),
            "tell" => (old.0, true),
            "quiet" => (old.0, false),
            n => match n.parse::<u32>().ok().filter(|n| (1..=MOST_MINUTES).contains(n)) {
                Some(n) => (n, old.1),
                None => {
                    return self.refuse(
                        login,
                        format!("You must include minutes from 1 to {MOST_MINUTES}, off, tell or quiet!"),
                    );
                }
            },
        };
        if (minutes, told) != old {
            (self.settings.name_minutes, self.settings.tell_names) = (minutes, told);
            // Not read again before it is written.
            self.ranks_at = self.now;
            let value = format!("{minutes} {}", if told { TOLD } else { "quiet" });
            self.save(Write::SharedSetting { name: NAMES.into(), value });
        }
        let pace = match minutes {
            0 => "never".to_owned(),
            1 => "every minute".to_owned(),
            n => format!("every {n} minutes"),
        };
        let told = if told { "on" } else { "off" };
        self.tell(
            login,
            format!("Server name changes: {HIGHLIGHT}{pace}{MESSAGE}. Messages: {HIGHLIGHT}{told}{MESSAGE}."),
        );
    }

    fn show_server_name(&mut self, login: &str) {
        if !self.hud.server.name.is_empty() && self.sees(login, Extra::ServerName) {
            self.show(login, View::ServerName(text::colored(&self.hud.server.name)));
        }
    }

    fn sees(&self, login: &str, extra: Extra) -> bool {
        self.players.get(login).is_some_and(|p| !p.panels_hidden && p.extras.contains(&extra))
    }

    /// Adds one of these panels, or takes it away.
    pub(super) fn toggle_extra(&mut self, login: &str, extra: Extra) {
        let Some(player) = self.players.get_mut(login) else { return };
        let on = player.extras.insert(extra);
        if !on {
            player.extras.remove(&extra);
        }
        let value = if on { "on" } else { "off" };
        self.save(Write::Preference { login: login.into(), name: extra.preference().into(), value: value.into() });
        if on {
            self.show_hud(login);
        } else {
            self.hide_extra(login, extra);
        }
    }

    /// The one of the two for what this player is doing.
    pub(super) fn sectors_of(player: &Player) -> Extra {
        if player.spectator { Extra::Sectors } else { Extra::OwnSectors }
    }

    /// On the panel itself.
    pub(super) fn close_sectors(&mut self, login: &str) {
        let Some(extra) = self.players.get(login).map(Self::sectors_of) else { return };
        if self.sees(login, extra) {
            self.toggle_extra(login, extra);
            self.tell(login, format!("Sectors Live is off: {HIGHLIGHT}/w {}{MESSAGE}.", extra.word()));
        }
    }

    pub(super) fn show_sectors(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let sectors = self.sees(login, Self::sectors_of(player)).then(|| self.sectors(player)).flatten();
        match sectors {
            Some(sectors) => self.show(login, View::Sectors(sectors)),
            None => self.hide(login, Slot::Sectors),
        }
    }

    fn hide_extra(&mut self, login: &str, extra: Extra) {
        // The other one stays.
        if matches!(extra, Extra::Sectors | Extra::OwnSectors) {
            return self.show_sectors(login);
        }
        for &slot in extra.slots() {
            self.hide(login, slot);
        }
    }

    /// For a player who arrives, or shows the panels again.
    pub(super) fn show_hud(&mut self, login: &str) {
        self.show_server_name(login);
        if self.sees(login, Extra::Tiles) {
            if let Some(tiles) = self.hud.tiles.clone() {
                self.show(login, View::Tiles(tiles));
            }
            if let Some(clock) = self.hud.clock.clone() {
                self.show(login, View::Clock(clock));
            }
        }
        self.show_live(login);
        self.show_sectors(login);
    }

    pub(super) fn hide_hud(&mut self, login: &str) {
        for extra in Extra::ALL {
            self.hide_extra(login, extra);
        }
    }

    /// Called after each input.
    pub(super) fn refresh_hud(&mut self) {
        if self.players.is_empty() {
            return;
        }
        // Between two seconds, only for another end: each event would else
        // show the next second early.
        if self.ends() != self.hud.ends || self.time_left().is_some() != self.hud.timed {
            self.refresh_time_left();
        }
        let spectators = self.players.values().filter(|p| p.spectator).count();
        let tiles = Tiles {
            visitors: self.hud.visitors,
            tracks: self.maps.len(),
            players: (self.players.len() - spectators, self.hud.server.max_players),
            spectators: (spectators, self.hud.server.max_spectators),
        };
        if self.hud.tiles.as_ref() != Some(&tiles) {
            self.hud.tiles = Some(tiles.clone());
            self.show_tiles(View::Tiles(tiles));
        }
        // Beats divide the day in a thousand parts, the same everywhere.
        let beat = (self.now + 3600).rem_euclid(86_400) * 10 / 864;
        let at = (self.now / 60, beat);
        if self.hud.clock_at != at {
            self.hud.clock_at = at;
            if let Some((time, offset)) = self.store.local_time(self.now) {
                let (sign, minutes) = (if offset < 0 { '-' } else { '+' }, offset.abs() / 60);
                let zone = match (minutes / 60, minutes % 60) {
                    (0, 0) => "UTC".to_owned(),
                    (h, 0) => format!("UTC{sign}{h}"),
                    (h, m) => format!("UTC{sign}{h}:{m:02}"),
                };
                let clock = Clock { time, zone, beat };
                self.hud.clock = Some(clock.clone());
                self.show_tiles(View::Clock(clock));
            }
        }
        // Once a second at most, however many players there are.
        if self.hud.live_at != self.now {
            let live = (self.map.checkpoints, self.live_rows());
            if live != self.hud.live {
                self.hud.live = live;
                self.hud.live_at = self.now;
                for login in self.logins() {
                    self.show_live(&login);
                }
            }
        }
    }

    fn ends(&self) -> Option<i64> {
        self.time_left().filter(|_| self.racing).map(|left| self.now + left)
    }

    fn countdown(&self) -> Option<TimeLeft> {
        let left = self.time_left().filter(|_| self.racing)?;
        let colour = match left {
            ..60 => "f44",
            60..300 => "ff4",
            _ => "fff",
        };
        Some(TimeLeft { text: text::countdown(left), colour })
    }

    pub(super) fn refresh_time_left(&mut self) {
        let timed = self.time_left().is_some();
        if std::mem::replace(&mut self.hud.timed, timed) != timed && self.racing {
            // The lists make room for it.
            for login in self.logins() {
                self.show_records_panel(&login);
            }
        }
        self.hud.ends = self.ends();
        let now = self.countdown();
        if self.hud.time_left != now {
            self.hud.time_left = now;
            for login in self.logins() {
                self.show_time_left(&login);
            }
        }
    }

    pub(super) fn show_time_left(&mut self, login: &str) {
        let hidden = self.players.get(login).is_none_or(|p| p.panels_hidden);
        match self.hud.time_left.clone().filter(|_| !hidden) {
            Some(left) => self.show(login, View::TimeLeft(left)),
            None => self.hide(login, Slot::TimeLeft),
        }
    }

    fn show_tiles(&mut self, view: View) {
        for login in self.logins() {
            if self.sees(&login, Extra::Tiles) {
                self.show(&login, view.clone());
            }
        }
    }

    /// The furthest first, then the fastest, then those who watch.
    fn live_rows(&self) -> Vec<LiveRow> {
        let mut players: Vec<&Player> = self.players.values().collect();
        players.sort_by_key(|p| (p.spectator, std::cmp::Reverse(p.progress().len()), p.progress().last().copied()));
        let row = |p: &Player| {
            let watched = p.watching.and_then(|id| self.players.values().find(|o| o.id == id && !o.spectator));
            LiveRow {
                id: p.id,
                name: p.name(),
                passed: p.progress().len(),
                time: p.progress().last().copied(),
                finished: p.finished && !p.progress().is_empty(),
                spectator: p.spectator,
                watching: watched.filter(|_| p.spectator).map(|o| text::plain(&o.nickname)),
            }
        };
        players.into_iter().take(LIVE_ROWS).map(row).collect()
    }

    fn show_live(&mut self, login: &str) {
        if !self.sees(login, Extra::Live) {
            return;
        }
        let player = &self.players[login];
        let place = player.place(Panel::Live);
        let mut rows = if player.live_closed { Vec::new() } else { self.hud.live.1.clone() };
        // The player stays in it, last when there is not enough room.
        let last = place.lines as usize - 1;
        if let Some(own) = rows.iter().position(|r| r.id == player.id).filter(|&i| i > last) {
            rows.swap(last, own);
        }
        rows.truncate(last + 1);
        let live = Live {
            width: place.width,
            open: !player.live_closed,
            // Players do not count the finish line.
            total: self.map.checkpoints.map(|n| n as usize - 1),
            clickable: player.spectator,
            rows,
        };
        self.show(login, View::Live(live));
    }

    pub(super) fn toggle_live(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        player.live_closed = !player.live_closed;
        let value = if player.live_closed { "closed" } else { "open" };
        self.save(Write::Preference { login: login.into(), name: "live".into(), value: value.into() });
        self.show_live(login);
    }

    /// `/cplive`: takes the panel away when all of it is on the screen,
    /// otherwise brings it back, whatever was hiding it.
    pub(super) fn switch_live(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let (hidden, closed, on) = (player.panels_hidden, player.live_closed, player.extras.contains(&Extra::Live));
        if on && !hidden && !closed {
            return self.toggle_extra(login, Extra::Live);
        }
        if closed {
            self.toggle_live(login);
        }
        if !on {
            self.toggle_extra(login, Extra::Live);
        }
        if hidden {
            self.toggle_panels(login);
        }
    }

    /// A spectator clicked on the line of a driver.
    pub(super) fn watch(&mut self, login: &str, answer: i64) {
        let id = answer - action::WATCH.start();
        let target = self.players.values().find(|p| p.id == id && !p.spectator).map(|p| p.login.clone());
        if let Some(target) = target.filter(|_| self.players[login].spectator) {
            self.call("ForceSpectatorTarget", vec![login.into(), target.into(), (-1).into()]);
        }
    }

    pub(super) fn read_server(&mut self) {
        self.act(Action::ReadServer);
    }
}
