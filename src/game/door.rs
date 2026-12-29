//! Strangers on a server of members, while no member is there. They watch from
//! the spectators and may go to another server. They are not among the players:
//! nothing counts them, and nothing they do is listened to.

use super::{
    Action, PlayerInfo, Session,
    activity::Kind,
    rank::Right,
    windows::{OpenWindow, Row, cell, link},
};
use crate::{
    store::Write,
    ui::{Place, Slot, action, theme},
};

/// Where their logins are saved, for when Warden comes back.
const AT_THE_DOOR: &str = "at the door";
/// Asked again this often, as long as the game server lets them play.
const FORCE_PERIOD: i64 = 5;

impl Session {
    /// Strangers have to wait for a member.
    fn closed(&self) -> bool {
        self.settings.members_only && !self.players.values().any(|p| p.rank.can(Right::AlwaysJoin))
    }

    pub(super) fn has_to_wait(&self, login: &str) -> bool {
        self.closed() && !self.can(login, Right::AlwaysJoin)
    }

    pub(super) fn wait(&mut self, info: PlayerInfo) {
        let login = info.login.clone();
        self.keep(Kind::Player, &login, "Waits for a member", "");
        self.act(Action::ForgetScreen { login: login.clone() });
        self.door.insert(login.clone(), info);
        self.save_door();
        self.force_to_watch(&login);
        self.door_window(&login);
    }

    fn force_to_watch(&mut self, login: &str) {
        self.call("ForceSpectator", vec![login.into(), 1.into()]);
    }

    pub(super) fn door_window(&mut self, login: &str) {
        let mut rows: Vec<Row> = vec![vec![cell("This server is open when a member is online.")]];
        if !self.settings.join_servers.is_empty() {
            rows.extend([vec![], vec![cell("Play on another server meanwhile:")]]);
            let join = |(name, login): &(String, String)| vec![link(format!("Join {name}"), join_link(login))];
            rows.extend(self.settings.join_servers.iter().map(join));
        } else if !self.settings.other_servers.is_empty() {
            rows.extend([vec![], vec![cell(format!("Public servers: {}", self.settings.other_servers))]]);
        }
        let lines = rows.len();
        let mut window =
            OpenWindow::new("Private server", ("Icons128x128_1", "Browse"), &[1.0], rows).rows_per_page(lines);
        let view = window.view();
        let theme = theme("").name().to_owned();
        self.act(Action::Show { to: login.to_owned(), theme, place: Place::default(), view });
    }

    /// They closed the window, which a word in the chat brings back.
    pub(super) fn door_answer(&mut self, login: &str, answer: i64) {
        if answer == action::CLOSE {
            self.hide(login, Slot::Window);
        }
    }

    pub(super) fn door_changed(&mut self, login: &str, nickname: String, spectator: bool, watching: Option<i64>) {
        let Some(info) = self.door.get_mut(login) else { return };
        info.spectator = spectator;
        info.watching = watching;
        if !nickname.is_empty() {
            info.nickname = nickname;
        }
        if !spectator {
            self.force_to_watch(login);
        }
    }

    pub(super) fn door_left(&mut self, login: &str) {
        self.door.remove(login);
        self.keep(Kind::Player, login, "Left without a member", "");
        self.act(Action::ForgetScreen { login: login.to_owned() });
        self.save_door();
    }

    /// A member came, or they became one: they may play.
    pub(super) fn watch_door(&mut self) {
        for login in self.door.keys().cloned().collect::<Vec<_>>() {
            if self.has_to_wait(&login) {
                if !self.door[&login].spectator && self.now % FORCE_PERIOD == 0 {
                    self.force_to_watch(&login);
                }
                continue;
            }
            let info = self.door.remove(&login).unwrap();
            self.save_door();
            self.hide(&login, Slot::Window);
            self.call("ForceSpectator", vec![login.as_str().into(), 0.into()]);
            self.joined(info);
        }
    }

    /// Those who were waiting when Warden left still do, the others were let in.
    pub(super) fn sort_at_start(&mut self, players: Vec<PlayerInfo>) -> (Vec<PlayerInfo>, Vec<PlayerInfo>) {
        self.door.clear();
        let waiting = self.store.setting(&self.settings.key, AT_THE_DOOR).unwrap_or_default();
        let waiting: Vec<&str> = waiting.split_whitespace().collect();
        players.into_iter().partition(|p| !waiting.contains(&p.login.as_str()))
    }

    fn save_door(&mut self) {
        let value = self.door.keys().cloned().collect::<Vec<_>>().join(" ");
        self.save(Write::Setting { server: self.settings.key.clone(), name: AT_THE_DOOR.into(), value });
    }
}

/// The game leaves this server and joins the other one.
fn join_link(login: &str) -> String {
    format!("tmtp://#join={login}")
}
