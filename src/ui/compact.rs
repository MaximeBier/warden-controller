//! One panel for all records, windows with tight rows. Positions are in the
//! units of the game: the screen goes from -64 to 64 and from -48 to 48.

use super::{
    CompareLine, Comparison, Counter, RecordsPanel, Slot, Theme, View, Window, action,
    classic::Classic,
    manialink::{Label, Page, label, quad},
};
use crate::game::text;

pub struct Compact;

impl Theme for Compact {
    fn name(&self) -> &'static str {
        "compact"
    }

    fn draw(&'static self, view: &View) -> String {
        match view {
            View::Window(w) => window(w),
            View::Counter(c) => counter(*c),
            View::Compare(line) => compare(line),
            View::Records(r) => records(r),
            View::Times(_) | View::Secrecs => Page::new(view.slot()).finish(),
            View::Door(_)
            | View::Map(_)
            | View::Game { .. }
            | View::Karma(_)
            | View::Menu(_)
            | View::Admin(_)
            | View::Vote(_)
            | View::Tiles(_)
            | View::Clock(_)
            | View::ServerName(_)
            | View::Live(_)
            | View::Sectors(_)
            | View::Servers(_)
            | View::Editor(_)
            | View::Grid
            | View::Image(_)
            | View::Pictures
            | View::TimeLeft(_)
            | View::Film(_)
            | View::Keys => Classic.draw(view),
        }
    }
}

const PANEL: (&str, &str) = ("BgsPlayerCard", "BgRacePlayerName");
const TITLE: (&str, &str) = ("BgsPlayerCard", "ProgressBar");
const OWN: (&str, &str) = ("BgsPlayerCard", "BgActivePlayerName");
const BUTTON: (&str, &str) = ("Bgs1InRace", "NavButton");
const BUTTON_ON: (&str, &str) = ("Bgs1InRace", "NavButtonBlink");

const GREY: &str = "cccf";
const YELLOW: &str = "ff0f";
const GREEN: &str = "3f5f";
const GOLD: &str = "fc0f";

/// Right above the race time.
fn counter(counter: Counter) -> String {
    let mut page = Page::new(Slot::Counter);
    page.open("frame", &[("posn", &format!("-3.2 {} 0", if counter.raised { -30.8 } else { -39.5 }))]);
    quad(&mut page, (0.0, 0.0, 0.0), (6.4, 2.8), PANEL, None);
    let total = counter.total.map(|n| format!("/{n}")).unwrap_or_default();
    let look = Label { align: "center", ..Label::default() };
    label(&mut page, (3.2, -1.45, 0.1), 5.6, &format!("$s$o{}$o{total}", counter.passed), look);
    page.close("frame");
    page.finish()
}

/// Above the counter: total gap, gap of the last section when asked for, reference.
fn compare(line: &CompareLine) -> String {
    let mut page = Page::new(Slot::Compare);
    page.open("frame", &[("posn", &format!("-8 {} 0", if line.raised { -27.7 } else { -36.4 }))]);
    quad(&mut page, (0.0, 0.0, 0.0), (16.0, 2.8), PANEL, Some(action::COMPARE));
    let mut put = |x: f32, width: f32, text: &str, look: Label| {
        label(&mut page, (x, -1.45, 0.1), width, &format!("$s{text}"), look);
    };
    let left = || Label { scale: 0.85, colour: "cccf", ..Label::default() };
    let right = |scale, colour| Label { align: "right", scale, colour, ..Label::default() };
    let side = |ms: i64| if ms > 0 { "f76f" } else { "6bff" };
    match line.comparison {
        Comparison::Loading => put(0.8, 9.0, "loading...", left()),
        Comparison::Unavailable => put(0.8, 9.0, "no checkpoint times", left()),
        Comparison::ToBeat(time) => {
            put(0.8, 3.5, "To beat", left());
            put(10.0, 5.0, &text::time(time), right(1.0, "ff0f"));
        }
        Comparison::Gap(gap) => {
            // On different routes, there is nothing to compare.
            let look = |ms: Option<i64>| ms.map_or(("?".to_owned(), "cccf"), |ms| (text::gap(ms), side(ms)));
            let (total, colour) = look(gap.total);
            put(6.4, 5.4, &format!("$o{total}"), Label { size: 2, ..right(0.9, colour) });
            if line.with_section {
                let (section, colour) = look(gap.section);
                put(10.4, 3.6, &section, right(0.95, colour));
            }
        }
    }
    put(15.2, 3.7, &line.reference, right(0.95, "ffff"));
    page.close("frame");
    page.finish()
}

