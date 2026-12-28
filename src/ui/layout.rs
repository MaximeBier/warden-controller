//! Where each player wants their panels, and the screen to change it.
//!
//! The game has nothing to drag with. A player clicks a panel, then its new
//! place on a grid that lights up under the mouse.

use super::{
    Slot, action,
    manialink::{Label, Page, label, quad, top_label},
};
use std::fmt::Display;

/// Panels that can be moved, each with the pages it is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Panel {
    Map,
    Karma,
    Records,
    Times,
    Counter,
    Menu,
    Tiles,
    Vote,
    ServerName,
    Live,
    Admin,
}

/// Left, top, width and height. The screen goes from -64 to 64, and from 48 at
/// the top to -48.
type Area = (f32, f32, f32, f32);

const SIDE: f32 = 64.0;
const TOP: f32 = 48.0;
const COLUMNS: i64 = 16;
const LINES: i64 = 16;
const SCALES: std::ops::RangeInclusive<i32> = 60..=150;
const SCALE_STEP: i32 = 10;
/// Of the arrows, in tenths.
const NUDGE: i32 = 5;

impl Panel {
    pub const ALL: [Self; 11] = [
        Self::Map,
        Self::Karma,
        Self::Records,
        Self::Times,
        Self::Counter,
        Self::Menu,
        Self::Tiles,
        Self::Vote,
        Self::ServerName,
        Self::Live,
        Self::Admin,
    ];

    pub fn of(slot: Slot) -> Option<Self> {
        Some(match slot {
            Slot::Map => Self::Map,
            Slot::Karma => Self::Karma,
            Slot::Records => Self::Records,
            Slot::Times => Self::Times,
            Slot::Counter | Slot::Compare => Self::Counter,
            Slot::Menu => Self::Menu,
            Slot::Tiles | Slot::Clock => Self::Tiles,
            Slot::Vote => Self::Vote,
            Slot::ServerName => Self::ServerName,
            Slot::Live => Self::Live,
            Slot::Admin => Self::Admin,
            Slot::Window | Slot::Keys | Slot::Game | Slot::Editor | Slot::Grid => return None,
        })
    }

