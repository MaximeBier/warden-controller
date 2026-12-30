//! The left side of the screen: numbers of the server, clock, name of the
//! server, and where everybody is on the map.
//!
//! The same for all, so it is worked out once and sent again only after a change.

use super::{
    events::Action,
    mode::Mode,
    player::Player,
    session::Session,
    text::{
        self,
        color::{HIGHLIGHT, MESSAGE},
    },
};
use crate::{
    store::Write,
    ui::{Clock, Live, LiveRow, Panel, Place, Slot, Tiles, TimeLeft, View, action},
};

const LIVE_ROWS: usize = 250;
/// The setting with the minutes of each name.
const NAMES: &str = "names";
/// A day.
const MOST_MINUTES: u32 = 1440;

/// Panels each player may add or take away, with `/w`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Extra {
    Tiles,
    Live,
    ServerName,
    /// Only while watching somebody.
    Sectors,
    Servers,
}

impl Extra {
    pub const ALL: [Self; 5] = [Self::Tiles, Self::Live, Self::ServerName, Self::Sectors, Self::Servers];

    /// What follows `/w`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Tiles => "tiles",
            Self::Live => "live",
            Self::ServerName => "server",
            Self::Sectors => "gaps",
            Self::Servers => "switch",
        }
    }

    /// Also by its name until 0.36.
    pub fn named(word: &str) -> Option<Self> {
        let word = if word == "sectors" { "gaps" } else { word };
        Self::ALL.into_iter().find(|e| e.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Tiles => "Server tiles",
            Self::Live => "Checkpoints Live",
            Self::ServerName => "Server name",
            Self::Sectors => "Gap History",
            Self::Servers => "Server switch",
        }
    }

    pub fn preference(self) -> &'static str {
        match self {
            Self::Tiles => "panel tiles",
            Self::Live => "panel live",
            Self::ServerName => "panel server",
            Self::Sectors => "panel sectors",
            Self::Servers => "panel switch",
        }
    }

    /// Whether a player who never chose sees it.
    pub fn by_default(self) -> bool {
        matches!(self, Self::Live | Self::Sectors | Self::Servers)
    }

    fn slots(self) -> &'static [Slot] {
        match self {
            Self::Tiles => &[Slot::Tiles, Slot::Clock],
            Self::Live => &[Slot::Live],
            Self::ServerName => &[Slot::ServerName],
            Self::Sectors => &[Slot::Sectors],
            Self::Servers => &[Slot::Servers],
        }
    }
}

