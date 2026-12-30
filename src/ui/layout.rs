//! Where each player wants their panels, and the screen to change it.
//!
//! The game has nothing to drag with. A player clicks a panel, then its new
//! place on a grid that lights up under the mouse.

use super::{
    Slot, action,
    groups::Groups,
    manialink::{Label, Page, label, quad, top_label},
};
use std::{collections::BTreeMap, fmt::Display};

/// Panels that can be moved, each with the pages it is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Panel {
    Map,
    Karma,
    Local,
    Rpg,
    Dedi,
    Tmx,
    Times,
    BestCps,
    Secrecs,
    Counter,
    Menu,
    Tiles,
    Vote,
    ServerName,
    Live,
    Admin,
    Compare,
    TimeLeft,
    Sectors,
    Servers,
    Week,
}

/// Left, top, width and height. The screen goes from -64 to 64, and from 48 at
/// the top to -48.
pub(super) type Area = (f32, f32, f32, f32);

pub(super) const SIDE: f32 = 64.0;
pub(super) const TOP: f32 = 48.0;
const COLUMNS: i64 = 16;
const LINES: i64 = 16;
const SCALES: std::ops::RangeInclusive<i32> = 60..=150;
const SCALE_STEP: i32 = 10;
const WIDTHS: std::ops::RangeInclusive<i32> = 70..=200;
const LINES_SHOWN: std::ops::RangeInclusive<i32> = 4..=24;
/// Of the small and the large arrows, in tenths: 3 and 30 dots on a screen of 1920.
const STEPS: [i32; 2] = [2, 20];
/// The time left stands above the lists, which start this much lower.
pub const TIME_ROOM: i32 = 48;

impl Panel {
    pub const ALL: [Self; 21] = [
        Self::Map,
        Self::Karma,
        Self::Local,
        Self::Rpg,
        Self::Dedi,
        Self::Tmx,
        Self::Times,
        Self::BestCps,
        Self::Secrecs,
        Self::Counter,
        Self::Menu,
        Self::Tiles,
        Self::Vote,
        Self::ServerName,
        Self::Live,
        Self::Admin,
        Self::Compare,
        Self::TimeLeft,
        Self::Sectors,
        Self::Servers,
        Self::Week,
    ];

    /// The lists of records.
    pub const LISTS: [Self; 4] = [Self::Local, Self::Rpg, Self::Dedi, Self::Tmx];

    pub fn of(slot: Slot) -> Option<Self> {
        Some(match slot {
            Slot::Map => Self::Map,
            Slot::Karma => Self::Karma,
            Slot::Records => Self::Local,
            Slot::RpgRecords => Self::Rpg,
            Slot::DediRecords => Self::Dedi,
            Slot::TmxRecords => Self::Tmx,
            Slot::Times => Self::Times,
            Slot::BestCps => Self::BestCps,
            Slot::Secrecs => Self::Secrecs,
            Slot::Counter => Self::Counter,
            Slot::Compare => Self::Compare,
            Slot::Menu => Self::Menu,
            Slot::Tiles | Slot::Clock => Self::Tiles,
            Slot::Vote => Self::Vote,
            Slot::ServerName => Self::ServerName,
            Slot::Live => Self::Live,
            Slot::Admin => Self::Admin,
            Slot::TimeLeft => Self::TimeLeft,
            Slot::Sectors => Self::Sectors,
            Slot::Servers => Self::Servers,
            Slot::Week => Self::Week,
            Slot::Window
            | Slot::Keys
            | Slot::Game
            | Slot::Editor
            | Slot::Grid
            | Slot::Image
            | Slot::Pictures
            | Slot::Film
            | Slot::ChatCorner => {
                return None;
            }
        })
    }

