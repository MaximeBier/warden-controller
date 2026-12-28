//! Other materials for the classic look: the same panels at the same places, with
//! plain colours instead of the backgrounds of the game. No picture to download.

use super::{Panel, Theme, View, classic};
use crate::game::text;

/// Colours are `rgba` with one hexadecimal digit each, as the game wants them.
/// Empty means nothing is drawn.
pub struct Skin {
    pub name: &'static str,
    pub panel: &'static str,
    pub window: &'static str,
    /// Around both.
    border: &'static str,
    /// Behind a title, and the line below it.
    head: &'static str,
    line: &'static str,
    pub title: &'static str,
    pub ink: &'static str,
    /// For what matters less.
    pub dim: &'static str,
    /// The first three records and the names of values.
    top: &'static str,
    /// The line of the player.
    pub own: &'static str,
    pub own_ink: &'static str,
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
    /// The counter and the comparison are one card at the top of the screen.
    pub card: Option<&'static str>,
}

pub static PARCHMENT: Skin = Skin {
    name: "parchment",
    panel: "edaf",
    window: "edaf",
    border: "741f",
    head: "",
    line: "821f",
    title: "821f",
    ink: "321f",
    dim: "754f",
    top: "821f",
    own: "821f",
    own_ink: "fecf",
    button: "9634",
    chosen: "321f",
    chosen_ink: "fecf",
    hover: "fff6",
    votes: ["255f", "821f", "fecf"],
    light: true,
    brightness: 4.0,
    card: None,
};

const DARK: Skin = Skin {
    name: "smoke",
    panel: "111a",
    window: "111c",
    border: "",
    head: "",
    line: "",
    title: "ffff",
    ink: "ffff",
    dim: "dddf",
    top: "fc4f",
    own: "fc45",
    own_ink: "ffff",
    button: "fff2",
    chosen: "fc4f",
    chosen_ink: "112f",
    hover: "fff4",
    votes: ["3a6d", "d43d", "ffff"],
    light: false,
    brightness: 10.0,
    card: Some("111c"),
};

pub static SMOKE: Skin = DARK;

pub static VEIL: Skin = Skin {
    name: "veil",
    panel: "000a",
    window: "000c",
    line: "5fbf",
    top: "5fbf",
    own: "5fbd",
    own_ink: "021f",
    chosen: "5fbf",
    chosen_ink: "021f",
    card: Some("000c"),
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
    card: Some("013d"),
    ..DARK
};

impl Theme for Skin {
    fn name(&self) -> &'static str {
        self.name
    }

    fn draw(&'static self, view: &View) -> String {
        classic::draw(Some(self), view)
    }

    fn home(&self, panel: Panel) -> (i32, i32) {
        // From above the race time to the top of the screen.
        if self.card.is_some() && panel == Panel::Counter { (0, 810) } else { (0, 0) }
    }
}

type Attributes = Vec<(&'static str, String)>;

fn value<'a>(attributes: &'a Attributes, key: &str) -> Option<&'a str> {
    attributes.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
}

fn numbers(text: Option<&str>) -> Vec<f32> {
    text.unwrap_or("").split(' ').filter_map(|n| n.parse().ok()).collect()
}

impl Skin {
    /// What the page gets instead of a tag of the classic look.
    pub(super) fn dress(&self, name: &str, mut attributes: Attributes, raw: bool) -> Vec<(&'static str, Attributes)> {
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
                (Some("BgsPlayerCard"), Some(_)) => self.surface(attributes, self.panel),
                (Some("Bgs1InRace"), Some("BgWindow1")) => self.surface(attributes, self.window),
                (Some("Bgs1InRace"), Some("BgList")) => vec![],
                (Some("Bgs1InRace"), Some("BgButtonSmall")) => self.surface(attributes, self.chosen),
                (Some("Bgs1InRace"), Some(_)) => self.surface(attributes, self.button),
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
                    let mut text = text::recoloured(value, ink, |c| self.readable(c));
                    // A shadow only blurs dark letters.
                    if self.light {
                        text = text.replace("$s", "");
                    }
                    // Without a colour of its own, the style of the game gives one.
                    *value = if coloured || text.trim().is_empty() { text } else { format!("${ink}{text}") };
                }
                _ => {}
            }
        }
    }

    /// Three digits, as in a `$f00`.
    pub(super) fn readable(&self, colour: &str) -> String {
        let digits: Vec<f32> = colour.chars().filter_map(|c| c.to_digit(16)).map(|d| d as f32).collect();
        let [r, g, b] = digits[..] else { return colour.into() };
        let brightness = r * 0.3 + g * 0.59 + b * 0.11;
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

    /// Plain, or a button which the game lights up under the mouse.
    fn surface(&self, mut attributes: Attributes, colour: &str) -> Vec<(&'static str, Attributes)> {
        attributes.retain(|(key, _)| !matches!(*key, "style" | "substyle"));
        if value(&attributes, "action").or(value(&attributes, "url")).is_some() {
            let hover = self.hover.into();
            attributes.extend([
                ("focusareacolor1", colour.into()),
                ("focusareacolor2", hover),
                ("text", " ".to_owned()),
            ]);
            return vec![("label", attributes)];
        }
        let big = colour == self.panel || colour == self.window;
        if !big || self.border.is_empty() {
            attributes.push(("bgcolor", colour.into()));
            return vec![("quad", attributes)];
        }
        let mut inside = attributes.clone();
        // Windows count from the right, 64 times larger.
        let old = value(&attributes, "size").is_some();
        let (right, edge, front) = if old { (-1.0, 1.0 / 64.0, -0.01) } else { (1.0, 1.0, 0.005) };
        let size = numbers(value(&attributes, if old { "size" } else { "sizen" }));
        let mut at = numbers(value(&attributes, if old { "pos" } else { "posn" }));
        at.resize(3, 0.0);
        inside.retain(|(key, _)| !matches!(*key, "pos" | "posn" | "size" | "sizen"));
        let place = format!("{:.4} {:.4} {:.3}", at[0] + right * 0.15 * edge, at[1] - 0.2 * edge, at[2] + front);
        let room = format!("{:.4} {:.4}", size[0] - 0.3 * edge, size[1] - 0.4 * edge);
        inside.extend([
            (if old { "pos" } else { "posn" }, place),
            (if old { "size" } else { "sizen" }, room),
            ("bgcolor", colour.into()),
        ]);
        attributes.push(("bgcolor", self.border.into()));
        vec![("quad", attributes), ("quad", inside)]
    }

    fn title(&self, mut attributes: Attributes, thin: f32) -> Vec<(&'static str, Attributes)> {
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
        let text = text::recoloured("$o$fffA$zB$$fff", "321", |c| PARCHMENT.readable(c));
        assert_eq!(text, "$o$321A$z$321B$$fff");
    }
}
