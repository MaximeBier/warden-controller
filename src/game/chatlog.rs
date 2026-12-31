//! `/chatlog`: the last lines of the public chat, for those who missed them.
//! Kept in memory only.

use super::{
    dashboard::Origin,
    events::Action,
    news::{News, words},
    session::Session,
    text::{self, color::SERVER},
    windows::{OpenWindow, cell},
};
use crate::store::Write;

const LINES: usize = 50;
/// Characters on one row of the window.
const WIDTH: usize = 70;

pub(super) struct ChatLine {
    at: i64,
    nickname: String,
    text: String,
}

/// Cuts between words, or inside those longer than a row.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut size = 0;
    for word in text.split_whitespace() {
        let word: Vec<char> = word.chars().collect();
        for part in word.chunks(width) {
            if size > 0 && size + 1 + part.len() > width {
                rows.push(String::new());
                size = 0;
            }
            let row = rows.last_mut().unwrap();
            if size > 0 {
                row.push(' ');
                size += 1;
            }
            row.extend(part);
            size += part.len();
        }
    }
    rows
}

impl Session {
    /// Commands never come here.
    pub(super) fn remember_chat(&mut self, login: &str, text: &str) {
        let written = text;
        if text::plain(text).trim().is_empty() {
            return;
        }
        if self.muted.contains_key(login) {
            // The game server shows it to nobody, and does not say so.
            return self.refuse(login, "You are muted!");
        }
        let Some(player) = self.players.get(login) else { return };
        let nickname = player.name();
        self.keep_chat(login, nickname, written);
    }

    pub(super) fn away(&mut self, login: &str) {
        const WORDS: &str = "Away From Keyboard!";
        if self.muted.contains_key(login) {
            return self.refuse(login, "You are muted!");
        }
        let Some(player) = self.players.get(login) else { return };
        let (name, spectator) = (player.name(), player.spectator);
        self.act(Action::Chat { to: None, text: format!("$z$s[{name}$z$s] {SERVER}$i{WORDS}") });
        self.keep_chat(login, name, WORDS);
        if !spectator {
            self.make_spectator(login);
        }
    }

    pub(super) fn keep_chat(&mut self, login: &str, nickname: String, written: &str) {
        if self.settings.keep_chat {
            self.save(Write::Chat {
                server: self.settings.key.clone(),
                login: login.to_owned(),
                text: written.trim().to_owned(),
                at: self.now,
            });
        }
        // What comes from Discord is there already.
        if self.asked.as_ref().is_none_or(|a| a.origin != Origin::Discord) {
            self.tell_outside(|_| News::Chat { name: words(&nickname), text: words(written) });
        }
        self.keep_line(nickname, written);
    }

    /// For `/chatlog`.
    pub(super) fn keep_line(&mut self, nickname: String, written: &str) {
        let line = ChatLine { at: self.now, nickname, text: text::plain(written) };
        if self.chat_history.len() == LINES {
            self.chat_history.pop_front();
        }
        self.chat_history.push_back(line);
    }

    pub(super) fn chat_window(&mut self, login: &str) {
        if self.chat_history.is_empty() {
            return self.refuse(login, "No chat history found!");
        }
        let times: Vec<i64> = self.chat_history.iter().map(|l| l.at).collect();
        let mut rows = Vec::new();
        for (line, time) in self.chat_history.iter().zip(self.store.clock(&times)) {
            for (i, part) in wrap(&line.text, WIDTH).into_iter().enumerate() {
                let (time, name) =
                    if i == 0 { (time.as_str(), text::colored(&line.nickname)) } else { ("", String::new()) };
                rows.push(vec![cell(time), cell(name), cell(part)]);
            }
        }
        let last = rows.len() - 1;
        let window = OpenWindow::new("Recent chat history", ("Icons64x64_1", "Outbox"), &[0.1, 0.2, 0.7], rows);
        self.open(login, window.wide().at_row(last));
    }
}