    fn index(self) -> i64 {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0) as i64
    }

    pub fn slots(self) -> &'static [Slot] {
        match self {
            Self::Map => &[Slot::Map],
            Self::Karma => &[Slot::Karma],
            Self::Local => &[Slot::Records],
            Self::Rpg => &[Slot::RpgRecords],
            Self::Dedi => &[Slot::DediRecords],
            Self::Tmx => &[Slot::TmxRecords],
            Self::Times => &[Slot::Times],
            Self::BestCps => &[Slot::BestCps],
            Self::Secrecs => &[Slot::Secrecs],
            Self::Counter => &[Slot::Counter],
            Self::Compare => &[Slot::Compare],
            Self::Menu => &[Slot::Menu],
            Self::Tiles => &[Slot::Tiles, Slot::Clock],
            Self::Vote => &[Slot::Vote],
            Self::ServerName => &[Slot::ServerName],
            Self::Live => &[Slot::Live],
            Self::Admin => &[Slot::Admin],
            Self::TimeLeft => &[Slot::TimeLeft],
            Self::Sectors => &[Slot::Sectors],
            Self::Servers => &[Slot::Servers],
            Self::Week => &[Slot::Week],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Map => "Current Track",
            Self::Karma => "ManiaKarma",
            Self::Local => "Local Records",
            Self::Rpg => "RPG Records",
            Self::Dedi => "Dedi Records",
            Self::Tmx => "TMX Records",
            Self::Times => "Best times",
            Self::BestCps => "Best CPs",
            Self::Secrecs => "Secrecs",
            Self::Counter => "Checkpoint",
            Self::Compare => "Compared time",
            Self::Menu => "Buttons",
            Self::Tiles => "Server tiles",
            Self::Vote => "Vote",
            Self::ServerName => "Server name",
            Self::Live => "CP Live",
            Self::Admin => "Admin",
            Self::TimeLeft => "Time left",
            Self::Sectors => "Gap History",
            Self::Servers => "Server switch",
            Self::Week => "Track of the Week",
        }
    }

    /// The name of the preference that keeps its place.
    pub fn preference(self) -> String {
        format!("place {}", self.title().to_lowercase())
    }

    /// The keys of a vote only work while its panel is there.
    pub fn may_hide(self) -> bool {
        self != Self::Vote
    }

    /// Those of the middle move by themselves, for spectators.
    pub fn may_link(self) -> bool {
        !matches!(self, Self::Vote | Self::Admin | Self::Counter | Self::Compare)
    }

    /// Whether a player may do without it while they drive. Gap History is only
    /// there for those who watch.
    pub fn may_clear(self) -> bool {
        self.may_hide() && self != Self::Sectors
    }

    pub fn is_list(self) -> bool {
        Self::LISTS.contains(&self)
    }

    pub fn may_widen(self) -> bool {
        self.is_list() || matches!(self, Self::Map | Self::Live | Self::Sectors)
    }

    pub fn has_lines(self) -> bool {
        self.is_list() || matches!(self, Self::Live | Self::Sectors)
    }

    /// Before the player changes anything.
    pub fn usual(self) -> Place {
        let lines = match self {
            Self::Live => 12,
            // One more would hide what the player writes in the chat.
            Self::Sectors => 9,
            _ => 10,
        };
        Place { hidden: matches!(self, Self::Dedi | Self::Tmx), lines, ..Place::default() }
    }

    /// Where the classic look draws it, when it is full.
    pub(super) fn area(self) -> Area {
        match self {
            Self::Map => (48.9, 48.0, 15.1, 8.65),
            Self::Karma => (48.9, 32.5, 15.1, 10.75),
            Self::Local | Self::Rpg | Self::Dedi | Self::Tmx => (48.9, 21.35, 15.1, 21.3),
            Self::BestCps => (53.5, -26.3, 9.9, 2.5),
            Self::Secrecs => (53.5, -28.75, 9.9, 2.5),
            Self::Times => (53.5, -32.1, 9.9, 8.65),
            Self::Counter => (-8.0, -34.1, 16.0, 4.0),
            Self::Compare => (-8.0, -38.2, 16.0, 3.9),
            Self::Menu => (-64.2, 47.8, 34.5, 2.1),
            Self::Tiles => (-63.9, 45.3, 18.7, 6.5),
            Self::Vote => (-64.4, 28.6, 19.2, 5.7),
            Self::ServerName => (-64.4, 22.7, 21.0, 2.2),
            Self::Live => (-64.4, 20.0, 21.0, 17.0),
            Self::Admin => (-62.0, -45.6, 24.0, 2.5),
            Self::TimeLeft => (48.9, 21.6, 15.1, 5.0),
            // Below Checkpoints Live when it is full, above the cameras of the game.
            Self::Sectors => (-64.4, -4.4, 21.0, 19.8),
            // Below the buttons, with the two others under it. A line for each server.
            Self::Servers => (-64.2, 45.3, 22.0, 2.1),
            Self::Week => (-64.2, 45.3, 22.0, 4.3),
        }
    }

    /// At its usual size, with this many lines.
    pub(super) fn height(self, rows: usize) -> f32 {
        match self {
            Self::Live => 2.0 + 1.8 * rows as f32,
            Self::Sectors => 3.6 + 1.8 * rows as f32,
            Self::Servers => 2.2 * rows as f32 - 0.1,
            _ if self.is_list() => list_height(rows),
            _ => self.area().3,
        }
    }
}

/// How far a panel is from its usual place, in tenths, and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub right: i32,
    pub up: i32,
    /// 100 is the usual size.
    pub scale: i32,
    /// 100 is the usual width.
    pub width: i32,
    /// How many lines a list has.
    pub lines: i32,
    /// Not at its usual place. Of a group, the first one tells it for all.
    pub moved: bool,
    pub hidden: bool,
}

impl Default for Place {
    fn default() -> Self {
        Self { right: 0, up: 0, scale: 100, width: 100, lines: 10, moved: false, hidden: false }
    }
}

pub(super) fn tenths(x: f32) -> i32 {
    (x * 10.0).round() as i32
}

