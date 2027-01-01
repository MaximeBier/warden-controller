//! Strangers on a server of members, while no member is there. They watch from
//! the spectators and may go to another server. They are not among the players:
//! nothing counts them, and nothing they do is listened to.

use super::{Action, PlayerInfo, Session, activity::Kind, rank::Right};
use crate::{
    store::Write,
    ui::{Door, Place, Slot, View, theme},
};

/// Where their logins are saved, for when Warden comes back.
const AT_THE_DOOR: &str = "at the door";
/// Asked again this often at most, as long as the game server lets them play.
const FORCE_PERIOD: i64 = 2;

/// A stranger who waits.
pub(super) struct Waiting {
    info: PlayerInfo,
    /// When they were last sent to the spectators.
    forced_at: i64,
}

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
        self.keep(Kind::Player, &login, "Waiting for a member", "");
        self.act(Action::ForgetScreen { login: login.clone() });
        self.door.insert(login.clone(), Waiting { info, forced_at: self.now });
        self.save_door();
        self.force_to_watch(&login);
        self.door_window(&login);
        self.arrivals.push(login);
    }

    fn force_to_watch(&mut self, login: &str) {
        if let Some(waiting) = self.door.get_mut(login) {
            waiting.forced_at = self.now;
        }
        self.call("ForceSpectator", vec![login.into(), 1.into()]);
    }

    pub(super) fn nickname_at_door(&self, login: &str) -> Option<&String> {
        self.door.get(login).map(|waiting| &waiting.info.nickname)
    }

    pub(super) fn door_window(&mut self, login: &str) {
        let servers = self.settings.join_servers.clone();
        let view = View::Door(Door { servers, others: self.settings.other_servers.clone() });
        let theme = theme("").name().to_owned();
        self.act(Action::Show { to: login.to_owned(), theme, place: Place::default(), view });
    }

    pub(super) fn door_changed(&mut self, login: &str, nickname: String, spectator: bool, watching: Option<i64>) {
        let Some(waiting) = self.door.get_mut(login) else { return };
        let info = &mut waiting.info;
        let came_back = info.spectator && !spectator;
        info.spectator = spectator;
        info.watching = watching;
        if !nickname.is_empty() {
            info.nickname = nickname;
        }
        // Too soon after the last time, the tick does it.
        if !spectator && self.now - waiting.forced_at >= FORCE_PERIOD {
            if came_back {
                tracing::warn!("{login} came back to the track while waiting for a member");
            }
            self.force_to_watch(login);
        }
    }

    /// The game server is not known to forget it, but costs nothing to remind.
    pub(super) fn door_map_began(&mut self) {
        for login in self.door.keys().cloned().collect::<Vec<_>>() {
            self.force_to_watch(&login);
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
                let waiting = &self.door[&login];
                if !waiting.info.spectator && self.now - waiting.forced_at >= FORCE_PERIOD {
                    self.force_to_watch(&login);
                }
                continue;
            }
            let info = self.door.remove(&login).unwrap().info;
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
