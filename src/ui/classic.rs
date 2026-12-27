//! The look players know from XAseco: same places, same styles of the game.

use super::{
    CompareLine, Comparison, Counter, GlobalScore, KarmaPanel, MapPanel, RecordList, RecordsPanel, Slot, Theme, View,
    VotePanel, Window, action,
    manialink::Page,
    manialink::{Label, label, quad},
};
use crate::game::{karma::STEPS, text};
use std::fmt::Display;

pub struct Classic;

impl Theme for Classic {
    fn name(&self) -> &'static str {
        "classic"
    }

    fn draw(&self, view: &View) -> String {
        match view {
            View::Window(w) => window(w),
            View::Counter(c) => counter(*c),
            View::Compare(line) => compare(line),
            View::Map(map) => current_map(map),
            View::Karma(k) => karma(*k),
            View::Game { map_box } => game(*map_box),
            View::Menu => menu(),
            View::Admin => admin(),
            View::Records(r) => records(r),
            View::Vote(v) => vote(v),
            View::Keys => keys(),
        }
    }
}

/// The cameras of the game start at -33.7, everything raised stays above.
const RAISE: f32 = 8.5;

/// Two centred lines without a background. The game highlights what can be
/// clicked, so only lines with an action have one.
fn two_lines(slot: Slot, y: f32, [small, big]: [(&str, Label); 2]) -> String {
    let mut page = Page::new(slot);
    page.open("frame", &[("posn", &format!("0 {y} 0"))]);
    label(&mut page, (0.0, 0.0, 0.1), 16.0, small.0, small.1);
    label(&mut page, (0.0, -1.9, 0.1), 16.0, big.0, big.1);
    page.close("frame");
    page.finish()
}

fn centred(scale: f32, colour: &'static str) -> Label {
    Label { align: "center", scale, colour, ..Label::default() }
}

fn counter(counter: Counter) -> String {
    let total = counter.total.map(|n| format!(" of $o{n}")).unwrap_or_default();
    let count = format!("$o{}$o{total}", counter.passed);
    two_lines(
        Slot::Counter,
        -34.2 + if counter.raised { RAISE } else { 0.0 },
        [("CHECKPOINT", centred(0.72, "fc0f")), (&count, centred(0.9, "ffff"))],
    )
}

fn compare(line: &CompareLine) -> String {
    let (gap, look) = match line.comparison {
        Comparison::Unavailable => ("$sno checkpoint times".to_owned(), centred(0.8, "cccf")),
        Comparison::ToBeat(time) => (format!("$s{}", text::time(time)), centred(1.1, "ff0f")),
        Comparison::Gap(gap) => {
            (format!("$s$o{}", text::gap(gap.total)), centred(1.1, if gap.total > 0 { "f00f" } else { "00ff" }))
        }
    };
    // A click opens the window.
    let click = |look: Label| Label { action: Some(action::COMPARE), ..look };
    let y = -38.7 + if line.raised { RAISE } else { 0.0 };
    let title = format!("$svs {}", line.reference);
    two_lines(Slot::Compare, y, [(&title, click(centred(0.8, "ffff"))), (&gap, click(look))])
}

fn records(panel: &RecordsPanel) -> String {
    let rows = [
        ("PB:", panel.personal, None),
        ("Local:", panel.local, Some(action::LOCAL_RECORDS)),
        ("Dedi:", panel.dedimania, Some(action::DEDIMANIA_RECORDS)),
        ("RPG:", panel.rpg, Some(action::RPG_RECORDS)),
    ];
    let mut page = Page::new(Slot::Records);
    page.open("frame", &[("posn", &"53.5 -32.7 0")]);
    let label = |page: &mut Page, x: f32, y: f32, align: &str, text: &str, action: Option<i64>| {
        let (pos, size) = (format!("{x} {y} 2"), format!("{} 2", if align == "right" { 4.5 } else { 4.9 }));
        let mut attributes: Vec<(&str, &dyn Display)> =
            vec![("posn", &pos), ("sizen", &size), ("halign", &align), ("valign", &"center"), ("text", &text)];
        if let Some(action) = &action {
            attributes.push(("action", action));
        }
        page.add("label", &attributes);
    };
    page.add("format", &[("textsize", &1), ("textcolor", &"dddf")]);
    for (i, (name, ..)) in rows.iter().enumerate() {
        label(&mut page, 4.5, row_y(i), "right", name, None);
    }
    page.add("format", &[("textsize", &1), ("textcolor", &"ffff")]);
    for (i, (_, time, action)) in rows.iter().enumerate() {
        let time = time.map_or_else(|| "   --.--".to_owned(), text::time);
        label(&mut page, 5.0, row_y(i), "left", &time, *action);
    }
    page.close("frame");
    record_list(&mut page, LOCALS_Y, &panel.locals);
    if let Some(list) = &panel.main {
        record_list(&mut page, MAIN_Y, list);
    }
    page.finish()
}