impl Place {
    /// As it is saved.
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: Vec<i32> = text.split(' ').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [right, up, scale, width, lines, moved, hidden] = numbers[..] else { return None };
        let fits = right.abs() <= 1300
            && up.abs() <= 1000
            && SCALES.contains(&scale)
            && WIDTHS.contains(&width)
            && LINES_SHOWN.contains(&lines);
        fits.then_some(Self { right, up, scale, width, lines, moved: moved != 0, hidden: hidden != 0 })
    }

    pub fn save(self) -> String {
        let Self { right, up, scale, width, lines, moved, hidden } = self;
        format!("{right} {up} {scale} {width} {lines} {} {}", i32::from(moved), i32::from(hidden))
    }

    pub(super) fn area(self, panel: Panel) -> Area {
        let (x, y, width, height) = panel.area();
        let scale = self.scale as f32 / 100.0;
        let width = width * if panel.may_widen() { self.width as f32 / 100.0 } else { 1.0 };
        let height = if panel.has_lines() { panel.height(self.lines as usize) } else { height };
        (x + self.right as f32 / 10.0, y + self.up as f32 / 10.0, width * scale, height * scale)
    }

    /// With its top left corner there, or as near as the screen allows.
    fn at(self, panel: Panel, left: f32, top: f32) -> Self {
        let (.., width, height) = self.area(panel);
        let (x, y, ..) = panel.area();
        let left = left.min(SIDE - width).max(-SIDE);
        let top = top.max(height - TOP).min(TOP);
        Self { right: tenths(left - x), up: tenths(top - y), ..self }
    }

    /// A place chosen when the panel was smaller may be too near the side.
    pub fn on_the_screen(self, panel: Panel) -> Self {
        let (x, y, ..) = self.area(panel);
        self.at(panel, x, y)
    }

    /// Its middle goes to the middle of this square of the grid.
    pub fn dropped(self, panel: Panel, square: i64) -> Self {
        let (.., width, height) = self.area(panel);
        let (x, y) = square_corner(square);
        let (w, h) = square_size();
        Self { moved: true, ..self.at(panel, x + (w - width) / 2.0, y - (h - height) / 2.0) }
    }

    pub fn nudged(self, panel: Panel, nudge: Nudge) -> Self {
        let (x, y, ..) = self.area(panel);
        let step = STEPS[usize::from(nudge.far)] as f32 / 10.0;
        let new = self.at(panel, x + nudge.right as f32 * step, y + nudge.up as f32 * step);
        Self { moved: true, ..new }
    }

    /// The side of the screen it is on stays where it is.
    pub fn resized(self, panel: Panel, what: Size, steps: i32) -> Self {
        let within = |value: i32, range: std::ops::RangeInclusive<i32>| value.clamp(*range.start(), *range.end());
        let new = match what {
            Size::All => Self { scale: within(self.scale + steps * SCALE_STEP, SCALES), ..self },
            Size::Width if panel.may_widen() => Self { width: within(self.width + steps * SCALE_STEP, WIDTHS), ..self },
            Size::Lines if panel.has_lines() => Self { lines: within(self.lines + steps, LINES_SHOWN), ..self },
            _ => self,
        };
        let (x, y, width, height) = self.area(panel);
        let (.., new_width, new_height) = new.area(panel);
        // More of a list, or none lost: it cannot be larger than the screen.
        if new_height > 2.0 * TOP || new_width > 2.0 * SIDE {
            return self;
        }
        let part = |middle: f32, half: f32| match middle / half {
            m if m < -0.4 => 0.0,
            m if m > 0.4 => 1.0,
            _ => 0.5,
        };
        let left = x + (width - new_width) * part(x + width / 2.0, SIDE);
        // Lists grow downwards.
        let below = if panel.has_lines() { 0.0 } else { part(height / 2.0 - y, TOP) };
        new.at(panel, left, y - (height - new_height) * below)
    }

    /// The secrecs were part of the best times until 0.36, and at the top of
    /// them. This is where the best times alone were on the screen.
    pub fn without_secrecs(self) -> Self {
        let below = Panel::Secrecs.area().1 - Panel::Times.area().1;
        Self { up: self.up + tenths(below * (100 - self.scale) as f32 / 100.0), ..self }
    }

    /// The button of the best CPs came later: it goes with the one of the secrecs, right above it,
    /// or below when that is at the top of the screen.
    pub fn beside_secrecs(self) -> Self {
        let step = Panel::BestCps.area().1 - Panel::Secrecs.area().1;
        let up = |steps: f32| self.up + tenths(step * (steps * self.scale as f32 / 100.0 - 1.0));
        let above = Self { up: up(1.0), ..self };
        if above.area(Panel::BestCps).1 > TOP { Self { up: up(-1.0), ..self } } else { above }
    }

    /// Moves a finished page there.
    pub fn apply(self, panel: Panel, page: String) -> String {
        if self.right == 0 && self.up == 0 && self.scale == 100 {
            return page;
        }
        let Some((start, rest)) = page.split_once('>') else { return page };
        let Some(inside) = rest.strip_suffix("</manialink>") else { return page };
        let (x, y, ..) = panel.area();
        let (left, top, ..) = self.area(panel);
        let scale = self.scale as f32 / 100.0;
        format!(
            "{start}><frame posn=\"{left:.1} {top:.1} 0\" scale=\"{scale}\"><frame posn=\"{:.2} {:.2} 0\">{inside}</frame></frame></manialink>",
            -x, -y
        )
    }
}

/// The first three lines are always there.
pub fn list_height(rows: usize) -> f32 {
    3.3 + rows.max(3) as f32 * 1.8
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nudge {
    pub right: i32,
    pub up: i32,
    pub far: bool,
}

/// What a player can make larger or smaller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    All,
    Width,
    Lines,
}

fn square_size() -> (f32, f32) {
    (2.0 * SIDE / COLUMNS as f32, 2.0 * TOP / LINES as f32)
}

fn square_corner(square: i64) -> (f32, f32) {
    let (w, h) = square_size();
    (-SIDE + (square % COLUMNS) as f32 * w, TOP - (square / COLUMNS) as f32 * h)
}

const CHAT: &str = "Chat";

/// What leaves the screen while a player drives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clearing {
    /// All of them, but for those below.
    pub all: bool,
    /// The chat of the game, which is no panel.
    pub chat: bool,
    /// Those with a choice of their own, whatever is chosen for all.
    pub own: BTreeMap<Panel, bool>,
}

impl Clearing {
    pub fn takes(&self, panel: Panel) -> bool {
        panel.may_clear() && self.own.get(&panel).copied().unwrap_or(self.all)
    }

    /// How many do not do as the others.
    pub fn exceptions(&self) -> usize {
        self.own.values().filter(|own| **own != self.all).count()
    }

    pub fn save(&self) -> String {
        let word = |on: bool| if on { "on" } else { "off" };
        let own = self.own.iter().map(|(panel, on)| format!(",{}={}", panel.title(), word(*on)));
        [word(self.all).to_owned(), format!(",{CHAT}={}", word(self.chat))].into_iter().chain(own).collect()
    }

