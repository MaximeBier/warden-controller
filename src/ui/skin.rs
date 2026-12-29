//! Other materials for the classic look: the same panels at the same places, with
//! plain colours or pictures instead of the backgrounds of the game.

use super::{Slot, Theme, View, classic, manialink::Page};
use crate::game::text;
use std::sync::OnceLock;

/// Where the pictures of the themes are, with a slash at the end.
static PICTURES: OnceLock<String> = OnceLock::new();

/// Once, when the program starts. Themes made of pictures are not there without it.
pub fn find_pictures_at(address: &str) {
    let _ = PICTURES.set(format!("{}/", address.trim_end_matches('/')));
}

/// The picture on the button of Warden, instead of an icon of the game.
static LOGO: OnceLock<String> = OnceLock::new();

pub fn use_logo(address: &str) {
    let _ = LOGO.set(address.into());
}

pub fn logo() -> Option<&'static str> {
    LOGO.get().map(String::as_str)
}

/// Colours are `rgba` with one hexadecimal digit each, as the game wants them.
/// Empty means nothing is drawn.
pub struct Skin {
    pub name: &'static str,
    pub panel: &'static str,
    pub window: &'static str,
    /// Behind a title, and the line below it.
    head: &'static str,
    line: &'static str,
    pub title: &'static str,
    pub ink: &'static str,
    /// For what matters less.
    pub dim: &'static str,
    /// The first three records and the names of values.
    top: &'static str,
    /// No panel behind the counter and the best times, which stand over the track.
    pub(super) bare: bool,
    /// The line of the player.
    pub own: &'static str,
    pub own_ink: &'static str,
    /// Behind what only looks like a button.
    button: &'static str,
    pub chosen: &'static str,
    pub chosen_ink: &'static str,
    pub hover: &'static str,
    /// Buttons to vote for or against a map, with their text.
    pub votes: [&'static str; 3],
    /// Colours of names and messages stay readable: above this brightness on a
    /// dark background, below it on a light one.
    light: bool,
    brightness: f32,
    /// Drawn with pictures, in a folder of this name. `panel` and `window` are
    /// only for what has no picture.
    pub pictures: bool,
    /// Of the run against another one: ahead, behind, not driven yet.
    pub faster: &'static str,
    pub slower: &'static str,
    pub to_come: &'static str,
    /// A gap written on one of the first two.
    pub on_gap: &'static str,
}

pub static PARCHMENT: Skin = Skin {
    name: "parchment",
    panel: "edaf",
    window: "edaf",
    head: "",
    line: "",
    title: "821f",
    ink: "321f",
    dim: "754f",
    top: "821f",
    bare: false,
    own: "821f",
    own_ink: "fecf",
    button: "9632",
    chosen: "321f",
    chosen_ink: "fecf",
    hover: "fff6",
    votes: ["255f", "821f", "fecf"],
    light: true,
    brightness: 4.0,
    pictures: true,
    faster: "147f",
    slower: "a11f",
    to_come: "3213",
    on_gap: "fecf",
};

const DARK: Skin = Skin {
    name: "smoke",
    panel: "111a",
    window: "111c",
    head: "",
    line: "",
    title: "ffff",
    ink: "ffff",
    dim: "dddf",
    top: "fc4f",
    bare: false,
    own: "fc45",
    own_ink: "ffff",
    button: "fff2",
    chosen: "fc4f",
    chosen_ink: "112f",
    hover: "fff4",
    votes: ["3a6d", "d43d", "ffff"],
    light: false,
    brightness: 10.0,
    pictures: false,
    faster: "5bff",
    slower: "f65f",
    to_come: "fff3",
    on_gap: "111f",
};

pub static SMOKE: Skin = DARK;

pub static VEIL: Skin = Skin {
    name: "veil",
    bare: true,
    panel: "000a",
    window: "000c",
    line: "5fbf",
    top: "5fbf",
    own: "5fbd",
    own_ink: "021f",
    chosen: "5fbf",
    chosen_ink: "021f",
    ..DARK
};

pub static MIDNIGHT: Skin = Skin {
    name: "midnight",
    panel: "013b",
    window: "013d",
    head: "0139",
    line: "df4f",
    top: "df4f",
    own: "df4f",
    own_ink: "124f",
    chosen: "df4f",
    chosen_ink: "124f",
    ..DARK
};

/// From here on, letters are lost on paper.
const LIGHT_NAME: f32 = 7.0;

/// From 0 to 15.
fn brightness(colour: &str) -> f32 {
    colour.chars().filter_map(|c| c.to_digit(16)).zip([0.3, 0.59, 0.11]).map(|(d, part)| d as f32 * part).sum()
}

impl Theme for Skin {
    fn name(&self) -> &'static str {
        self.name
    }

