//! What a player wants off the screen while they drive: panels, and the chat.
//!
//! They go at the first checkpoint and never at the start, where the player may
//! still be waiting.

use super::{
    player::Player,
    session::Session,
    text::color::{HIGHLIGHT, MESSAGE},
};
use crate::{
    store::Write,
    ui::{Chat, Clearing, Panel, Slot},
};
use std::collections::HashMap;

/// The preference with the choice for all, then those of single panels.
const PREFERENCE: &str = "clear while driving";
/// Whether the chat of the game is there at all.
pub(super) const CHAT: &str = "chat";

/// What this player does on the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Moving {
    /// Before the first checkpoint, over the finish line, or not on the track.
    #[default]
    No,
    Yes,
    /// The same, but they asked for their panels until the next start.
    Shown,
}

/// What the game draws itself, and the cross next to its chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct OfTheGame {
    pub chat: bool,
    /// The list of who passed a checkpoint first, at the bottom right.
    pub times: bool,
    /// The cross, with what is chosen for the chat.
    pub corner: Option<Chat>,
}

pub(super) fn read(preferences: &HashMap<String, String>) -> Clearing {
    Clearing::read(preferences.get(PREFERENCE).map(String::as_str).unwrap_or_default())
}

impl Player {
    /// Whether this panel stays away for now, because they drive.
    pub(super) fn clears(&self, panel: Panel) -> bool {
        self.clears_now() && self.clearing.takes(panel)
    }

    fn clears_now(&self) -> bool {
        self.moving == Moving::Yes && !self.spectator && self.editing.is_none()
    }

    pub(super) fn wants_of_the_game(&self) -> OfTheGame {
        let (now, rolls) = (self.clears_now(), self.film.is_some_and(|film| film.rolls()));
        let gone = self.panels_hidden || now && self.clearing.all || rolls;
        OfTheGame {
            chat: !(self.chat_hidden || now && self.clearing.chat || rolls),
            // They have no setting of their own.
            times: !(now && self.clearing.all),
            corner: (!gone).then(|| self.chat()),
        }
    }

    pub(super) fn chat(&self) -> Chat {
        match self.clearing.chat {
            _ if self.chat_hidden => Chat::Hidden,
            true => Chat::Driving,
            false => Chat::Shown,
        }
    }

    pub(super) fn chat_state(&self) -> &'static str {
        match self.chat() {
            Chat::Hidden => "$f00Always hidden",
            Chat::Driving => "$0f0On",
            Chat::Shown => "Off",
        }
    }

    pub(super) fn clearing_state(&self) -> String {
        let state = if self.clearing.all { "$0f0On" } else { "Off" };
        match self.clearing.exceptions() {
            0 => state.to_owned(),
            n => format!("{state}$g, except {n}"),
        }
    }
}

impl Session {
    pub(super) fn moves(&mut self, login: &str, moving: Moving) {
        let Some(player) = self.players.get_mut(login) else { return };
        player.moving = moving;
        self.clear_screen(login);
    }

    /// Once they went through a checkpoint, whatever Warden saw before.
    pub(super) fn is_on_the_way(&mut self, login: &str) {
        if self.players.get(login).is_some_and(|p| p.moving != Moving::Shown) {
            self.moves(login, Moving::Yes);
        }
    }

    /// Takes away what is in the way of the player now, and brings back the rest.
    /// Those that go keep their room, so that no other panel moves.
    fn clear_screen(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let (mut go, mut come) = (Vec::new(), Vec::new());
        for panel in Panel::ALL {
            for &slot in panel.slots() {
                match player.on_screen.get(&slot) {
                    Some(shown) if !shown.aside && player.clears(panel) => go.push(slot),
                    // The scoreboard has some of them.
                    Some(shown) if shown.aside && !player.clears(panel) && !(self.ending && slot.is_under_scores()) => {
                        come.push(shown.view.clone());
                    }
                    _ => {}
                }
            }
        }
        go.into_iter().for_each(|slot| self.set_aside(login, slot));
        come.into_iter().for_each(|view| self.show(login, view));
        if self.players.get(login).is_some_and(|p| p.of_the_game != p.wants_of_the_game()) {
            self.show_game(login);
        }
    }

