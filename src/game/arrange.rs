//! `/w edit`: each player moves, resizes and hides their own panels.

use super::{
    hud::Extra,
    rank::Rank,
    session::Session,
    windows::{OpenWindow, Row, button, cell},
};
use crate::{
    store::Write,
    ui::{Edit, Editor, Panel, Place, Slot, View},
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
            _ => None,
        }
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
        let Some(player) = self.players.get(login) else { return };
        let Some(picked) = player.editing else { return };
        let panels = Panel::ALL
            .into_iter()
            .filter(|&panel| panel != Panel::Admin || player.rank > Rank::Player)
            .filter(|&panel| panel != Panel::TimeLeft || self.time_left().is_some())
            .filter(|&panel| panel != Panel::Servers || self.has_others())
            .map(|panel| {
                let place = Place { hidden: player.place(panel).hidden, ..player.place_now(panel) };
                let off = panel.extra().is_some_and(|extra| !player.extras.contains(&extra));
                (panel, Place { hidden: place.hidden || off, ..place })
            })
            .collect();
        if picked.is_some() {
            self.show(login, View::Grid);
        } else {
            self.hide(login, Slot::Grid);
        }
        self.show(login, View::Editor(Editor { panels, picked }));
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
                match panel.extra() {
                    Some(extra) => self.toggle_extra(login, extra),
                    None => self.change_place(login, panel, |p| Place { hidden: !p.hidden, ..p }),
                }
            }
            (Edit::Drop(square), Some(panel)) => {
                let now = player.place_now(panel);
                self.change_place(login, panel, |_| now.dropped(panel, square));
            }
            (Edit::Nudge(nudge), Some(panel)) => {
                let now = player.place_now(panel);
                self.change_place(login, panel, |_| now.nudged(panel, nudge));
            }
            (Edit::Resize(what, steps), Some(panel)) => {
                self.change_place(login, panel, |p| p.resized(panel, what, steps));
            }
            // It was picked, so it is there, even if it usually is not.
            (Edit::Reset, Some(panel)) => {
                self.change_place(login, panel, |p| Place { hidden: p.hidden, ..panel.usual() });
            }
            _ => {}
        }
        self.show_editor(login);
    }

    /// Panels that are not as they usually are.
    fn changed_panels(&self, login: &str) -> Vec<Panel> {
        let Some(player) = self.players.get(login) else { return Vec::new() };
        let place = |panel: Panel| player.places.get(&panel).is_some_and(|p| *p != panel.usual());
        let changed = |e: Extra| player.extras.contains(&e) != e.by_default();
        let extra = |panel: Panel| panel.extra().is_some_and(changed);
        Panel::ALL.into_iter().filter(|&p| place(p) || extra(p)).collect()
    }

    fn ask_reset(&mut self, login: &str) {
        let changed = self.changed_panels(login);
        if changed.is_empty() {
            self.start_arranging(login);
            return self.refuse(login, "No panel was changed!");
        }
        let mut rows: Vec<Row> = vec![vec![cell("Reset these panels:")]];
        rows.extend(changed.chunks(2).map(|two| two.iter().map(|p| cell(p.title())).collect()));
        rows.extend([vec![], vec![button("Reset them", "warden reset"), button("Cancel", "warden edit")]]);
        let window = OpenWindow::new("Reset all?", ("Icons64x64_1", "TrackInfo"), &[0.5, 0.5], rows);
        self.open(login, window.passing());
    }

    pub(super) fn reset_panels(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        let changed = |e: &Extra| player.extras.contains(e) != e.by_default();
        let changed: Vec<_> = Extra::ALL.into_iter().filter(changed).collect();
        for panel in std::mem::take(&mut player.places).into_keys() {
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
        // Those that were one panel are kept together: `places` works out the
        // place of one from the other when only one was saved.
        let other = match panel {
            Panel::Counter => Some(Panel::Compare),
            Panel::Compare => Some(Panel::Counter),
            Panel::Times => Some(Panel::Secrecs),
            Panel::Secrecs => Some(Panel::Times),
            _ => None,
        };
        for panel in other.into_iter().chain([panel]) {
            let place = self.players[login].place(panel);
            self.save(Write::Preference { login: login.into(), name: panel.preference(), value: place.save() });
        }
        // From now on, it is not the place of an old look: see `places`.
        if panel == Panel::Compare {
            self.save(Write::Preference { login: login.into(), name: "gap".into(), value: "classic".into() });
        }
    }
}
