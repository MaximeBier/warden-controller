//! Small manialink writer.

use super::Slot;
use crate::rpc::xml::escape;
use std::fmt::{Display, Write};

pub fn empty(slot: Slot) -> String {
    format!("<manialink id=\"{}\"></manialink>", slot.id())
}

pub struct Page {
    out: String,
}

impl Page {
    pub fn new(slot: Slot) -> Self {
        Self { out: format!("<manialink id=\"{}\">", slot.id()) }
    }

    fn tag(&mut self, name: &str, attributes: &[(&str, &dyn Display)], end: &str) -> &mut Self {
        let _ = write!(self.out, "<{name}");
        for (key, value) in attributes {
            let _ = write!(self.out, " {key}=\"{}\"", escape(&value.to_string()));
        }
        self.out.push_str(end);
        self
    }

    pub fn open(&mut self, name: &str, attributes: &[(&str, &dyn Display)]) -> &mut Self {
        self.tag(name, attributes, ">")
    }

    pub fn add(&mut self, name: &str, attributes: &[(&str, &dyn Display)]) -> &mut Self {
        self.tag(name, attributes, "/>")
    }

    pub fn close(&mut self, name: &str) -> &mut Self {
        let _ = write!(self.out, "</{name}>");
        self
    }

    /// A piece to put into another page.
    pub fn part() -> Self {
        Self { out: String::new() }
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
    let mut attributes: Vec<(&str, &dyn Display)> = vec![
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
    let attributes: Vec<(&str, &dyn Display)> = vec![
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
    let mut attributes: Vec<(&str, &dyn Display)> =
        vec![("posn", &position), ("sizen", &size), ("style", &style), ("substyle", &substyle)];
    if let Some(action) = &action {
        attributes.push(("action", action));
    }
    page.add("quad", &attributes);
}