/// The dark background of XAseco, for the panels as well as the bars on them.
const PANEL: (&str, &str) = ("BgsPlayerCard", "BgCardSystem");
/// From top to bottom: map, previous and best time drawn by the game, ratings and records.
const MAP_Y: f32 = 48.0;
const KARMA_Y: f32 = 32.86;
const LOCALS_Y: f32 = 22.1;
const MAIN_Y: f32 = 0.7;
const LIST_HEIGHT: f32 = 21.0;
const PANEL_WIDTH: f32 = 15.5;

/// A panel on the right side of the screen, with its title bar.
fn side_panel(page: &mut Page, y: f32, height: f32, icon: (&str, &str), title: &str, action: i64) {
    page.open("frame", &[("posn", &format!("49.2 {y} 0"))]);
    quad(page, (0.0, 0.0, 0.0), (PANEL_WIDTH, height), PANEL, None);
    quad(page, (0.4, -0.36, 0.1), (PANEL_WIDTH - 0.8, 2.0), PANEL, Some(action));
    quad(page, (0.7, -0.2, 0.2), (1.9, 2.3), icon, None);
    label(page, (3.2, -1.36, 0.2), 11.8, title, Label::default());
}

/// Ten lines: the first three records, then those around the player.
fn record_list(page: &mut Page, y: f32, list: &RecordList) {
    side_panel(page, y, LIST_HEIGHT, ("Icons128x128_1", "Rankings"), &list.title, list.action);
    // The columns end with the last line: the rest of the panel stays dark.
    let filled = list.rows.len() as f32 * 1.8 + 0.3;
    for (x, width, colour) in [(0.4, 2.0, "aaa5"), (2.4, 3.65, "aaa3"), (6.05, PANEL_WIDTH - 6.45, "aaa1")] {
        page.add(
            "quad",
            &[("posn", &format!("{x} -2.6 0.02")), ("sizen", &format!("{width:.2} {filled:.1}")), ("bgcolor", &colour)],
        );
    }
    quad(page, (0.4, -2.6, 0.05), (PANEL_WIDTH - 0.8, 5.7), PANEL, None);
    if let Some(i) = list.rows.iter().position(|r| r.own) {
        let y = -2.7 - i as f32 * 1.8;
        if i >= 3 {
            quad(page, (0.4, y, 0.05), (PANEL_WIDTH - 0.8, 2.0), PANEL, None);
        }
        if list.rows[i].rank.is_some() {
            quad(page, (-1.9, y, 0.05), (2.0, 2.0), PANEL, None);
            quad(page, (-1.7, y - 0.2, 0.1), (1.6, 1.6), ("Icons64x64_1", "ArrowNext"), None);
        }
    }
    let own = list.rows.iter().find(|r| r.own).and_then(|r| r.rank);
    for (i, row) in list.rows.iter().enumerate() {
        let y = -3.6 - i as f32 * 1.8;
        let look = |align, colour| Label { align, colour, scale: 0.9, ..Label::default() };
        let colour = match row.rank {
            _ if row.own => "3f5f",
            Some(1..=3) => "ff0f",
            // Better than the player, then worse.
            Some(rank) if own.is_none_or(|own| rank < own) => "f00f",
            _ => "cccf",
        };
        let rank = row.rank.map_or_else(|| "--".to_owned(), |rank| format!("{rank}."));
        let time = row.time.map_or_else(|| "--".to_owned(), text::time);
        label(page, (2.3, y, 0.2), 1.9, &rank, look("right", "ffff"));
        label(page, (5.9, y, 0.2), 3.8, &time, look("right", colour));
        label(page, (6.1, y, 0.2), 9.8, &row.name, look("left", "ffff"));
    }
    page.close("frame");
}

