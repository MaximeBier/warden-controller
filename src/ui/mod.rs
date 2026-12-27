//! What players see.
//!
//! The rules describe a [`View`]; a [`Theme`] draws it. A new look only needs
//! a new theme. [`Screens`] remembers what each player has on screen, so a
//! panel is sent again only when it changed.

mod classic;
mod compact;
mod manialink;

use crate::game::text;
use manialink::{Label, Page, label, quad};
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
    pub const COMPARE: i64 = 11;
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
    Counter,
    Compare,
    Admin,
    Records,
    Vote,
    Keys,
}

impl Slot {
    pub fn id(self) -> u32 {
        match self {
            Slot::Window => 1,
            Slot::Counter => 2,
            Slot::Compare => 6,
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
    /// Checkpoints passed, right above the race time.
    Counter(Counter),
    /// The run against another one, above the counter.
    Compare(CompareLine),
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
            View::Counter(_) => Slot::Counter,
            View::Compare(_) => Slot::Compare,
            View::Admin => Slot::Admin,
            View::Records(_) => Slot::Records,
            View::Vote(_) => Slot::Vote,
            View::Keys => Slot::Keys,
        }
    }
}

/// Both without the finish line, which players do not count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Counter {
    pub passed: usize,
    pub total: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompareLine {
    /// `RPG 51`
    pub reference: String,
    pub comparison: Comparison,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Comparison {
    /// The checkpoint times of the reference are not known.
    Unavailable,
    /// Not started yet: the final time of the reference.
    ToBeat(u32),
    Gap(Gap),
}

/// In milliseconds, negative when ahead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub total: i64,
    /// Since the previous checkpoint alone.
    pub section: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordsPanel {
    pub personal: Option<u32>,
    pub local: Option<u32>,
    pub rpg: Option<u32>,
    pub dedimania: Option<u32>,
    /// The first records and those around the player, on the main web site.
    pub main: Option<RecordList>,
    pub locals: RecordList,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordList {
    pub title: String,
    /// Button that opens the whole list.
    pub action: i64,
    pub rows: Vec<RecordRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordRow {
    pub rank: usize,
    pub time: u32,
    pub name: String,
    pub own: bool,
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
    /// Names of the columns, if any.
    pub heading: Vec<String>,
    pub tabs: Vec<Tab>,
    /// Rows of the current page. A row with a single cell spans the window.
    pub rows: Vec<Vec<Cell>>,
    pub page: usize,
    pub pages: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub text: String,
    pub action: i64,
    pub selected: bool,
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

static THEMES: [&dyn Theme; 2] = [&classic::Classic, &compact::Compact];

/// Themes a player can choose. The first one is the default.
pub fn themes() -> &'static [&'static dyn Theme] {
    &THEMES
}

pub fn theme(name: &str) -> &'static dyn Theme {
    THEMES.iter().copied().find(|t| t.name().eq_ignore_ascii_case(name)).unwrap_or(THEMES[0])
}

type Look = (&'static str, &'static str);

/// Right above the race time, the same place in every theme.
fn counter(counter: Counter, background: Look) -> String {
    let mut page = Page::new(Slot::Counter);
    page.open("frame", &[("posn", &"-3.2 -39.5 0")]);
    quad(&mut page, (0.0, 0.0, 0.0), (6.4, 2.8), background, Some(action::COMPARE));
    let total = counter.total.map(|n| format!("/{n}")).unwrap_or_default();
    let look = Label { align: "center", ..Label::default() };
    label(&mut page, (3.2, -1.45, 0.1), 5.6, &format!("$s$o{}$o{total}", counter.passed), look);
    page.close("frame");
    page.finish()
}

/// Above the counter: total gap, gap of the last section, reference.
fn compare(line: &CompareLine, background: Look) -> String {
    let mut page = Page::new(Slot::Compare);
    page.open("frame", &[("posn", &"-8 -36.4 0")]);
    quad(&mut page, (0.0, 0.0, 0.0), (16.0, 2.8), background, Some(action::COMPARE));
    let mut put = |x: f32, width: f32, text: &str, look: Label| {
        label(&mut page, (x, -1.45, 0.1), width, &format!("$s{text}"), look);
    };
    let left = || Label { scale: 0.85, colour: "cccf", ..Label::default() };
    let right = |scale, colour| Label { align: "right", scale, colour, ..Label::default() };
    let side = |ms: i64| if ms > 0 { "f76f" } else { "6bff" };
    match line.comparison {
        Comparison::Unavailable => put(0.8, 9.0, "no checkpoint times", left()),
        Comparison::ToBeat(time) => {
            put(0.8, 3.5, "To beat", left());
            put(10.0, 5.0, &text::time(time), right(1.0, "ff0f"));
        }
        Comparison::Gap(gap) => {
            put(6.4, 5.4, &format!("$o{}", text::gap(gap.total)), Label { size: 2, ..right(0.9, side(gap.total)) });
            put(10.4, 3.6, &text::gap(gap.section), right(0.95, side(gap.section)));
        }
    }
    put(15.2, 3.7, &line.reference, right(0.95, "ffff"));
    page.close("frame");
    page.finish()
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