    fn draw(&'static self, view: &View) -> String {
        classic::draw(Some(self), view)
    }

    fn is_ready(&self) -> bool {
        !self.pictures || PICTURES.get().is_some()
    }

    fn has_pictures(&self) -> bool {
        self.pictures
    }
}

/// The sheets of paper, lines and buttons which are drawn: the size each is made
/// for, in units of the screen. The nearest one is stretched.
const PICTURES_OF: [(&str, f32, f32); 37] = [
    ("paper-14_95x8_7", 14.95, 8.7),
    ("paper-14_95x10_75", 14.95, 10.75),
    ("paper-14_95x14_1", 14.95, 14.1),
    ("paper-14_95x17_7", 14.95, 17.7),
    ("paper-14_95x21_3", 14.95, 21.3),
    ("paper-14_95x26_7", 14.95, 26.7),
    ("paper-21x5_9", 21.0, 5.9),
    ("paper-21x9_5", 21.0, 9.5),
    ("paper-21x12_2", 21.0, 12.2),
    ("paper-21x14_9", 21.0, 14.9),
    ("paper-21x20_3", 21.0, 20.3),
    ("paper-10_4x8", 10.4, 8.0),
    ("paper-28x4_2", 28.0, 4.2),
    ("paper-54x3_5", 54.0, 3.5),
    ("paper-19_6x3_2", 19.6, 3.2),
    ("paper-16x2_3", 16.0, 2.3),
    ("paper-9x2_3", 9.0, 2.3),
    ("paper-6_4x2_1", 6.4, 2.1),
    ("paper-4_6x6_5", 4.6, 6.5),
    ("paper-12x5", 12.0, 5.0),
    ("window-78x47", 78.0, 47.0),
    ("window-78x35", 78.0, 35.0),
    ("window-78x23", 78.0, 23.0),
    ("window-100x44", 100.0, 44.0),
    ("window-54x30", 54.0, 30.0),
    ("rule-15", 14.95, 0.85),
    ("rule-21", 21.0, 0.85),
    ("rule-76", 76.0, 0.85),
    ("own-14", 14.15, 1.9),
    ("own-20", 20.2, 1.9),
    ("own-76", 76.0, 2.5),
    ("button-12", 12.3, 2.7),
    ("chosen-12", 12.3, 2.7),
    ("button-7", 7.0, 2.4),
    ("chosen-7", 7.0, 2.4),
    ("button-2", 2.1, 1.7),
    ("chosen-2", 2.1, 1.7),
];

/// Drawn with ink. The game keeps its own icon for the others.
const ICONS: [&str; 31] = [
    "ArrowFastNext",
    "ArrowFastPrev",
    "ArrowFirst",
    "ArrowGreen",
    "ArrowLast",
    "ArrowNext",
    "ArrowPrev",
    "ArrowRed",
    "Browse",
    "Buddies",
    "Camera",
    "Challenge",
    "ClipPlay",
    "ClipRewind",
    "Close",
    "LoadTrack",
    "Manialink",
    "NewTrack",
    "Options",
    "Outbox",
    "Podium",
    "ProfileAdvanced",
    "Race",
    "Rankings",
    "Refresh",
    "ScoreReplay",
    "Statistics",
    "ToolLeague1",
    "TrackInfo",
    "Trophy",
    "Warmup",
];