fn current_map(map: &MapPanel) -> String {
    let mut page = Page::new(Slot::Map);
    side_panel(&mut page, MAP_Y, 8.6, ("Icons128x128_1", "Challenge"), "Current Track", action::MAP);
    label(&mut page, (1.0, -3.55, 0.2), 13.6, &map.name, Label::default());
    label(&mut page, (1.0, -5.3, 0.2), 13.6, &format!("by {}", map.author), Label { scale: 0.9, ..Label::default() });
    if let Some(time) = map.author_time {
        quad(&mut page, (0.8, -6.2, 0.2), (1.6, 1.9), ("BgRaceScore2", "ScoreReplay"), None);
        label(&mut page, (2.7, -7.2, 0.2), 5.0, &text::time(time), Label { scale: 0.82, ..Label::default() });
    }
    page.close("frame");
    page.finish()
}

fn votes_text(votes: usize) -> String {
    format!("{votes} {}", if votes == 1 { "vote" } else { "votes" })
}

/// `LOCAL 76` with the number of votes below, next to a thin line.
fn karma_score(page: &mut Page, x: f32, name: &str, karma: Option<usize>, votes: &str) {
    let colour = match karma {
        None => "ffff",
        Some(0..=30) => "f00f",
        Some(31..=60) => "ff0f",
        Some(_) => "0f0f",
    };
    let value = karma.map_or_else(|| "--".to_owned(), |k| k.to_string());
    let line = format!("{x} -5.4 0.2");
    page.add("quad", &[("posn", &line), ("sizen", &"0.1 2.85"), ("bgcolor", &"fff5")]);
    label(page, (x + 0.3, -5.95, 0.2), 3.0, name, Label { scale: 0.65, ..Label::default() });
    label(page, (x + 3.6, -5.95, 0.2), 3.0, &format!("$o{value}"), Label { scale: 0.9, colour, ..Label::default() });
    label(page, (x + 0.3, -7.3, 0.2), 6.6, votes, Label { scale: 0.85, colour: "0f3f", ..Label::default() });
}

/// Pictures of ManiaKarma, read by the game of each player like on other servers.
const CUPS: &str = "http://maniacdn.net/undef.de/xaseco1/mania-karma/cup_";
const CUP_OFFSETS: [f32; 10] = [0.8, 0.85, 0.85, 0.875, 0.9, 0.925, 0.95, 0.975, 1.0, 1.025];

