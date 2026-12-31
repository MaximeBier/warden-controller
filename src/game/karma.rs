//! `/karma`: what players think of the map, in the six steps of ManiaKarma.

use super::{
    commands::split,
    events::Action,
    session::Session,
    text::{
        self,
        color::{HIGHLIGHT, KARMA, RECORD},
    },
    windows::{OpenWindow, Row, Tab, cell},
};
use crate::{
    services::karma::{Delivery, GlobalKarma, KEY},
    store::Write,
    ui::{GlobalScore, KarmaPanel, View},
};
use std::collections::HashMap;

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
        self.settings.vote_needs_finish && self.vote_of(login).is_none() && self.own(&self.local, login).is_none()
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

    /// Name of a voter, without the login of somebody Warden never saw.
    fn voter(&self, login: &str) -> Option<String> {
        if let Some(p) = self.players.get(login) {
            return Some(p.name());
        }
        let known = self.store.player(login)?;
        let named = !known.nickname.is_empty() && (known.last_seen > 0 || known.nickname != login);
        named.then(|| text::colored(&known.nickname))
    }

    /// `/karma details [track]` and `/karma totals [track]`, for everybody. The service
    /// only tells how many voted for each step, and the votes of the players who are here.
    pub(super) fn karma_window(&mut self, login: &str, arguments: &str) {
        let (page, track) = split(arguments);
        let here = self.map.uid.clone();
        let map = if track.is_empty() { Some(self.map.clone()) } else { self.pick_map(login, track) };
        let Some(map) = map else { return };
        let known = self.shared_karma.known.as_ref().filter(|_| map.uid == here);
        let mut votes = if map.uid == here {
            self.ratings.clone()
        } else {
            self.store.ratings(&map.uid).into_iter().collect::<HashMap<_, _>>()
        };
        let totals = page.eq_ignore_ascii_case("totals");
        // Votes the service counts without telling who made them.
        let mut more = None;
        let rows: Vec<Row> = if totals {
            let all = votes.len();
            let count = |value| votes.values().filter(|v| **v == value).count();
            let row = |(i, &(value, command, name, _)): (usize, &(i64, &str, &str, usize))| {
                let mark = if votes.get(login) == Some(&value) { RECORD } else { "" };
                let count = count(value);
                let percent = (count * 100 + all / 2).checked_div(all).unwrap_or(0);
                let everywhere = known.map_or_else(|| "--".to_owned(), |g| g.counts[i].to_string());
                [name.into(), format!("/{command}"), count.to_string(), format!("{percent}%"), everywhere]
                    .map(|text| cell(format!("{mark}{text}")))
                    .to_vec()
            };
            STEPS.iter().enumerate().map(row).collect()
        } else {
            for (player, value) in known.iter().flat_map(|g| &g.players) {
                votes.entry(player.clone()).or_insert(*value);
            }
            more = known.map(|g| g.votes).filter(|&all| all > votes.len());
            let named = |(player, value): (String, i64)| (-value, self.voter(&player), player);
            let mut votes: Vec<_> = votes.into_iter().map(named).collect();
            votes.sort_by_cached_key(|(value, name, player)| {
                (*value, name.is_none(), name.as_deref().map(|n| text::plain(n).to_lowercase()), player.clone())
            });
            let row = |(value, name, player): (i64, Option<String>, String)| {
                let mark = if player == login { RECORD } else { "" };
                let step = STEPS.iter().find(|(v, ..)| *v == -value).map_or(("", ""), |s| (s.1, s.2));
                vec![
                    name.map_or_else(|| cell("Unknown player"), |name| Self::player_cell(&name, &player)),
                    cell(format!("{mark}{}", step.1)),
                    cell(format!("{mark}{}", step.0)),
                ]
            };
            let rows: Vec<Row> = votes.into_iter().map(row).collect();
            let nobody = if more.is_some() { "No votes on this server yet." } else { "No votes yet." };
            if rows.is_empty() { vec![vec![cell(nobody)]] } else { rows }
        };
        let track = if map.uid == here { String::new() } else { format!(" uid:{}", map.uid) };
        let tab = |text: &str, page: &str, selected| Tab {
            text: text.into(),
            command: format!("karma {page}{track}"),
            selected,
        };
        let tabs = vec![tab("Players", "details", !totals), tab("Totals", "totals", totals)];
        let title = format!("Karma: {}", text::colored(&map.name));
        let player = more.map_or_else(|| "Player".to_owned(), |all| format!("Player ({all} votes on all servers)"));
        let (widths, heading): (&[f32], &[&str]) = if totals {
            (&[0.28, 0.16, 0.16, 0.18, 0.22], &["Vote", "", "Here", "Percent", "ManiaKarma"])
        } else {
            (&[0.55, 0.3, 0.15], &[&player, "Vote", ""])
        };
        let window = OpenWindow::new(title, ("Icons64x64_1", "ToolLeague1"), widths, rows);
        self.open(login, window.heading(heading).tabs(tabs));
    }
}
