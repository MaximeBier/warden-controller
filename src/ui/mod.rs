//! What players see.
//!
//! The rules describe a [`View`]; a [`Theme`] draws it. A new look only needs
//! a new theme. [`Screens`] remembers what each player has on screen, so a
//! panel is sent again only when it changed.

mod classic;
mod manialink;

use std::collections::HashMap;

/// Answers of the fixed buttons, the same numbers as XAseco where it has them.
/// From [`action::DYNAMIC`] on, numbers belong to the open window.
pub mod action {
    pub const CLOSE: i64 = 0;
    pub const FIRST_PAGE: i64 = -4;
    pub const PREVIOUS_PAGE: i64 = -2;
    pub const NEXT_PAGE: i64 = 2;
    pub const LAST_PAGE: i64 = 4;
    pub const LOCAL_RECORDS: i64 = 8;
    pub const DEDIMANIA_RECORDS: i64 = 9;
    pub const RPG_RECORDS: i64 = 10;
    pub const VOTE_YES: i64 = 18;
    pub const VOTE_NO: i64 = 19;
    pub const ADMIN_PREVIOUS: i64 = 21;
    pub const ADMIN_NEXT: i64 = 23;
    pub const ADMIN_REPLAY: i64 = 24;
    pub const ADMIN_PASS: i64 = 25;
    pub const ADMIN_CANCEL: i64 = 26;
    pub const ADMIN_PLAYERS: i64 = 27;
    pub const TOGGLE_PANELS: i64 = 90;
    pub const DYNAMIC: i64 = 10_000;
}

/// One place on screen, holding at most one view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Window,
    Admin,
    Records,
    Vote,
    Keys,
}

impl Slot {
    pub fn id(self) -> u32 {
        match self {
            Slot::Window => 1,
            Slot::Admin => 3,
            Slot::Records => 4,
            Slot::Vote => 5,
            Slot::Keys => 90,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum View {
    Window(Window),
    /// Buttons for moderators.
    Admin,
    Records(RecordsPanel),
    Vote(VotePanel),
    /// Invisible, catches the key that hides the panels.
    Keys,
}

impl View {
    pub fn slot(&self) -> Slot {
        match self {
            View::Window(_) => Slot::Window,
            View::Admin => Slot::Admin,
            View::Records(_) => Slot::Records,
            View::Vote(_) => Slot::Vote,
            View::Keys => Slot::Keys,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordsPanel {
    pub personal: Option<u32>,
    pub local: Option<u32>,
    pub rpg: Option<u32>,
    pub dedimania: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VotePanel {
    pub yes: usize,
    pub needed: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub title: String,
    pub icon: (&'static str, &'static str),
    /// Relative widths of the columns.
    pub columns: Vec<f32>,
    /// Rows of the current page. A row with a single cell spans the window.
    pub rows: Vec<Vec<Cell>>,
    pub page: usize,
    pub pages: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub text: String,
    pub action: Option<i64>,
}

pub trait Theme: Sync {
    fn name(&self) -> &'static str;
    fn draw(&self, view: &View) -> String;
}

static THEMES: [&dyn Theme; 1] = [&classic::Classic];

/// Themes a player can choose. The first one is the default.
pub fn themes() -> &'static [&'static dyn Theme] {
    &THEMES
}

pub fn theme(name: &str) -> &'static dyn Theme {
    THEMES.iter().copied().find(|t| t.name().eq_ignore_ascii_case(name)).unwrap_or(THEMES[0])
}

/// What each player currently has on screen.
#[derive(Default)]
pub struct Screens {
    shown: HashMap<(String, Slot), String>,
}

impl Screens {
    /// The page to send, or `None` when the player already sees it.
    pub fn show(&mut self, login: &str, theme: &str, view: &View) -> Option<String> {
        let page = self::theme(theme).draw(view);
        let shown = self.shown.entry((login.to_owned(), view.slot())).or_default();
        if *shown == page {
            return None;
        }
        shown.clone_from(&page);
        Some(page)
    }

    pub fn hide(&mut self, login: &str, slot: Slot) -> Option<String> {
        self.shown.remove(&(login.to_owned(), slot)).map(|_| manialink::empty(slot))
    }

    /// The player left: their screen is gone.
    pub fn forget(&mut self, login: &str) {
        self.shown.retain(|(l, _), _| l != login);
    }

    pub fn forget_all(&mut self) {
        self.shown.clear();
    }
}