const WIDTH: f32 = 15.5;
const ROW: f32 = 1.8;

fn records(panel: &RecordsPanel) -> String {
    let mut page = Page::new(panel.panel.slots()[0]);
    if panel.list.rows.is_empty() {
        return page.finish();
    }
    let mut body = Page::part();
    let mut y = 0.0;
    for list in [&panel.list] {
        quad(&mut body, (0.4, y - 0.36, 0.1), (WIDTH - 0.4, 2.0), TITLE, Some(list.action));
        label(&mut body, (1.1, y - 1.36, 0.2), 13.5, &list.title, Label::default());
        y -= 3.6;
        let mut previous = 0;
        for row in &list.rows {
            let (Some(rank), Some(time)) = (row.rank, row.time) else { continue };
            if rank > previous + 1 {
                // Some ranks are left out here.
                body.add(
                    "quad",
                    &[
                        ("posn", &format!("0.6 {:.2} 0.15", y + 0.78)),
                        ("sizen", &format!("{:.1} 0.09", WIDTH - 1.2)),
                        ("bgcolor", &"fff5"),
                    ],
                );
                y -= 0.25;
            }
            previous = rank;
            if row.own {
                quad(&mut body, (0.3, y + 0.9, 0.12), (WIDTH - 0.3, ROW), OWN, None);
            }
            let colour = match rank {
                _ if row.own => GREEN,
                1..=3 => YELLOW,
                _ => "ffff",
            };
            let look =
                Label { align: "right", scale: 0.85, colour: if row.own { "ffff" } else { GREY }, ..Label::default() };
            label(&mut body, (2.3, y, 0.2), 1.7, &rank.to_string(), look);
            let look = Label { align: "right", scale: 0.9, colour, ..Label::default() };
            label(&mut body, (6.7, y, 0.2), 4.0, &text::time(time), look);
            label(&mut body, (7.2, y, 0.2), WIDTH - 8.1, &row.name, Label { scale: 0.9, ..Label::default() });
            y -= ROW;
        }
        y += 0.9;
    }
    page.open("frame", &[("posn", &"49.2 22.1 0")]);
    quad(&mut page, (0.0, 0.0, 0.0), (WIDTH, 0.6 - y), PANEL, None);
    page.append(body).close("frame");
    page.finish()
}

