//! What stays on the screen of each player, and the lists of records there.

use super::{
    Remote,
    clear::Moving,
    compare::Source,
    events::Action,
    player::Player,
    records::{Leaderboard, Record},
    session::{RemoteState, Session},
    text::{self, color::*},
};
use crate::{
    store::Write,
    ui::{BestTimes, MapPanel, Panel, Place, RecordList, RecordRow, RecordsPanel, Slot, TIME_ROOM, View, action},
};
use std::collections::{BTreeMap, BTreeSet};

/// Seconds until the pages are sent again, once the game had time to fetch the pictures.
const REDRAWS: [i64; 2] = [10, 40];
/// Seconds between somebody who comes or leaves and the lists that show it.
const GATHER: i64 = 3;

impl Session {
    /// What the game itself draws.
    pub(super) fn show_game(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let (map_box, wanted) = (player.panels_hidden, player.wants_of_the_game());
        self.players.get_mut(login).unwrap().of_the_game = wanted;
        self.show(login, View::Game { map_box, chat: wanted.chat, times: wanted.times });
        match wanted.corner {
            Some(chat) => self.show(login, View::ChatCorner(chat)),
            None => self.hide(login, Slot::ChatCorner),
        }
    }

    pub(super) fn show_panels(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let hidden = player.panels_hidden;
        self.unsettle(login);
        self.show(login, View::Keys);
        // Warden shows the same things at the same place.
        self.show_game(login);
        if hidden {
            for slot in [Slot::Times, Slot::BestCps, Slot::Secrecs, Slot::Map, Slot::Karma, Slot::Menu, Slot::Admin] {
                self.hide(login, slot);
            }
            for panel in Panel::LISTS {
                self.hide(login, panel.slots()[0]);
            }
            self.hide_hud(login);
        } else {
            self.show_hud(login);
            self.show_records_panel(login);
            let map = MapPanel {
                width: self.players[login].place(Panel::Map).width,
                name: text::colored(&self.map.name),
                author: self.map.author.clone(),
                author_time: self.map.author_time,
            };
            self.show(login, View::Map(map));
            self.show_karma(login);
            self.show(login, View::Menu(self.discord_button()));
            self.show_bar(login);
        }
        self.show_time_left(login);
        self.refresh_compare(login);
        self.show_vote(login);
    }

    /// For a theme made of pictures, or a logo.
    pub(super) fn fetch_pictures(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        let pictures = crate::ui::theme(&player.theme).has_pictures();
        let icon = self.settings.discord_icon.is_some();
        if pictures || icon || crate::ui::logo().is_some() {
            player.redraws = REDRAWS.map(|wait| self.now + wait).into();
        }
        if pictures {
            self.show(login, View::Pictures);
        }
    }

    pub(super) fn end_redraws(&mut self) {
        for login in self.logins() {
            let player = self.players.get_mut(&login).unwrap();
            let before = player.redraws.len();
            player.redraws.retain(|&at| at > self.now);
            if player.redraws.len() < before {
                self.act(Action::Redraw { login });
            }
        }
    }

    pub(super) fn toggle_panels(&mut self, login: &str) {
        // A way out, even if they do not see its buttons.
        if self.players.get(login).is_some_and(|p| p.film.is_some()) {
            return self.stop_film(login);
        }
        let hidden = self.players.get(login).is_some_and(|p| p.panels_hidden);
        if !hidden && self.show_cleared(login) {
            return;
        }
        let Some(player) = self.players.get_mut(login) else { return };
        player.panels_hidden = !player.panels_hidden;
        // All of them come back, even while they drive.
        if !player.panels_hidden && player.moving == Moving::Yes {
            player.moving = Moving::Shown;
        }
        let value = if player.panels_hidden { "hidden" } else { "shown" };
        self.save(Write::Preference { login: login.into(), name: "panels".into(), value: value.into() });
        self.show_panels(login);
        if value == "hidden" {
            self.tell(login, format!("Press {HIGHLIGHT}F7{MESSAGE} to show the panels."));
        }
    }

    pub(super) fn board(&self, remote: Remote) -> Option<&Leaderboard> {
        match self.remote.get(&remote) {
            Some(RemoteState::Ready { board, .. }) => Some(board),
            _ => None,
        }
    }