/// The widget of ManiaKarma: ten cups, the karma and six buttons.
fn karma(panel: KarmaPanel) -> String {
    let mut page = Page::new(Slot::Karma);
    side_panel(&mut page, KARMA_Y, 10.7, ("Icons64x64_1", "ToolLeague1"), "ManiaKarma", action::KARMA);
    // The bar follows all servers together, when this one shares its ratings.
    let global = match panel.global {
        Some(GlobalScore::Known { karma, votes }) => (votes > 0).then_some(karma),
        Some(_) | None => panel.karma,
    };
    let won = global.unwrap_or(0) / 10;
    for (i, offset) in CUP_OFFSETS.into_iter().enumerate() {
        // Each one a little larger than the one before, and in front of it.
        let growth = i as f32 / 10.0 * offset;
        let position = format!("{:.2} -4.95 0.{}", 2.23 + offset * i as f32, 20 + i);
        let size = format!("{:.2} {:.2}", 1.1 + growth, 1.5 + growth);
        let image = format!("{CUPS}{}.png", if i < won { "gold" } else { "silver" });
        page.add("quad", &[("posn", &position), ("sizen", &size), ("valign", &"bottom"), ("image", &image)]);
    }
    match panel.global {
        None => karma_score(&mut page, 2.1, "LOCAL", panel.karma, &votes_text(panel.votes)),
        Some(global) => {
            let (karma, votes) = match global {
                GlobalScore::Loading => (None, "Loading...".to_owned()),
                GlobalScore::Unavailable => (None, "Unavailable".to_owned()),
                GlobalScore::Known { karma, votes } => ((votes > 0).then_some(karma), votes_text(votes)),
            };
            karma_score(&mut page, 2.1, "GLOBAL", karma, &votes);
            karma_score(&mut page, 8.75, "LOCAL", panel.karma, &votes_text(panel.votes));
        }
    }
    for (i, (value, text, ..)) in STEPS.into_iter().enumerate() {
        let x = 1.83 + 2.0 * i as f32;
        let (free, text_colour) = if value > 0 { ("dfdf", "070f") } else { ("fddf", "700f") };
        let own = panel.own == Some(value);
        let background = match (own, panel.locked) {
            (true, _) => "9cff",
            (_, true) => "f70f",
            _ => free,
        };
        // The game highlights this kind of label under the mouse.
        let (position, vote) = (format!("{x:.2} -8.55 0.3"), action::KARMA_VOTES.start() + i as i64);
        page.add(
            "label",
            &[
                ("posn", &position),
                ("sizen", &"1.8 1.4"),
                ("focusareacolor1", &background),
                ("focusareacolor2", &if own || panel.locked { background } else { "ffff" }),
                ("action", &vote),
                ("text", &" "),
            ],
        );
        let look = Label { align: "center", scale: 0.8, colour: text_colour, ..Label::default() };
        label(&mut page, (x + 0.9, -9.25, 0.4), 1.8, text, look);
    }
    page.close("frame");
    page.finish()
}

fn menu() -> String {
    let mut page = Page::new(Slot::Menu);
    page.open("frame", &[("posn", &"-49.7 47.7 0")]);
    quad(&mut page, (0.0, 0.0, 0.0), (7.7, 2.1), PANEL, Some(action::MENU));
    quad(&mut page, (0.8, -0.1, 0.1), (1.7, 1.9), ("Icons128x128_1", "United"), None);
    label(&mut page, (2.9, -1.05, 0.1), 4.4, "$sMenu", Label::default());
    page.close("frame");
    page.finish()
}

fn row_y(i: usize) -> f32 {
    // Tenths avoid float noise such as -4.3999996 in the page.
    -((8 + 18 * i) as f32) / 10.0
}

fn vote(panel: &VotePanel) -> String {
    let mut page = Page::new(Slot::Vote);
    let yes = format!("$0f0Yes - F5  $fff{}/{}", panel.yes, panel.needed);
    let buttons = [("-56.8", yes.as_str(), action::VOTE_YES, 1), ("-46", "$f00No - F6", action::VOTE_NO, 2)];
    for (x, label, action, key) in buttons {
        page.open("frame", &[("posn", &format!("{x} -45.6 0"))])
            .add(
                "quad",
                &[
                    ("sizen", &"10 2.5"),
                    ("halign", &"center"),
                    ("style", &"Bgs1InRace"),
                    ("substyle", &"BgButtonSmall"),
                    ("action", &action),
                    ("actionkey", &key),
                ],
            )
            .add(
                "label",
                &[
                    ("posn", &"0 -0.3 2"),
                    ("sizen", &"9 1.5"),
                    ("halign", &"center"),
                    ("style", &"TextButtonSmall"),
                    ("text", &label),
                ],
            )
            .close("frame");
    }
    page.finish()
}

