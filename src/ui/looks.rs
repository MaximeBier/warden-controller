//! The comparison block in several looks, for the master admin to try in the
//! game with `/look`. Goes away once one of them is chosen.

use super::{
    CompareLine, Comparison, Counter, Slot, action,
    classic::{RAISE, click_area},
    manialink::{Page, quad},
};
use crate::game::text;

pub const LOOKS: usize = 6;

const MESSAGE: &str = "TextRaceMessage";
/// The font of the race time.
const CHRONO: &str = "TextRaceChrono";

fn put(page: &mut Page, (x, y, z): (f32, f32, f32), width: f32, align: &str, (style, scale): (&str, f32), text: &str) {
    page.add(
        "label",
        &[
            ("posn", &format!("{x:.2} {y:.2} {z}")),
            // The game measures the room before it scales the text.
            ("sizen", &format!("{:.2} 3", width / scale)),
            ("scale", &scale),
            ("halign", &align),
            ("valign", &"center"),
            ("style", &style),
            ("text", &text),
        ],
    );
}

fn block(slot: Slot, raised: bool, draw: impl FnOnce(&mut Page)) -> String {
    let mut page = Page::new(slot);
    page.open("frame", &[("posn", &format!("0 {} 0", if raised { RAISE } else { 0.0 }))]);
    draw(&mut page);
    page.close("frame");
    page.finish()
}

pub fn counter(c: Counter) -> String {
    let total = c.total.map(|n| format!(" of {n}")).unwrap_or_default();
    block(Slot::Counter, c.raised, |page| {
        if c.look == 1 {
            quad(page, (-8.2, -35.5, 0.0), (16.4, 7.0), ("BgsPlayerCard", "BgCardSystem"), None);
            put(page, (-7.3, -37.1, 0.1), 8.0, "left", (MESSAGE, 0.42), "$s$fc0CHECKPOINT");
            put(page, (7.3, -37.1, 0.1), 6.5, "right", (MESSAGE, 0.5), &format!("$s$fff{}{total}", c.passed));
        } else {
            put(page, (0.0, -34.2, 0.1), 16.0, "center", (MESSAGE, 0.35), "$s$fc0CHECKPOINT");
            put(page, (0.0, -36.2, 0.1), 16.0, "center", (MESSAGE, 0.5), &format!("$s$fff{}{total}", c.passed));
        }
    })
}

pub fn compare(line: &CompareLine) -> String {
    let (gap, colour, chrono) = match line.comparison {
        Comparison::Unavailable => ("no checkpoint times".to_owned(), "$ccc", MESSAGE),
        Comparison::ToBeat(time) => (text::time(time), "$ff0", CHRONO),
        Comparison::Gap(gap) => (text::gap(gap.total), if gap.total > 0 { "$f44" } else { "$4bf" }, CHRONO),
    };
    let digits = |scale: f32| (chrono, if chrono == CHRONO { scale } else { 0.4 });
    let coloured = format!("$s{colour}{gap}");
    let reference = format!("$s$fffvs {}", line.reference);
    block(Slot::Compare, line.raised, |page| {
        match line.look {
            1 => {
                put(page, (-7.3, -40.3, 0.2), 6.0, "left", (MESSAGE, 0.5), &reference);
                put(page, (7.3, -40.3, 0.2), 8.3, "right", digits(0.5), &coloured);
            }
            2 => {
                let plain = format!("$000vs {}  {gap}", line.reference);
                for (x, y) in [(-0.12, 0.0), (0.12, 0.0), (0.0, 0.16), (0.0, -0.16), (0.16, -0.22)] {
                    put(page, (x, -40.4 + y, 0.1), 24.0, "center", (MESSAGE, 0.8), &plain);
                }
                put(page, (0.0, -40.4, 0.2), 24.0, "center", (MESSAGE, 0.8), &format!("{reference}  {coloured}"));
            }
            3 => {
                let width = 3.0 + 0.72 * (line.reference.len() + gap.len() + 5) as f32;
                let place = (-width / 2.0, -39.2, 0.0);
                quad(page, place, (width, 2.9), ("BgsPlayerCard", "BgRacePlayerName"), None);
                let text = format!("{reference}  {coloured}");
                put(page, (0.0, -40.6, 0.2), width - 1.0, "center", (MESSAGE, 0.55), &text);
            }
            4 => {
                put(page, (0.0, -38.6, 0.1), 16.0, "center", (MESSAGE, 0.42), &reference);
                put(page, (0.0, -41.0, 0.1), 16.0, "center", digits(0.55), &coloured);
            }
            5 => {
                put(page, (-0.9, -40.5, 0.1), 9.0, "right", (MESSAGE, 0.6), &reference);
                put(page, (0.4, -40.5, 0.1), 12.0, "left", digits(0.6), &coloured);
            }
            _ => {
                quad(page, (-8.2, -38.6, 0.0), (16.4, 3.6), ("BgsPlayerCard", "ProgressBar"), None);
                put(page, (-7.3, -40.4, 0.2), 6.0, "left", (MESSAGE, 0.5), &reference);
                put(page, (7.3, -40.4, 0.2), 8.3, "right", digits(0.45), &coloured);
            }
        }
        click_area(page, (-8.2, -38.3), (16.4, 4.2), action::COMPARE, "0000");
    })
}
