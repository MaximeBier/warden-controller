//! What stands before the name of a player in the chat: the number of tracks they cleared.
//!
//! The game server cannot add it: with `chat_prefix`, every message passes through Warden.

use super::{
    session::Session,
    text::{self, color::*},
};

/// The green of a cleared track under Best times.
const CLEARED: &str = "$0f0";

impl Session {
    /// The rest of the time, the game server delivers the chat alone.
    pub(super) fn route_chat(&mut self) {
        // It may still be on, from before a crash.
        self.call("ChatEnableManualRouting", vec![self.settings.chat_prefix.into(), true.into()]);
    }

    pub fn chat_is_routed(&self) -> bool {
        self.begun && self.settings.chat_prefix
    }

    /// Hands a message to everybody.
    pub(super) fn forward_chat(&mut self, login: &str, text: &str) {
        if !self.chat_is_routed() || self.muted.contains_key(login) {
            return;
        }
        // Strangers who wait read along, as when the game server does it.
        let readers: Vec<&str> = self.players.keys().chain(self.door.keys()).map(String::as_str).collect();
        // An empty list would mean everybody.
        if !readers.is_empty() {
            let readers = readers.join(",");
            let line = self.with_number(login, text);
            self.call("ChatSendServerMessageToLogin", vec![line.into(), readers.into()]);
        }
    }

    /// Those who wait for a member are not listened to, but the others may read them.
    pub(super) fn forward_from_door(&mut self, login: &str, text: &str) {
        if !text.trim_start().starts_with('/') {
            self.forward_chat(login, text);
        }
    }

    /// What stands before the name. Nothing for those without any.
    pub(super) fn number_of(&self, login: &str) -> String {
        let number = self.tally(login).filter(|t| t.cleared > 0);
        number.map_or_else(String::new, |t| format!("{CLEARED}{}{HIGHLIGHT} ", t.cleared))
    }

    /// `42 [Name] message`, with the rest as the game writes it.
    fn with_number(&self, login: &str, message: &str) -> String {
        let number = self.number_of(login);
        let nickname = self.players.get(login).map(|p| &p.nickname).or_else(|| self.nickname_at_door(login));
        let name = text::colored(nickname.map_or(login, String::as_str));
        format!("$z$s{number}{SERVER}[{HIGHLIGHT}{name}$z$s{SERVER}] {message}")
    }
}