fn admin() -> String {
    let buttons = [
        ("1 -0.4 2", "1.7 1.7", "ClipRewind", action::ADMIN_PREVIOUS),
        ("4 -0.4 2", "1.7 1.8", "Refresh", action::ADMIN_REPLAY),
        ("7 -0.4 2", "1.7 1.7", "ClipPlay", action::ADMIN_NEXT),
        ("10 0.1 2", "2.1 2.8", "ArrowGreen", action::ADMIN_PASS),
        ("13 0.1 2", "2.1 2.8", "ArrowRed", action::ADMIN_CANCEL),
        ("16.1 -0.2 2", "1.8 2.1", "Buddy", action::ADMIN_PLAYERS),
    ];
    let mut page = Page::new(Slot::Admin);
    page.open("frame", &[("posn", &"-33.5 -45.6 0")]);
    page.add("quad", &[("sizen", &"18.8 2.5"), ("style", &"Bgs1InRace"), ("substyle", &"NavButton")]);
    for (pos, size, icon, action) in buttons {
        page.add(
            "quad",
            &[("posn", &pos), ("sizen", &size), ("style", &"Icons64x64_1"), ("substyle", &icon), ("action", &action)],
        );
    }
    page.close("frame");
    page.finish()
}

/// Not a panel: tells the game which of its own boxes to draw.
fn game(map_box: bool) -> String {
    let visible = |name: &str, on: bool| format!("<{name} visible=\"{on}\"/>");
    let mut out = String::from("<manialinks><manialink id=\"0\"><line></line></manialink><custom_ui>");
    out += &visible("challenge_info", map_box);
    for name in ["net_infos", "chat", "checkpoint_list", "round_scores", "scoretable"] {
        out += &visible(name, true);
    }
    out + "</custom_ui></manialinks>"
}

/// Off screen, only there to catch F7.
fn keys() -> String {
    let mut page = Page::new(Slot::Keys);
    page.add(
        "quad",
        &[
            ("posn", &"70 70 1"),
            ("sizen", &"1 1"),
            ("style", &"Bgs1InRace"),
            ("substyle", &"BgButtonSmall"),
            ("action", &action::TOGGLE_PANELS),
            ("actionkey", &3),
        ],
    );
    page.finish()
}

const HEADER: f32 = 0.07;
const LINE: f32 = 0.04;