type Attributes = Vec<(&'static str, String)>;
type Tags = Vec<(&'static str, Attributes)>;

fn value<'a>(attributes: &'a Attributes, key: &str) -> Option<&'a str> {
    attributes.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
}

fn numbers(text: Option<&str>) -> Vec<f32> {
    text.unwrap_or("").split(' ').filter_map(|n| n.parse().ok()).collect()
}

/// A line of a list, which is no button to look at.
fn in_a_list(place: &Area) -> bool {
    place.width > place.height * 8.0 || place.old && place.height < 3.0
}

/// A place on the screen, in units from the left and the top. Windows use older
/// ones: 64 times larger, and from the right.
struct Area {
    left: f32,
    top: f32,
    /// As written, because windows may leave it out.
    depth: Option<String>,
    width: f32,
    height: f32,
    old: bool,
}

impl Area {
    fn of(attributes: &Attributes) -> Self {
        let old = value(attributes, "size").is_some();
        let (at, room) = if old { ("pos", "size") } else { ("posn", "sizen") };
        let (place, size) = (numbers(value(attributes, at)), numbers(value(attributes, room)));
        let nth = |list: &[f32], i: usize| list.get(i).copied().unwrap_or(0.0) * if old { 64.0 } else { 1.0 };
        let (width, height) = (nth(&size, 0), nth(&size, 1));
        let before = |key| match value(attributes, key) {
            Some("center") => 0.5,
            Some("right" | "bottom") => 1.0,
            _ => 0.0,
        };
        Self {
            left: nth(&place, 0) * if old { -1.0 } else { 1.0 } - width * before("halign"),
            top: nth(&place, 1) + height * before("valign"),
            depth: value(attributes, at).and_then(|p| p.split(' ').nth(2)).map(str::to_owned),
            width,
            height,
            old,
        }
    }

    fn with(&self, image: String) -> Attributes {
        let Self { left, top, width, height, .. } = *self;
        let (at, room, unit) = if self.old { ("pos", "size", 64.0) } else { ("posn", "sizen", 1.0) };
        let depth = self.depth.as_ref().map(|d| format!(" {d}")).unwrap_or_default();
        let left = if self.old { -left / unit } else { left };
        vec![
            (at, format!("{left:.4} {:.4}{depth}", top / unit)),
            (room, format!("{:.4} {:.4}", width / unit, height / unit)),
            ("image", image),
        ]
    }
}

/// Too small to be seen, but on the screen: the game may not fetch what is beside it.
pub(super) fn all_pictures() -> String {
    let mut page = Page::new(Slot::Pictures);
    let icons = ICONS.iter().copied().chain(["cup-won", "cup-left"]).map(|name| format!("icon-{name}"));
    let papers = PICTURES_OF.iter().map(|(name, ..)| *name).chain(["ribbon"]).map(str::to_owned);
    for name in papers.chain(icons) {
        page.add("quad", &[("posn", &"-63.9 47.9 -40"), ("sizen", &"0.01 0.01"), ("image", &PARCHMENT.picture(&name))]);
    }
    page.finish()
}

