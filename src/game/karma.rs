//! `/karma`: what players think of the map, in the six steps of ManiaKarma.

use super::{
    session::{Action, Session},
    text::{
        self,
        color::{HIGHLIGHT, KARMA, RECORD},
    },
    windows::{OpenWindow, cell},
};
use crate::{
    services::karma::{Delivery, GlobalKarma, KEY},
    store::Write,
    ui::{GlobalScore, KarmaPanel, View},
};

/// Seconds before the service is asked again after a failure.
const PAUSE: i64 = 10 * 60;

/// Ratings of this map on all servers.
#[derive(Default)]
pub(super) struct SharedKarma {
    /// To be read, as soon as somebody is there.
    pub wanted: bool,
    loading: bool,
    failed: bool,
    not_before: i64,
    known: Option<GlobalKarma>,
}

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
        // The pause stays: another map does not repair the service.
        let not_before = self.shared_karma.not_before;
        self.shared_karma = SharedKarma { wanted: self.settings.share_karma, not_before, ..Default::default() };
        self.ratings = self.store.ratings(&self.map.uid).into_iter().collect();
    }

    /// Called every second.
    pub(super) fn load_karma(&mut self) {
        let shared = &mut self.shared_karma;
        if !shared.wanted || shared.loading || self.players.is_empty() || self.now < shared.not_before {
            return;
        }
        (shared.wanted, shared.loading) = (false, true);
        let action = Action::LoadKarma { map: self.map.clone(), players: self.logins() };
        self.act(action);
    }

    pub(super) fn karma_loaded(&mut self, uid: &str, result: Result<GlobalKarma, String>) {
        if uid != self.map.uid {
            return;
        }
        let shared = &mut self.shared_karma;
        shared.loading = false;
        shared.failed = result.is_err();
        match result {
            Ok(karma) => shared.known = Some(karma),
            Err(e) => {
                tracing::warn!("ratings of all servers unavailable: {e}");
                shared.wanted = true;
                shared.not_before = self.now + PAUSE;
            }
        }
        for login in self.logins() {
            self.show_karma(&login);
        }
    }

    /// The vote made here, or the one made on another server.
    fn vote_of(&self, login: &str) -> Option<i64> {
        let elsewhere = || self.shared_karma.known.as_ref()?.players.get(login);
        self.ratings.get(login).or_else(elsewhere).copied()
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
        let own = self.vote_of(login);
        let shared = &self.shared_karma;
        let global = self.settings.share_karma.then_some(match &shared.known {
            Some(g) => GlobalScore::Known { karma: g.karma, votes: g.votes },
            None if shared.failed => GlobalScore::Unavailable,
            None => GlobalScore::Loading,
        });
        let locked = self.must_finish(login);
        self.show(
            login,
            View::Karma(KarmaPanel { karma: self.karma(), votes: self.ratings.len(), global, own, locked }),
        );
    }

    fn must_finish(&self, login: &str) -> bool {
        self.settings.vote_needs_finish && self.vote_of(login).is_none() && self.local.of(login).is_none()
    }

    pub(super) fn rate(&mut self, login: &str, value: i64) {
        if self.must_finish(login) {
            return self.refuse(login, "You need to finish this track before voting!");
        }
        let before = self.ratings.insert(login.to_owned(), value);
        let message = match before {
            Some(before) if before == value => "You have already voted for this Track".to_owned(),
            Some(_) => format!("Vote changed for Track {HIGHLIGHT}{}{KARMA}!", text::plain(&self.map.name)),
            None => format!("Vote successful for Track {HIGHLIGHT}{}{KARMA}!", text::plain(&self.map.name)),
        };
        let changed = before != Some(value);
        if changed && self.settings.share_karma {
            self.save(Write::Deliver {
                server: self.settings.key.clone(),
                service: KEY.into(),
                subject: format!("{}/{login}", self.map.uid),
                payload: serde_json::to_string(&Delivery::new(&self.map, login, value)).unwrap_or_default(),
                at: self.now,
            });
        }
        self.save(Write::Rating { uid: self.map.uid.clone(), login: login.into(), value });
        self.tell(login, format!("{KARMA}{message}"));
        if changed {
            self.tell_opinion(login, value);
        }
        for login in self.logins() {
            self.show_karma(&login);
        }
    }

    fn tell_opinion(&mut self, login: &str, value: i64) {
        let Some((.., name, _)) = STEPS.iter().find(|(v, ..)| *v == value) else { return };
        tracing::info!("{login} thinks {} is {name}", self.map.uid);
        self.note(super::activity::Kind::Vote, login, format!("This track is {name}"));
        let nickname = text::plain(&self.players[login].nickname);
        let message = format!("{HIGHLIGHT}{nickname}{KARMA} thinks this Track is {HIGHLIGHT}{name}{KARMA}!");
        for other in self.logins() {
            if other != login {
                self.tell(&other, &message);
            }
        }
    }

    pub(super) fn tell_karma(&mut self, login: &str) {
        let all = self.shared_karma.known.as_ref().filter(|g| g.votes > 0).map(|g| g.karma);
        let karma = all.or_else(|| self.karma()).map_or_else(|| "--".to_owned(), |k| k.to_string());
        self.tell(
            login,
            format!("{KARMA}Karma of {HIGHLIGHT}{}{KARMA} is {HIGHLIGHT}{karma}{KARMA}.", text::plain(&self.map.name)),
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
