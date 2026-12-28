//! Other ways to show the run against another one, instead of the counter and
//! the gap above the race time. They only use plain colours, those of the theme.

use super::{
    CompareLine, Comparison, Slot, action,
    classic::{RAISE, click_area},
    layout::Area,
    manialink::{Label, Page, label},
    skin::{SMOKE, Skin},
};
use crate::game::text;

/// What each player chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GapLook {
    #[default]
    Classic,
    /// One line right above the race time.
    Line,
    /// Along the top, with a piece for each checkpoint.
    Ribbon,
    /// The pieces on the edge of the screen, with a tag that moves along.
    Edge,
    /// The last checkpoints, on the left.
    Table,
    /// In large letters after a checkpoint, then gone.
    Flash,
}

/// On the edge: free of the menu and the current track.
const EDGE: (f32, f32) = (-49.4, 98.0);
const TAG: f32 = 12.0;
/// The lines of the table.
const LAST: usize = 5;

impl GapLook {
    pub const ALL: [Self; 6] = [Self::Classic, Self::Line, Self::Ribbon, Self::Edge, Self::Table, Self::Flash];

    pub fn title(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Line => "Line",
            Self::Ribbon => "Ribbon",
            Self::Edge => "Edge",
            Self::Table => "Table",
            Self::Flash => "Flash",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.title().eq_ignore_ascii_case(name))
    }

    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    /// Whether it says itself how many checkpoints were passed.
    pub fn counts(self) -> bool {
        !matches!(self, Self::Classic | Self::Flash)
    }

    /// Where it is until the player moves it.
    pub(super) fn area(self) -> Area {
        match self {
            Self::Classic => (-8.0, -38.2, 16.0, 3.9),
            Self::Line => (-9.8, -39.0, 19.6, 3.2),
            Self::Ribbon => (-27.0, 48.0, 54.0, 3.5),
            Self::Edge => (EDGE.0, 48.0, EDGE.1, 6.3),
            // Below Checkpoints Live when it is full, above the chat.
            Self::Table => (-64.4, -4.0, 21.0, 12.2),
            Self::Flash => (-15.0, 35.0, 30.0, 9.0),
        }
    }
}

/// `None` is the classic look, whose dark cousin lends its colours.
pub(super) fn draw(skin: Option<&'static Skin>, line: &CompareLine) -> String {
    let mut drawing =
        Drawing { page: Page::dressed(Slot::Compare, None), skin: skin.unwrap_or(&SMOKE), line, shadow: "" };
    let (x, y, width, height) = line.look.area();
    let y = if line.raised && line.look == GapLook::Line { y + RAISE } else { y };
    drawing.page.open("frame", &[("posn", &format!("{x} {y:.1} 1"))]);
    match line.look {
        GapLook::Classic => {}
        GapLook::Line => drawing.one_line(width, height),
        GapLook::Ribbon => drawing.ribbon(width, height),
        GapLook::Edge => drawing.edge(width),
        GapLook::Table => drawing.table(width, height),
        GapLook::Flash => drawing.flash(width / 2.0),
    }
    // Nothing to click in the middle of the road.
    if line.look != GapLook::Flash {
        let (left, wide) = match line.look {
            GapLook::Edge => (drawing.tag(width), TAG),
            _ => (0.0, width),
        };
        click_area(&mut drawing.page, (left, 0.0), (wide, height), action::COMPARE, "0000");
    }
    drawing.page.close("frame");
    drawing.page.finish()
}

struct Drawing<'a> {
    page: Page,
    skin: &'static Skin,
    line: &'a CompareLine,
    shadow: &'static str,
}

