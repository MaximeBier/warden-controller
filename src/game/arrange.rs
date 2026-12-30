//! `/w edit`: each player moves, resizes and hides their own panels.

use super::{
    hud::Extra,
    player::{GROUPS, Player},
    rank::Rank,
    session::Session,
    windows::{OpenWindow, Row, button, cell},
};
use crate::{
    store::Write,
    ui::{Edit, Editor, Groups, Panel, Place, Slot, View},
};

impl Panel {
    /// The panels with a setting of their own.
    fn extra(self) -> Option<Extra> {
        match self {
            Self::Tiles => Some(Extra::Tiles),
            Self::Live => Some(Extra::Live),
            Self::ServerName => Some(Extra::ServerName),
            Self::Sectors => Some(Extra::Sectors),
            Self::Servers => Some(Extra::Servers),
            Self::Week => Some(Extra::Week),
            _ => None,
        }
    }
}

impl Player {
    /// Whether they left this panel on.
    pub(super) fn wants(&self, panel: Panel) -> bool {
        !self.place(panel).hidden && panel.extra().is_none_or(|extra| self.extras.contains(&extra))
    }
}

impl Session {
    pub(super) fn start_arranging(&mut self, login: &str) {
        self.close_window(login);
        let Some(player) = self.players.get_mut(login) else { return };
        player.editing = Some(None);
        if player.panels_hidden {
            self.toggle_panels(login);
        } else {
            self.show_panels(login);
        }
        self.show_editor(login);
    }

    fn show_editor(&mut self, login: &str) {
        self.settle_places(login);
        let Some(player) = self.players.get(login) else { return };
        let Some(picked) = player.editing else { return };
        let editor = self.editor(player, picked);
        if picked.is_some() {
            self.show(login, View::Grid);
        } else {
            self.hide(login, Slot::Grid);
        }
        self.show(login, View::Editor(editor));
    }

    /// Whether this player has this panel at all, on or off.
    pub(super) fn may_have(&self, player: &Player, panel: Panel) -> bool {
        match panel {
            Panel::Admin => player.rank > Rank::Player,
            Panel::TimeLeft => self.time_left().is_some(),
            Panel::Servers => self.has_others(),
            Panel::Week => self.has_week(),
            _ => true,
        }
    }

    fn editor(&self, player: &Player, picked: Option<Panel>) -> Editor {
        let panels = Panel::ALL.into_iter().filter(|&panel| self.may_have(player, panel));
        let place = |panel| (panel, Place { hidden: !player.wants(panel), ..player.place_now(panel) });
        Editor {
            panels: panels.map(place).collect(),
            picked,
            groups: player.groups.clone(),
            clearing: player.clearing.clone(),
            chat_hidden: player.chat_hidden,
            servers: player.on_screen.get(&Slot::Servers).map_or(1, |shown| shown.view.lines()),
        }
    }

    fn stop_arranging(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        player.editing = None;
        self.hide(login, Slot::Editor);
        self.hide(login, Slot::Grid);
        self.show_panels(login);
    }