/// Windows use the old relative units of the game, like XAseco, where x grows
/// to the left.
fn window(w: &Window) -> String {
    let tabs = usize::from(!w.tabs.is_empty());
    let above = tabs + usize::from(!w.heading.is_empty());
    let body = (w.rows.len().max(w.lines) + above) as f32 * LINE;
    let width = w.width;
    let half = width / 2.0;
    let mut page = Page::new(Slot::Window);
    let text_style = "TextTitle3";

    page.open("frame", &[("pos", &format!("{half} 0.47 0"))])
        .add(
            "quad",
            &[
                ("size", &format!("{width} {:.3}", 0.11 + HEADER + body)),
                ("style", &"Bgs1InRace"),
                ("substyle", &"BgWindow1"),
            ],
        )
        .add(
            "quad",
            &[
                ("pos", &format!("-{half} -0.01 -0.1")),
                ("size", &format!("{:.3} {HEADER}", width - 0.02)),
                ("halign", &"center"),
                ("style", &"Bgs1InRace"),
                ("substyle", &"BgTitle2"),
            ],
        )
        .add(
            "quad",
            &[
                ("pos", &"-0.055 -0.045 -0.2"),
                ("size", &format!("{HEADER} {HEADER}")),
                ("halign", &"center"),
                ("valign", &"center"),
                ("style", &w.icon.0),
                ("substyle", &w.icon.1),
            ],
        )
        .add(
            "label",
            &[
                ("pos", &"-0.10 -0.025 -0.2"),
                ("size", &format!("{:.3} {HEADER}", width - 0.27)),
                ("halign", &"left"),
                ("style", &"TextTitle2"),
                ("text", &w.title),
            ],
        );
    if w.pages > 1 {
        page.add(
            "label",
            &[
                ("pos", &format!("-{:.3} -0.028 -0.2", width - 0.03)),
                ("size", &format!("0.12 {HEADER}")),
                ("halign", &"right"),
                ("style", &"TextTitle2"),
                ("text", &format!("$n({}/{})", w.page + 1, w.pages)),
            ],
        );
    }
    page.add(
        "quad",
        &[
            ("pos", &format!("-{half} -{:.3} -0.1", 0.02 + HEADER)),
            ("size", &format!("{:.3} {:.3}", width - 0.02, 0.02 + body)),
            ("halign", &"center"),
            ("style", &"Bgs1InRace"),
            ("substyle", &"BgList"),
        ],
    );

    let total: f32 = w.columns.iter().sum::<f32>().max(0.001);
    let tab = width / w.tabs.len().max(1) as f32;
    for (i, choice) in w.tabs.iter().enumerate() {
        let (x, y) = (i as f32 * tab, HEADER + LINE);
        page.add(
            "quad",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.15", 0.015 + x, y - 0.013)),
                ("size", &format!("{:.3} {:.3}", tab - 0.03, LINE + 0.005)),
                ("style", &"Bgs1InRace"),
                ("substyle", &"NavButton"),
                ("action", &choice.action),
            ],
        )
        .add(
            "label",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, y - 0.008)),
                ("size", &format!("{:.3} {:.3}", tab - 0.05, LINE + 0.02)),
                ("style", &text_style),
                ("text", &format!("{}{}", if choice.selected { "$ff0" } else { "" }, choice.text)),
            ],
        );
    }
    let mut x = 0.0;
    for (name, column) in w.heading.iter().zip(&w.columns) {
        let column_width = column / total * width;
        page.add(
            "label",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, HEADER + (tabs + 1) as f32 * LINE - 0.008)),
                ("size", &format!("{:.3} {:.3}", column_width - 0.01, LINE + 0.02)),
                ("style", &text_style),
                ("text", name),
            ],
        );
        x += column_width;
    }
    for (n, row) in w.rows.iter().enumerate() {
        let y = HEADER + (above + n + 1) as f32 * LINE;
        let mut x = 0.0;
        for (i, cell) in row.iter().enumerate() {
            let cell_width = if row.len() == 1 { width } else { w.columns.get(i).map_or(0.1, |c| c / total * width) };
            if let Some(action) = &cell.action {
                page.add(
                    "quad",
                    &[
                        ("pos", &format!("-{:.3} -{:.3} -0.15", 0.015 + x, y - 0.013)),
                        ("size", &format!("{:.3} {:.3}", cell_width - 0.03, LINE + 0.005)),
                        ("halign", &"left"),
                        ("style", &"Bgs1InRace"),
                        ("substyle", &"NavButton"),
                        ("action", action),
                    ],
                );
            }
            page.add(
                "label",
                &[
                    ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, y - 0.008)),
                    (
                        "size",
                        &format!(
                            "{:.3} {:.3}",
                            cell_width - if w.heading.is_empty() { 0.05 } else { 0.01 },
                            LINE + 0.02
                        ),
                    ),
                    ("halign", &"left"),
                    ("style", &text_style),
                    ("text", &cell.text),
                ],
            );
            x += cell_width;
        }
    }

    let y = 0.04 + HEADER + body;
    let mut button = |x: f32, y: f32, size: f32, icon: &str, action: Option<i64>| {
        let (pos, size) = (format!("-{x:.3} -{y:.3} -0.2"), format!("{size} {size}"));
        let mut attributes: Vec<(&str, &dyn Display)> = vec![
            ("pos", &pos),
            ("size", &size),
            ("halign", &"center"),
            ("style", &"Icons64x64_1"),
            ("substyle", &icon),
        ];
        if let Some(action) = &action {
            attributes.push(("action", action));
        }
        page.add("quad", &attributes);
    };
    // A star where an arrow leads nowhere.
    let arrows = [
        (0.04, "ArrowFirst", action::FIRST_PAGE, w.page > 0),
        (width * 0.25, "ArrowPrev", action::PREVIOUS_PAGE, w.page > 0),
        (width * 0.75, "ArrowNext", action::NEXT_PAGE, w.page + 1 < w.pages),
        (width - 0.04, "ArrowLast", action::LAST_PAGE, w.page + 1 < w.pages),
    ];
    if w.pages > 1 {
        for (x, icon, action, on) in arrows {
            button(x, y + 0.005, 0.055, if on { icon } else { "StarGold" }, on.then_some(action));
        }
    }
    button(half, y, 0.06, "Close", Some(action::CLOSE));
    page.close("frame");
    page.finish()
}