    /// The player's best time on this map, on any service.
    pub(super) fn personal_best(&self, login: &str) -> Option<u32> {
        [Some(&self.local), self.board(Remote::Rpg), self.board(Remote::Dedimania)]
            .into_iter()
            .flatten()
            .filter_map(|b| self.own(b, login).map(|(_, r)| r.time))
            .min()
    }

    pub(super) fn show_records_panel(&mut self, login: &str) {
        let Some(player) = self.players.get(login).filter(|p| !p.panels_hidden) else { return };
        let best = |board: Option<&Leaderboard>| board.and_then(|b| b.best()).map(|r| r.time);
        let times = BestTimes {
            personal: self.personal_best(login),
            dedimania: best(self.board(Remote::Dedimania)),
            tmx: self.replays.best,
            rpg: best(self.board(Remote::Rpg)),
            clear: self.clearing_here(login).and_then(|c| Some((c.target?, c.cleared?))),
        };
        let lists = Panel::LISTS.map(|panel| {
            let place = player.place(panel);
            let list = (!place.hidden).then(|| self.list_of(player, panel, place.lines as usize)).flatten();
            (panel, place, list)
        });
        self.show(login, View::Times(times));
        self.show(login, View::BestCps);
        self.show(login, View::Secrecs);
        for (panel, place, list) in lists {
            match list {
                Some(list) => self.show(login, View::Records(RecordsPanel { panel, width: place.width, list })),
                None => self.hide(login, panel.slots()[0]),
            }
        }
    }

    /// For the scoreboard or the race. The panels that stay do not take its room.
    pub(super) fn set_aside(&mut self, login: &str, slot: Slot) {
        if let Some(shown) = self.players.get_mut(login).and_then(|p| p.on_screen.get_mut(&slot)) {
            shown.aside = true;
        }
        self.act(Action::Hide { to: login.to_owned(), slot });
    }

    pub(super) fn unsettle(&mut self, login: &str) {
        if let Some(player) = self.players.get_mut(login) {
            player.unsettled = true;
        }
    }

    /// How many lines a panel has now, or nothing when it is not there.
    fn lines_of(&self, player: &Player, panel: Panel) -> Option<usize> {
        let shown = player.on_screen.get(&panel.slots()[0]).map(|shown| shown.view.lines());
        if player.editing.is_none() {
            return shown;
        }
        // While they are arranged, each one has the room it may need.
        let place = player.place(panel);
        (self.may_have(player, panel) && player.wants(panel)).then_some(match panel {
            Panel::Servers => shown.unwrap_or_default().max(1),
            _ if panel.has_lines() => place.lines as usize,
            _ => 0,
        })
    }

    /// Where each panel is now, those of a group below each other.
    fn stack(&self, player: &Player) -> BTreeMap<Panel, Place> {
        // The time left is in its usual place, above the lists.
        let clock = Some(player.place(Panel::TimeLeft)).filter(|p| {
            !p.hidden && !p.moved && self.time_left().is_some() && player.groups.of(Panel::TimeLeft).len() == 1
        });
        let lower = clock.map_or(0, |p| TIME_ROOM * p.scale / 100);
        let with_lines = |panel: Panel| (panel, player.place(panel), self.lines_of(player, panel));
        let groups = player.groups.all().into_iter();
        let groups = groups.map(|group| group.into_iter().map(with_lines).collect::<Vec<_>>());
        groups.flat_map(|group| Place::stacked(&group, lower)).collect()
    }

    /// Once all is known: sends again those that move because another one is
    /// higher, lower or gone.
    pub(super) fn settle_places(&mut self, login: &str) {
        let Some(player) = self.players.get(login).filter(|p| p.unsettled) else { return };
        let stack = self.stack(player);
        let moved: Vec<Panel> =
            stack.iter().filter(|(p, place)| player.place_now(**p) != **place).map(|(p, _)| *p).collect();
        let slots = || moved.iter().flat_map(|panel| panel.slots());
        // What was just sent goes to its new place at once.
        let mut sent = Vec::new();
        for action in &mut self.out {
            if let Action::Show { to, place, view, .. } = action
                && to == login
                && let Some(now) = Panel::of(view.slot()).and_then(|panel| stack.get(&panel))
            {
                *place = *now;
                sent.push(view.slot());
            }
        }
        let there = |slot: &&Slot| player.on_screen.get(slot).is_some_and(|shown| !shown.aside);
        let again: Vec<View> = slots()
            .filter(there)
            .filter(|slot| !sent.contains(slot))
            .map(|slot| player.on_screen[slot].view.clone())
            .collect();
        if let Some(player) = self.players.get_mut(login) {
            player.stack = stack;
            player.unsettled = false;
        }
        for view in again {
            self.show(login, view);
        }
    }