impl Skin {
    /// What the page gets instead of a tag of the classic look.
    pub(super) fn dress(&self, name: &str, mut attributes: Attributes, raw: bool) -> Tags {
        match name {
            "label" | "format" => {
                if !raw {
                    self.write(&mut attributes);
                }
                vec![(if name == "label" { "label" } else { "format" }, attributes)]
            }
            _ => match (value(&attributes, "style"), value(&attributes, "substyle")) {
                // Only buttons are known to react to a key.
                _ if value(&attributes, "actionkey").is_some() => vec![("quad", attributes)],
                (Some("BgsPlayerCard"), Some("BgRacePlayerName")) => self.title(attributes, 0.14),
                (Some("Bgs1InRace"), Some("BgTitle2")) => self.title(attributes, 0.003),
                (Some(a), Some(b)) if (a, b) == classic::OWN => self.surface(attributes, self.own, Some("own")),
                (Some(a), Some(b)) if (a, b) == classic::BANNER => self.surface(attributes, self.panel, Some("ribbon")),
                (Some("BgsPlayerCard"), Some(_)) => self.surface(attributes, self.panel, Some("paper")),
                (Some("Bgs1InRace"), Some("BgWindow1")) => self.surface(attributes, self.window, Some("window")),
                (Some("Bgs1InRace"), Some("BgList")) => vec![],
                (Some("Bgs1InRace"), Some("BgButtonSmall")) => self.surface(attributes, self.chosen, Some("chosen")),
                (Some("Bgs1InRace"), Some(_)) => self.surface(attributes, self.button, Some("button")),
                // An empty place of the classic look.
                (_, Some("StarGold")) if self.pictures => vec![],
                (_, Some(icon)) if self.pictures => {
                    let name = ICONS.contains(&icon).then(|| format!("icon-{icon}"));
                    vec![("quad", name.map_or(attributes.clone(), |name| self.icon(&name, attributes)))]
                }
                _ if value(&attributes, "image").is_some_and(|i| logo().is_some_and(|l| i == l)) => {
                    vec![("quad", attributes)]
                }
                _ if self.pictures => {
                    // The cups of ManiaKarma.
                    if let Some((_, image)) = attributes.iter_mut().find(|(key, _)| *key == "image") {
                        *image = self.picture(if image.contains("gold") { "icon-cup-won" } else { "icon-cup-left" });
                    }
                    vec![("quad", attributes)]
                }
                _ => vec![("quad", attributes)],
            },
        }
    }

    fn write(&self, attributes: &mut Attributes) {
        let coloured = value(attributes, "textcolor").is_some();
        for (key, value) in attributes.iter_mut() {
            match *key {
                "textcolor" => {
                    *value = match value.as_str() {
                        "ffff" | "ddef" => self.ink.into(),
                        "cccf" | "dddf" => self.dim.into(),
                        "ff0f" | "fc0f" => self.top.into(),
                        other => format!("{}f", self.readable(&other[..3])),
                    }
                }
                "text" => {
                    let ink = &self.ink[..3];
                    let text = self.coloured(value, ink);
                    // Without a colour of its own, the style of the game gives one.
                    *value = if coloured || text.trim().is_empty() { text } else { format!("${ink}{text}") };
                }
                _ => {}
            }
        }
    }

