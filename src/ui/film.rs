//! A page of characters made to be read by a program in a video: plain
//! colours, a mark in each corner, and the number of the page as a bar code.

use super::{Film, Slot, action, manialink::Page};

/// The middle of each mark, from the middle of the screen.
const MARKS: (f32, f32, f32) = (60.0, 41.0, -36.0);
const MARK: f32 = 2.4;
const FIRST: (f32, f32) = (-56.0, 34.0);
const CELL: (f32, f32) = (5.6, 5.6);
const BIT: f32 = 4.0;

impl Film {
    pub const COLUMNS: usize = 20;
    pub const ROWS: usize = 12;
    pub const CELLS: usize = Self::COLUMNS * Self::ROWS;
    /// The bar code has no room for more.
    pub const MOST_PAGES: usize = 1 << 12;

    /// The number of the page on 12 bits, then the sum of its three digits on 4.
    fn code(&self) -> usize {
        let sum = (self.page & 15) + (self.page >> 4 & 15) + (self.page >> 8 & 15) + 5;
        self.page << 4 | sum & 15
    }
}

pub(super) fn draw(film: &Film) -> String {
    let mut page = Page::new(Slot::Film);
    page.open("frame", &[("posn", &"0 0 45")]);
    let mut square = |x: f32, y: f32, z: f32, width: f32, height: f32, colour: &str| {
        page.add(
            "quad",
            &[
                ("posn", &format!("{x:.2} {y:.2} {z}")),
                ("sizen", &format!("{width} {height}")),
                ("halign", &"center"),
                ("valign", &"center"),
                ("bgcolor", &colour),
            ],
        );
    };
    square(0.0, 0.0, 0.0, 130.0, 98.0, "000f");
    let (side, top, bottom) = MARKS;
    for (x, y) in [(-side, top), (side, top), (-side, bottom), (side, bottom)] {
        square(x, y, 0.1, MARK, MARK, "f0ff");
    }
    let code = film.code();
    for bit in 0..16 {
        let colour = if code >> (15 - bit) & 1 == 1 { "ffff" } else { "00ff" };
        square((bit as f32 - 7.5) * BIT, 41.0, 0.1, BIT - 0.6, 2.4, colour);
    }
    let first = film.characters.first().map_or(0, |&c| c as u32);
    let mut say = |x: f32, y: f32, align: &str, size: &str, text: &str, action: Option<i64>| {
        let place = format!("{x:.2} {y:.2} 0.2");
        let answer = action.unwrap_or_default();
        let mut attributes: Vec<(&'static str, &dyn std::fmt::Display)> =
            vec![("posn", &place), ("halign", &align), ("textsize", &size), ("text", &text)];
        if action.is_some() {
            attributes.push(("action", &answer));
        }
        page.add("label", &attributes);
    };
    say(-56.0, 47.0, "left", "4", &format!("Page {}/{}", film.page + 1, film.pages), None);
    say(56.0, 47.0, "right", "4", &format!("U+{first:04X}"), None);
    say(-10.0, -40.0, "center", "3", if film.paused { "$0f0Resume" } else { "Pause" }, Some(action::FILM_PAUSE));
    say(10.0, -40.0, "center", "3", "Stop", Some(action::FILM_STOP));
    let mut cell = |n: usize, text: &str| {
        let (column, row) = ((n % Film::COLUMNS) as f32, (n / Film::COLUMNS) as f32);
        let place = format!("{:.1} {:.1} 1", FIRST.0 + column * CELL.0, FIRST.1 - row * CELL.1);
        page.add("label", &[("posn", &place), ("sizen", &"5.2 5"), ("textsize", &"3"), ("text", &text)]);
    };
    // The same letter everywhere, for marks that need one to stand on.
    cell(0, "o");
    for (n, character) in film.characters.iter().enumerate() {
        cell(n + 1, &format!("o{character}"));
    }
    page.close("frame");
    page.finish()
}