    pub fn read(saved: &str) -> Self {
        let own = |entry: &str| {
            let (name, on) = entry.split_once('=')?;
            Some((Panel::ALL.into_iter().find(|p| p.may_clear() && p.title() == name)?, on == "on"))
        };
        let entries = || saved.split(',');
        let chat = entries().any(|entry| entry.split_once('=') == Some((CHAT, "on")));
        Self { all: entries().next() == Some("on"), chat, own: entries().filter_map(own).collect() }
    }
}

/// Whether a player has the chat of the game. One choice, for the cross next to
/// it and for the list of the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Chat {
    #[default]
    Shown,
    /// Gone while they drive.
    Driving,
    Hidden,
}

impl Chat {
    /// What the next click makes of it.
    pub fn next(self) -> Self {
        match self {
            Self::Shown => Self::Driving,
            Self::Driving => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }

    pub fn light(self) -> &'static str {
        light(self == Self::Hidden, self == Self::Driving)
    }
}

/// The colour of what is off, hidden while they drive, or shown.
fn light(hidden: bool, clears: bool) -> &'static str {
    match hidden {
        true => "a00f",
        false if clears => "fd0f",
        false => "0c0f",
    }
}

/// The screen where a player arranges their panels.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// Those this player may see.
    pub panels: Vec<(Panel, Place)>,
    pub picked: Option<Panel>,
    pub groups: Groups,
    pub clearing: Clearing,
    pub chat: Chat,
    /// How many lines the server switch has.
    pub servers: usize,
}

const fn nudge(right: i32, up: i32, far: bool) -> Edit {
    Edit::Nudge(Nudge { right, up, far })
}

/// What a click means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edit {
    Pick(Panel),
    Drop(i64),
    /// Right below this one, to follow it from now on.
    Attach(Panel),
    Nudge(Nudge),
    Resize(Size, i32),
    /// Adds or removes it.
    Toggle(Panel),
    /// Whether it leaves the screen while they drive, or does as the others.
    Clear(Option<bool>),
    /// The same for all panels, then for the chat.
    ClearAll,
    ClearChat,
    /// Makes this of the chat. Not only while they arrange.
    Chat(Chat),
    /// In the list: shown, hidden while they drive, then not there at all.
    Cycle(Panel),
    Reset,
    Back,
    ResetAll,
    Done,
    /// The button that is always there: opens the screen, or closes it.
    Open,
}

impl Edit {
    const BUTTONS: [Self; 27] = [
        nudge(-1, 0, false),
        nudge(0, 1, false),
        nudge(0, -1, false),
        nudge(1, 0, false),
        nudge(-1, 0, true),
        nudge(0, 1, true),
        nudge(0, -1, true),
        nudge(1, 0, true),
        Self::Resize(Size::All, -1),
        Self::Resize(Size::All, 1),
        Self::Resize(Size::Width, -1),
        Self::Resize(Size::Width, 1),
        Self::Resize(Size::Lines, -1),
        Self::Resize(Size::Lines, 1),
        Self::Reset,
        Self::Back,
        Self::ResetAll,
        Self::Done,
        Self::Open,
        Self::Clear(None),
        Self::Clear(Some(false)),
        Self::Clear(Some(true)),
        Self::ClearAll,
        Self::ClearChat,
        Self::Chat(Chat::Hidden),
        Self::Chat(Chat::Shown),
        Self::Chat(Chat::Driving),
    ];

    pub fn action(self) -> i64 {
        let first = *action::EDIT.start();
        match self {
            Self::Drop(square) => first + 100 + square,
            Self::Attach(panel) => first + 400 + panel.index(),
            Self::Cycle(panel) => first + 425 + panel.index(),
            Self::Pick(panel) => first + 50 + panel.index(),
            Self::Toggle(panel) => first + 75 + panel.index(),
            _ => first + Self::BUTTONS.iter().position(|b| *b == self).unwrap_or(0) as i64,
        }
    }

    pub fn read(answer: i64) -> Option<Self> {
        let n = usize::try_from(answer - action::EDIT.start()).ok()?;
        match n {
            0..50 => Self::BUTTONS.get(n).copied(),
            50..75 => Panel::ALL.get(n - 50).map(|p| Self::Pick(*p)),
            75..100 => Panel::ALL.get(n - 75).map(|p| Self::Toggle(*p)),
            400..425 => Panel::ALL.get(n - 400).map(|p| Self::Attach(*p)),
            425..450 => Panel::ALL.get(n - 425).map(|p| Self::Cycle(*p)),
            _ => Some(n as i64 - 100).filter(|s| *s < COLUMNS * LINES).map(Self::Drop),
        }
    }
}

const FRONT: f32 = 20.0;
/// To follow a panel: how much of the bar is over it, and below it.
const BAR: (f32, f32) = (0.6, 1.8);
/// The box with the buttons: how high it is, and its width.
const BOX: f32 = FRONT + 3.0;
const WIDTH: f32 = 44.0;

/// A plain rectangle.
pub fn fill(page: &mut Page, (x, y, z): (f32, f32, f32), (width, height): (f32, f32), colour: &str) {
    let (position, size) = (format!("{x:.2} {y:.2} {z}"), format!("{width:.2} {height:.2}"));
    page.add("quad", &[("posn", &position), ("sizen", &size), ("bgcolor", &colour)]);
}

