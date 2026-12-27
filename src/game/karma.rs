//! `/karma`: what players think of the map, in the six steps of ManiaKarma.

use super::{
    session::Session,
    text::{
        self,
        color::{HIGHLIGHT, KARMA, RECORD},
    },
    windows::{OpenWindow, cell},
};
use crate::{
    store::Write,
    ui::{KarmaPanel, View},
};

/// From best to worst: value in the database, command, name, points in the karma.
pub const STEPS: [(i64, &str, &str, usize); 6] = [
    (3, "+++", "fantastic", 100),
    (2, "++", "beautiful", 80),
    (1, "+", "good", 60),
    (-1, "-", "bad", 40),
    (-2, "--", "poor", 20),
    (-3, "---", "waste", 0),
];

/// The step a chat line stands for, with or without a slash.
pub(super) fn step(text: &str) -> Option<i64> {
    STEPS.iter().find(|(_, command, ..)| *command == text).map(|(value, ..)| *value)
}

impl Session {
    pub(super) fn load_ratings(&mut self) {
        self.ratings = self.store.ratings(&self.map.uid).into_iter().collect();
    }

    fn count(&self, value: i64) -> usize {
        self.ratings.values().filter(|&&v| v == value).count()
    }

    /// From 0 to 100, unknown without any vote.
    fn karma(&self) -> Option<usize> {
        let points: usize = STEPS.iter().map(|&(value, _, _, points)| self.count(value) * points).sum();
        let votes = self.ratings.len();
        (votes > 0).then(|| (points + votes / 2) / votes)
    }

    pub(super) fn show_karma(&mut self, login: &str) {
        if self.players.get(login).is_none_or(|p| p.panels_hidden) {
            return;
        }
        let own = self.ratings.get(login).copied();
        let locked = own.is_none() && self.local.of(login).is_none();
        self.show(login, View::Karma(KarmaPanel { karma: self.karma(), votes: self.ratings.len(), own, locked }));
    }

    pub(super) fn rate(&mut self, login: &str, value: i64) {
        // As with ManiaKarma, one finish is needed first.
        if self.local.of(login).is_none() && !self.ratings.contains_key(login) {
            return self.refuse(login, "You need to finish this track before voting!");
        }
        let message = match self.ratings.insert(login.to_owned(), value) {
            Some(before) if before == value => "You have already voted for this Track".to_owned(),
            Some(_) => format!("Vote changed for Track {HIGHLIGHT}{}{KARMA}!", text::plain(&self.map.name)),
            None => format!("Vote successful for Track {HIGHLIGHT}{}{KARMA}!", text::plain(&self.map.name)),
        };
        self.save(Write::Rating { uid: self.map.uid.clone(), login: login.into(), value });
        self.tell(login, format!("{KARMA}{message}"));
        for login in self.logins() {
            self.show_karma(&login);
        }
    }

    pub(super) fn tell_karma(&mut self, login: &str) {
        let karma = self.karma().map_or_else(|| "--".to_owned(), |k| k.to_string());
        self.tell(
            login,
            format!("{KARMA}Karma of {HIGHLIGHT}{}{KARMA} is {HIGHLIGHT}{karma}", text::plain(&self.map.name)),
        );
    }

    pub(super) fn karma_window(&mut self, login: &str) {
        let votes = self.ratings.len();
        let own = self.ratings.get(login).copied();
        let rows = STEPS
            .iter()
            .map(|&(value, command, name, _)| {
                let mark = if own == Some(value) { RECORD } else { "" };
                let count = self.count(value);
                let percent = (count * 100 + votes / 2).checked_div(votes).unwrap_or(0);
                vec![
                    cell(format!("{mark}{name}")),
                    cell(format!("{mark}/{command}")),
                    cell(format!("{mark}{count}")),
                    cell(format!("{mark}{percent}%")),
                ]
            })
            .collect();
        let window = OpenWindow::new("ManiaKarma", ("Icons64x64_1", "ToolLeague1"), &[0.4, 0.2, 0.2, 0.2], rows)
            .heading(&["Track", "Vote", "Votes", "Percent"]);
        self.open(login, window);
    }
}