    pub(super) fn arrange(&mut self, login: &str, answer: i64) {
        let Some(edit) = Edit::read(answer) else { return };
        if edit == Edit::Open {
            return match self.players.get(login).is_some_and(|p| p.editing.is_some()) {
                true => self.stop_arranging(login),
                false => self.start_arranging(login),
            };
        }
        if matches!(edit, Edit::HideChat | Edit::ShowChat) {
            self.hide_chat(login, edit == Edit::HideChat);
            // The list shows it too, when it is there.
            return self.show_editor(login);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        // A late click, when it is over.
        let Some(picked) = player.editing else { return };
        match (edit, picked) {
            (Edit::Pick(panel), _) => player.editing = Some(Some(panel)),
            (Edit::Back, _) => player.editing = Some(None),
            (Edit::Done, _) => return self.stop_arranging(login),
            (Edit::ResetAll, _) => {
                self.stop_arranging(login);
                return self.ask_reset(login);
            }
            (Edit::Toggle(panel), _) if panel.may_hide() => {
                player.editing = Some(None);
                self.toggle_panel(login, panel);
            }
            (Edit::Cycle(panel), None) if panel.may_hide() => self.cycle_panel(login, panel),
            (Edit::CycleChat, None) => self.cycle_chat(login),
            (Edit::Drop(square), Some(panel)) => {
                let place = player.place_now(panel).dropped(panel, square);
                self.move_panel(login, panel, place);
            }
            (Edit::Nudge(nudge), Some(panel)) => {
                // A small step of one alone would put it over the others.
                let Some(player) = self.players.get(login) else { return };
                let group = player.groups.of(panel);
                let first = group.into_iter().find(|&p| self.may_have(player, p) && player.wants(p)).unwrap_or(panel);
                let place = player.place_now(first).nudged(first, nudge);
                self.move_panel(login, first, place);
            }
            (Edit::Attach(above), Some(panel)) if above.may_link() && panel.may_link() => {
                self.attach(login, panel, above);
            }
            (Edit::Resize(what, steps), Some(panel)) => {
                self.change_place(login, panel, |p| p.resized(panel, what, steps));
            }
            (Edit::Clear(own), Some(panel)) if panel.may_clear() => self.clear_panel(login, panel, own),
            (Edit::ClearAll, _) => self.toggle_clearing(login),
            (Edit::ClearChat, _) => self.toggle_chat_clearing(login),
            // It was picked, so it is there, even if it usually is not.
            (Edit::Reset, Some(panel)) => {
                self.bring_back(login, panel);
                self.clear_panel(login, panel, None);
            }
            _ => {}
        }
        self.show_editor(login);
    }

    fn toggle_panel(&mut self, login: &str, panel: Panel) {
        match panel.extra() {
            Some(extra) => self.toggle_extra(login, extra),
            None => self.change_place(login, panel, |p| Place { hidden: !p.hidden, ..p }),
        }
    }

    /// Shown, hidden while they drive, off, and shown again.
    fn cycle_panel(&mut self, login: &str, panel: Panel) {
        let Some(player) = self.players.get(login) else { return };
        let (there, clears, all) = (player.wants(panel), player.clearing.takes(panel), player.clearing.all);
        // As all the others when that is the same: it still follows them.
        let own = |clears: bool| (clears != all).then_some(clears);
        match (there, clears) {
            (true, false) if panel.may_clear() => self.clear_panel(login, panel, own(true)),
            (true, _) => self.toggle_panel(login, panel),
            (false, _) => {
                if panel.may_clear() {
                    self.clear_panel(login, panel, own(false));
                }
                self.toggle_panel(login, panel);
            }
        }
    }

    fn cycle_chat(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let (off, clears) = (player.chat_hidden, player.clearing.chat);
        // Hidden while they drive, or no longer when it comes back.
        if clears == off {
            self.toggle_chat_clearing(login);
        }
        if clears || off {
            self.hide_chat(login, !off);
        }
    }

    /// Those that move with this panel: its whole group with the first one on
    /// the screen, otherwise nobody.
    fn moving(&self, player: &Player, panel: Panel) -> Vec<Panel> {
        let group = player.groups.of(panel);
        let there = |p: &&Panel| self.may_have(player, **p) && player.wants(**p);
        if group.iter().find(there) == Some(&panel) { group } else { vec![panel] }
    }

    /// At this place, with its group, or alone when it followed another one.
    fn move_panel(&mut self, login: &str, panel: Panel, place: Place) {
        let Some(player) = self.players.get(login) else { return };
        // The first one tells the place for all, even while it is hidden.
        let first = self.moving(player, panel)[0];
        let new = match first == panel {
            true => place,
            false => player.place(first).in_place_of(first, panel, place),
        };
        let Some(player) = self.players.get_mut(login) else { return };
        if player.groups.above(panel).is_some() && first == panel {
            player.groups.take_out(panel);
        }
        self.keep_groups(login);
        self.change_place(login, first, |_| new);
    }

    fn attach(&mut self, login: &str, panel: Panel, above: Panel) {
        let Some(player) = self.players.get(login) else { return };
        let mut moving = self.moving(player, panel);
        if moving.contains(&above) {
            moving = vec![panel];
        }
        let group = player.groups.of(panel);
        // The next one becomes the first, where the group is.
        let next = group.get(1).filter(|_| moving == [panel] && group[0] == panel).copied();
        let place = next.map(|next| player.place(next).in_place_of(next, panel, player.place(panel)));
        let Some(player) = self.players.get_mut(login) else { return };
        player.groups.attach(&moving, above);
        self.keep_groups(login);
        match next.zip(place) {
            Some((next, place)) => self.change_place(login, next, |_| place),
            None => self.show_panels(login),
        }
    }

    /// As it usually is, with those it usually follows.
    fn bring_back(&mut self, login: &str, panel: Panel) {
        let Some(player) = self.players.get(login) else { return };
        let moving = self.moving(player, panel);
        let first = moving[0];
        let Some(player) = self.players.get_mut(login) else { return };
        if first == panel && player.groups.above(panel).is_some() {
            player.groups.take_out(panel);
        }
        let places = player.places.clone();
        player.groups.bring_back(&moving, |p| places.get(&p).is_none_or(|place| !place.moved));
        self.keep_groups(login);
        if first != panel {
            self.change_place(login, first, |p| Place { right: 0, up: 0, moved: false, ..p });
        }
        self.change_place(login, panel, |p| Place { hidden: p.hidden, ..panel.usual() });
    }

    fn keep_groups(&mut self, login: &str) {
        let value = self.players[login].groups.save();
        self.save(Write::Preference { login: login.into(), name: GROUPS.into(), value });
    }

    /// Panels that are not as they usually are.
    fn changed_panels(&self, login: &str) -> Vec<Panel> {
        let Some(player) = self.players.get(login) else { return Vec::new() };
        let place = |panel: Panel| player.places.get(&panel).is_some_and(|p| *p != panel.usual());
        let changed = |e: Extra| player.extras.contains(&e) != e.by_default();
        let extra = |panel: Panel| panel.extra().is_some_and(changed);
        let usual = Groups::default();
        let linked = |panel: Panel| player.groups.above(panel) != usual.above(panel);
        Panel::ALL
            .into_iter()
            .filter(|&p| place(p) || extra(p) || linked(p) || player.clearing.own.contains_key(&p))
            .collect()
    }

    fn ask_reset(&mut self, login: &str) {
        let changed = self.changed_panels(login);
        let chat = self.players.get(login).filter(|p| p.chat_hidden).map(|_| "Chat");
        let changed: Vec<_> = changed.into_iter().map(Panel::title).chain(chat).collect();
        if changed.is_empty() {
            self.start_arranging(login);
            return self.refuse(login, "No panel was changed!");
        }
        let mut rows: Vec<Row> = vec![vec![cell("Reset these panels:")]];
        rows.extend(changed.chunks(2).map(|two| two.iter().map(|title| cell(*title)).collect()));
        rows.extend([vec![], vec![button("Reset them", "warden reset"), button("Cancel", "warden edit")]]);
        let window = OpenWindow::new("Reset all?", ("Icons64x64_1", "TrackInfo"), &[0.5, 0.5], rows);
        self.open(login, window.passing());
    }

    pub(super) fn reset_panels(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        let changed = |e: &Extra| player.extras.contains(e) != e.by_default();
        let changed: Vec<_> = Extra::ALL.into_iter().filter(changed).collect();
        player.groups = Groups::default();
        let places = std::mem::take(&mut player.places);
        let own = std::mem::take(&mut player.clearing.own);
        self.keep_groups(login);
        if !own.is_empty() {
            self.keep_clearing(login);
        }
        if self.players[login].chat_hidden {
            self.hide_chat(login, false);
        }
        for panel in places.into_keys() {
            self.keep_place(login, panel);
        }
        changed.into_iter().for_each(|extra| self.toggle_extra(login, extra));
        self.start_arranging(login);
    }

    pub(super) fn change_place(&mut self, login: &str, panel: Panel, change: impl Fn(Place) -> Place) {
        let Some(player) = self.players.get_mut(login) else { return };
        let place = player.places.entry(panel).or_insert(panel.usual());
        *place = change(*place);
        self.keep_place(login, panel);
        self.show_panels(login);
    }

    fn keep_place(&mut self, login: &str, panel: Panel) {
        // Those that were one panel, or came later beside another one, are kept
        // together: `places` works out the place of one from the other when only
        // one was saved.
        let together: &[Panel] = match panel {
            Panel::Counter | Panel::Compare => &[Panel::Counter, Panel::Compare],
            Panel::Times | Panel::Secrecs | Panel::BestCps => &[Panel::Times, Panel::Secrecs, Panel::BestCps],
            _ => &[panel],
        };
        for &panel in together {
            let place = self.players[login].place(panel);
            self.save(Write::Preference { login: login.into(), name: panel.preference(), value: place.save() });
        }
        // From now on, it is not the place of an old look: see `places`.
        if panel == Panel::Compare {
            self.save(Write::Preference { login: login.into(), name: "gap".into(), value: "classic".into() });
        }
    }
}