#[cfg(test)]
mod tests {
    use super::super::{Cell, Gap, RecordList, RecordRow, Screens};
    use super::*;

    /// Reads the page like the game would, to catch broken markup.
    fn check(xml: &str) {
        let mut reader = quick_xml::Reader::from_str(xml);
        loop {
            match reader.read_event().unwrap_or_else(|e| panic!("{e}: {xml}")) {
                quick_xml::events::Event::Eof => break,
                quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                    for a in e.attributes() {
                        a.unwrap().unescape_value().unwrap();
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn every_view_is_well_formed() {
        let cell = |text: &str, action| Cell { text: text.into(), action };
        let list = |title: &str| RecordList {
            title: title.into(),
            action: 8,
            rows: [Some(1), Some(5), None]
                .map(|rank| RecordRow { rank, time: rank.map(|_| 1), name: "<&>".into(), own: rank.is_none() })
                .into(),
        };
        let run = |comparison| View::Compare(CompareLine { reference: "RPG 51".into(), comparison, raised: true });
        for page in [0, 1, 2] {
            let views = [
                View::Admin,
                View::Menu,
                View::Karma(KarmaPanel { karma: Some(76), votes: 5, global: None, own: Some(2), locked: false }),
                View::Karma(KarmaPanel {
                    karma: None,
                    votes: 0,
                    global: Some(GlobalScore::Loading),
                    own: None,
                    locked: true,
                }),
                View::Map(MapPanel { name: "<a>".into(), author: "b&c".into(), author_time: Some(1) }),
                View::Keys,
                View::Game { map_box: false },
                View::Records(RecordsPanel { personal: Some(61_230), ..Default::default() }),
                View::Records(RecordsPanel {
                    main: Some(list("RPG & co")),
                    locals: list("Local"),
                    ..Default::default()
                }),
                View::Counter(Counter { passed: 0, total: None, raised: false }),
                View::Counter(Counter { passed: 2, total: Some(9), raised: true }),
                run(Comparison::Unavailable),
                run(Comparison::ToBeat(1)),
                run(Comparison::Gap(Gap { total: 61_000, section: -10 })),
                View::Vote(VotePanel { yes: 1, needed: 2 }),
                View::Window(Window {
                    title: "A & \"B\" <c>".into(),
                    icon: ("BgRaceScore2", "Podium"),
                    width: 1.22,
                    lines: 4,
                    columns: vec![0.2, 0.8],
                    heading: vec!["CP".into(), "Me & you".into()],
                    tabs: vec![super::super::Tab { text: "<Off>".into(), action: 10_002, selected: page == 1 }],
                    rows: vec![
                        vec![cell("$f00<&\">", None), cell("x", Some(10_001))],
                        vec![cell("whole", None)],
                        vec![],
                    ],
                    page,
                    pages: 3,
                }),
            ];
            for theme in super::super::THEMES {
                views.iter().for_each(|v| check(&theme.draw(v)));
            }
        }
    }

    #[test]
    fn panels_are_sent_once() {
        let mut screens = Screens::default();
        let panel = |time| View::Records(RecordsPanel { local: Some(time), ..Default::default() });
        assert!(screens.show("a", "classic", &panel(1000)).is_some());
        assert!(screens.show("a", "classic", &panel(1000)).is_none());
        assert!(screens.show("b", "classic", &panel(1000)).is_some());
        assert!(screens.show("a", "unknown theme", &panel(2000)).unwrap().contains("2.00"));
        assert!(screens.hide("a", Slot::Vote).is_none());
        assert!(screens.hide("a", Slot::Records).is_some());
        screens.forget("b");
        assert!(screens.show("b", "classic", &panel(1000)).is_some());
    }
}
