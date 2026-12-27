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

    pub fn finish(mut self) -> String {
        self.out.push_str("</manialink>");
        self.out
    }
}