    /// Without any record, only the local list is there. The one of tmrpg.com
    /// gives its place to Dedimania on a map it does not have.
    fn list_of(&self, player: &Player, panel: Panel, lines: usize) -> Option<RecordList> {
        let filled = |board: Option<&'_ Leaderboard>| board.is_some_and(|b| !b.all().is_empty());
        let remote = |remote| self.board(remote).filter(|b| filled(Some(b)));
        let dedimania = || {
            let (board, source) = (remote(Remote::Dedimania)?, Source::Remote(Remote::Dedimania));
            Some(self.record_list("Dedimania Records", action::DEDIMANIA_RECORDS, source, board, player, lines))
        };
        match panel {
            Panel::Local => {
                let (title, action) = ("Local Records", action::LOCAL_RECORDS);
                Some(self.record_list(title, action, Source::Local, &self.local, player, lines))
            }
            Panel::Rpg => {
                let Some(board) = remote(Remote::Rpg) else {
                    return dedimania().filter(|_| player.place(Panel::Dedi).hidden);
                };
                let stars = match self.remote.get(&Remote::Rpg) {
                    Some(RemoteState::Ready { stars: Some(stars @ 1..), .. }) => format!(" ({stars})"),
                    _ => String::new(),
                };
                let (title, source) = (format!("RPG Records{stars}"), Source::Remote(Remote::Rpg));
                Some(self.record_list(title, action::RPG_RECORDS, source, board, player, lines))
            }
            Panel::Dedi => dedimania(),
            Panel::Tmx => {
                let board = self.replays.board().filter(|b| filled(Some(b)))?;
                Some(self.record_list("TMX Records", action::TMX_RECORDS, Source::Tmx, board, player, lines))
            }
            _ => None,
        }
    }

    fn record_list(
        &self,
        title: impl Into<String>,
        action: i64,
        source: Source,
        board: &Leaderboard,
        player: &Player,
        lines: usize,
    ) -> RecordList {
        let login = &*player.login;
        // The replays of TMX have no login.
        let own = self.own(board, login).map(|(rank, _)| rank - 1);
        let missing = own.is_none() && source != Source::Tmx;
        let is_here = |r: &Record| !self.accounts.same(&r.login, login) && self.is_present(&r.login);
        let here: Vec<usize> = board.all().iter().enumerate().filter(|(_, r)| is_here(r)).map(|(i, _)| i).collect();
        let shown = places_shown(board.all().len(), own, &here, lines - usize::from(missing));
        let rows = shown.into_iter().map(|i| (i, &board.all()[i]));
        let row = |(i, r): (usize, &Record)| RecordRow {
            rank: Some(i + 1),
            time: Some(r.time),
            name: text::colored(&r.nickname),
            own: self.accounts.same(&r.login, login),
            here: is_here(r),
            compared: self.compares_with(login, source, &r.login),
            action: Some(self.record_buttons.borrow_mut().action(source, &r.login)),
            replay: (source == Source::Remote(Remote::Rpg)).then(|| self.replay_page(r)).flatten(),
        };
        let last = missing.then(|| RecordRow {
            rank: None,
            time: None,
            name: player.name(),
            own: true,
            here: false,
            compared: false,
            action: None,
            replay: None,
        });
        RecordList { title: title.into(), action, rows: rows.map(row).chain(last).collect() }
    }

    /// Several who come or leave at once change the lists of the others once.
    pub(super) fn mark_who_is_here(&mut self) {
        if !self.racing || self.people_changed.is_none_or(|at| self.now < at + GATHER) {
            return;
        }
        self.people_changed = None;
        for login in self.logins() {
            self.show_records_panel(&login);
        }
    }

    pub(super) fn refresh_records_panels(&mut self) {
        for login in self.logins() {
            self.show_records_panel(&login);
            self.show_karma(&login);
        }
        self.refresh_all_compare();
    }
}