/// What the game server says about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerDetails {
    pub login: String,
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
        let name = names[turn.unsigned_abs() as usize % names.len()].clone();
        if name == self.hud.server.name {
            return;
        }
        tracing::debug!("new name of the server: {name}");
        self.call("SetServerName", vec![name.as_str().into()]);
        self.server_details(ServerDetails { name, ..self.hud.server.clone() });
    }

    /// What was chosen on any server, instead of the settings file.
    pub(super) fn read_names(&mut self) {
        let saved = self.store.setting(&self.settings.key, NAMES);
        // 0.26 wrote a word after the minutes.
        if let Some(minutes) = saved.and_then(|s| s.split(' ').next()?.parse().ok()) {
            self.settings.name_minutes = minutes;
        }
    }

    /// `/names`
    pub(super) fn choose_names(&mut self, login: &str, arguments: &str) {
        if self.settings.names.is_empty() {
            return self.refuse(login, "This server has a single name!");
        }
        let minutes = match &*arguments.trim().to_lowercase() {
            "" => self.settings.name_minutes,
            "off" => 0,
            n => match n.parse().ok().filter(|n| (1..=MOST_MINUTES).contains(n)) {
                Some(n) => n,
                None => {
                    return self.refuse(login, format!("You must include minutes from 1 to {MOST_MINUTES}, or off!"));
                }
            },
        };
        if minutes != self.settings.name_minutes {
            self.settings.name_minutes = minutes;
            // Not read again before it is written.
            self.ranks_at = self.now;
            self.save(Write::SharedSetting { name: NAMES.into(), value: minutes.to_string() });
        }
        let pace = match minutes {
            0 => "never".to_owned(),
            1 => "every minute".to_owned(),
            n => format!("every {n} minutes"),
        };
        self.tell(login, format!("Server name changes: {HIGHLIGHT}{pace}{MESSAGE}."));
    }

    fn show_server_name(&mut self, login: &str) {
        if !self.hud.server.name.is_empty() && self.sees(login, Extra::ServerName) {
            self.show(login, View::ServerName(text::colored(&self.hud.server.name)));
        }
    }

    pub(super) fn sees(&self, login: &str, extra: Extra) -> bool {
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
            self.stack_left(login);
        }
    }

    /// The cross on the panel itself: as in `/w edit`, and tells how to bring it back.
    pub(super) fn close_extra(&mut self, login: &str, extra: Extra) {
        // A late click must not bring it back.
        if self.sees(login, extra) {
            self.toggle_extra(login, extra);
            self.tell(login, format!("{} is off: {HIGHLIGHT}/w {}{MESSAGE}.", extra.title(), extra.word()));
        }
    }

    pub(super) fn show_sectors(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let sectors = self.sees(login, Extra::Sectors).then(|| self.sectors(player)).flatten();
        match sectors {
            Some(sectors) => self.show(login, View::Sectors(sectors)),
            None => self.hide(login, Slot::Sectors),
        }
    }

    fn hide_extra(&mut self, login: &str, extra: Extra) {
        for &slot in extra.slots() {
            self.hide(login, slot);
        }
    }

    /// For a player who arrives, or shows the panels again.
    pub(super) fn show_hud(&mut self, login: &str) {
        self.show_server_name(login);
        self.show_live(login);
        self.show_sectors(login);
        self.show_others(login);
        self.show_own_tiles(login);
    }

    fn show_own_tiles(&mut self, login: &str) {
        if self.sees(login, Extra::Tiles) {
            if let Some(tiles) = self.hud.tiles.clone() {
                self.show(login, View::Tiles(tiles));
            }
            if let Some(clock) = self.hud.clock.clone() {
                self.show(login, View::Clock(clock));
            }
        }
    }

    /// The tiles stand below the server switch, or in its place without it.
    pub(super) fn stack_left(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        // While they are arranged, it has the room it may need.
        let least = usize::from(player.editing.is_some() && self.has_others());
        let servers = self.others.shown.len().max(least);
        let column = Panel::LEFT.map(|panel| {
            let place = player.place(panel);
            let on = match panel {
                Panel::Servers => servers > 0 && player.extras.contains(&Extra::Servers),
                _ => true,
            };
            (panel, Place { hidden: place.hidden || !on, ..place }, servers)
        });
        let before = player.place_now(Panel::Tiles);
        if let Some(player) = self.players.get_mut(login) {
            player.stack.extend(Place::stacked(column, 0));
            if player.place_now(Panel::Tiles) != before {
                self.show_own_tiles(login);
            }
        }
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
        let mut rows = self.hud.live.1.clone();
        // The player stays in it, last when there is not enough room.
        let last = place.lines as usize - 1;
        if let Some(own) = rows.iter().position(|r| r.id == player.id).filter(|&i| i > last) {
            rows.swap(last, own);
        }
        rows.truncate(last + 1);
        let live = Live {
            width: place.width,
            // Players do not count the finish line.
            total: self.map.checkpoints.map(|n| n as usize - 1),
            clickable: player.spectator,
            rows,
        };
        self.show(login, View::Live(live));
    }

    /// `/cplive`: takes the panel away when it is on the screen, otherwise
    /// brings it back, whatever was hiding it.
    pub(super) fn switch_live(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let (hidden, on) = (player.panels_hidden, player.extras.contains(&Extra::Live));
        if on && !hidden {
            return self.toggle_extra(login, Extra::Live);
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