/// Lights up under the mouse.
fn target(page: &mut Page, (x, y, z): (f32, f32, f32), (width, height): (f32, f32), action: i64, colours: [&str; 2]) {
    let (position, size) = (format!("{x:.2} {y:.2} {z}"), format!("{width:.2} {height:.2}"));
    let attributes: [(&str, &dyn Display); 6] = [
        ("posn", &position),
        ("sizen", &size),
        ("focusareacolor1", &colours[0]),
        ("focusareacolor2", &colours[1]),
        ("action", &action),
        ("text", &" "),
    ];
    page.add("label", &attributes);
}

fn outline(page: &mut Page, (x, y, width, height): Area, colour: &str) {
    const LINE: f32 = 0.2;
    for (left, top, w, h) in [
        (x, y, width, LINE),
        (x, y - height + LINE, width, LINE),
        (x, y, LINE, height),
        (x + width - LINE, y, LINE, height),
    ] {
        fill(page, (left, top, FRONT + 1.0), (w, h), colour);
    }
}

/// The squares to choose from. A page of its own: it is large and never changes.
pub fn grid() -> String {
    let mut page = Page::new(Slot::Grid);
    let (w, h) = square_size();
    for square in 0..COLUMNS * LINES {
        let (x, y) = square_corner(square);
        target(&mut page, (x, y, FRONT), (w, h), Edit::Drop(square).action(), ["0000", "fd06"]);
    }
    for i in 1..COLUMNS {
        fill(&mut page, (-SIDE + i as f32 * w, TOP, FRONT - 1.0), (0.1, 2.0 * TOP), "fff3");
    }
    for i in 1..LINES {
        fill(&mut page, (-SIDE, TOP - i as f32 * h, FRONT - 1.0), (2.0 * SIDE, 0.1), "fff3");
    }
    page.finish()
}

fn state(clears: bool) -> &'static str {
    if clears { "hidden" } else { "shown" }
}

/// Below is what the game draws: nothing follows a panel that ends there.
const LOWEST: f32 = -36.0;
/// Drawn by the game itself: the previous and the best time.
const BEST: Area = (48.9, 39.17, 15.1, 6.3);

fn overlap(a: Area, b: Area) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 > b.1 - b.3 && b.1 > a.1 - a.3
}

impl Editor {
    /// What is there, with the part of the screen it takes.
    fn shown(&self) -> impl Iterator<Item = (Panel, Area)> {
        self.panels.iter().filter(|(_, place)| !place.hidden).map(|&(panel, place)| {
            let (x, y, width, height) = place.area(panel);
            let height = if panel == Panel::Servers { height + 2.2 * (self.servers.max(1) - 1) as f32 } else { height };
            (panel, (x.max(-SIDE), y, width.min(SIDE - x), height))
        })
    }

    fn area_of(&self, panel: Panel) -> Option<Area> {
        self.shown().find(|(p, _)| *p == panel).map(|(_, area)| area)
    }

    /// Those that move with this one: all of its group with the first one.
    pub fn moving(&self, panel: Panel) -> Vec<Panel> {
        let group: Vec<_> = self.groups.of(panel).into_iter().filter(|p| self.area_of(*p).is_some()).collect();
        if group.first() == Some(&panel) { group } else { vec![panel] }
    }

    /// The panels this one can follow: with nothing else right below them.
    fn targets(&self, picked: Panel) -> Vec<(Panel, Area)> {
        let moving = self.moving(picked);
        let free = |&(panel, (x, y, width, height)): &(Panel, Area)| {
            let group = self.groups.of(panel);
            let below = (x, y - height, width, BAR.1);
            let taken = |(p, area): (Panel, Area)| !group.contains(&p) && !moving.contains(&p) && overlap(below, area);
            !self.shown().any(taken) && !overlap(below, BEST) && y - height > LOWEST
        };
        let other = |panel: Panel| panel != picked && panel.may_link() && self.groups.above(picked) != Some(panel);
        match picked.may_link() {
            true => self.shown().filter(|(panel, _)| other(*panel)).filter(free).collect(),
            false => Vec::new(),
        }
    }

    /// A line along those that are linked, for each column.
    fn mark_groups(&self, page: &mut Page) {
        for group in self.groups.all() {
            let areas: Vec<_> = group.into_iter().filter_map(|p| self.area_of(p)).collect();
            if areas.len() < 2 {
                continue;
            }
            let right = areas[0].0 + areas[0].2 / 2.0 > 0.0;
            for column in areas.chunk_by(|a, b| a.1 > b.1) {
                let (first, last) = (column[0], column[column.len() - 1]);
                let edge =
                    |sign: f32, of: fn(&Area) -> f32| column.iter().map(|a| sign * of(a)).fold(f32::MIN, f32::max);
                let x = if right { -edge(-1.0, |a| a.0) - 0.9 } else { edge(1.0, |a| a.0 + a.2) + 0.3 };
                fill(page, (x, first.1, FRONT + 1.0), (0.6, first.1 - last.1 + last.3), "0d0f");
            }
        }
    }

