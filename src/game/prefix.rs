//! What stands before the name of a player in the chat.
//!
//! The game server cannot add it: with `chat_prefix`, every message passes through Warden.

use super::{
    rank::Rank,
    session::Session,
    text::{self, color::*},
};

/// The same ring in another colour. It is in the font of the game.
fn symbol(rank: Rank) -> &'static str {
    match rank {
        Rank::MasterAdmin => "$f44๏",
        Rank::Moderator => "$3f3๏",
        Rank::Friend => "$0ff๏",
        Rank::Player => "",
    }
}
const WINNER: &str = "$fc0¤";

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
        let readers = self.logins();
        // An empty list would mean everybody.
        if !readers.is_empty() {
            let line = self.with_prefix(login, text);
            self.call("ChatSendServerMessageToLogin", vec![line.into(), readers.join(",").into()]);
        }
    }

    /// `๏ [Name] message`, with the rest as the game writes it.
    pub(super) fn with_prefix(&self, login: &str, message: &str) -> String {
        let winner = if self.is_weekly_winner(login) { WINNER } else { "" };
        let mut line = "$z$s".to_owned();
        for symbol in [symbol(self.rank_of(login)), winner].into_iter().filter(|s| !s.is_empty()) {
            line += &format!("{symbol} ");
        }
        let name = self.players.get(login).map_or_else(|| text::colored(login), |p| p.name());
        line + &format!("{SERVER}[{HIGHLIGHT}{name}$z$s{SERVER}] {message}")
    }
}
