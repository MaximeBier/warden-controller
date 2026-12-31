//! The look players know from XAseco: same places, same styles of the game.

use super::{
    AdminButton, BestTimes, Cell, Chat, Clock, CompareLine, Comparison, Counter, DiscordButton, GAME_LINK, Gap,
    GlobalScore, Group, KarmaPanel, Live, MapPanel, Pager, RecordList, RecordsPanel, Slot, Tab, Theme, Tiles, TimeLeft,
    View, VotePanel, Window, action, layout,
    manialink::Page,
    manialink::{Label, cross, label, quad, top_label},
    skin::{Skin, logo},
};
use crate::game::{karma::STEPS, text};
use std::fmt::Display;

pub struct Classic;

impl Theme for Classic {
    fn name(&self) -> &'static str {
        "classic"
    }

    fn draw(&'static self, view: &View) -> String {
        draw(None, view)
    }
}

type Dress = Option<&'static Skin>;

pub(super) fn draw(skin: Dress, view: &View) -> String {
    match view {
        View::Window(w) => window(skin, w),
        View::Door(d) => super::door::draw(skin, d),
        View::Counter(c) => counter(skin, *c),
        View::Compare(line) => compare(line),
        View::Map(map) => current_map(skin, map),
        View::Karma(k) => karma(skin, *k),
        View::Game { map_box, chat, times } => game(*map_box, *chat, *times),
        View::Menu(discord) => menu(skin, discord.as_ref()),
        View::Admin(buttons) => admin(skin, buttons),
        View::Records(r) => records(skin, r),
        View::Times(r) => best_times(skin, r),
        View::BestCps => small_bar(skin, Slot::BestCps, -26.3, "Best CPs", action::BEST_CPS),
        // The one of PyXaseco, at the same height: above the best times.
        View::Secrecs => small_bar(skin, Slot::Secrecs, -28.75, "Secrecs", action::SECTIONS),
        View::Vote(v) => vote(skin, v),
        View::Keys => keys(),
        View::Tiles(t) => tiles(skin, t),
        View::Clock(c) => clock(skin, c),
        View::ServerName(name) => server_name(skin, name),
        View::Live(l) => live(skin, l),
        View::Sectors(s) => sectors(skin, s),
        View::Servers(s) => servers(skin, s),
        View::Week(w) => week(skin, w),
        View::Editor(e) => e.draw(),
        View::TimeLeft(t) => time_left(skin, t),
        View::Film(f) => super::film::draw(f),
        View::ChatCorner(chat) => chat_corner(skin, *chat),
        View::Grid => layout::grid(),
        View::Pictures => super::skin::all_pictures(),
        View::Image(address) => image(address),
    }
}

/// For spectators only: the cameras of the game start at -33.7, everything
/// raised stays above.
const RAISE: f32 = 9.1;

fn centred(scale: f32, colour: &'static str) -> Label {
    Label { align: "center", scale, colour, ..Label::default() }
}

/// Lighter than the panels, with a border.
const FRAME: (&str, &str) = ("Bgs1InRace", "NavButton");

/// The line of the player and the counter, in a skin only.
pub(super) const OWN: (&str, &str) = ("BgsPlayerCard", "BgActivePlayerName");
pub(super) const BANNER: (&str, &str) = ("BgsPlayerCard", "BgActivePlayerCard");

/// What stands on the scenery has the background of a panel in a skin, where
/// buttons are only a little lighter than what is behind them.
fn outside(skin: Dress) -> (&'static str, &'static str) {
    if skin.is_some() { PANEL } else { FRAME }
}

/// The counter as PyXaseco draws it: 16 wide, with the comparison below it.
fn counter(skin: Dress, counter: Counter) -> String {
    let total = counter.total.map(|n| format!(" $oof$o {n}")).unwrap_or_default();
    let mut page = Page::dressed(Slot::Counter, skin);
    page.open("frame", &[("posn", &format!("0 {:.1} 0", counter_top(counter.raised)))]);
    let bare = skin.is_some_and(|s| s.bare);
    if !bare {
        quad(&mut page, (-8.0, 0.0, 0.0), (16.0, 4.0), if skin.is_some() { BANNER } else { FRAME }, None);
    }
    let shadow = if bare { "$s" } else { "" };
    // The picture behind them is dark in every theme.
    page.raw = skin.is_some_and(|s| s.pictures);
    let below = if page.raw { ("-1.65", 0.8) } else { ("-1.8", 0.9) };
    let count = format!("{shadow}$o{}{total}", counter.passed);
    let title = format!("{shadow}CHECKPOINT");
    let lines = [("-0.65", 0.6, "fc0f", &*title), (below.0, below.1, "ddef", &*count)];
    for (y, scale, colour, text) in lines {
        page.add(
            "label",
            &[
                ("posn", &format!("0 {y} 0.01")),
                ("halign", &"center"),
                ("textsize", &1),
                ("scale", &scale),
                ("textcolor", &colour),
                ("text", &text),
            ],
        );
    }
    page.close("frame");
    page.finish()
}

fn counter_top(raised: bool) -> f32 {
    -34.1 + if raised { RAISE } else { 0.0 }
}

/// Width of a letter of the gap.
const GAP_LETTER: f32 = 1.15;

/// Between the counter and the race time, in the font of the race time.
fn compare(line: &CompareLine) -> String {
    let (message, chrono) = (("TextRaceMessage", 0.3), ("TextRaceChrono", 0.5));
    let side = |ms: i64| if ms > 0 { "$f00" } else { "$00f" };
    let mut page = Page::new(Slot::Compare);
    let (gap, (style, scale)) = match line.comparison {
        Comparison::Loading => ("$s$cccloading...".to_owned(), message),
        Comparison::Unavailable => ("$s$cccno checkpoint times".to_owned(), message),
        // Nothing was driven yet: the time to beat.
        Comparison::ToBeat(time) => (format!("$s$ccc{}", text::time(time)), message),
        Comparison::Gap(gap) => (format!("$s{}{}", side(gap.total), text::gap(gap.total)), chrono),
    };
    page.open("frame", &[("posn", &format!("0 {:.1} 1", counter_top(line.raised) - 4.8))]);
    for (y, (style, scale), text) in [("0", message, &line.reference), ("-1.8", (style, scale), &gap)] {
        page.add(
            "label",
            &[
                ("posn", &format!("0 {y} 0.1")),
                ("scale", &scale),
                ("halign", &"center"),
                ("valign", &"center"),
                ("style", &style),
                ("text", text),
            ],
        );
    }
    // The last section alone, beside the total.
    if let Comparison::Gap(Gap { total, section }) = line.comparison
        && line.with_section
    {
        let letters = text::gap(total).len();
        page.add(
            "label",
            &[
                ("posn", &format!("{:.2} -1.8 0.1", 0.5 * GAP_LETTER * letters as f32 + 1.0)),
                ("scale", &0.3),
                ("valign", &"center"),
                ("style", &"TextRaceChrono"),
                ("text", &format!("$s{}({})", side(section), text::gap(section))),
            ],
        );
    }
    // A click opens the window.
    click_area(&mut page, (-8.0, 0.7), (16.0, 3.8), action::COMPARE, "0000");
    page.close("frame");
    page.finish()
}

fn records(skin: Dress, panel: &RecordsPanel) -> String {
    let mut page = Page::dressed(panel.panel.slots()[0], skin);
    record_list(&mut page, PANEL_WIDTH * panel.width as f32 / 100.0, &panel.list);
    page.finish()
}