    pub(super) fn draw(&self) -> String {
        let mut page = Page::new(Slot::Editor);
        let moving = self.picked.map(|p| self.moving(p)).unwrap_or_default();
        for (panel, area) in self.shown() {
            let (y, height) = (area.1, area.3);
            let colour = if moving.contains(&panel) { "fd0f" } else { "fffc" };
            outline(&mut page, area, colour);
            // Once one is picked, they only show the room they take.
            if self.picked.is_some() {
                continue;
            }
            let (colours, size) = (["000b", "fd08"], (area.2, height));
            target(&mut page, (area.0, y, FRONT), size, Edit::Pick(panel).action(), colours);
            let look = Label { align: "center", colour, ..Label::default() };
            let middle = (area.0 + area.2 / 2.0, y - height / 2.0, FRONT + 1.0);
            label(&mut page, middle, area.2 - 4.4, &format!("$s{}", panel.title()), look);
            if panel.may_hide() {
                let (left, action) = (area.0 + area.2 - 2.0, Edit::Toggle(panel).action());
                target(&mut page, (left, y, FRONT + 2.0), (2.0, 2.0), action, ["600d", "f00f"]);
                let look = Label { align: "center", ..Label::default() };
                label(&mut page, (left + 1.0, y - 1.0, FRONT + 2.1), 1.8, "$ox", look);
            }
        }
        match self.picked.and_then(|p| self.panels.iter().find(|(panel, _)| *panel == p)) {
            Some(&(panel, place)) => {
                for (target_panel, (x, y, width, height)) in self.targets(panel) {
                    let (top, action) = (y - height + BAR.0, Edit::Attach(target_panel).action());
                    target(&mut page, (x, top, FRONT + 2.0), (width, BAR.0 + BAR.1), action, ["0a0e", "0f0f"]);
                    let look = Label { align: "center", ..Label::default() };
                    let middle = (x + width / 2.0, top - (BAR.0 + BAR.1) / 2.0, FRONT + 2.1);
                    label(&mut page, middle, width - 1.0, "$sAttach here", look);
                }
                self.change_box(&mut page, panel, place);
            }
            None => {
                self.mark_groups(&mut page);
                self.list_box(&mut page);
            }
        }
        page.finish()
    }

    /// In the middle, where no panel is.
    fn open_box(page: &mut Page, height: f32, title: &str) {
        page.open("frame", &[("posn", &format!("{} 14 0", -WIDTH / 2.0))]);
        quad(page, (0.0, 0.0, BOX), (WIDTH, height), ("Bgs1InRace", "BgWindow1"), None);
        quad(page, (0.5, -0.5, BOX + 0.1), (WIDTH - 1.0, 3.0), ("Bgs1InRace", "BgTitle2"), None);
        top_label(page, (1.6, -1.1, BOX + 0.2), WIDTH - 3.0, title, Label { size: 2, ..Label::default() });
    }

    fn button(page: &mut Page, (x, y, width): (f32, f32, f32), text: &str, edit: Edit) {
        quad(page, (x, y, BOX + 0.1), (width, 3.6), ("Bgs1InRace", "NavButton"), Some(edit.action()));
        let look = Label { align: "center", ..Label::default() };
        label(page, (x + width / 2.0, y - 1.8, BOX + 0.2), width - 0.8, text, look);
    }

    /// Larger than the others: the way out must be found.
    fn done(page: &mut Page, (x, y, width): (f32, f32, f32), edit: Edit) {
        quad(page, (x, y, BOX + 0.1), (width, 3.6), ("Bgs1InRace", "NavButton"), Some(edit.action()));
        let look = Label { align: "center", size: 2, ..Label::default() };
        label(page, (x + width / 2.0, y - 1.8, BOX + 0.2), width - 0.8, "$oDone", look);
    }

    /// Every panel there is, to add or to remove.
    fn list_box(&self, page: &mut Page) {
        const COLUMNS: usize = 3;
        const LINE: f32 = 3.0;
        const TOP: f32 = -6.4;
        let panels = self.panels.iter().filter(|(panel, _)| panel.may_hide());
        let mut lines: Vec<_> = panels
            .map(|(panel, place)| (panel.title(), Edit::Cycle(*panel), place.hidden, self.clearing.takes(*panel)))
            .collect();
        lines.push((CHAT, Edit::Chat(self.chat.next()), self.chat == Chat::Hidden, self.chat == Chat::Driving));
        let driving = TOP - 0.2 - lines.len().div_ceil(COLUMNS) as f32 * LINE;
        let bottom = driving - 4.0;
        Self::open_box(page, 5.4 - bottom, "Click a panel, then anywhere on the screen to place it.");
        let look = Label { colour: "cccf", ..Label::default() };
        let hint = "Click a name: $0c0shown$g, $fd0hidden while you drive$g, $f33off$g.";
        label(page, (1.6, -5.0, BOX + 0.2), WIDTH - 3.0, hint, look);
        for (i, (name, edit, hidden, clears)) in lines.into_iter().enumerate() {
            let width = (WIDTH - 2.0) / COLUMNS as f32;
            let (x, y) = (1.0 + (i % COLUMNS) as f32 * width, TOP - (i / COLUMNS) as f32 * LINE);
            let action = Some(edit.action());
            quad(page, (x, y, BOX + 0.1), (width - 0.3, LINE - 0.1), ("Bgs1InRace", "NavButton"), action);
            fill(page, (x + 1.1, y - 1.0, BOX + 0.2), (0.9, 0.9), light(hidden, clears));
            let colour = if hidden { "999f" } else { "ffff" };
            let look = Label { colour, ..Label::default() };
            label(page, (x + 3.0, y - LINE / 2.0, BOX + 0.2), width - 3.8, name, look);
        }
        label(
            page,
            (1.6, driving - 1.8, BOX + 0.2),
            11.0,
            "While you drive",
            Label { colour: "cccf", ..Label::default() },
        );
        for (x, width, name, clears, edit) in [
            (13.0, 16.5, "All panels", self.clearing.all, Edit::ClearAll),
            (29.8, 13.2, CHAT, self.chat == Chat::Driving, Edit::ClearChat),
        ] {
            Self::button(
                page,
                (x, driving, width),
                &format!("{name}: {}{}", if clears { "$fd0" } else { "" }, state(clears)),
                edit,
            );
        }
        Self::button(page, (1.0, bottom, 13.0), "Reset all", Edit::ResetAll);
        Self::done(page, (WIDTH - 21.3, bottom, 20.0), Edit::Done);
        page.close("frame");
    }