impl Drawing<'_> {
    fn fill(&mut self, (x, y, z): (f32, f32, f32), (width, height): (f32, f32), colour: &str) {
        let (position, size) = (format!("{x:.2} {y:.2} {z}"), format!("{width:.2} {height:.2}"));
        self.page.add("quad", &[("posn", &position), ("sizen", &size), ("bgcolor", &colour)]);
    }

    /// What the text stands on.
    fn sheet(&mut self, place: (f32, f32, f32), size: (f32, f32), colour: &str) {
        match self.skin.sheet(place, size) {
            Some(paper) => {
                // For as long as the game has not read the picture.
                let ((x, y, z), (width, height)) = (place, size);
                self.fill((x + 0.3, y - 0.3, z - 0.005), (width - 0.6, height - 0.6), colour);
                let attributes: Vec<_> = paper.iter().map(|(key, v)| (*key, v as &dyn std::fmt::Display)).collect();
                self.page.add("quad", &attributes);
            }
            None => self.fill(place, size, colour),
        }
    }

    fn write(&mut self, (x, y): (f32, f32), width: f32, text: &str, look: Label) {
        label(&mut self.page, (x, y, 0.2), width, &format!("{}{text}", self.shadow), look);
    }

    fn small(&self, align: &'static str) -> Label {
        Label { align, scale: 0.95, colour: self.skin.dim, ..Label::default() }
    }

    fn colour(&self, gap: i64) -> &'static str {
        if gap > 0 { self.skin.slower } else { self.skin.faster }
    }

    /// `12 / 23`, the first number brighter.
    fn count(&self) -> String {
        let total = self.line.total.map(|n| format!(" / {n}")).unwrap_or_default();
        format!("${}{}$g{total}", &self.skin.ink[..3], self.line.passed)
    }

    fn name(&self) -> String {
        text::recoloured(&self.line.name, &self.skin.ink[..3], |c| self.skin.readable(c))
    }

    /// The gap, or why there is none, in the middle of a place `width` wide.
    fn middle(&mut self, (x, y): (f32, f32), width: f32) {
        let plain = |colour| Label { align: "center", colour, ..Label::default() };
        let large = |colour| Label { size: 2, scale: 1.12, ..plain(colour) };
        let (text, look) = match self.line.comparison {
            Comparison::Loading => ("loading...".to_owned(), plain(self.skin.dim)),
            Comparison::Unavailable => ("no CP times".to_owned(), plain(self.skin.dim)),
            Comparison::ToBeat(time) => (text::time(time), plain(self.skin.ink)),
            Comparison::Gap(gap) => (format!("$o{}", text::gap(gap.total)), large(self.colour(gap.total))),
        };
        self.write((x, y), width, &text, look);
    }

    fn one_line(&mut self, width: f32, height: f32) {
        self.sheet((0.0, 0.0, 0.0), (width, height), self.skin.window);
        self.write((0.7, -1.6), 5.2, &self.line.reference, self.small("left"));
        self.middle((width / 2.0, -1.55), 7.0);
        self.write((width - 0.7, -1.6), 5.2, &self.count(), self.small("right"));
    }

    fn ribbon(&mut self, width: f32, height: f32) {
        self.sheet((0.0, 0.0, 0.0), (width, height), self.skin.window);
        self.write((1.0, -1.5), 19.0, &format!("{}  {}", self.line.reference, self.name()), self.small("left"));
        self.middle((width / 2.0, -1.5), 9.0);
        let last = match self.line.comparison {
            Comparison::Gap(gap) => {
                format!("Last ${}{}$g    ", &self.colour(gap.section)[..3], text::gap(gap.section))
            }
            _ => String::new(),
        };
        let text = format!("{last}Checkpoint {}", self.count());
        self.write((width - 1.0, -1.5), 19.0, &text, self.small("right"));
        self.pieces((0.0, -3.12), (width, 0.38));
    }

    /// The left side of the tag: under the end of the last checkpoint, but
    /// away from the panels in the corners.
    fn tag(&self, width: f32) -> f32 {
        let part = self.line.passed as f32 / self.line.total.unwrap_or(0).max(1) as f32;
        (part * width - TAG / 2.0).clamp(6.0, width - TAG)
    }

    fn edge(&mut self, width: f32) {
        self.pieces((0.0, 0.0), (width, 0.75));
        let left = self.tag(width);
        self.sheet((left, -1.3, 0.0), (TAG, 5.0), self.skin.window);
        self.middle((left + TAG / 2.0, -2.95), TAG - 1.0);
        let text = format!("{}   {}", self.line.reference, self.count());
        self.write((left + TAG / 2.0, -5.1), TAG - 1.0, &text, Label { scale: 0.85, ..self.small("center") });
    }

    /// One for each checkpoint, or for those in a row on long tracks, where
    /// they would be too many.
    fn pieces(&mut self, (x, y): (f32, f32), (width, height): (f32, f32)) {
        const MOST: usize = 40;
        // The finish line is not a checkpoint.
        let Some(total) = self.line.total.filter(|n| *n > 0) else { return };
        let step = width / total as f32;
        let between = if total > MOST { 0.0 } else { 0.16 };
        let mut parts: Vec<(usize, usize, &str)> = Vec::new();
        for i in 0..total {
            let colour = self.line.steps.get(i).map_or(self.skin.to_come, |s| self.colour(s.gap.section));
            match parts.last_mut() {
                Some((_, count, last)) if total > MOST && *last == colour => *count += 1,
                _ => parts.push((i, 1, colour)),
            }
        }
        for (start, count, colour) in parts {
            self.fill((x + start as f32 * step, y, 0.1), (count as f32 * step - between, height), colour);
        }
    }

    fn table(&mut self, width: f32, height: f32) {
        self.sheet((0.0, 0.0, 0.0), (width, height), self.skin.panel);
        let title = Label { colour: self.skin.title, ..Label::default() };
        self.write((1.2, -1.2), 13.0, &format!("$oChasing {}", self.line.reference), title);
        self.write((width - 0.8, -1.2), 5.0, &self.count(), self.small("right"));
        let steps = self.line.steps.iter().enumerate().rev().take(LAST);
        for (row, (i, step)) in steps.enumerate() {
            let y = -3.5 - row as f32 * 1.8;
            let now = row == 0;
            let bold = if now { "$o" } else { "" };
            if now {
                self.fill((0.4, y + 0.95, 0.05), (width - 0.8, 1.9), self.skin.to_come);
                self.fill((14.6, y + 0.95, 0.1), (width - 15.0, 1.9), self.colour(step.gap.total));
            }
            let plain = Label { colour: if now { self.skin.ink } else { self.skin.dim }, ..self.small("right") };
            let gap = if now { self.skin.on_gap } else { self.colour(step.gap.total) };
            let finish = self.line.total.is_some_and(|n| i >= n);
            let number = if finish { "F".to_owned() } else { (i + 1).to_string() };
            self.write((3.0, y), 2.2, &format!("{bold}{number}"), Label { ..plain });
            self.write((9.6, y), 6.0, &format!("{bold}{}", text::time(step.time)), plain);
            let look = Label { colour: gap, ..self.small("right") };
            self.write((width - 1.0, y), 5.4, &format!("{bold}{}", text::gap(step.gap.total)), look);
        }
        if self.line.steps.is_empty() {
            self.middle((width / 2.0, -6.8), width - 2.0);
        }
    }

    /// Without a background, in the font of the race time.
    fn flash(&mut self, middle: f32) {
        let Comparison::Gap(gap) = self.line.comparison else { return };
        // Whatever the theme, this is on the scenery.
        self.skin = &SMOKE;
        self.shadow = "$s";
        let text = format!("$s${}{}", &self.colour(gap.total)[..3], text::gap(gap.total));
        self.page.add(
            "label",
            &[
                ("posn", &format!("{middle} -3 0.2")),
                ("sizen", &"26 5"),
                ("halign", &"center"),
                ("valign", &"center"),
                ("style", &"TextRaceChrono"),
                ("text", &text),
            ],
        );
        let text = format!("{}  {}", self.line.reference, self.name());
        self.write((middle, -7.9), 28.0, &text, Label { size: 2, scale: 1.0, ..self.small("center") });
    }
}