fn best_times(skin: Dress, panel: &BestTimes) -> String {
    let mut rows = vec![
        ("PB:", panel.personal, Some(action::OWN_BEST)),
        ("Dedi:", panel.dedimania, Some(action::DEDIMANIA_RECORDS)),
        ("TMX:", panel.tmx, Some(action::TMX_RECORDS)),
        ("RPG:", panel.rpg, Some(action::RPG_RECORDS)),
    ];
    // One more line, in the same room.
    let y = |i: usize| if panel.clear.is_some() { -((3 + 165 * i / 10) as f32) / 10.0 } else { row_y(i) };
    let cleared = panel.clear.is_some_and(|(_, cleared)| cleared);
    rows.extend(panel.clear.map(|(time, _)| ("Clear:", Some(time), Some(action::CLEAR))));
    let mut page = Page::dressed(Slot::Times, skin);
    page.open("frame", &[("posn", &"53.5 -32.7 0")]);
    let bare = skin.is_some_and(|s| s.bare);
    if skin.is_some() && !bare {
        quad(&mut page, (0.0, 0.6, 0.0), (11.5, 8.0), PANEL, None);
    }
    let shadow = if bare { "$s" } else { "" };
    let label = |page: &mut Page, x: f32, y: f32, align: &str, text: &str, action: Option<i64>| {
        let (pos, size) = (format!("{x} {y} 2"), format!("{} 2", if align == "right" { 4.5 } else { 4.9 }));
        let mut attributes: Vec<(&'static str, &dyn Display)> =
            vec![("posn", &pos), ("sizen", &size), ("halign", &align), ("valign", &"center"), ("text", &text)];
        if let Some(action) = &action {
            attributes.push(("action", action));
        }
        page.add("label", &attributes);
    };
    page.add("format", &[("textsize", &1), ("textcolor", &"dddf")]);
    for (i, (name, ..)) in rows.iter().enumerate() {
        label(&mut page, 4.5, y(i), "right", &format!("{shadow}{name}"), None);
    }
    page.add("format", &[("textsize", &1), ("textcolor", &"ffff")]);
    for (i, (_, time, action)) in rows.iter().enumerate() {
        let time = time.map_or_else(|| "   --.--".to_owned(), text::time);
        let green = if cleared && i == rows.len() - 1 { "$0f0" } else { "" };
        label(&mut page, 5.0, y(i), "left", &format!("{shadow}{green}{time}"), *action);
    }
    page.close("frame");
    page.finish()
}

/// A small bar that opens a window.
fn small_bar(skin: Dress, slot: Slot, y: f32, name: &str, action: i64) -> String {
    let mut page = Page::dressed(slot, skin);
    page.open("frame", &[("posn", &format!("53.5 {y} 0"))]);
    quad(&mut page, (0.0, 0.0, 0.0), (9.9, 2.5), ("Bgs1InRace", "BgWindow1"), Some(action));
    page.add("format", &[("textsize", &1), ("textcolor", &"ffff")]);
    page.add(
        "label",
        &[
            ("posn", &"4.95 -1.05 0.2"),
            ("sizen", &"9 2"),
            ("halign", &"center"),
            ("valign", &"center"),
            ("text", &if skin.is_some() { name.to_owned() } else { format!("$i$s{name}") }),
        ],
    );
    page.close("frame");
    page.finish()
}

/// The clock players know from FlexiTime, between the karma and the records.
fn time_left(skin: Dress, left: &TimeLeft) -> String {
    let mut page = Page::dressed(Slot::TimeLeft, skin);
    page.open("frame", &[("posn", &"50 21.6 0")]);
    if !skin.is_some_and(|s| s.bare) {
        // The round corners of the right stay out of the screen.
        let (left, width) = if skin.is_some() { (-1.1, 15.1) } else { (0.0, 18.0) };
        quad(&mut page, (left, 0.0, 0.0), (width, 5.0), ("BgsPlayerCard", "BgPlayerCardBig"), None);
    }
    page.add(
        "label",
        &[
            ("posn", &"13.5 -2.4 0.1"),
            ("halign", &"right"),
            ("valign", &"center"),
            ("scale", &0.6),
            ("style", &"TextRaceChrono"),
            ("text", &format!("$s${}{}", left.colour, left.text)),
        ],
    );
    page.close("frame");
    page.finish()
}

/// The logo of Warden, or an icon of the game when there is none.
pub const LOGO: (&str, &str) = ("Warden", "Logo");
/// Instead of the icon of a window that was opened from another one.
pub const BACK: (&str, &str) = ("Icons64x64_1", "ArrowPrev");
/// The dark background of XAseco, for the panels as well as the bars on them.
const PANEL: (&str, &str) = ("BgsPlayerCard", "BgCardSystem");
/// Lighter, for the title bars.
const TITLE: (&str, &str) = ("BgsPlayerCard", "BgRacePlayerName");
/// From top to bottom, with the same space between them: map, previous and best
/// time drawn by the game from 48.9 39.17 to 64 32.9, ratings and records.
const MAP_Y: f32 = 48.0;
const KARMA_Y: f32 = 32.5;
const LOCALS_Y: f32 = 21.35;
const KARMA_HEIGHT: f32 = 10.75;
const PLAY: (&str, &str) = ("Icons64x64_1", "ClipPlay");
const PANEL_X: f32 = 48.9;
const PANEL_WIDTH: f32 = 15.8;
/// The panels go a little beyond the screen, where no text can be.
const BEYOND: f32 = 1.0;

/// A panel on the right side of the screen, with its title bar.
fn side_panel(page: &mut Page, y: f32, (width, height): (f32, f32), icon: (&str, &str), title: &str, action: i64) {
    page.open("frame", &[("posn", &format!("{PANEL_X} {y} 0"))]);
    // Its torn edge has to stay on the screen.
    let paper = if page.skin().is_some_and(|s| s.pictures) { width - 0.85 } else { width };
    quad(page, (0.0, 0.0, 0.01), (paper, height), PANEL, None);
    quad(page, (0.4, -0.36, 0.1), (width - 0.8, 2.0), TITLE, None);
    // Not the bar itself: the game lights it up, but may keep the click.
    click_area(page, (0.4, -0.36), (width - 0.8, 2.0), action, hover(page.skin()));
    // The globe of ManiaKarma fills its picture, the others have a border.
    let (y, size) = if icon.1 == "ToolLeague1" { (-0.15, 2.3) } else { (0.0, 2.5) };
    quad(page, (0.6, y, 0.2), (size, size), icon, None);
    panel_title(page, width - 5.6, title);
}

fn panel_title(page: &mut Page, width: f32, title: &str) {
    let (text, colour) = match page.skin() {
        Some(skin) => (format!("$o{title}"), skin.title),
        None => (title.to_owned(), "ffff"),
    };
    page.raw = true;
    top_label(page, (3.2, -0.55, 0.2), width, &text, Label { colour, ..Label::default() });
    page.raw = false;
}

fn hover(skin: Dress) -> &'static str {
    skin.map_or(HOVER, |s| s.hover)
}

const HOVER: &str = "fff4";
/// Next to who is on the server.
const HERE: (&str, &str) = ("Icons64x64_1", "LvlGreen");

/// Invisible, except for the colour it has under the mouse.
fn click_area(page: &mut Page, at: (f32, f32), size: (f32, f32), action: i64, hover: &str) {
    click(page, at, size, ("action", &action), hover);
}

