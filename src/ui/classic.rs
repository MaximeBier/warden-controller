//! The look players know from XAseco: same places, same styles of the game.

use super::{
    CompareLine, Comparison, Counter, RecordsPanel, Slot, Theme, View, VotePanel, Window, action,
    manialink::Page,
    manialink::{Label, label},
};
use crate::game::text;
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
            View::Admin => admin(),
            View::Records(r) => records(r),
            View::Vote(v) => vote(v),
            View::Keys => keys(),
        }
    }
}

/// Two centred lines without a background, clickable like any label.
fn two_lines(slot: Slot, y: f32, [small, big]: [(&str, Label); 2]) -> String {
    let mut page = Page::new(slot);
    page.open("frame", &[("posn", &format!("0 {y} 0"))]);
    label(&mut page, (0.0, 0.0, 0.1), 16.0, small.0, Label { action: Some(action::COMPARE), ..small.1 });
    label(&mut page, (0.0, -1.6, 0.1), 16.0, big.0, Label { action: Some(action::COMPARE), ..big.1 });
    page.close("frame");
    page.finish()
}

fn centred(scale: f32, colour: &'static str) -> Label {
    Label { align: "center", scale, colour, ..Label::default() }
}

fn counter(counter: Counter) -> String {
    let total = counter.total.map(|n| format!(" of $o{n}")).unwrap_or_default();
    let count = format!("$o{}$o{total}", counter.passed);
    two_lines(Slot::Counter, -35.2, [("CHECKPOINT", centred(0.72, "fc0f")), (&count, centred(0.9, "ffff"))])
}

