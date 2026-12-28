//! What stands before the name of a player in the chat.
//!
//! The game server cannot add it: every message passes through Warden.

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