fn window(w: &Window) -> String {
    const WIDTH: f32 = 81.0;
    const ROW: f32 = 2.4;
    let tabs = if w.bars.is_empty() { 0.0 } else { 3.2 };
    let heading = if w.heading.is_empty() { 0.0 } else { 2.6 };
    let body = tabs + heading + w.rows.len() as f32 * ROW + 1.0;
    let height = 11.4 + body;
    let mut page = Page::new(Slot::Window);
    page.open("frame", &[("posn", &format!("{} {:.2} 20", -WIDTH / 2.0, height / 2.0 + 3.0))]);
    quad(&mut page, (0.0, 0.0, 0.0), (WIDTH, height), ("Bgs1InRace", "BgWindow1"), None);
    quad(&mut page, (0.8, -0.9, 0.1), (WIDTH - 1.6, 5.0), ("Bgs1InRace", "BgTitle2"), None);
    let (icon, back) = (super::classic::window_icon(w), w.back.then_some(action::BACK));
    quad(&mut page, (1.7, -1.4, 0.2), (4.2, 3.8), icon, back);
    label(&mut page, (6.8, -3.3, 0.2), 60.0, &w.title, Label { size: 3, ..Label::default() });
    if w.pages > 1 {
        let number = format!("{}/{}", w.page + 1, w.pages);
        label(
            &mut page,
            (WIDTH - 2.0, -3.3, 0.2),
            10.0,
            &number,
            Label { align: "right", size: 2, ..Label::default() },
        );
    }
    quad(&mut page, (0.8, -6.6, 0.1), (WIDTH - 1.6, body), ("Bgs1InRace", "BgList"), None);

    let step = (WIDTH - 3.4) / w.tabs().count().max(1) as f32;
    let step = step.min(13.0);
    for (i, tab) in w.tabs().enumerate() {
        button(&mut page, 1.7 + i as f32 * step, -8.4, step - 0.4, &tab.text, tab.action, tab.selected);
    }
    let total: f32 = w.columns.iter().sum::<f32>().max(0.001);
    let widths: Vec<f32> = w.columns.iter().map(|c| c / total * (WIDTH - 4.0)).collect();
    let mut y = -7.8 - tabs;
    let mut x = 2.2;
    for (name, width) in w.heading.iter().zip(&widths) {
        label(
            &mut page,
            (x, y, 0.2),
            width - 0.6,
            name,
            Label { size: 2, scale: 0.8, colour: GOLD, ..Label::default() },
        );
        x += width;
    }
    y -= heading;
    for (n, row) in w.rows.iter().enumerate() {
        if n % 2 == 0 && !row.is_empty() {
            page.add(
                "quad",
                &[
                    ("posn", &format!("1.4 {:.2} 0.15", y + ROW / 2.0)),
                    ("sizen", &format!("{} {ROW}", WIDTH - 2.8)),
                    ("bgcolor", &"0003"),
                ],
            );
        }
        let mut x = 2.2;
        for (i, cell) in row.iter().enumerate() {
            let width = if row.len() == 1 { WIDTH - 4.0 } else { widths.get(i).copied().unwrap_or(8.0) };
            match cell.action {
                Some(action) => button(&mut page, x - 0.4, y, width - 0.4, &cell.text, action, false),
                None => {
                    label(
                        &mut page,
                        (x, y, 0.2),
                        width - 0.6,
                        &cell.text,
                        Label { size: 2, scale: 0.85, ..Label::default() },
                    );
                }
            }
            x += width;
        }
        y -= ROW;
    }

    let mut arrow = |x: f32, icon: &str, action: i64| {
        quad(&mut page, (x, 4.3 - height, 0.2), (3.4, 3.6), ("Icons64x64_1", icon), Some(action));
    };
    arrow(WIDTH / 2.0 - 1.7, "Close", action::CLOSE);
    if w.page > 0 {
        arrow(1.2, "ArrowFirst", action::FIRST_PAGE);
        arrow(18.5, "ArrowPrev", action::PREVIOUS_PAGE);
    }
    if w.page + 1 < w.pages {
        arrow(58.3, "ArrowNext", action::NEXT_PAGE);
        arrow(76.4, "ArrowLast", action::LAST_PAGE);
    }
    page.close("frame");
    page.finish()
}

/// `y` is the middle of the button.
fn button(page: &mut Page, x: f32, y: f32, width: f32, text: &str, action: i64, on: bool) {
    quad(page, (x, y + 1.15, 0.2), (width, 2.3), if on { BUTTON_ON } else { BUTTON }, Some(action));
    label(
        page,
        (x + 0.7, y, 0.3),
        width - 1.2,
        text,
        Label { colour: if on { "000f" } else { "ffff" }, ..Label::default() },
    );
}