fn compare(line: &CompareLine) -> String {
    let (gap, look) = match line.comparison {
        Comparison::Unavailable => ("$sno checkpoint times".to_owned(), centred(0.8, "cccf")),
        Comparison::ToBeat(time) => (format!("$s{}", text::time(time)), centred(1.1, "ff0f")),
        Comparison::Gap(gap) => {
            (format!("$s$o{}", text::gap(gap.total)), centred(1.1, if gap.total > 0 { "f00f" } else { "00ff" }))
        }
    };
    two_lines(Slot::Compare, -39.0, [(&format!("$svs {}", line.reference), centred(0.8, "ffff")), (&gap, look)])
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
        let (pos, size) = (format!("{x} {y} 2"), format!("{} 2", if align == "right" { 4.5 } else { 6.5 }));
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
const WIDTH: f32 = 1.0;

/// Windows use the old relative units of the game, like XAseco, where x grows
/// to the left.
fn window(w: &Window) -> String {
    let tabs = usize::from(!w.tabs.is_empty());
    let above = tabs + usize::from(!w.heading.is_empty());
    let body = (w.rows.len() + above) as f32 * LINE;
    let half = WIDTH / 2.0;
    let mut page = Page::new(Slot::Window);
    let text_style = "TextTitle3";

    page.open("frame", &[("pos", &format!("{half} 0.47 0"))])
        .add(
            "quad",
            &[
                ("size", &format!("{WIDTH} {:.3}", 0.11 + HEADER + body)),
                ("style", &"Bgs1"),
                ("substyle", &"BgWindow3"),
            ],
        )
        .add(
            "quad",
            &[
                ("pos", &format!("-{half} -0.01 -0.1")),
                ("size", &format!("{:.3} {HEADER}", WIDTH - 0.02)),
                ("halign", &"center"),
                ("style", &"BgsPlayerCard"),
                ("substyle", &"BgPlayerName"),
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
                ("size", &format!("{:.3} {HEADER}", WIDTH - 0.27)),
                ("halign", &"left"),
                ("style", &"TextTitle2"),
                ("text", &w.title),
            ],
        );
    if w.pages > 1 {
        page.add(
            "label",
            &[
                ("pos", &format!("-{:.3} -0.028 -0.2", WIDTH - 0.03)),
                ("size", &format!("0.12 {HEADER}")),
                ("halign", &"right"),
                ("style", &"TextTitle2"),
                ("text", &format!("{}/{}", w.page + 1, w.pages)),
            ],
        );
    }
    page.add(
        "quad",
        &[
            ("pos", &format!("-{half} -{:.3} -0.1", 0.02 + HEADER)),
            ("size", &format!("{:.3} {:.3}", WIDTH - 0.02, 0.02 + body)),
            ("halign", &"center"),
            ("style", &"BgsPlayerCard"),
            ("substyle", &"BgActivePlayerName"),
        ],
    );

    let total: f32 = w.columns.iter().sum::<f32>().max(0.001);
    let tab = WIDTH / w.tabs.len().max(1) as f32;
    for (i, choice) in w.tabs.iter().enumerate() {
        let (x, y) = (i as f32 * tab, HEADER + LINE);
        page.add(
            "quad",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.15", 0.015 + x, y - 0.013)),
                ("size", &format!("{:.3} {:.3}", tab - 0.03, LINE + 0.005)),
                ("style", &"Bgs1InRace"),
                ("substyle", &(if choice.selected { "NavButtonBlink" } else { "NavButton" })),
                ("action", &choice.action),
            ],
        )
        .add(
            "label",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, y - 0.008)),
                ("size", &format!("{:.3} {:.3}", tab - 0.05, LINE + 0.02)),
                ("style", &text_style),
                ("text", &choice.text),
            ],
        );
    }
    let mut x = 0.0;
    for (name, column) in w.heading.iter().zip(&w.columns) {
        let width = column / total * WIDTH;
        page.add(
            "label",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, HEADER + (tabs + 1) as f32 * LINE - 0.008)),
                ("size", &format!("{:.3} {:.3}", width - 0.01, LINE + 0.02)),
                ("style", &text_style),
                ("text", &format!("$fc0{name}")),
            ],
        );
        x += width;
    }
    for (n, row) in w.rows.iter().enumerate() {
        let y = HEADER + (above + n + 1) as f32 * LINE;
        let mut x = 0.0;
        for (i, cell) in row.iter().enumerate() {
            let width = if row.len() == 1 { WIDTH } else { w.columns.get(i).map_or(0.1, |c| c / total * WIDTH) };
            if let Some(action) = &cell.action {
                page.add(
                    "quad",
                    &[
                        ("pos", &format!("-{:.3} -{:.3} -0.15", 0.015 + x, y - 0.013)),
                        ("size", &format!("{:.3} {:.3}", width - 0.03, LINE + 0.005)),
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
                        &format!("{:.3} {:.3}", width - if w.heading.is_empty() { 0.05 } else { 0.01 }, LINE + 0.02),
                    ),
                    ("halign", &"left"),
                    ("style", &text_style),
                    ("text", &cell.text),
                ],
            );
            x += width;
        }
    }

    let y = 0.04 + HEADER + body;
    let mut button = |x: f32, icon: &str, action: i64| {
        page.add(
            "quad",
            &[
                ("pos", &format!("-{x:.3} -{y:.3} -0.2")),
                ("size", &"0.06 0.06"),
                ("halign", &"center"),
                ("style", &"Icons64x64_1"),
                ("substyle", &icon),
                ("action", &action),
            ],
        );
    };
    button(half, "Close", action::CLOSE);
    if w.page > 0 {
        button(0.05, "ArrowFirst", action::FIRST_PAGE);
        button(0.12, "ArrowPrev", action::PREVIOUS_PAGE);
    }
    if w.page + 1 < w.pages {
        button(WIDTH - 0.12, "ArrowNext", action::NEXT_PAGE);
        button(WIDTH - 0.05, "ArrowLast", action::LAST_PAGE);
    }
    page.close("frame");
    page.finish()
}

#[cfg(test)]
mod tests {
    use super::super::{Cell, Gap, RecordList, RecordRow, Screens, themes};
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
            rows: [1, 5].map(|rank| RecordRow { rank, time: 1, name: "<&>".into(), own: rank == 5 }).into(),
        };
        let run = |comparison| View::Compare(CompareLine { reference: "RPG 51".into(), comparison });
        for page in [0, 1, 2] {
            let views = [
                View::Admin,
                View::Keys,
                View::Records(RecordsPanel { personal: Some(61_230), ..Default::default() }),
                View::Records(RecordsPanel {
                    main: Some(list("RPG & co")),
                    locals: list("Local"),
                    ..Default::default()
                }),
                View::Counter(Counter { passed: 0, total: None }),
                View::Counter(Counter { passed: 2, total: Some(9) }),
                run(Comparison::Unavailable),
                run(Comparison::ToBeat(1)),
                run(Comparison::Gap(Gap { total: 61_000, section: -10 })),
                View::Vote(VotePanel { yes: 1, needed: 2 }),
                View::Window(Window {
                    title: "A & \"B\" <c>".into(),
                    icon: ("BgRaceScore2", "Podium"),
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
            for theme in themes() {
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
        assert!(screens.show("a", "unknown theme", &panel(2000)).unwrap().contains("0:02.00"));
        assert!(screens.hide("a", Slot::Vote).is_none());
        assert!(screens.hide("a", Slot::Records).is_some());
        screens.forget("b");
        assert!(screens.show("b", "classic", &panel(1000)).is_some());
    }
}