    fn change_box(&self, page: &mut Page, panel: Panel, place: Place) {
        const MIDDLE: Label = Label { align: "center", scale: 1.0, size: 1, colour: "ffff", action: None };
        // One more line, for those that may leave the screen.
        let more = if panel.may_clear() { 4.0 } else { 0.0 };
        Self::open_box(page, 17.6 + more, &format!("$fd0{}", panel.title()));
        // Between the buttons, a click changes nothing: it must not reach the grid.
        target(page, (0.0, 0.0, BOX + 0.05), (WIDTH, 17.6 + more), Edit::Pick(panel).action(), ["0000", "0000"]);
        let text = match (self.moving(panel).len(), self.groups.above(panel).is_some_and(|p| self.area_of(p).is_some()))
        {
            (2.., _) => "$sClick anywhere on the screen to move the group there.",
            (_, true) => "$sClick anywhere on the screen to place it there alone.",
            _ => "$sClick anywhere on the screen to place it there.",
        };
        // Nobody expects this from the game.
        let look = Label { size: 2, colour: "ff0f", ..MIDDLE };
        label(page, (WIDTH / 2.0, -5.2, BOX + 0.2), WIDTH - 3.0, text, look);
        let small = || Label { colour: "cccf", ..Label::default() };
        for (x, name, far) in [(1.4, "Small step", false), (22.6, "Large step", true)] {
            label(page, (x, -8.9, BOX + 0.2), 6.6, name, small());
            for (i, (icon, right, up)) in
                [("ArrowPrev", -1, 0), ("ArrowUp", 0, 1), ("ArrowDown", 0, -1), ("ArrowNext", 1, 0)]
                    .into_iter()
                    .enumerate()
            {
                let (x, action) = (x + 6.8 + 3.2 * i as f32, Some(nudge(right, up, far).action()));
                quad(page, (x, -7.3, BOX + 0.1), (3.0, 3.2), ("Icons64x64_1", icon), action);
            }
        }
        let sizes = [
            (Size::All, "Size", format!("{}%", place.scale), true),
            (Size::Width, "Width", format!("{}%", place.width), panel.may_widen()),
            (Size::Lines, "Lines", place.lines.to_string(), panel.has_lines()),
        ];
        for (i, (size, name, value, _)) in sizes.into_iter().filter(|s| s.3).enumerate() {
            let x = 1.4 + 14.1 * i as f32;
            label(page, (x, -12.0, BOX + 0.2), 3.6, name, small());
            Self::button(page, (x + 3.7, -10.2, 2.6), "$o-", Edit::Resize(size, -1));
            label(page, (x + 8.3, -12.0, BOX + 0.2), 4.0, &value, MIDDLE);
            Self::button(page, (x + 10.3, -10.2, 2.6), "$o+", Edit::Resize(size, 1));
        }
        if panel.may_clear() {
            label(page, (1.4, -15.3, BOX + 0.2), 12.0, "While you drive", small());
            let own = self.clearing.own.get(&panel).copied();
            let as_all = format!("As all panels: {}", state(self.clearing.all));
            for (x, width, text, choice) in [
                (12.6, 13.0, as_all.as_str(), None),
                (26.0, 8.3, "Shown", Some(false)),
                (WIDTH - 9.3, 8.3, "Hidden", Some(true)),
            ] {
                let mark = if choice == own { "$fd0" } else { "" };
                Self::button(page, (x, -13.5, width), &format!("{mark}{text}"), Edit::Clear(choice));
            }
        }
        let last = -13.5 - more;
        if panel.may_hide() {
            Self::button(page, (1.0, last, 10.0), "Remove", Edit::Toggle(panel));
        }
        Self::button(page, (17.0, last, 10.0), "Reset", Edit::Reset);
        Self::done(page, (WIDTH - 15.0, last, 14.0), Edit::Back);
        page.close("frame");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_stays_on_the_screen() {
        for panel in Panel::ALL {
            for square in 0..COLUMNS * LINES {
                for (what, steps) in [Size::All, Size::Width, Size::Lines].into_iter().zip([-9, 0, 9]) {
                    let place = panel.usual().resized(panel, what, steps).dropped(panel, square);
                    let place = place.nudged(panel, Nudge { right: 1, up: 1, far: true });
                    let (x, y, width, height) = place.area(panel);
                    assert!(x >= -64.1 && x + width <= 64.1 && y <= 48.1 && y - height >= -48.1, "{panel:?} {square}");
                    assert_eq!(Place::parse(&place.save()), Some(place));
                }
            }
        }
    }

    #[test]
    fn what_the_player_writes_in_the_chat_stays_visible() {
        // Seen in the game: the letters begin at -24.4.
        let (_, y, _, height) = Panel::Sectors.usual().area(Panel::Sectors);
        assert!(y - height > -24.4 && y - height < -24.0);
    }

    #[test]
    fn a_larger_panel_keeps_its_side_of_the_screen() {
        let place = Place::default().resized(Panel::Times, Size::All, 2);
        let (x, y, width, height) = place.area(Panel::Times);
        assert_eq!(place.scale, 120);
        assert!((x + width - 63.4).abs() < 0.1 && (y - height + 40.75).abs() < 0.1);
        // Wider only grows one way, and more lines only the other.
        let (.., usual_width, usual_height) = Panel::Local.usual().area(Panel::Local);
        let (x, _, width, height) = Panel::Local.usual().resized(Panel::Local, Size::Width, 3).area(Panel::Local);
        assert!((x + width - 64.0).abs() < 0.1 && width > usual_width && height == usual_height);
        let (_, y, width, height) = Panel::Local.usual().resized(Panel::Local, Size::Lines, 3).area(Panel::Local);
        assert!((y - 21.35).abs() < 0.1 && width == usual_width && height > usual_height);
        let karma = Panel::Karma.usual();
        assert_eq!(karma.resized(Panel::Karma, Size::Width, 1), karma);
    }

    #[test]
    fn the_best_times_stay_where_they_were_with_the_secrecs() {
        let on_screen = |panel: Panel, place: Place| {
            let page = place.apply(panel, "<manialink id=\"7\"><quad/></manialink>".into());
            let numbers = |text: &str| -> Vec<f32> { text.split(' ').take(2).map(|n| n.parse().unwrap()).collect() };
            let frames: Vec<_> = page.split("posn=\"").skip(1).map(numbers).collect();
            // Where the page puts the top of the best times.
            (frames[0][1] + place.scale as f32 / 100.0 * (frames[1][1] + Panel::Times.area().1), frames[0][0])
        };
        for scale in [60, 90, 100, 150] {
            let together = Place { right: -300, up: 200, scale, moved: true, ..Place::default() };
            let (before, after) =
                (on_screen(Panel::Secrecs, together), on_screen(Panel::Times, together.without_secrecs()));
            assert!((before.0 - after.0).abs() < 0.11 && before.1 == after.1, "{scale}: {before:?} {after:?}");
        }
    }

    #[test]
    fn the_best_cps_stand_right_above_the_secrecs() {
        assert_eq!(Panel::Secrecs.usual().beside_secrecs(), Panel::BestCps.usual());
        for scale in [60, 100, 150] {
            let secrecs = Place { right: -300, up: 200, scale, moved: true, ..Place::default() };
            let (best, below) = (secrecs.beside_secrecs().area(Panel::BestCps), secrecs.area(Panel::Secrecs));
            // The two bars touch each other.
            assert!((best.1 - best.3 - below.1).abs() < 0.13 && best.0 == below.0, "{scale}: {best:?} {below:?}");
            // At the top of the screen, there is only room below.
            let secrecs = secrecs.at(Panel::Secrecs, 0.0, TOP);
            let (best, above) = (secrecs.beside_secrecs().area(Panel::BestCps), secrecs.area(Panel::Secrecs));
            assert!((above.1 - above.3 - best.1).abs() < 0.13, "{scale}: {best:?} {above:?}");
        }
    }

    #[test]
    fn a_panel_can_follow_those_with_room_below() {
        let editor = |hidden: &[Panel]| Editor {
            panels: Panel::ALL.map(|p| (p, Place { hidden: hidden.contains(&p), ..p.usual() })).into(),
            picked: None,
            groups: Groups::default(),
            clearing: Clearing::default(),
            chat: Chat::Shown,
            servers: 2,
        };
        let off =
            [Panel::Rpg, Panel::Dedi, Panel::Tmx, Panel::Tiles, Panel::Sectors, Panel::TimeLeft, Panel::ServerName];
        let targets = |hidden: &[Panel], picked| -> Vec<Panel> {
            editor(hidden).targets(picked).into_iter().map(|(panel, _)| panel).collect()
        };
        assert_eq!(
            targets(&off, Panel::Secrecs),
            [Panel::Local, Panel::BestCps, Panel::Live, Panel::Servers, Panel::Week]
        );
        // Not the one it follows already, and one of the middle follows nobody.
        assert!(!targets(&off[1..], Panel::Rpg).contains(&Panel::Local));
        assert_eq!(targets(&off, Panel::Counter), []);
        // The first one takes along those that are there.
        assert_eq!(editor(&off).moving(Panel::Local), [Panel::Local]);
        assert_eq!(editor(&off[1..]).moving(Panel::Local), [Panel::Local, Panel::Rpg]);
        assert_eq!(editor(&off[1..]).moving(Panel::Rpg), [Panel::Rpg]);
        // Both lines of the server switch are its own.
        assert!((editor(&off).area_of(Panel::Servers).unwrap().3 - 4.3).abs() < 0.01);
    }

    #[test]
    fn every_click_is_read_back() {
        let drops = (0..COLUMNS * LINES).map(Edit::Drop);
        for edit in Edit::BUTTONS
            .into_iter()
            .chain(Panel::ALL.map(Edit::Pick))
            .chain(Panel::ALL.map(Edit::Toggle))
            .chain(Panel::ALL.map(Edit::Cycle))
            .chain(Panel::ALL.map(Edit::Attach))
            .chain(drops)
        {
            assert_eq!(Edit::read(edit.action()), Some(edit));
            assert!(action::EDIT.contains(&edit.action()));
        }
        assert_eq!(Edit::read(*action::EDIT.end()), None);
    }

    #[test]
    fn pages_move_only_when_asked() {
        let page = || "<manialink id=\"7\"><quad/></manialink>".to_owned();
        assert_eq!(Place::default().apply(Panel::Map, page()), page());
        let moved = Place { right: -100, scale: 80, ..Place::default() }.apply(Panel::Map, page());
        assert_eq!(
            moved,
            "<manialink id=\"7\"><frame posn=\"38.9 48.0 0\" scale=\"0.8\"><frame posn=\"-48.90 -48.00 0\"><quad/></frame></frame></manialink>"
        );
    }
}