/// Of a list that is too long: the first three, the last one, the player with the
/// one above and the one below, then others who are `here`, the nearest first.
/// What is left goes to those around the player. Counted from 0.
fn places_shown(count: usize, own: Option<usize>, here: &[usize], lines: usize) -> Vec<usize> {
    let usual = usual_places(count, own, lines);
    if count <= lines {
        return usual;
    }
    let near = |place: &usize| (place.abs_diff(own.unwrap_or(0)), *place);
    let sorted = |places: &[usize]| {
        let mut places = places.to_vec();
        places.sort_by_key(near);
        places
    };
    let beside = own.into_iter().flat_map(|own| [Some(own), own.checked_sub(1), Some(own + 1)]).flatten();
    let kept = (0..TOP).chain([count - 1]).chain(beside.filter(|i| *i < count));
    let mut shown = BTreeSet::new();
    for place in kept.chain(sorted(here)).chain(sorted(&usual)) {
        if shown.len() < lines {
            shown.insert(place);
        }
    }
    shown.into_iter().collect()
}

const TOP: usize = 3;

/// The same without anybody here.
fn usual_places(count: usize, own: Option<usize>, lines: usize) -> Vec<usize> {
    if count <= lines {
        return (0..count).collect();
    }
    let last = count - 1;
    let around = lines.saturating_sub(TOP + 1);
    let start = own.unwrap_or(0).saturating_sub(around / 2).clamp(TOP, last - around);
    let end = (lines > TOP).then_some(last);
    (0..TOP.min(lines)).chain(start..start + around).chain(end).collect()
}

#[cfg(test)]
mod tests {
    use super::places_shown;

    #[test]
    fn those_who_are_here_come_first() {
        let ranks = |own: Option<usize>, here: &[usize], lines| -> Vec<usize> {
            let here: Vec<usize> = here.iter().map(|rank| rank - 1).collect();
            places_shown(30, own.map(|rank| rank - 1), &here, lines).into_iter().map(|i| i + 1).collect()
        };
        assert_eq!(ranks(Some(15), &[7, 25], 10), [1, 2, 3, 7, 13, 14, 15, 16, 25, 30]);
        // Too many of them: the nearest.
        assert_eq!(ranks(Some(15), &[5, 6, 8, 20, 21, 22], 10), [1, 2, 3, 8, 14, 15, 16, 20, 21, 30]);
        assert_eq!(ranks(None, &[2, 9, 20], 7), [1, 2, 3, 4, 9, 20, 30]);
        assert_eq!(ranks(Some(1), &[30, 12], 6), [1, 2, 3, 4, 12, 30]);
        for (own, lines) in (1..=30).flat_map(|own| (3..29).map(move |lines| (own, lines))) {
            let shown = ranks(Some(own), &[4, 11, 12, 29], lines);
            assert!(shown.len() == lines && shown.is_sorted_by(|a, b| a < b), "{own} {lines}");
        }
    }

    #[test]
    fn a_long_list_keeps_its_first_and_last_places() {
        let ranks = |count, own: Option<usize>, lines| -> Vec<usize> {
            places_shown(count, own.map(|rank| rank - 1), &[], lines).into_iter().map(|i| i + 1).collect()
        };
        assert_eq!(ranks(30, Some(15), 10), [1, 2, 3, 12, 13, 14, 15, 16, 17, 30]);
        // At the top, at the end, and without a time.
        assert_eq!(ranks(30, Some(2), 10), [1, 2, 3, 4, 5, 6, 7, 8, 9, 30]);
        assert_eq!(ranks(30, Some(30), 10), [1, 2, 3, 24, 25, 26, 27, 28, 29, 30]);
        assert_eq!(ranks(30, Some(29), 10), [1, 2, 3, 24, 25, 26, 27, 28, 29, 30]);
        assert_eq!(ranks(30, None, 9), [1, 2, 3, 4, 5, 6, 7, 8, 30]);
        // Short lists, small and large panels.
        assert_eq!(ranks(4, Some(4), 10), [1, 2, 3, 4]);
        assert_eq!(ranks(11, Some(6), 10), [1, 2, 3, 4, 5, 6, 7, 8, 9, 11]);
        assert_eq!(ranks(30, Some(15), 5), [1, 2, 3, 15, 30]);
        assert_eq!(ranks(30, None, 4), [1, 2, 3, 30]);
        for (count, lines) in (0..40).flat_map(|count| (3..26).map(move |lines| (count, lines))) {
            for own in (1..=count).map(Some).chain([None]) {
                let shown = ranks(count, own, lines);
                assert!(shown.len() == count.min(lines) && shown.is_sorted_by(|a, b| a < b), "{count} {own:?} {lines}");
                assert!(lines < 5 || own.is_none_or(|own| shown.contains(&own)));
            }
        }
    }
}
