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
/// Asked again this often, as long as the game server lets them play.
const FORCE_PERIOD: i64 = 5;
/// Sent away after this long, if it never does. The game may still be loading at first.
const LONGEST_FORCE: i64 = 60;
/// Sent away once they came back to the track this often. The game server should refuse it.
const ESCAPES: u32 = 3;

/// A stranger who waits.
pub(super) struct Waiting {
    info: PlayerInfo,
    /// Since when they are not a spectator.
    playing_since: i64,
    escapes: u32,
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
        self.keep(Kind::Player, &login, "Waits for a member", "");
        self.act(Action::ForgetScreen { login: login.clone() });
        self.door.insert(login.clone(), Waiting { info, playing_since: self.now, escapes: 0 });
        self.save_door();
        self.force_to_watch(&login);
        self.door_window(&login);
    }

    fn force_to_watch(&mut self, login: &str) {
        self.call("ForceSpectator", vec![login.into(), 1.into()]);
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
        if info.spectator && !spectator {
            waiting.escapes += 1;
            waiting.playing_since = self.now;
            tracing::warn!("{login} came back to the track, {} times now, while waiting for a member", waiting.escapes);
        }
        info.spectator = spectator;
        info.watching = watching;
        if !nickname.is_empty() {
            info.nickname = nickname;
        }
        if !spectator && waiting.escapes < ESCAPES {
            self.force_to_watch(login);
        } else if !spectator {
            self.send_away(login);
        }
    }

    fn send_away(&mut self, login: &str) {
        self.keep(Kind::Player, login, "Sent away, could not be kept among the spectators", "");
        self.call("Kick", vec![login.into(), "Private server, open when a member is online".into()]);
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
                if !waiting.info.spectator && self.now % FORCE_PERIOD == 0 {
                    if self.now - waiting.playing_since < LONGEST_FORCE {
                        self.force_to_watch(&login);
                    } else {
                        self.send_away(&login);
                    }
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
