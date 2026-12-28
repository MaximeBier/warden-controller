//! `/ignore`: a player no longer reads what another one writes.
//!
//! The game server cannot do this by itself. While somebody here ignores
//! somebody else here, or if names have a prefix, it hands every message to
//! Warden, which sends it to the others. The rest of the time it delivers the
//! chat alone, as usual.

use super::{
    commands::{not_a_player, split},
    session::Session,
    text::color::{HIGHLIGHT, MESSAGE},
    windows::{OpenWindow, button, cell},
};
use crate::store::Write;

const PREFERENCE: &str = "ignored";
const TITLE: &str = "Ignored players";

/// As it is saved: logins hold no space.
pub(super) fn read(saved: Option<&String>) -> Vec<String> {
    saved.map(|s| s.split_whitespace().map(str::to_owned).collect()).unwrap_or_default()
}

impl Session {
    /// Without a login, the list. Again with the same one, the end of it.
    pub(super) fn ignore(&mut self, login: &str, arguments: &str) {
        let (target, _) = split(arguments);
        let Some(player) = self.players.get(login) else { return };
        if target.is_empty() {
            return self.ignored_window(login);
        }
        let known = player.ignored.iter().any(|l| l == target);
        if target == login || !known && !self.players.contains_key(target) {
            return self.refuse(login, not_a_player(target));
        }
        let player = self.players.get_mut(login).unwrap();
        player.ignored.retain(|l| l != target);
        if !known {
            player.ignored.push(target.to_owned());
        }
        let value = player.ignored.join(" ");
        self.save(Write::Preference { login: login.into(), name: PREFERENCE.into(), value });
        let (name, state) = (self.name_of(target), if known { "no longer" } else { "now" });
        self.tell(login, format!("{HIGHLIGHT}{name}$z$s{MESSAGE} is {state} ignored."));
        self.route_chat();
        if self.click.is_some() {
            self.ignored_window(login);
        }
    }

    fn ignored_window(&mut self, login: &str) {
        let ignored = self.players[login].ignored.clone();
        if ignored.is_empty() {
            if self.click.is_some() {
                self.close_list(login);
            }
            return self.tell(login, "No ignored player found!");
        }
        let row = |l: &String| vec![cell(self.name_of(l)), cell(l), button("Remove", format!("ignore {l}"))];
        let rows = ignored.iter().map(row).collect();
        self.open(login, OpenWindow::new(TITLE, ("Icons128x128_1", "Buddies"), &[0.5, 0.3, 0.2], rows));
    }

    pub(super) fn ignores(&self, login: &str, writer: &str) -> bool {
        self.players.get(login).is_some_and(|p| p.ignored.iter().any(|l| l == writer))
    }

    /// Whether the chat must pass through Warden.
    fn chat_needs_care(&self) -> bool {
        self.settings.chat_prefix
            || self.players.values().any(|p| p.ignored.iter().any(|l| self.players.contains_key(l)))
    }

    /// Called whenever somebody comes, leaves or changes their list.
    pub(super) fn route_chat(&mut self) {
        let wanted = self.chat_needs_care();
        if self.routed != Some(wanted) {
            // At the start it may still be on, from before a crash.
            self.routed = Some(wanted);
            self.call("ChatEnableManualRouting", vec![wanted.into(), true.into()]);
        }
    }

    pub fn chat_is_routed(&self) -> bool {
        self.routed == Some(true)
    }

    /// Hands a message to all who want to read it.
    pub(super) fn forward_chat(&mut self, login: &str, text: &str) {
        if !self.chat_is_routed() || self.muted.contains_key(login) {
            return;
        }
        let readers: Vec<&str> = self.players.keys().map(|l| &**l).filter(|l| !self.ignores(l, login)).collect();
        // An empty list would mean everybody.
        if readers.is_empty() {
            return;
        }
        let readers = readers.join(",");
        if self.settings.chat_prefix {
            let line = self.with_prefix(login, text);
            self.call("ChatSendServerMessageToLogin", vec![line.into(), readers.into()]);
        } else {
            self.call("ChatForwardToLogin", vec![text.into(), login.into(), readers.into()]);
        }
    }
}
