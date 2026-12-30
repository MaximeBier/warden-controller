//! Small manialink writer.

use super::{Slot, skin::Skin};
use crate::rpc::xml::escape;
use std::fmt::{Display, Write};

pub fn empty(slot: Slot) -> String {
    format!("<manialink id=\"{}\"></manialink>", slot.id())
}

pub struct Page {
    out: String,
    skin: Option<&'static Skin>,
    /// The next texts already have the colours of the skin.
    pub raw: bool,
}

impl Page {
    pub fn new(slot: Slot) -> Self {
        Self::dressed(slot, None)
    }

    /// Every background and text of the classic look becomes that of the skin.
    pub fn dressed(slot: Slot, skin: Option<&'static Skin>) -> Self {
        debug_assert!(Slot::PAGES.contains(&slot), "{slot:?} would stay on the screen on another server");
        Self { out: format!("<manialink id=\"{}\">", slot.id()), skin, raw: false }
    }

    pub fn skin(&self) -> Option<&'static Skin> {
        self.skin
    }

    /// For what comes next only.
    pub fn dress(&mut self, skin: Option<&'static Skin>) {
        self.skin = skin;
    }

    fn tag(&mut self, name: &str, attributes: &[(&str, &dyn Display)], end: &str) -> &mut Self {
        let _ = write!(self.out, "<{name}");
        for (key, value) in attributes {
            let _ = write!(self.out, " {key}=\"{}\"", escape(&value.to_string()));
        }
        self.out.push_str(end);
        self
    }

    fn dressed_tag(&mut self, skin: &Skin, name: &str, attributes: &[(&'static str, &dyn Display)], end: &str) {
        let attributes = attributes.iter().map(|(key, value)| (*key, value.to_string())).collect();
        for (name, attributes) in skin.dress(name, attributes, self.raw) {
            let shown: Vec<(&str, &dyn Display)> = attributes.iter().map(|(k, v)| (*k, v as &dyn Display)).collect();
            self.tag(name, &shown, end);
        }
    }

    pub fn open(&mut self, name: &str, attributes: &[(&str, &dyn Display)]) -> &mut Self {
        self.tag(name, attributes, ">")
    }

    pub fn add(&mut self, name: &str, attributes: &[(&'static str, &dyn Display)]) -> &mut Self {
        match self.skin {
            Some(skin) => self.dressed_tag(skin, name, attributes, "/>"),
            None => {
                self.tag(name, attributes, "/>");
            }
        }
        self
    }

    pub fn close(&mut self, name: &str) -> &mut Self {
        let _ = write!(self.out, "</{name}>");
        self
    }

    /// A piece to put into another page.
    pub fn part() -> Self {
        Self { out: String::new(), skin: None, raw: false }
    }

    pub fn append(&mut self, part: Page) -> &mut Self {
        self.out.push_str(&part.out);
        self
    }

    pub fn finish(mut self) -> String {
        self.out.push_str("</manialink>");
        self.out
    }
}

/// How a label looks, in the units of the game screen.
pub struct Label {
    pub align: &'static str,
    pub size: u8,
    pub scale: f32,
    pub colour: &'static str,
    pub action: Option<i64>,
}

impl Default for Label {
    fn default() -> Self {
        Self { align: "left", size: 1, scale: 1.0, colour: "ffff", action: None }
    }
}

/// `width` is the room for the text, which the game squeezes when needed.
pub fn label(page: &mut Page, (x, y, z): (f32, f32, f32), width: f32, text: &str, look: Label) {
    let (position, size) = (format!("{x:.2} {y:.2} {z}"), format!("{width:.2} 2"));
    let mut attributes: Vec<(&'static str, &dyn Display)> = vec![
        ("posn", &position),
        ("sizen", &size),
        ("halign", &look.align),
        ("valign", &"center"),
        ("textsize", &look.size),
        ("scale", &look.scale),
        ("textcolor", &look.colour),
        ("text", &text),
    ];
    if let Some(action) = &look.action {
        attributes.push(("action", action));
    }
    page.add("label", &attributes);
}

/// Like `label`, from its top as in the widgets players know from other servers.
pub fn top_label(page: &mut Page, (x, y, z): (f32, f32, f32), width: f32, text: &str, look: Label) {
    let (position, size) = (format!("{x:.2} {y:.2} {z}"), format!("{width:.2} 1.7"));
    let attributes: Vec<(&'static str, &dyn Display)> = vec![
        ("posn", &position),
        ("sizen", &size),
        ("halign", &look.align),
        ("textsize", &look.size),
        ("scale", &look.scale),
        ("textcolor", &look.colour),
        ("text", &text),
    ];
    page.add("label", &attributes);
}

/// A picture of the game, clickable when it has an action.
pub fn quad(
    page: &mut Page,
    (x, y, z): (f32, f32, f32),
    (width, height): (f32, f32),
    (style, substyle): (&str, &str),
    action: Option<i64>,
) {
    let (position, size) = (format!("{x:.2} {y:.2} {z}"), format!("{width:.2} {height:.2}"));
    let mut attributes: Vec<(&'static str, &dyn Display)> =
        vec![("posn", &position), ("sizen", &size), ("style", &style), ("substyle", &substyle)];
    if let Some(action) = &action {
        attributes.push(("action", action));
    }
    page.add("quad", &attributes);
}

/// What closes a panel, the same everywhere.
pub fn cross(page: &mut Page, place: (f32, f32, f32), action: i64) {
    quad(page, place, (1.8, 1.8), ("Icons64x64_1", "Close"), Some(action));
}