    /// F7 while they drive: everything until the next start.
    pub(super) fn show_cleared(&mut self, login: &str) -> bool {
        let Some(player) = self.players.get(login) else { return false };
        let away = player.on_screen.keys().filter_map(|slot| Panel::of(*slot)).any(|panel| player.clears(panel))
            || !player.wants_of_the_game().times
            || player.clears_now() && player.clearing.chat && !player.chat_hidden;
        if away {
            self.moves(login, Moving::Shown);
        }
        away
    }

    /// `/w driving`: all of them, but for those with a choice of their own.
    pub(super) fn toggle_clearing(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        player.clearing.all = !player.clearing.all;
        let what = if player.clearing.all { "hidden" } else { "shown" };
        self.keep_clearing(login);
        if self.click.is_none() {
            self.tell(login, format!("Panels are {HIGHLIGHT}{what}{MESSAGE} while you drive."));
        }
    }

    /// `/w chat`. It is drawn by the game, which may show nothing of what a
    /// player writes meanwhile: never with the panels, only when asked for.
    pub(super) fn toggle_chat_clearing(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let chat = if player.chat() == Chat::Driving { Chat::Shown } else { Chat::Driving };
        self.set_chat(login, chat);
        if chat == Chat::Shown && self.click.is_none() {
            self.tell(login, format!("The chat is {HIGHLIGHT}shown{MESSAGE} while you drive."));
        }
    }

    /// From the cross, the list of the editor or a command.
    pub(super) fn set_chat(&mut self, login: &str, chat: Chat) {
        let Some(player) = self.players.get_mut(login) else { return };
        let before = player.chat();
        // Saved before as hidden and for the race both.
        let (hidden, clears) = (chat == Chat::Hidden, chat == Chat::Driving);
        let (was_hidden, cleared) = (player.chat_hidden, player.clearing.chat);
        (player.chat_hidden, player.clearing.chat) = (hidden, clears);
        if hidden != was_hidden {
            let value = if hidden { "hidden" } else { "shown" };
            self.save(Write::Preference { login: login.into(), name: CHAT.into(), value: value.into() });
        }
        if clears != cleared {
            self.keep_clearing(login);
        }
        self.show_game(login);
        // After a click too: nothing leaves the screen yet, and they must know what they lose.
        if clears && before != chat {
            let text = "from the first checkpoint on: you may miss messages.";
            self.tell(login, format!("The chat will be {HIGHLIGHT}hidden{MESSAGE} while you drive, {text}"));
        }
    }

    /// In `/w edit`, for one panel. With nothing of its own, it does as the others.
    pub(super) fn clear_panel(&mut self, login: &str, panel: Panel, own: Option<bool>) {
        let Some(player) = self.players.get_mut(login) else { return };
        let before = match own {
            Some(own) => player.clearing.own.insert(panel, own),
            None => player.clearing.own.remove(&panel),
        };
        if before != own {
            self.keep_clearing(login);
        }
    }

    pub(super) fn keep_clearing(&mut self, login: &str) {
        let value = self.players[login].clearing.save();
        self.save(Write::Preference { login: login.into(), name: PREFERENCE.into(), value });
        self.clear_screen(login);
    }
}

impl Slot {
    /// The scoreboard at the end of a track takes its place.
    pub(super) fn is_under_scores(self) -> bool {
        match Panel::of(self) {
            Some(
                Panel::Times
                | Panel::BestCps
                | Panel::Secrecs
                | Panel::Map
                | Panel::Karma
                | Panel::Counter
                | Panel::Compare,
            ) => true,
            panel => panel.is_some_and(Panel::is_list),
        }
    }
}