    pub fn slots(self) -> &'static [Slot] {
        match self {
            Self::Map => &[Slot::Map],
            Self::Karma => &[Slot::Karma],
            Self::Records => &[Slot::Records],
            Self::Times => &[Slot::Times],
            Self::Counter => &[Slot::Counter, Slot::Compare],
            Self::Menu => &[Slot::Menu],
            Self::Tiles => &[Slot::Tiles, Slot::Clock],
            Self::Vote => &[Slot::Vote],
            Self::ServerName => &[Slot::ServerName],
            Self::Live => &[Slot::Live],
            Self::Admin => &[Slot::Admin],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Map => "Current Track",
            Self::Karma => "ManiaKarma",
            Self::Records => "Records",
            Self::Times => "Best times",
            Self::Counter => "Checkpoint",
            Self::Menu => "Menu",
            Self::Tiles => "Server tiles",
            Self::Vote => "Vote",
            Self::ServerName => "Server name",
            Self::Live => "CP Live",
            Self::Admin => "Admin",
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

    /// Where the classic look draws it, when it is full.
    fn area(self) -> Area {
        match self {
            Self::Map => (48.9, 48.0, 15.1, 8.65),
            Self::Karma => (48.9, 32.5, 15.1, 10.75),
            Self::Records => (48.9, 21.35, 15.1, 43.0),
            Self::Times => (53.5, -28.75, 9.9, 12.0),
            Self::Counter => (-8.0, -34.1, 16.0, 8.0),
            Self::Menu => (-64.2, 47.8, 7.7, 2.1),
            Self::Tiles => (-63.9, 45.3, 18.7, 6.5),
            Self::Vote => (-64.4, 28.6, 19.2, 5.7),
            Self::ServerName => (-64.4, 22.7, 21.0, 2.2),
            Self::Live => (-64.4, 20.0, 21.0, 17.0),
            Self::Admin => (-62.0, -45.6, 24.0, 2.5),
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
    pub hidden: bool,
}

impl Default for Place {
    fn default() -> Self {
        Self { right: 0, up: 0, scale: 100, hidden: false }
    }
}

fn tenths(x: f32) -> i32 {
    (x * 10.0).round() as i32
}

impl Place {
    /// As it is saved.
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: Vec<i32> = text.split(' ').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [right, up, scale, hidden] = numbers[..] else { return None };
        let fits = right.abs() <= 1300 && up.abs() <= 1000 && SCALES.contains(&scale);
        fits.then_some(Self { right, up, scale, hidden: hidden != 0 })
    }

    pub fn save(self) -> String {
        format!("{} {} {} {}", self.right, self.up, self.scale, i32::from(self.hidden))
    }

    fn area(self, panel: Panel) -> Area {
        let (x, y, width, height) = panel.area();
        let scale = self.scale as f32 / 100.0;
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

    /// Its middle goes to the middle of this square of the grid.
    pub fn dropped(self, panel: Panel, square: i64) -> Self {
        let (.., width, height) = self.area(panel);
        let (x, y) = square_corner(square);
        let (w, h) = square_size();
        self.at(panel, x + (w - width) / 2.0, y - (h - height) / 2.0)
    }

    pub fn nudged(self, panel: Panel, right: i32, up: i32) -> Self {
        let (x, y, ..) = self.area(panel);
        self.at(panel, x + (right * NUDGE) as f32 / 10.0, y + (up * NUDGE) as f32 / 10.0)
    }

    /// The side of the screen it is on stays where it is.
    pub fn resized(self, panel: Panel, steps: i32) -> Self {
        let (x, y, width, height) = self.area(panel);
        let new = Self { scale: (self.scale + steps * SCALE_STEP).clamp(*SCALES.start(), *SCALES.end()), ..self };
        let (.., new_width, new_height) = new.area(panel);
        let part = |middle: f32, half: f32| match middle / half {
            m if m < -0.4 => 0.0,
            m if m > 0.4 => 1.0,
            _ => 0.5,
        };
        let left = x + (width - new_width) * part(x + width / 2.0, SIDE);
        let top = y - (height - new_height) * part(height / 2.0 - y, TOP);
        new.at(panel, left, top)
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

fn square_size() -> (f32, f32) {
    (2.0 * SIDE / COLUMNS as f32, 2.0 * TOP / LINES as f32)
}

fn square_corner(square: i64) -> (f32, f32) {
    let (w, h) = square_size();
    (-SIDE + (square % COLUMNS) as f32 * w, TOP - (square / COLUMNS) as f32 * h)
}

/// The screen where a player arranges their panels.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// Those this player may see.
    pub panels: Vec<(Panel, Place)>,
    pub picked: Option<Panel>,
}

/// What a click means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edit {
    Pick(Panel),
    Drop(i64),
    Nudge(i32, i32),
    Resize(i32),
    Hide,
    Reset,
    Back,
    ResetAll,
    Done,
}

impl Edit {
    const BUTTONS: [Self; 11] = [
        Self::Nudge(-1, 0),
        Self::Nudge(0, 1),
        Self::Nudge(0, -1),
        Self::Nudge(1, 0),
        Self::Resize(-1),
        Self::Resize(1),
        Self::Hide,
        Self::Reset,
        Self::Back,
        Self::ResetAll,
        Self::Done,
    ];

    fn action(self) -> i64 {
        let first = *action::EDIT.start();
        match self {
            Self::Drop(square) => first + 100 + square,
            Self::Pick(panel) => first + 50 + Panel::ALL.iter().position(|p| *p == panel).unwrap_or(0) as i64,
            _ => first + Self::BUTTONS.iter().position(|b| *b == self).unwrap_or(0) as i64,
        }
    }

    pub fn read(answer: i64) -> Option<Self> {
        let n = usize::try_from(answer - action::EDIT.start()).ok()?;
        match n {
            0..50 => Self::BUTTONS.get(n).copied(),
            50..100 => Panel::ALL.get(n - 50).map(|p| Self::Pick(*p)),
            _ => Some(n as i64 - 100).filter(|s| *s < COLUMNS * LINES).map(Self::Drop),
        }
    }
}

const FRONT: f32 = 20.0;

/// A plain rectangle.
fn fill(page: &mut Page, (x, y, z): (f32, f32, f32), (width, height): (f32, f32), colour: &str) {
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

impl Editor {
    pub fn draw(&self) -> String {
        let mut page = Page::new(Slot::Editor);
        for &(panel, place) in &self.panels {
            let (x, y, width, height) = place.area(panel);
            let area = (x.max(-SIDE), y, width.min(SIDE - x), height);
            let picked = self.picked == Some(panel);
            let colour = match (picked, place.hidden) {
                (true, _) => "fd0f",
                (_, true) => "f44c",
                _ => "fffc",
            };
            outline(&mut page, area, colour);
            // Once one is picked, they only show the room they take.
            if self.picked.is_some() {
                continue;
            }
            let (colours, size) = (["000b", "fd08"], (area.2, height));
            target(&mut page, (area.0, y, FRONT), size, Edit::Pick(panel).action(), colours);
            let name = if place.hidden { format!("{} (hidden)", panel.title()) } else { panel.title().to_owned() };
            let look = Label { align: "center", colour, ..Label::default() };
            let middle = (area.0 + area.2 / 2.0, y - height / 2.0, FRONT + 1.0);
            label(&mut page, middle, area.2 - 0.6, &format!("$s{name}"), look);
        }
        self.toolbar(&mut page);
        page.finish()
    }

    /// In the middle, where no panel is.
    fn toolbar(&self, page: &mut Page) {
        const WIDTH: f32 = 44.0;
        let front = |z: f32| FRONT + 2.0 + z;
        page.open("frame", &[("posn", &format!("{} 8 0", -WIDTH / 2.0))]);
        quad(page, (0.0, 0.0, front(0.0)), (WIDTH, 10.4), ("Bgs1InRace", "BgWindow1"), None);
        quad(page, (0.5, -0.5, front(0.1)), (WIDTH - 1.0, 3.0), ("Bgs1InRace", "BgTitle2"), None);
        let picked = self.picked.and_then(|p| self.panels.iter().find(|(panel, _)| *panel == p));
        let title = picked.map_or("Click a panel to change it.".to_owned(), |(panel, _)| {
            format!("$fd0{}$fff: click its new place.", panel.title())
        });
        top_label(page, (1.6, -1.1, front(0.2)), WIDTH - 3.0, &title, Label { size: 2, ..Label::default() });
        let mut button = |x: f32, width: f32, text: &str, edit: Edit| {
            quad(page, (x, -5.0, front(0.1)), (width, 3.6), ("Bgs1InRace", "NavButton"), Some(edit.action()));
            let look = Label { align: "center", ..Label::default() };
            label(page, (x + width / 2.0, -6.8, front(0.2)), width - 0.8, text, look);
        };
        let Some((panel, place)) = picked else {
            button(1.5, 13.0, "Reset all", Edit::ResetAll);
            button(29.5, 13.0, "Done", Edit::Done);
            page.close("frame");
            return;
        };
        button(14.2, 2.6, "$o-", Edit::Resize(-1));
        button(21.0, 2.6, "$o+", Edit::Resize(1));
        if panel.may_hide() {
            button(24.4, 5.8, if place.hidden { "Show" } else { "Hide" }, Edit::Hide);
        }
        button(30.4, 5.8, "Reset", Edit::Reset);
        button(36.4, 6.4, "Back", Edit::Back);
        let arrows = [("ArrowPrev", -1, 0), ("ArrowUp", 0, 1), ("ArrowDown", 0, -1), ("ArrowNext", 1, 0)];
        for (i, (icon, right, up)) in arrows.into_iter().enumerate() {
            let action = Some(Edit::Nudge(right, up).action());
            quad(page, (1.4 + 3.0 * i as f32, -5.2, front(0.1)), (3.0, 3.2), ("Icons64x64_1", icon), action);
        }
        let look = Label { align: "center", ..Label::default() };
        label(page, (18.9, -6.8, front(0.2)), 4.0, &format!("{}%", place.scale), look);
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
                for steps in [-9, 0, 9] {
                    let place = Place::default().resized(panel, steps).dropped(panel, square).nudged(panel, 1, 1);
                    let (x, y, width, height) = place.area(panel);
                    assert!(x >= -64.1 && x + width <= 64.1 && y <= 48.1 && y - height >= -48.1, "{panel:?} {square}");
                    assert_eq!(Place::parse(&place.save()), Some(place));
                }
            }
        }
    }

    #[test]
    fn a_larger_panel_keeps_its_side_of_the_screen() {
        let place = Place::default().resized(Panel::Times, 2);
        let (x, y, width, height) = place.area(Panel::Times);
        assert_eq!(place.scale, 120);
        assert!((x + width - 63.4).abs() < 0.1 && (y - height + 40.75).abs() < 0.1);
    }

    #[test]
    fn every_click_is_read_back() {
        let drops = (0..COLUMNS * LINES).map(Edit::Drop);
        for edit in Edit::BUTTONS.into_iter().chain(Panel::ALL.map(Edit::Pick)).chain(drops) {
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
