//! The other servers of this Warden: how many players each has, and the way there.
//!
//! Only open servers are told about. One of members never is.

use super::{
    events::Action,
    hud::Extra,
    session::Session,
    text,
    windows::{OpenWindow, button, cell, link},
};
use crate::ui::{self, OtherServer, Servers, Slot, View, action};
use std::collections::BTreeMap;

/// Seconds between two changes on the screens, however many players come and leave.
const PERIOD: i64 = 5;

/// What the other servers know of one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Crowd {
    pub login: String,
    /// With its colours of now.
    pub name: String,
    pub drivers: usize,
    pub spectators: usize,
    /// For drivers. 0 when it is not known.
    pub places: i64,
}

/// By the key of the server.
pub type Crowds = BTreeMap<String, Crowd>;

#[derive(Default)]
pub(super) struct Others {
    /// What was last told about this one.
    told: Option<Crowd>,
    crowds: Crowds,
    /// The last comment given to the game server.
    comment: Option<String>,
    /// As the players see them, and since when.
    shown: Vec<OtherServer>,
    shown_at: i64,
}

impl Session {
    /// Nobody else knows this server once its connection was lost, and the game
    /// server may have started again with the comment of its own file.
    pub(super) fn forget_told(&mut self) {
        self.others.told = None;
        self.others.comment = None;
    }

    /// One written by an admin stays until the next change. Once a second at
    /// most: the other servers change their names at the same second.
    pub(super) fn change_comment(&mut self) {
        if self.settings.comment.is_empty() {
            return;
        }
        // While a server does not answer, the last comment stays.
        let name = |key: &str| self.others.crowds.get(key).map(|c| c.name.as_str()).filter(|n| !n.is_empty());
        let Some(comment) = text::filled(&self.settings.comment, name) else { return };
        if self.others.comment.as_ref() != Some(&comment) {
            self.call("SetServerComment", vec![comment.as_str().into()]);
            self.others.comment = Some(comment);
        }
    }

    /// Tells the others who is here, once a second at most.
    pub(super) fn tell_others(&mut self) {
        let server = &self.hud.server;
        if server.login.is_empty() || !self.settings.open_servers.iter().any(|(key, _)| *key == self.settings.key) {
            return;
        }
        let spectators = self.players.values().filter(|p| p.spectator).count();
        let crowd = Crowd {
            login: server.login.clone(),
            name: text::styled(&server.name),
            drivers: self.players.len() - spectators,
            spectators,
            places: server.max_players,
        };
        if self.others.told.as_ref() != Some(&crowd) {
            self.others.told = Some(crowd.clone());
            self.act(Action::TellOthers(crowd));
        }
    }

    pub(super) fn others_changed(&mut self, crowds: Crowds) {
        self.others.crowds = crowds;
    }

    /// Whether this Warden has another server to go to.
    pub(super) fn has_others(&self) -> bool {
        self.settings.open_servers.iter().any(|(key, _)| *key != self.settings.key)
    }

    /// Those that answer, in the order of the settings.
    fn other_servers(&self) -> Vec<OtherServer> {
        let others = self.settings.open_servers.iter().filter(|(key, _)| *key != self.settings.key);
        let crowds = others.filter_map(|(key, _)| self.others.crowds.get(key));
        let row = |c: &Crowd| OtherServer {
            name: c.name.clone(),
            login: c.login.clone(),
            players: c.drivers + c.spectators,
            full: c.places > 0 && c.drivers as i64 >= c.places,
        };
        crowds.take(action::JOIN.count()).map(row).collect()
    }

    /// Called after each input.
    pub(super) fn refresh_others(&mut self) {
        let servers = self.other_servers();
        if servers != self.others.shown {
            // All servers change their colours at the same second, so this one is seen to do it too.
            let names = |list: &[OtherServer]| list.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
            if self.now - self.others.shown_at >= PERIOD || names(&servers) != names(&self.others.shown) {
                self.others.shown = servers;
                self.others.shown_at = self.now;
                for login in self.logins() {
                    self.show_others(&login);
                }
            }
        }
        let changed = |p: &&super::player::Player| p.is_driving() != p.asked_before_leaving;
        for login in self.players.values().filter(changed).map(|p| p.login.clone()).collect::<Vec<_>>() {
            self.show_others(&login);
        }
    }

    pub(super) fn show_others(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        let asks = player.is_driving();
        player.asked_before_leaving = asks;
        if self.others.shown.is_empty() || !self.sees(login, Extra::Servers) {
            return self.hide(login, Slot::Servers);
        }
        self.show(login, View::Servers(Servers { rows: self.others.shown.clone(), asks }));
    }

    /// A click on the panel during a run: it may be hours long.
    pub(super) fn ask_to_leave(&mut self, login: &str, answer: i64) {
        let Some(server) = self.others.shown.get((answer - action::JOIN.start) as usize) else { return };
        let rows = vec![
            vec![cell(format!("Go to {}$z?", server.name))],
            vec![cell("$f44You will lose your run on this track.")],
            vec![],
            vec![link("Join", ui::join_link(&server.login)), button("Cancel", "close"), cell("")],
        ];
        let window = OpenWindow::new("Are you sure?", ("Icons64x64_1", "TrackInfo"), &[0.35, 0.25, 0.4], rows);
        self.open(login, window.passing());
    }
}