    /// Between two places that do not follow each other.
    pub(super) fn gap_line(&self) -> &'static str {
        if self.light { "821a" } else { "fffa" }
    }

    /// Too bright for a name to stand on.
    pub(super) fn bright_line(&self) -> bool {
        !self.light && self.own_ink != self.ink
    }

    pub(super) fn own_name_ink(&self) -> &'static str {
        if self.bright_line() { self.ink } else { self.own_ink }
    }

    /// Colours of Warden follow the skin, those of names stay as they are.
    pub(super) fn coloured(&self, text: &str, ink: &str) -> String {
        let text = text::recoloured(text, ink, |c| self.readable(c));
        if !self.light {
            return text;
        }
        // A shadow only blurs dark letters, and light ones need it.
        let text = text.replace("$s", "").replace("$S", "");
        if !self.has_light_names(&text) {
            return text;
        }
        format!("$s{}", text.replace("$z", "$z$s").replace("$Z", "$Z$s"))
    }

    /// Names keep their colours, even those of the paper.
    fn has_light_names(&self, text: &str) -> bool {
        text::name_colours(text).any(|c| brightness(c) > LIGHT_NAME)
    }

    /// Three digits, as in a `$f00`.
    pub(super) fn readable(&self, colour: &str) -> String {
        let digits: Vec<f32> = colour.chars().filter_map(|c| c.to_digit(16)).map(|d| d as f32).collect();
        let [r, g, b] = digits[..] else { return colour.into() };
        let brightness = brightness(colour);
        let grey = r.max(g).max(b) - r.min(g).min(b) < 3.0;
        let new: Box<dyn Fn(f32) -> f32> = match self.light {
            true if grey => return self.ink[..3].into(),
            true if brightness > self.brightness => Box::new(|d| d * self.brightness / brightness),
            false if brightness < self.brightness => {
                Box::new(|d| d + (15.0 - d) * (self.brightness - brightness) / (15.0 - brightness))
            }
            _ => return colour.into(),
        };
        digits.into_iter().map(|d| format!("{:x}", new(d).round() as u8)).collect()
    }

    fn picture(&self, name: &str) -> String {
        format!("{}{}/{name}.png", PICTURES.get().map_or("", String::as_str), self.name)
    }

    /// Plain, or a button which the game lights up under the mouse.
    fn surface(&self, mut attributes: Attributes, colour: &str, picture: Option<&str>) -> Tags {
        attributes.retain(|(key, _)| !matches!(*key, "style" | "substyle"));
        let is_button = ["action", "url", "manialink"].iter().any(|key| value(&attributes, key).is_some());
        let on_a_line = is_button && picture == Some("button");
        let picture = picture.filter(|_| self.pictures);
        let mut out = match picture.and_then(|p| self.paper(&attributes, p)) {
            Some(quad) => {
                let behind = matches!(picture, Some("paper" | "window" | "own" | "chosen"));
                let plain = behind.then(|| ("quad", Self::behind(&attributes, colour)));
                plain.into_iter().chain([("quad", quad)]).collect()
            }
            None if on_a_line => self.drawn_button(&attributes),
            None if is_button => vec![],
            None => {
                attributes.push(("bgcolor", colour.into()));
                return vec![("quad", attributes)];
            }
        };
        if is_button {
            let plain = if out.is_empty() && !on_a_line { colour } else { "0000" };
            attributes.extend([
                ("focusareacolor1", plain.to_owned()),
                ("focusareacolor2", self.hover.into()),
                ("text", " ".to_owned()),
            ]);
            out.push(("label", attributes));
        }
        out
    }

    /// A button without a picture. The place of the text is a tag of its own.
    fn drawn_button(&self, attributes: &Attributes) -> Tags {
        let place = Area::of(attributes);
        let (width, height) = (place.width, place.height);
        // From the left and the top of the button.
        let part = |(x, y): (f32, f32), (width, height): (f32, f32), colour: &str| {
            let (left, top) = (place.left + x, place.top - y);
            let mut quad = Area { left, top, width, height, depth: place.depth.clone(), ..place }.with(String::new());
            quad.retain(|(key, _)| *key != "image");
            quad.push(("bgcolor", colour.to_owned()));
            ("quad", quad)
        };
        // The lines of the paper are enough.
        if self.pictures {
            return vec![];
        }
        if in_a_list(&place) {
            return vec![part((0.0, height - 0.13), (width, 0.13), "fff4")];
        }
        vec![
            part((0.15, 0.15), (width - 0.3, height - 0.3), "fff1"),
            part((0.15, 0.15), (0.25, height - 0.3), self.top),
        ]
    }

    /// Text stays readable until the game has the picture. Torn edges hide this.
    fn behind(attributes: &Attributes, colour: &str) -> Attributes {
        const INSIDE: f32 = 0.3;
        let place = Area::of(attributes);
        // The older units also go the other way.
        let back = if place.old { 0.0005 } else { -0.005 };
        let depth = place.depth.as_deref().and_then(|d| d.parse::<f32>().ok()).unwrap_or(0.0) + back;
        let plain = Area {
            left: place.left + INSIDE,
            top: place.top - INSIDE,
            depth: Some(format!("{depth:.4}")),
            width: place.width - 2.0 * INSIDE,
            height: place.height - 2.0 * INSIDE,
            ..place
        };
        let mut quad = plain.with(String::new());
        quad.retain(|(key, _)| *key != "image");
        quad.push(("bgcolor", colour.into()));
        quad
    }

    /// A panel at this place, in a theme with pictures.
    pub(super) fn sheet(&self, (x, y, z): (f32, f32, f32), (width, height): (f32, f32)) -> Option<Attributes> {
        let place = vec![("posn", format!("{x} {y} {z}")), ("sizen", format!("{width} {height}"))];
        self.pictures.then(|| self.paper(&place, "paper")).flatten()
    }

    /// Sheets go a little beyond the place itself, with their torn edges. None for
    /// a line of a list, which is no button to look at.
    fn paper(&self, attributes: &Attributes, group: &str) -> Option<Attributes> {
        let place = Area::of(attributes);
        if group == "button" && in_a_list(&place) {
            return None;
        }
        if group == "ribbon" {
            return Some(place.with(self.picture(group)));
        }
        let far = |w: f32, h: f32| (place.width / w).ln().abs() + (place.height / h).ln().abs();
        let (name, w, h) = *PICTURES_OF
            .iter()
            .filter(|(name, ..)| name.starts_with(group))
            .min_by(|a, b| far(a.1, a.2).total_cmp(&far(b.1, b.2)))?;
        let edge = if matches!(group, "paper" | "window") { (0.614, 0.846) } else { (0.0, 0.0) };
        let (x, y) = (edge.0 * place.width / w, edge.1 * place.height / h);
        let whole = Area {
            left: place.left - x,
            top: place.top + y,
            width: place.width + 2.0 * x,
            height: place.height + 2.0 * y,
            ..place
        };
        Some(whole.with(self.picture(name)))
    }

    fn icon(&self, name: &str, mut attributes: Attributes) -> Attributes {
        /// The width of a square of this height on a wide screen.
        const SQUARE: f32 = 0.726;
        let place = Area::of(&attributes);
        let height = place.height * 0.64;
        let width = height * SQUARE;
        let left = place.left + (place.width - width) / 2.0;
        let top = place.top - (place.height - height) / 2.0;
        let new = Area { left, top, width, height, ..place }.with(self.picture(name));
        attributes.retain(|(key, _)| {
            !matches!(*key, "style" | "substyle" | "halign" | "valign") && new.iter().all(|(k, _)| k != key)
        });
        attributes.extend(new);
        attributes
    }

    fn title(&self, mut attributes: Attributes, thin: f32) -> Tags {
        if self.pictures {
            let bar = Area::of(&attributes);
            // Drawn in the middle of its picture, on the bottom of the bar.
            let line = Area { top: bar.top - bar.height + 0.4, height: 0.85, ..bar };
            return self.paper(&line.with(String::new()), "rule").map(|line| ("quad", line)).into_iter().collect();
        }
        attributes.retain(|(key, _)| !matches!(*key, "style" | "substyle"));
        let mut out = Vec::new();
        if !self.head.is_empty() {
            let mut head = attributes.clone();
            head.push(("bgcolor", self.head.into()));
            out.push(("quad", head));
        }
        if !self.line.is_empty() {
            let (at, size) = if value(&attributes, "size").is_some() { ("pos", "size") } else { ("posn", "sizen") };
            let (place, room) = (numbers(value(&attributes, at)), numbers(value(&attributes, size)));
            attributes.retain(|(key, _)| *key != at && *key != size);
            attributes.extend([
                (at, format!("{} {:.3} {}", place[0], place[1] - room[1], place[2])),
                (size, format!("{} {thin}", room[0])),
                ("bgcolor", self.line.into()),
            ]);
            out.push(("quad", attributes));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_stay_readable() {
        assert_eq!(PARCHMENT.readable("fff"), "321");
        assert_eq!(PARCHMENT.readable("821"), "821");
        assert_eq!(SMOKE.readable("000"), "aaa");
        assert_eq!(SMOKE.readable("ff0"), "ff0");
        assert_eq!(PARCHMENT.coloured("$s$o$fffA$zB$$fff", "321"), "$o$321A$z$321B$$fff");
    }

    /// Whatever the theme and the place, a player sees the colours others chose.
    #[test]
    fn names_keep_their_colours() {
        use crate::ui::*;
        let nickname = "$w$fffA$000B$ff0C$00fD$s$F0fE$i$8f8F$080G$abcH";
        let name = || text::colored(nickname);
        let row = |own, rank| RecordRow {
            rank,
            time: Some(1),
            name: name(),
            own,
            compared: !own,
            action: None,
            replay: None,
        };
        let cell = |text| Cell { text, action: Some(10_001), url: None, icon: None };
        let live = |watching| LiveRow {
            id: 1,
            name: name(),
            passed: 1,
            time: Some(1),
            finished: false,
            spectator: watching,
            watching: watching.then(name),
        };
        let mut views = vec![
            View::ServerName(name()),
            View::Map(MapPanel { width: 100, name: name(), author: name(), author_time: None }),
            View::Live(Live {
                width: 100,
                open: true,
                total: None,
                clickable: true,
                rows: vec![live(false), live(true)],
            }),
            View::Records(RecordsPanel {
                panel: Panel::Rpg,
                width: 100,
                list: RecordList {
                    title: "RPG Records".into(),
                    action: 8,
                    rows: vec![row(false, Some(1)), row(true, Some(2)), row(false, Some(9))],
                },
            }),
            View::Window(Window {
                marked: vec![0],
                title: format!("Records of {}$z  1", name()),
                icon: ("BgRaceScore2", "Podium"),
                back: false,
                width: 1.0,
                lines: 1,
                columns: vec![1.0],
                heading: vec![],
                pager: None,
                bars: vec![],
                rows: vec![vec![cell(name())], vec![cell(format!("$0f0On {}", name()))]],
                page: 0,
                pages: 1,
            }),
        ];
        views.extend(GapLook::ALL.map(|look| {
            View::Compare(CompareLine {
                reference: "RPG 1".into(),
                name: name(),
                comparison: Comparison::ToBeat(1),
                passed: 0,
                total: None,
                steps: vec![],
                look,
                raised: false,
            })
        }));
        // What each letter looks like, whatever is written between them.
        let colours = |text: &str| {
            let (mut colour, mut out) = (String::new(), String::new());
            let mut rest = text;
            while let Some(c) = rest.chars().next() {
                let hex = rest.len() > 3 && c == '$' && rest[1..].chars().take(3).all(|c| c.is_ascii_hexdigit());
                if hex {
                    colour = rest[1..4].to_lowercase();
                    rest = &rest[4..];
                } else if c == '$' {
                    rest = &rest[2..];
                } else {
                    out += &format!("{colour}{c} ");
                    rest = &rest[c.len_utf8()..];
                }
            }
            out
        };
        let chosen = colours(&nickname.replace("$F0f", "$f0f"));
        for theme in THEMES {
            for view in &views {
                let page = theme.draw(view);
                let shown: Vec<_> = page.split('"').filter(|t| t.contains("A$000")).collect();
                let expected = page.matches("B$").count();
                assert_eq!(shown.len(), expected, "{}: {page}", theme.name());
                for text in shown {
                    assert!(colours(text).contains(&chosen), "{}: {text} for {view:?}", theme.name());
                }
            }
            assert!(theme.draw(&views[0]).contains("A$000"), "{}", theme.name());
        }
    }

    #[test]
    fn a_sheet_of_paper_fits_the_place() {
        let paper = |at: &'static str, place: &str, room: &'static str, size: &str| {
            let attributes = vec![(at, place.to_owned()), (room, size.to_owned())];
            PARCHMENT.paper(&attributes, "paper").unwrap()
        };
        let panel = paper("posn", "10 20 0.1", "sizen", "14.95 21.3");
        assert_eq!(value(&panel, "posn"), Some("9.3860 20.8460 0.1"));
        assert_eq!(value(&panel, "sizen"), Some("16.1780 22.9920"));
        assert!(value(&panel, "image").unwrap().ends_with("parchment/paper-14_95x21_3.png"));
        // In a window, more to the left is a larger number.
        let window = paper("pos", "0.5 0.25", "size", "0.4375 0.065625");
        assert_eq!(value(&window, "pos"), Some("0.5096 0.2632"));
        assert_eq!(value(&window, "size"), Some("0.4567 0.0921"));
    }

    #[test]
    fn lines_of_a_list_are_not_drawn_as_buttons() {
        let button = |size: &str| vec![("posn", "0 0 0".to_owned()), ("sizen", size.to_owned())];
        assert!(PARCHMENT.paper(&button("9 2.5"), "button").is_some());
        assert!(PARCHMENT.paper(&button("35 3"), "button").is_none());
    }
}