fn click(
    page: &mut Page,
    (x, y): (f32, f32),
    (width, height): (f32, f32),
    target: (&'static str, &dyn Display),
    hover: &str,
) {
    let (position, size) = (format!("{x} {y:.2} 0.3"), format!("{width:.1} {height:.1}"));
    page.add(
        "label",
        &[
            ("posn", &position),
            ("sizen", &size),
            ("focusareacolor1", &"0000"),
            ("focusareacolor2", &hover),
            target,
            ("text", &" "),
        ],
    );
}

/// Behind the line of the player, whose name keeps its colours: they are chosen
/// for a dark screen, so a bright line ends before it.
fn own_line(page: &mut Page, y: f32, width: f32) {
    let Some(skin) = page.skin() else { return };
    let bright = if skin.bright_line() { 5.6 } else { width - 0.8 };
    quad(page, (0.4, y, 0.05), (bright, 1.9), OWN, None);
    if skin.bright_line() {
        let (place, size) = (format!("6 {y:.2} 0.05"), format!("{:.2} 1.9", width - 6.4));
        page.add("quad", &[("posn", &place), ("sizen", &size), ("bgcolor", &format!("{}4", &skin.own[..3]))]);
    }
}

/// The first three records, then those around the player.
fn record_list(page: &mut Page, width: f32, list: &RecordList) {
    let size = (width, layout::list_height(list.rows.len()));
    side_panel(page, LOCALS_Y, size, ("Icons128x128_1", "Rankings"), &list.title, list.action);
    if page.skin().is_some() {
        if let Some(i) = list.rows.iter().position(|r| r.own) {
            own_line(page, -2.7 - i as f32 * 1.8, width);
        }
    } else {
        shades(page, width, list);
    }
    // Between two lines, some places are not shown.
    for (i, two) in list.rows.windows(2).enumerate() {
        if let (Some(above), Some(below)) = (two[0].rank, two[1].rank)
            && below > above + 1
        {
            let at = format!("0.6 {:.2} 0.15", -2.7 - (i + 1) as f32 * 1.8);
            let size = format!("{:.2} 0.12", width - 1.2);
            page.add(
                "quad",
                &[("posn", &at), ("sizen", &size), ("bgcolor", &page.skin().map_or("fffa", |s| s.gap_line()))],
            );
        }
    }
    // Pointers beside the panel: white for the player, red for the record they
    // compare with, which wins when both are the same. A dot for others who are
    // on the server.
    for (i, row) in list.rows.iter().enumerate() {
        let y = -2.7 - i as f32 * 1.8;
        let (at, size, icon) = match (row.compared, row.own && row.rank.is_some()) {
            // This one has wide borders.
            (true, _) => ((-2.0, y + 0.45, 0.1), (2.2, 2.9), ("Icons64x64_1", "ArrowRed")),
            (_, true) => ((-1.7, y - 0.2, 0.1), (1.6, 1.6), ("Icons64x64_1", "ArrowNext")),
            _ if row.here => ((-1.5, y - 0.2, 0.1), (1.2, 1.6), HERE),
            _ => continue,
        };
        quad(page, (-1.9, y, 0.05), (2.0, 2.0), PANEL, None);
        quad(page, at, size, icon, None);
    }
    let own = list.rows.iter().find(|r| r.own).and_then(|r| r.rank);
    for (i, row) in list.rows.iter().enumerate() {
        let y = -3.0 - i as f32 * 1.8;
        let look = |align, colour| Label { align, colour, scale: 0.9, ..Label::default() };
        let colour = match row.rank {
            _ if row.own => page.skin().map_or("3f5f", |s| s.own_ink),
            Some(1..=3) => "ff0f",
            _ if page.skin().is_some() => "ffff",
            // Better than the player, then worse.
            Some(rank) if own.is_none_or(|own| rank < own) => "f00f",
            _ => "cccf",
        };
        let rank = row.rank.map_or_else(|| "--.".to_owned(), |rank| format!("{rank}."));
        let time = row.time.map_or_else(|| "--".to_owned(), text::time);
        let (mut plain, mut name) = ("ffff", row.name.clone());
        if let Some(skin) = page.skin().filter(|_| row.own) {
            plain = skin.own_ink;
            page.raw = true;
        }
        top_label(page, (2.3, y, 0.2), 1.7, &rank, look("right", plain));
        top_label(page, (5.9, y, 0.2), 3.8, &time, look("right", colour));
        // The button that plays it takes the end of the line, so the name is shorter.
        let button = if row.replay.is_some() { 1.8 } else { 0.0 };
        if let Some(skin) = page.skin().filter(|_| row.own) {
            plain = skin.own_name_ink();
            name = text::recoloured(&name, &plain[..3], str::to_owned);
        }
        top_label(page, (6.1, y, 0.2), width - BEYOND - 6.3 - button, &name, look("left", plain));
        page.raw = false;
        let end = if row.replay.is_some() { BEYOND + button } else { 0.4 };
        if let Some(action) = &row.action {
            click_area(page, (0.4, y + 0.3), (width - 0.4 - end, 1.8), *action, hover(page.skin()));
        }
        if let Some(url) = &row.replay {
            if page.skin().is_some_and(|s| s.pictures) {
                // Its ink is as red as the line of the player, and smaller than the icon of the game.
                if row.own {
                    let place = format!("{:.2} {:.2} 0.15", width - end - 0.1, y + 0.05);
                    page.raw = true;
                    page.add("quad", &[("posn", &place), ("sizen", &"1.9 1.5"), ("bgcolor", &plain)]);
                    page.raw = false;
                }
                quad(page, (width - end - 0.4, y + 0.6, 0.2), (2.6, 2.6), PLAY, None);
            } else {
                quad(page, (width - end, y + 0.2, 0.2), (1.8, 1.8), PLAY, None);
            }
            click(page, (width - end, y + 0.3), (1.8, 1.8), ("url", url), hover(page.skin()));
        }
    }
    page.close("frame");
}

/// Columns and darker lines, for the first three and the player.
fn shades(page: &mut Page, width: f32, list: &RecordList) {
    // The columns end with the last line: the rest of the panel stays dark.
    let filled = list.rows.len() as f32 * 1.8 + 0.2;
    for (x, wide, colour) in [(0.4, 2.0, "aaa5"), (2.4, 3.65, "aaa3"), (6.05, width - 6.45, "aaa1")] {
        page.add(
            "quad",
            &[
                ("posn", &format!("{x:.2} -2.6 0.02")),
                ("sizen", &format!("{wide:.2} {filled:.1}")),
                ("bgcolor", &colour),
            ],
        );
    }
    quad(page, (0.4, -2.6, 0.05), (width - 0.8, 5.7), PANEL, None);
    if let Some(i) = list.rows.iter().position(|r| r.own) {
        let y = -2.7 - i as f32 * 1.8;
        if i >= 3 {
            quad(page, (0.4, y, 0.05), (width - 0.8, 2.0), PANEL, None);
        }
    }
}

fn current_map(skin: Dress, map: &MapPanel) -> String {
    let mut page = Page::dressed(Slot::Map, skin);
    let width = PANEL_WIDTH * map.width as f32 / 100.0;
    side_panel(&mut page, MAP_Y, (width, 8.65), ("Icons128x128_1", "Challenge"), "Current Track", action::MAP);
    click_area(&mut page, (0.4, -2.5), (width - 0.8, 5.6), action::MAP, hover(skin));
    top_label(&mut page, (1.0, -2.7, 0.2), width - 2.25, &map.name, Label::default());
    let author = format!("by {}", map.author);
    top_label(&mut page, (1.0, -4.5, 0.2), width - 0.95, &author, Label { scale: 0.9, ..Label::default() });
    if let Some(time) = map.author_time {
        quad(&mut page, (0.7, -6.25, 0.2), (1.7, 1.7), ("BgRaceScore2", "ScoreReplay"), None);
        top_label(&mut page, (2.7, -6.55, 0.2), 6.2, &text::time(time), Label { scale: 0.8, ..Label::default() });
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
    let line = format!("{x} -5.45 0.2");
    page.add("quad", &[("posn", &line), ("sizen", &"0.1 2.85"), ("bgcolor", &"fff5")]);
    let after = if name == "GLOBAL" { 3.3 } else { 3.0 };
    top_label(page, (x + 0.3, -5.45, 0.2), 4.0, name, Label { scale: 0.65, ..Label::default() });
    let look = Label { scale: 0.9, colour, ..Label::default() };
    top_label(page, (x + after, -5.35, 0.2), 3.0, &format!("$o{value}"), look);
    top_label(page, (x + 0.3, -6.65, 0.2), 6.6, votes, Label { scale: 0.85, colour: "0f3f", ..Label::default() });
}

/// Pictures of ManiaKarma, read by the game of each player like on other servers.
const CUPS: &str = "http://maniacdn.net/undef.de/xaseco1/mania-karma/cup_";
const CUP_OFFSETS: [f32; 10] = [0.8, 0.85, 0.85, 0.875, 0.9, 0.925, 0.95, 0.975, 1.0, 1.025];

/// The widget of ManiaKarma: ten cups, the karma and six buttons.
fn karma(skin: Dress, panel: KarmaPanel) -> String {
    let mut page = Page::dressed(Slot::Karma, skin);
    side_panel(
        &mut page,
        KARMA_Y,
        (PANEL_WIDTH, KARMA_HEIGHT),
        ("Icons64x64_1", "ToolLeague1"),
        "ManiaKarma",
        action::KARMA,
    );
    // All of it but the votes, which are buttons of their own.
    click_area(&mut page, (0.4, -2.5), (PANEL_WIDTH - 0.8, 5.9), action::KARMA, hover(skin));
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
        let (mut free, mut text_colour) = if value > 0 { ("dfdf", "070f") } else { ("fddf", "700f") };
        let own = panel.own == Some(value);
        if let Some(skin) = skin.filter(|_| !own && !panel.locked) {
            let [plus, minus, ink] = skin.votes;
            (free, text_colour) = (if value > 0 { plus } else { minus }, ink);
        }
        let background = match (own, panel.locked) {
            (true, _) => "9cff",
            (_, true) => "f70f",
            _ => free,
        };
        // The game highlights this kind of label under the mouse.
        let (position, vote) = (format!("{:.2} -8.58 0.3", x + 0.2), action::KARMA_VOTES.start() + i as i64);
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
        let (y, scale) = if value > 0 { (-8.75, 0.8) } else { (-8.5, 0.9) };
        let look = Label { align: "center", scale, colour: text_colour, ..Label::default() };
        page.raw = true;
        top_label(&mut page, (x + 1.12, y, 0.4), 1.8, text, look);
        page.raw = false;
    }
    page.close("frame");
    page.finish()
}

/// The picture on a plain background, next to the background alone.
fn image(address: &str) -> String {
    let mut page = Page::new(Slot::Image);
    for (x, title, picture) in [(-21.0, "Background", None), (1.0, "Picture", Some(address))] {
        page.open("frame", &[("posn", &format!("{x:.1} 30 10"))]);
        page.add("quad", &[("posn", &"0 0 0"), ("sizen", &"20 20"), ("bgcolor", &"03af")]);
        if let Some(address) = picture {
            page.add("quad", &[("posn", &"2 -2 0.1"), ("sizen", &"16 16"), ("image", &address)]);
        }
        label(&mut page, (10.0, 1.2, 0.1), 18.0, &format!("$s{title}"), centred(1.0, "ffff"));
        page.close("frame");
    }
    page.finish()
}

fn menu(skin: Dress, discord: Option<&DiscordButton>) -> String {
    let mut page = Page::dressed(Slot::Menu, skin);
    page.open("frame", &[("posn", &"-64.2 47.8 0")]);
    let mut left = 0.0;
    let mut button = |name: &str, width: f32, icon, picture: Option<&str>, target: (&'static str, &dyn Display)| {
        let (style, substyle) = outside(skin);
        page.add(
            "quad",
            &[
                ("posn", &format!("{left:.2} 0 0")),
                ("sizen", &format!("{width} 2.1")),
                ("style", &style),
                ("substyle", &substyle),
                target,
            ],
        );
        match picture {
            Some(picture) => {
                // Square on a wide screen.
                let at = format!("{:.2} -0.1 0.1", left + 0.8);
                page.raw = true;
                page.add("quad", &[("posn", &at), ("sizen", &"1.45 1.9"), ("image", &picture)]);
                page.raw = false;
            }
            None => quad(&mut page, (left + 0.7, -0.1, 0.1), (1.7, 1.9), icon, None),
        }
        label(&mut page, (left + 2.7, -1.05, 0.1), width - 3.1, &format!("$s{name}"), Label::default());
        left += width + 0.2;
    };
    button("Warden", 8.8, ("Icons128x128_1", "Options"), logo(), ("action", &action::WARDEN));
    button("Help", 6.5, ("Icons64x64_1", "TrackInfo"), None, ("action", &action::MENU));
    button("Edit HUD", 9.8, ("Icons128x128_1", "NewTrack"), None, ("action", &layout::Edit::Open.action()));
    if let Some(discord) = discord {
        button("Discord", 8.8, ("Icons128x128_1", "Buddies"), discord.picture.as_deref(), ("url", &discord.url));
    }
    page.close("frame");
    page.finish()
}

/// A small box below the menu, in one line of four.
fn tile(page: &mut Page, column: usize, action: Option<i64>) {
    page.open("frame", &[("posn", &format!("{:.1} 45.3 0", -63.9 + 4.7 * column as f32))]);
    quad(page, (0.0, 0.0, 0.0), (4.6, 6.5), ("BgsPlayerCard", "ProgressBar"), action);
}

/// A value with its name below, in the upper or the lower half of a tile.
fn tile_value(page: &mut Page, y: f32, value: &str, colour: &'static str, name: &str) {
    top_label(page, (2.3, y, 0.2), 3.65, value, centred(1.0, colour));
    top_label(page, (2.3, y - 1.5, 0.2), 6.35, name, centred(0.6, "fc0f"));
}

const UPPER: f32 = -0.6;
const LOWER: f32 = -3.4;

fn tiles(skin: Dress, tiles: &Tiles) -> String {
    let mut page = Page::dressed(Slot::Tiles, skin);
    let numbers =
        [("Buddies", tiles.visitors, "VISITORS", None), ("LoadTrack", tiles.tracks, "TRACKS", Some(action::TRACKS))];
    for (i, (icon, number, name, action)) in numbers.into_iter().enumerate() {
        tile(&mut page, i, action);
        let (x, y, size) = if icon == "LoadTrack" { (0.4, 0.0, 3.8) } else { (0.7, -0.3, 3.2) };
        quad(&mut page, (x, y, 0.1), (size, size), ("Icons128x128_1", icon), None);
        tile_value(&mut page, LOWER, &number.to_string(), "ffff", name);
        page.close("frame");
    }
    tile(&mut page, 3, None);
    for (y, (count, places), name) in [(UPPER, tiles.players, "PLAYER"), (LOWER, tiles.spectators, "SPECTATOR")] {
        let full = places > 0 && count as i64 >= places;
        tile_value(&mut page, y, &format!("{count}/{places}"), if full { "f00f" } else { "ffff" }, name);
    }
    page.close("frame");
    page.finish()
}

fn clock(skin: Dress, clock: &Clock) -> String {
    let mut page = Page::dressed(Slot::Clock, skin);
    tile(&mut page, 2, None);
    tile_value(&mut page, UPPER, &clock.time, "ffff", &clock.zone);
    tile_value(&mut page, LOWER, &format!("{:03}", clock.beat), "ffff", "BEAT");
    page.close("frame");
    page.finish()
}

fn server_name(skin: Dress, name: &str) -> String {
    let mut page = Page::dressed(Slot::ServerName, skin);
    let width = (text::plain(name).chars().count() as f32 * 0.82 + 1.2).clamp(7.0, 21.0);
    page.open("frame", &[("posn", &"-64.4 22.7 0")]);
    quad(&mut page, (0.0, 0.0, 0.0), (width, 2.2), PANEL, None);
    label(&mut page, (0.6, -1.1, 0.1), width - 1.2, name, Label::default());
    page.close("frame");
    page.finish()
}

/// In the letters of the plugin that Checkpoints Live comes from.
fn write(page: &mut Page, x: f32, y: f32, scale: f32, align: &str, width: f32, text: &str) {
    let (position, size) = (format!("{x:.2} {y:.2} 0.2"), format!("{width:.1} 2"));
    page.add(
        "label",
        &[
            ("posn", &position),
            ("sizen", &size),
            ("halign", &align),
            ("valign", &"center"),
            ("scale", &scale),
            ("style", &"TextRaceMessage"),
            ("text", &text),
        ],
    );
}

fn sectors(skin: Dress, sectors: &super::Sectors) -> String {
    let wide = 21.0 * sectors.width as f32 / 100.0;
    let height = layout::Panel::Sectors.height(sectors.rows.len());
    let mut page = Page::dressed(Slot::Sectors, skin);
    page.open("frame", &[("posn", &"-64.4 -4.4 0")]);
    // The background of the lists of records.
    quad(&mut page, (0.0, 0.0, 0.01), (wide, height), PANEL, None);
    write(&mut page, 0.4, -0.9, 0.45, "left", 19.0, "$ffeGap History");
    let reference = sectors.reference.as_ref().map(|r| format!("$abcvs $9b1{r}")).unwrap_or_default();
    let title = format!("{}$z {reference}", sectors.driver);
    write(&mut page, 9.2, -0.9, 0.45, "left", (wide - 11.4) / 0.45, &title);
    cross(&mut page, (wide - 2.0, -0.1, 0.2), action::SECTORS);
    let ends = [3.0, 0.4 * wide + 0.3, 0.68 * wide, wide - 1.0];
    for (x, name) in ends.into_iter().zip(["CP", "Time", "Gap", "Sect."]) {
        write(&mut page, x, -2.9, 0.36, "right", 12.0, &format!("$abc{name}"));
    }
    let (slower, faster) = skin.map_or(("f44", "5bf"), |s| (&s.slower[..3], &s.faster[..3]));
    let gap = |ms: i64| format!("${}{}", if ms > 0 { slower } else { faster }, text::gap(ms));
    for (i, row) in sectors.rows.iter().enumerate() {
        let y = -4.4 - 1.8 * i as f32;
        write(&mut page, ends[0], y, 0.48, "right", 6.0, &format!("$f93{}", row.end));
        write(&mut page, ends[1], y, 0.48, "right", 10.9, &format!("$ffc{}", text::time(row.time)));
        if let Some(g) = row.gap {
            write(&mut page, ends[2], y, 0.48, "right", 11.0, &gap(g.total));
            write(&mut page, ends[3], y, 0.48, "right", 12.0, &gap(g.section));
        }
    }
    page.close("frame");
    page.finish()
}

/// Of the server switch, and of the track of the week below it.
const WIDE: f32 = 22.0;
const ROW: f32 = 2.1;

/// A line for each server, in the look of the buttons above them. One cross for all.
fn servers(skin: Dress, servers: &super::Servers) -> String {
    let mut page = Page::dressed(Slot::Servers, skin);
    page.open("frame", &[("posn", &"-64.2 45.3 0")]);
    for (i, server) in servers.rows.iter().enumerate() {
        let y = 0.0 - i as f32 * (ROW + 0.1);
        quad(&mut page, (0.0, y, 0.0), (WIDE, ROW), outside(skin), None);
        label(&mut page, (0.8, y - 1.05, 0.1), 12.2, &format!("$s{}", server.name), Label::default());
        let (count, colour) = match (server.full, server.players) {
            (true, _) => ("Full".to_owned(), "f66f"),
            (_, 1) => ("1 player".to_owned(), "fc0f"),
            (_, n) => (format!("{n} players"), "fc0f"),
        };
        let look = Label { align: "right", colour, ..Label::default() };
        label(&mut page, (WIDE - 2.5, y - 1.05, 0.1), 5.8, &format!("$s{count}"), look);
        if server.full {
            continue;
        }
        let (asks, link) = (action::JOIN.start + i as i64, super::join_link(&server.login));
        let target: (&'static str, &dyn Display) = if servers.asks { ("action", &asks) } else { ("manialink", &link) };
        click(&mut page, (0.0, y), (WIDE - 2.3, ROW), target, hover(skin));
    }
    cross(&mut page, (WIDE - 2.1, -0.15, 0.2), action::SERVERS);
    page.close("frame");
    page.finish()
}

fn week(skin: Dress, week: &super::WeekPanel) -> String {
    let mut page = Page::dressed(Slot::Week, skin);
    page.open("frame", &[("posn", &"-64.2 45.3 0")]);
    let prize = week.prize.map_or_else(String::new, |coppers| format!("{coppers} C"));
    for (i, (name, value)) in [("Track of the Week", &week.left), (&*week.track, &prize)].into_iter().enumerate() {
        let y = 0.0 - i as f32 * (ROW + 0.1);
        quad(&mut page, (0.0, y, 0.0), (WIDE, ROW), outside(skin), None);
        // A long name takes the room of a prize that is not there.
        let room = if value.is_empty() { WIDE - 3.3 } else { 12.2 };
        label(&mut page, (0.8, y - 1.05, 0.1), room, &format!("$s{name}"), Label::default());
        if !value.is_empty() {
            let look = Label { align: "right", colour: "fc0f", ..Label::default() };
            label(&mut page, (WIDE - 2.5, y - 1.05, 0.1), 5.8, &format!("$s{value}"), look);
        }
        click_area(&mut page, (0.0, y), (WIDE - 2.3, ROW), action::WEEK, hover(skin));
    }
    cross(&mut page, (WIDE - 2.1, -0.15, 0.2), action::CLOSE_WEEK);
    page.close("frame");
    page.finish()
}

fn live(skin: Dress, live: &Live) -> String {
    let wide = 21.0 * live.width as f32 / 100.0;
    let mut page = Page::dressed(Slot::Live, skin);
    page.open("frame", &[("posn", &"-64.4 20 0")]);
    let height = if skin.is_some() { 2.3 + 1.8 * live.rows.len() as f32 } else { 2.0 };
    quad(&mut page, (0.0, 0.0, 0.0), (wide, height), ("BgsPlayerCard", "BgCard"), None);
    write(&mut page, 0.4, -0.9, 0.45, "left", 22.0, "$ffeCheckpoints Live");
    if let Some(total) = live.total {
        write(&mut page, 10.5, -0.9, 0.45, "left", 18.0, &format!("$abcTrack CPs: $9b1{total}"));
    }
    cross(&mut page, (wide - 2.0, -0.1, 0.2), action::LIVE);
    for (i, row) in live.rows.iter().enumerate() {
        let y = -2.9 - 1.8 * i as f32;
        if live.clickable && !row.spectator {
            let watch = action::WATCH.start() + row.id;
            quad(&mut page, (0.0, y + 0.9, 0.05), (wide, 1.8), FRAME, Some(watch));
        }
        if row.finished {
            quad(&mut page, (1.4, y + 0.8, 0.1), (1.6, 1.6), ("BgRaceScore2", "Warmup"), None);
        } else if row.spectator {
            quad(&mut page, (1.9, y + 0.6, 0.1), (1.2, 1.2), ("Icons64x64_1", "Camera"), None);
        } else {
            write(&mut page, 3.0, y + 0.1, 0.48, "right", 6.0, &format!("$f93{}", row.passed));
        }
        match (&row.watching, row.time) {
            (Some(name), _) => write(&mut page, 8.5, y, 0.35, "right", 14.0, name),
            _ if row.spectator => {}
            (_, time) => {
                let time = time.map_or_else(|| "--.--".to_owned(), text::time);
                write(&mut page, 8.5, y + 0.1, 0.48, "right", 10.9, &format!("$ffc{time}"));
            }
        }
        write(&mut page, 8.8, y + 0.1, 0.48, "left", (wide - 9.2) / 0.48, &row.name);
    }
    page.close("frame");
    page.finish()
}

fn row_y(i: usize) -> f32 {
    // Tenths avoid float noise such as -4.3999996 in the page.
    -((8 + 18 * i) as f32) / 10.0
}

/// On the left, between the rank drawn by the game and the name of the server:
/// away from the chat.
fn vote(skin: Dress, panel: &VotePanel) -> String {
    let mut page = Page::dressed(Slot::Vote, skin);
    page.open("frame", &[("posn", &"-64.4 28.6 0")]);
    quad(&mut page, (0.0, 0.0, 0.0), (19.2, 5.7), PANEL, None);
    quad(&mut page, (0.4, -0.36, 0.1), (18.4, 2.0), TITLE, None);
    quad(&mut page, (0.7, -0.4, 0.2), (1.9, 1.9), ("Icons64x64_1", "ClipPlay"), None);
    panel_title(&mut page, 7.8, if panel.extends { "Extend this track?" } else { "Skip this track?" });
    let count = format!("{}/{}  {} s", panel.yes, panel.needed, panel.left);
    top_label(&mut page, (18.3, -0.55, 0.2), 5.2, &count, Label { align: "right", ..Label::default() });
    if !panel.may_vote {
        top_label(&mut page, (9.6, -3.2, 0.2), 15.0, "Only drivers can vote.", centred(0.9, "cccf"));
        page.close("frame");
        return page.finish();
    }
    // The buttons of the vote of XAseco.
    let buttons = [
        (0.4, true, "$f8fYes - F5", "$080Yes - F5", action::VOTE_YES, 1),
        (9.8, false, "$333No - F6", "$c00No - F6", action::VOTE_NO, 2),
    ];
    for (x, yes, text, chosen, action, key) in buttons {
        let position = format!("{x} -2.75 0.1");
        // Only the colour of the text shows what this player chose.
        let text = if panel.own == Some(yes) { chosen } else { text };
        page.add(
            "quad",
            &[
                ("posn", &position),
                ("sizen", &"9 2.5"),
                ("style", &"Bgs1InRace"),
                ("substyle", &"BgButtonSmall"),
                ("action", &action),
                ("actionkey", &key),
            ],
        );
        page.raw = true;
        page.add(
            "label",
            &[
                ("posn", &format!("{:.1} -3.05 0.2", x + 4.5)),
                ("sizen", &"7 1.5"),
                ("halign", &"center"),
                ("style", &"TextButtonSmall"),
                ("text", &text),
            ],
        );
        page.raw = false;
    }
    page.close("frame");
    page.finish()
}

/// Below the chat, its left edge under the text. It grows to the right.
fn admin(skin: Dress, buttons: &[AdminButton]) -> String {
    let mut page = Page::dressed(Slot::Admin, skin);
    page.open("frame", &[("posn", &"-62 -45.6 0")]);
    let width = format!("{:.1} 2.5", 3.0 * buttons.len() as f32 + 0.8);
    let (style, substyle) = outside(skin);
    page.add("quad", &[("sizen", &width), ("style", &style), ("substyle", &substyle)]);
    for (i, button) in buttons.iter().enumerate() {
        // Some icons have wide borders.
        let (x, y, size) = match button.icon.1 {
            "ArrowGreen" | "ArrowRed" => (0.0, 0.1, "2.1 2.8"),
            "Buddy" => (0.1, -0.2, "1.8 2.1"),
            _ => (0.0, -0.4, "1.7 1.7"),
        };
        page.add(
            "quad",
            &[
                ("posn", &format!("{:.1} {y} 0.1", 1.0 + x + 3.0 * i as f32)),
                ("sizen", &size),
                ("style", &button.icon.0),
                ("substyle", &button.icon.1),
                ("action", &button.action),
            ],
        );
    }
    page.close("frame");
    page.finish()
}

/// Right above the button of the game that enlarges the chat. The picture of who
/// wrote last is right above it.
fn chat_corner(skin: Dress, chat: Chat) -> String {
    let mut page = Page::dressed(Slot::ChatCorner, skin);
    page.open("frame", &[("posn", &"-64 -33.5 0")]);
    let click = layout::Edit::Chat(chat.next()).action();
    if chat == Chat::Hidden {
        quad(&mut page, (0.0, 0.0, 0.1), (9.0, 2.3), outside(skin), Some(click));
        label(&mut page, (4.5, -1.15, 0.2), 8.0, "Show chat", Label { align: "center", ..Label::default() });
    } else {
        cross(&mut page, (0.1, -0.1, 0.2), click);
    }
    page.close("frame");
    page.finish()
}

/// Not a panel: tells the game which of its own boxes to draw.
///
/// Nothing known hides the previous and best times, nor the rank: the other parts
/// were tried in the game, and changed neither. All are sent each time.
fn game(map_box: bool, chat: bool, times: bool) -> String {
    let visible = |name: &str, on: bool| format!("<{name} visible=\"{on}\"/>");
    let mut out = String::from("<manialinks><manialink id=\"0\"><line></line></manialink><custom_ui>");
    out += &visible("challenge_info", map_box);
    out += &visible("chat", chat);
    out += &visible("checkpoint_list", times);
    for name in ["notice", "net_infos", "round_scores", "scoretable"] {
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
/// A line of buttons, whose text is larger than in the rows.
const BAR: f32 = 0.056;
const LARGER: f32 = 1.2;
/// Between two groups of buttons.
const APART: f32 = 0.07;
/// Behind the button of what is chosen.
const CHOSEN: (&str, &str) = ("Bgs1InRace", "BgButtonSmall");

/// The room a button needs for its text.
fn tab_width(tab: &Tab) -> f32 {
    text::plain(&tab.text).chars().count() as f32 * 0.0145 * LARGER + 0.045
}

/// One line of buttons, in groups from the left.
fn bar(page: &mut Page, groups: &[Group], width: f32, y: f32) {
    let space = |g: &Group| if g.choice { 0.0 } else { 0.01 };
    let wide = |g: &Group| g.tabs.iter().map(|t| tab_width(t) + space(g)).sum::<f32>() - space(g);
    let between = APART * groups.len().saturating_sub(1) as f32;
    let shrink = ((width - 0.03 - between) / groups.iter().map(wide).sum::<f32>()).min(1.0);
    let mut x: f32 = 0.015;
    for group in groups {
        for tab in &group.tabs {
            let tab_width = tab_width(tab) * shrink;
            let look = if tab.selected { CHOSEN } else { ("Bgs1InRace", "NavButton") };
            page.add(
                "quad",
                &[
                    ("pos", &format!("-{x:.3} -{y:.3} -0.15")),
                    ("size", &format!("{tab_width:.3} {:.3}", BAR - 0.006)),
                    ("style", &look.0),
                    ("substyle", &look.1),
                    ("action", &tab.action),
                ],
            );
            let ink = page.skin().map_or("000", |s| &s.chosen_ink[..3]);
            let text = if tab.selected { format!("${ink}{}", tab.text) } else { tab.text.clone() };
            page.raw = tab.selected;
            page.add(
                "label",
                &[
                    ("pos", &format!("-{:.3} -{:.3} -0.2", x + tab_width / 2.0, y + 0.006)),
                    ("size", &format!("{:.3} {:.3}", (tab_width - 0.02) / LARGER, LINE + 0.02)),
                    ("scale", &LARGER),
                    ("halign", &"center"),
                    ("style", &"TextTitle3"),
                    ("text", &text),
                ],
            );
            page.raw = false;
            x += tab_width + space(group) * shrink;
        }
        x += APART - space(group) * shrink;
    }
}

fn arrows_around(page: &mut Page, pager: &Pager, middle: f32, y: f32) {
    // They stay where they are from one page to the next.
    let near = if pager.text.chars().count() <= 14 { 0.15 } else { 0.18 };
    let far = near + 0.055;
    let icons = [(-far, "ArrowFirst"), (-near, "ArrowPrev"), (near, "ArrowNext"), (far, "ArrowLast")];
    for ((x, icon), action) in icons.into_iter().zip(&pager.actions) {
        // A gap where an arrow leads nowhere.
        let Some(action) = action else { continue };
        page.add(
            "quad",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.2", middle + x, y)),
                ("size", &"0.052 0.052"),
                ("halign", &"center"),
                ("style", &"Icons64x64_1"),
                ("substyle", &icon),
                ("action", action),
            ],
        );
    }
    page.add(
        "label",
        &[
            ("pos", &format!("-{middle:.3} -{:.3} -0.2", y + 0.007)),
            ("size", &format!("{:.3} {:.3}", 2.0 * near / LARGER - 0.05, LINE + 0.02)),
            ("scale", &LARGER),
            ("halign", &"center"),
            ("style", &"TextTitle3"),
            ("text", &pager.text),
        ],
    );
}

/// Of the game. The logo is a picture, for the looks that draw it.
pub(super) fn window_icon(w: &Window) -> (&'static str, &'static str) {
    match w.icon {
        _ if w.back => BACK,
        LOGO => ("Icons128x128_1", "Options"),
        icon => icon,
    }
}

/// Windows use the old relative units of the game, like XAseco, where x grows
/// to the left.
fn window(skin: Dress, w: &Window) -> String {
    let tabs = (w.bars.len() + usize::from(w.pager.is_some())) as f32 * BAR;
    let above = tabs + if w.heading.is_empty() { 0.0 } else { LINE };
    let body = w.rows.len().max(w.lines) as f32 * LINE + above;
    let width = w.width;
    let half = width / 2.0;
    let mut page = Page::dressed(Slot::Window, skin);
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
        );
    let size = format!("{HEADER} {HEADER}");
    let icon = window_icon(w);
    let picture = logo().filter(|_| w.icon == LOGO && !w.back);
    if let Some(address) = picture {
        // Square on a wide screen.
        let size = format!("{:.3} {HEADER}", HEADER * 0.76);
        let middle = ("center", "center");
        page.raw = true;
        page.add(
            "quad",
            &[
                ("pos", &"-0.055 -0.045 -0.2"),
                ("size", &size),
                ("halign", &middle.0),
                ("valign", &middle.1),
                ("image", &address),
            ],
        );
        page.raw = false;
    }
    let mut attributes: Vec<(&'static str, &dyn Display)> = vec![
        ("pos", &"-0.055 -0.045 -0.2"),
        ("size", &size),
        ("halign", &"center"),
        ("valign", &"center"),
        ("style", &icon.0),
        ("substyle", &icon.1),
    ];
    if w.back {
        attributes.push(("action", &action::BACK));
    }
    if picture.is_none() {
        page.add("quad", &attributes);
    }
    let title =
        skin.map_or_else(|| w.title.clone(), |s| format!("${}{}", &s.title[..3], s.coloured(&w.title, &s.title[..3])));
    page.raw = true;
    page.add(
        "label",
        &[
            ("pos", &"-0.10 -0.025 -0.2"),
            ("size", &format!("{:.3} {HEADER}", width - 0.27)),
            ("halign", &"left"),
            ("style", &"TextTitle2"),
            ("text", &title),
        ],
    );
    page.raw = false;
    if w.pages > 1 {
        page.add(
            "label",
            &[
                ("pos", &format!("-{:.3} -0.025 -0.2", width - 0.02)),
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
    // The lines of the window start here.
    let top = HEADER + LINE - 0.013;
    for (n, line) in w.bars.iter().enumerate() {
        bar(&mut page, line, width, top + n as f32 * BAR);
    }
    if let Some(pager) = &w.pager {
        // Above the middle of the times. The last column is only a margin.
        let start = |column: usize| w.columns.iter().take(column).sum::<f32>() / total * width + 0.025;
        let middle = (start(pager.column) + start(w.columns.len() - 2) + 0.095) / 2.0;
        arrows_around(&mut page, pager, middle, top + w.bars.len() as f32 * BAR);
    }
    let mut x = 0.0;
    for (name, column) in w.heading.iter().zip(&w.columns) {
        let column_width = column / total * width;
        page.add(
            "label",
            &[
                ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, HEADER + tabs + LINE - 0.008)),
                ("size", &format!("{:.3} {:.3}", column_width - 0.01, LINE + 0.02)),
                ("style", &text_style),
                ("text", name),
            ],
        );
        x += column_width;
    }
    for (n, row) in w.rows.iter().enumerate() {
        let y = HEADER + above + (n + 1) as f32 * LINE;
        if w.marked.contains(&n) {
            // Between the rank and the name.
            let x = 0.025 + w.columns.first().map_or(0.0, |c| c / total * width);
            page.add(
                "quad",
                &[
                    ("pos", &format!("-{:.3} -{:.3} -0.2", x - 0.026, y - 0.004)),
                    ("size", &"0.022 0.022"),
                    ("halign", &"center"),
                    ("style", &HERE.0),
                    ("substyle", &HERE.1),
                ],
            );
        }
        let mut x = 0.0;
        for (i, cell) in row.iter().enumerate() {
            let cell_width = if row.len() == 1 { width } else { w.columns.get(i).map_or(0.1, |c| c / total * width) };
            let target: Option<(&'static str, &dyn Display)> = match (&cell.action, &cell.url) {
                (Some(action), _) => Some(("action", action)),
                (None, Some(url)) if url.starts_with(GAME_LINK) => Some(("manialink", url)),
                (None, Some(url)) => Some(("url", url)),
                (None, None) => None,
            };
            // Side by side, cells of the same button have one frame.
            let same = |other: Option<&Cell>| cell.action.is_some() && other.is_some_and(|o| o.action == cell.action);
            let first = i.checked_sub(1).is_none_or(|i| !same(row.get(i)));
            if let Some(target) = target.filter(|_| first) {
                let others = row[i + 1..].iter().take_while(|c| same(Some(c))).count();
                let more: f32 = w.columns.iter().skip(i + 1).take(others).map(|c| c / total * width).sum();
                page.add(
                    "quad",
                    &[
                        ("pos", &format!("-{:.3} -{:.3} -0.15", 0.015 + x, y - 0.013)),
                        ("size", &format!("{:.3} {:.3}", cell_width + more - 0.03, LINE + 0.005)),
                        ("halign", &"left"),
                        ("style", &"Bgs1InRace"),
                        ("substyle", &"NavButton"),
                        target,
                    ],
                );
            }
            if let Some(icon) = cell.icon {
                page.add(
                    "quad",
                    &[
                        ("pos", &format!("-{:.3} -{:.3} -0.2", x + cell_width / 2.0, y - 0.011)),
                        ("size", &"0.04 0.04"),
                        ("halign", &"center"),
                        ("style", &icon.0),
                        ("substyle", &icon.1),
                    ],
                );
            }
            page.add(
                "label",
                &[
                    ("pos", &format!("-{:.3} -{:.3} -0.2", 0.025 + x, y - 0.008)),
                    (
                        "size",
                        // The text of a button stays inside it.
                        &format!(
                            "{:.3} {:.3}",
                            cell_width - if w.heading.is_empty() || target.is_some() { 0.05 } else { 0.01 },
                            LINE + 0.02
                        ),
                    ),
                    ("halign", &"left"),
                    ("style", &text_style),
                    ("text", &cell.text),
                ],
            );
            if let Some(target @ ("manialink", _)) = target {
                // The game did not follow a link to a server from the button itself, but does from this.
                let hover = hover(page.skin());
                page.add(
                    "label",
                    &[
                        ("pos", &format!("-{:.3} -{:.3} -0.25", 0.015 + x, y - 0.013)),
                        ("size", &format!("{:.3} {:.3}", cell_width - 0.03, LINE + 0.005)),
                        ("halign", &"left"),
                        ("focusareacolor1", &"0000"),
                        ("focusareacolor2", &hover),
                        target,
                        ("text", &" "),
                    ],
                );
            }
            x += cell_width;
        }
    }

    let y = 0.04 + HEADER + body;
    let mut button = |x: f32, y: f32, size: f32, icon: &str, action: Option<i64>| {
        let (pos, size) = (format!("-{x:.3} -{y:.3} -0.2"), format!("{size} {size}"));
        let mut attributes: Vec<(&'static str, &dyn Display)> = vec![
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
    let (back, on) = (w.page > 0, w.page + 1 < w.pages);
    let arrows = [
        (0.04, "ArrowFirst", action::FIRST_PAGE, back),
        (0.095, "ArrowFastPrev", action::BACK_FIVE, back),
        (width * 0.25, "ArrowPrev", action::PREVIOUS_PAGE, back),
        (width * 0.75, "ArrowNext", action::NEXT_PAGE, on),
        (width - 0.095, "ArrowFastNext", action::ON_FIVE, on),
        (width - 0.04, "ArrowLast", action::LAST_PAGE, on),
    ];
    if w.pages > 1 {
        // Five pages at once only where there are more.
        for (x, icon, action, on) in arrows.into_iter().filter(|a| w.pages > 5 || !a.1.contains("Fast")) {
            button(x, y + 0.005, 0.055, if on { icon } else { "StarGold" }, on.then_some(action));
        }
    }
    button(half, y, 0.06, "Close", Some(action::CLOSE));
    page.close("frame");
    page.finish()
}

#[cfg(test)]
mod tests {
    use super::super::{AdminButton, Cell, Editor, Gap, LiveRow, Panel, Place, RecordList, RecordRow, Screens};
    use super::*;

    /// Reads the page like the game would, to catch broken markup.
    fn check(xml: &str) {
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut sized = false;
        loop {
            match reader.read_event().unwrap_or_else(|e| panic!("{e}: {xml}")) {
                quick_xml::events::Event::Eof => break,
                quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                    let mut names = Vec::new();
                    for a in e.attributes() {
                        let a = a.unwrap();
                        let blank = a.unescape_value().unwrap().trim().is_empty();
                        names.push(if blank { "" } else { std::str::from_utf8(a.key.0).unwrap() }.to_owned());
                    }
                    let has = |name: &str| names.iter().any(|n| n == name);
                    sized |= e.name().0 == b"format" && has("textsize");
                    // The game writes larger where no size is told.
                    let text = e.name().0 == b"label" && has("text");
                    assert!(!text || sized || has("textsize") || has("style"), "a text without a size: {xml}");
                }
                _ => {}
            }
        }
    }

    #[test]
    fn the_buttons_fill_their_panel() {
        let link = DiscordButton { url: "http://a.b".into(), picture: None };
        let page = View::Menu(Some(link));
        let xml = super::super::theme("classic").draw(&page);
        let widths = xml.split("sizen=\"").filter_map(|rest| rest.split_once(" 2.1\"")?.0.parse::<f32>().ok());
        let widths: Vec<f32> = widths.collect();
        assert_eq!(widths.len(), 4);
        let (.., width, _) = Panel::Menu.area();
        assert!((widths.iter().sum::<f32>() + 0.6 - width).abs() < 0.01, "{widths:?}");
    }

    #[test]
    fn every_view_is_well_formed() {
        let cell = |text: &str, action| Cell { text: text.into(), action, url: None, icon: None };
        let list = |title: &str| RecordList {
            title: title.into(),
            action: 8,
            rows: [Some(1), Some(5), None]
                .map(|rank| RecordRow {
                    rank,
                    time: rank.map(|_| 1),
                    name: "<&>".into(),
                    own: rank.is_none(),
                    here: rank == Some(2),
                    compared: rank == Some(5),
                    action: rank.map(|_| 1_000_000),
                    replay: rank.map(|_| "http://x/?replay=a&replay=b".into()),
                })
                .into(),
        };
        let run = |comparison| {
            View::Compare(CompareLine { reference: "RPG 51".into(), comparison, with_section: true, raised: true })
        };
        super::super::find_pictures_at("http://a.b/themes");
        for page in [0, 1, 2] {
            let views = [
                View::Admin(vec![AdminButton { icon: ("Icons64x64_1", "Refresh"), action: 50 }]),
                View::Menu(None),
                View::Karma(KarmaPanel { karma: Some(76), votes: 5, global: None, own: Some(2), locked: false }),
                View::Karma(KarmaPanel {
                    karma: None,
                    votes: 0,
                    global: Some(GlobalScore::Loading),
                    own: None,
                    locked: true,
                }),
                View::Map(MapPanel { width: 100, name: "<a>".into(), author: "b&c".into(), author_time: Some(1) }),
                View::Keys,
                View::Grid,
                View::Pictures,
                View::Image("http://a.b/c.png?d=1&e=\"2\"".into()),
                View::Tiles(Tiles { visitors: 657, tracks: 921, players: (40, 40), spectators: (0, 16) }),
                View::Clock(Clock { time: "21:21".into(), zone: "UTC+1".into(), beat: 7 }),
                View::ServerName("$f00A & <b>".into()),
                View::Live(Live { width: 100, total: None, clickable: false, rows: vec![] }),
                View::Live(Live {
                    width: 150,
                    total: Some(6),
                    clickable: true,
                    rows: [(false, false, None), (false, true, Some(1)), (true, false, None)]
                        .map(|(spectator, finished, time)| LiveRow {
                            id: 3,
                            name: "<&>".into(),
                            passed: 2,
                            time,
                            finished,
                            spectator,
                            watching: spectator.then(|| "<x>".into()),
                        })
                        .into(),
                }),
                View::Sectors(crate::ui::Sectors {
                    width: 100 + 50 * page as i32,
                    driver: "$f00<a>".into(),
                    reference: (page > 1).then(|| "RPG 1".into()),
                    rows: [None, Some(Gap { total: 9, section: -9 })]
                        .map(|gap| super::super::Sector { end: "F".into(), time: 5, gap })
                        .into(),
                }),
                View::Servers(crate::ui::Servers {
                    rows: [page == 2, false]
                        .map(|full| crate::ui::OtherServer {
                            name: "A & <b>".into(),
                            login: "a_b".into(),
                            players: page,
                            full,
                        })
                        .into(),
                    asks: page == 1,
                }),
                View::Week(crate::ui::WeekPanel {
                    track: "A & <b>".into(),
                    left: "1 day left".into(),
                    prize: (page == 1).then_some(1_500),
                }),
                View::Door(crate::ui::Door { servers: vec![("<a>".into(), "b".into()); page], others: "&".into() }),
                View::Game { map_box: false, chat: page == 1, times: page == 2 },
                View::ChatCorner([Chat::Shown, Chat::Driving, Chat::Hidden][page % 3]),
                View::Film(crate::ui::Film { page, pages: 9, characters: vec!['&', '<', '★'], paused: page == 1 }),
                View::Editor(Editor {
                    panels: Panel::ALL.map(|p| (p, Place { hidden: page == 2, ..Place::default() })).into(),
                    picked: (page == 1).then_some(Panel::Local),
                    groups: Default::default(),
                    clearing: Default::default(),
                    chat: if page == 2 { Chat::Hidden } else { Chat::Shown },
                    servers: page,
                }),
                View::Times(BestTimes { personal: Some(61_230), ..Default::default() }),
                View::BestCps,
                View::Secrecs,
                View::Records(RecordsPanel { panel: Panel::Rpg, width: 130, list: list("RPG & co") }),
                View::Counter(Counter { passed: 0, total: None, raised: false }),
                View::Counter(Counter { passed: 2, total: Some(9), raised: true }),
                run(Comparison::Unavailable),
                run(Comparison::ToBeat(1)),
                run(Comparison::Gap(Gap { total: 61_000, section: -10 })),
                View::Vote(VotePanel { extends: false, yes: 1, needed: 2, left: 45, own: Some(true), may_vote: true }),
                View::Window(Window {
                    marked: vec![0],
                    title: "A & \"B\" <c>".into(),
                    icon: ("BgRaceScore2", "Podium"),
                    back: page == 1,
                    width: 1.22,
                    lines: 4,
                    columns: vec![0.2, 0.8],
                    heading: vec!["CP".into(), "Me & you".into()],
                    pager: (page == 1).then(|| super::super::Pager {
                        text: "CP 1-8 / <9>".into(),
                        column: 1,
                        actions: [None, None, Some(10_005), Some(10_006)],
                    }),
                    bars: [vec![], vec![vec![true, false]], vec![vec![true], vec![false, true]]][page]
                        .iter()
                        .map(|line| {
                            let tab = super::super::Tab { text: "<Off>".into(), action: 10_002, selected: true };
                            line.iter().map(|&choice| Group { tabs: vec![tab.clone(), tab.clone()], choice }).collect()
                        })
                        .collect(),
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
    fn the_gap_of_the_last_section_is_drawn_when_asked_for() {
        let line = |total, section, with_section| {
            let comparison = Comparison::Gap(Gap { total, section });
            compare(&CompareLine { reference: "RPG 1".into(), comparison, with_section, raised: false })
        };
        assert!(!line(2_190, 40, false).contains("(+0.04)"));
        assert!(line(2_190, 40, true).contains("(+0.04)"));
        // Also at the first checkpoint, where both are the same.
        assert!(line(310, 310, true).contains("(+0.31)"));
    }

    #[test]
    fn panels_are_sent_once() {
        let mut screens = Screens::default();
        let panel = |time| View::Times(BestTimes { tmx: Some(time), ..Default::default() });
        assert!(screens.show("a", "classic", Place::default(), &panel(1000)).is_some());
        assert!(screens.show("a", "classic", Place::default(), &panel(1000)).is_none());
        assert!(screens.show("b", "classic", Place::default(), &panel(1000)).is_some());
        assert!(screens.show("a", "unknown theme", Place::default(), &panel(2000)).unwrap().contains("2.00"));
        assert!(screens.hide("a", Slot::Vote).is_none());
        assert!(screens.hide("a", Slot::Times).is_some());
        screens.forget("b");
        assert!(screens.show("b", "classic", Place::default(), &panel(1000)).is_some());
    }

    #[test]
    fn a_sweep_empties_only_what_is_not_shown() {
        let mut screens = Screens::default();
        screens.show("a", "classic", Place::default(), &View::Times(BestTimes::default()));
        let page = screens.sweep("a");
        check(&page);
        for slot in Slot::PAGES {
            assert_eq!(page.contains(&super::super::manialink::empty(slot)), slot != Slot::Times, "{slot:?}");
        }
        assert!(page.len() < 1000, "{} bytes", page.len());
    }
}
