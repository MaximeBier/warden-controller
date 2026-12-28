//! `/chars`: which characters the game can show. Its font is not documented, so
//! the master admin clicks those that look right.

use super::{
    commands::split,
    session::Session,
    windows::{OpenWindow, Row, Tab, button},
};
use crate::store::Write;

const SETTING: &str = "characters";
const PER_ROW: usize = 12;
const ROWS: usize = 10;

/// To try, by kind.
const GROUPS: &[(&str, &str)] = &[
    ("Stars", "★☆✪✫✭✯✰✶✦✧⋆⭐※⁂٭"),
    ("Symbols", "♥♡♦♣♠♪♫●○◎◆◇■□▲△▼▽►◄☺☻☼♀♂☠✓✔✖✗∞≈≠≤≥√∑∂∆∏∫∩"),
    ("Arrows", "←↑→↓↔⇒⇔➤➜"),
    ("Signs", "–—‘’“”„†‡•…‰‹›€™№"),
    ("Lines", "─│┌┐└┘├┤┼═║█▓▒░▌▐▀▄"),
    (
        "Japanese",
        "、。〃々〆〇〈〉《》「」『』【】〒〔〕〖〗〠〡〢〣〤〥〦〧〨〩〰〶のシツッノメレムヒイけしゝマモジー・",
    ),
    ("Letters", "①②③⑨ⒶⓌⓡ㊊㊋㊣㉿ＷＡＲＤＥＮ！～｜ẀẁẂẃẄẅỲỳẠạẼẽ유웃ㅇㅅㅎᆢაეთოღჯ六乌匕尺丹山己千王工ʀɴɢɱᴡ"),
    (
        "Accents",
        "\u{947}\u{948}\u{945}\u{946}\u{953}\u{954}\u{e47}\u{e4b}\u{e4c}\u{e4d}\u{962}\u{963}\u{941}\u{943}\u{944}\u{952}\u{e3a}\u{308}",
    ),
];

impl Session {
    /// `group` shows one, `group code` changes one of its characters.
    pub(super) fn characters(&mut self, login: &str, arguments: &str) {
        let (group, code) = split(arguments);
        let mut good = self.store.setting(&self.settings.key, SETTING).unwrap_or_default();
        if let Some(known) = &self.characters {
            good.clone_from(known);
        }
        if let Some(c) = u32::from_str_radix(code, 16).ok().and_then(char::from_u32) {
            match good.contains(c) {
                true => good.retain(|g| g != c),
                false => good.push(c),
            }
            tracing::info!("characters the game shows: {good}");
            let server = self.settings.key.clone();
            self.save(Write::Setting { server, name: SETTING.into(), value: good.clone() });
            self.characters = Some(good.clone());
        }
        let chosen = GROUPS.iter().position(|g| g.0.eq_ignore_ascii_case(group)).unwrap_or(0);
        let tab = |(i, g): (usize, &(&str, _))| Tab {
            text: g.0.to_owned(),
            command: format!("admin chars {}", g.0),
            selected: i == chosen,
        };
        let tabs = GROUPS.iter().enumerate().map(tab).collect();
        let (name, characters) = GROUPS[chosen];
        let show = |&c: &char| {
            // An accent needs a letter to stand on.
            let on = if name == "Accents" { "o" } else { "" };
            let text = if good.contains(c) { format!("$0f0{on}{c}") } else { format!("{on}{c}") };
            button(text, format!("admin chars {name} {:x}", c as u32))
        };
        let rows: Vec<Row> =
            characters.chars().collect::<Vec<_>>().chunks(PER_ROW).map(|row| row.iter().map(show).collect()).collect();
        let window = OpenWindow::new(
            "Characters: click those that show correctly",
            ("Icons128x128_1", "Browse"),
            &[1.0 / PER_ROW as f32; PER_ROW],
            rows,
        );
        self.open(login, window.wide().rows_per_page(ROWS).tabs(tabs));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_character_is_there_twice() {
        let mut all: Vec<char> = GROUPS.iter().flat_map(|g| g.1.chars()).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        assert!(GROUPS.iter().all(|g| g.1.chars().count() <= PER_ROW * ROWS && !g.0.contains(' ')));
    }
}
