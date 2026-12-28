//! `/chars`: which characters the game can show. Its font is not documented, so
//! the master admin clicks those that look right.

use super::{
    commands::split,
    session::Session,
    windows::{OpenWindow, Row, Tab, button, cell},
};

const SETTING: &str = "characters";
const TITLE: &str = "Characters";
const PER_ROW: usize = 12;
const ROWS: usize = 10;
const PER_PAGE: usize = PER_ROW * ROWS;

type Ranges = &'static [(u32, u32)];

/// To try, by kind: from the first code to the last one.
const GROUPS: &[(&str, Ranges)] = &[
    // Seen in the pictures of its font.
    (
        DECORATION,
        &[
            (0x3010, 0x3029),
            (0x3030, 0x3037),
            (0xe3f, 0xe3f),
            (0xe4f, 0xe4f),
            (0xe5a, 0xe5b),
            (0x950, 0x950),
            (0x964, 0x965),
            (0x46a, 0x47c),
            (0x482, 0x482),
            (0x3a8, 0x3a9),
            (0x39e, 0x39e),
            (0xa4, 0xa4),
            (0xa7, 0xa7),
            (0xab, 0xab),
            (0xb6, 0xb7),
            (0xbb, 0xbb),
            (0xd7, 0xd7),
        ],
    ),
    ("Brackets", &[(0x3001, 0x303f)]),
    ("Latin", &[(0xa1, 0xac), (0xae, 0x24f), (0x1e00, 0x1eff)]),
    ("Greek", &[(0x370, 0x377), (0x37a, 0x3ff), (0x1f00, 0x1fff)]),
    ("Cyrillic", &[(0x400, 0x482), (0x48a, 0x52f)]),
    ("Hebrew", &[(0x5be, 0x5be), (0x5c0, 0x5c0), (0x5c3, 0x5c3), (0x5d0, 0x5f4)]),
    ("Thai", &[(0xe01, 0xe30), (0xe32, 0xe33), (0xe3f, 0xe46), (0xe4f, 0xe5b), (0xe81, 0xeb0)]),
    ("Indian", &[(0x904, 0x939), (0x950, 0x950), (0x958, 0x961), (0x964, 0x97f), (0x985, 0x9b9), (0xb85, 0xbb9)]),
    (
        ACCENTS,
        &[
            (0x300, 0x36f),
            (0x483, 0x487),
            (0x591, 0x5bd),
            (0x5bf, 0x5bf),
            (0x5c1, 0x5c2),
            (0x64b, 0x65f),
            (0x901, 0x903),
            (0x93c, 0x93c),
            (0x93e, 0x94d),
            (0x951, 0x957),
            (0x962, 0x963),
            (0xe31, 0xe31),
            (0xe34, 0xe3a),
            (0xe47, 0xe4e),
            (0x20d0, 0x20f0),
            (0x3099, 0x309a),
        ],
    ),
    ("Hiragana", &[(0x3041, 0x3096), (0x309b, 0x309f)]),
    ("Katakana", &[(0x30a0, 0x30ff), (0x31f0, 0x31ff)]),
    ("Jamo", &[(0x1100, 0x115e), (0x1161, 0x11ff)]),
    ("Hangul", &[(0xac00, 0xd7a3)]),
    ("Ideograms", &[(0x4e00, 0x9fa5)]),
    ("Wide", &[(0xff01, 0xff60), (0xffe0, 0xffe6)]),
    // Not seen there, but it may take some from elsewhere.
    ("Symbols", &[(0x2600, 0x26ff), (0x2b12, 0x2b1a), (0x2b50, 0x2b55), (0x22c6, 0x22c6), (0x66d, 0x66d)]),
    ("Dingbats", &[(0x2701, 0x27be)]),
    ("Shapes", &[(0x25a0, 0x25ff)]),
    ("Lines", &[(0x2500, 0x259f)]),
    ("Arrows", &[(0x2190, 0x21ff), (0x27f5, 0x27ff)]),
    ("Signs", &[(0x2010, 0x2027), (0x2030, 0x205e), (0x20a0, 0x20bf), (0x2100, 0x214f)]),
    ("Numbers", &[(0x2070, 0x2071), (0x2074, 0x208e), (0x2150, 0x218b), (0x2460, 0x24ff)]),
    ("Maths", &[(0x2200, 0x22c5), (0x22c7, 0x22ff), (0x2300, 0x23ff)]),
    ("Circled", &[(0x3200, 0x32ff)]),
    ("Squares", &[(0x3300, 0x33ff)]),
    ("Halfwidth", &[(0xff61, 0xff9f), (0xffa1, 0xffbe)]),
    ("Bopomofo", &[(0x3105, 0x312f), (0x31a0, 0x31bf)]),
    ("Korean", &[(0x3131, 0x3163), (0x3165, 0x318e)]),
    ("Radicals", &[(0x2e80, 0x2e99), (0x2e9b, 0x2ef3), (0x2f00, 0x2fd5)]),
    ("Phonetic", &[(0x250, 0x2ff), (0x1d00, 0x1dbf)]),
    ("Armenian", &[(0x531, 0x58a)]),
    ("Arabic", &[(0x60c, 0x64a), (0x660, 0x66c), (0x66e, 0x6d5), (0xfb50, 0xfbb1), (0xfe80, 0xfefc)]),
    ("Georgian", &[(0x10a0, 0x10ff)]),
    ("Cherokee", &[(0x13a0, 0x13f5)]),
    ("Runes", &[(0x16a0, 0x16f8)]),
    ("Braille", &[(0x2801, 0x28ff)]),
];
/// The best of the others, for names.
const DECORATION: &str = "Decoration";
/// They need a letter to stand on.
const ACCENTS: &str = "Accents";
/// Groups next to each other in the menu.
const COLUMNS: usize = 4;

fn characters(ranges: Ranges) -> impl Iterator<Item = char> {
    ranges.iter().flat_map(|&(first, last)| first..=last).filter_map(char::from_u32)
}

impl Session {
    /// The menu, one group with `group`, `group code` to change one of its
    /// characters, `group page 3` to change a whole page.
    pub(super) fn characters(&mut self, login: &str, arguments: &str) {
        let (group, change) = split(arguments);
        if group.is_empty() {
            return self.characters_menu(login);
        }
        let Some(&(name, ranges)) = GROUPS.iter().find(|g| g.0.eq_ignore_ascii_case(group)) else {
            return self.refuse(login, "Use /chars");
        };
        let all: Vec<char> = characters(ranges).collect();
        let mut good = self.good_characters();
        let mut place = 0;
        if let Some(page) = change.strip_prefix("page") {
            // The page they see, unless they wrote another one.
            let here = self.players.get(login).and_then(|p| p.window.as_ref()).map_or(0, OpenWindow::page);
            let page = page.trim().parse::<usize>().map_or(here, |p| p.saturating_sub(1));
            place = page.saturating_mul(PER_PAGE);
            let shown: Vec<char> = all.iter().skip(place).take(PER_PAGE).copied().collect();
            match shown.iter().all(|&c| good.contains(c)) {
                true => good.retain(|g| !shown.contains(&g)),
                false => good.extend(shown.iter().filter(|&&c| !good.contains(c)).collect::<Vec<_>>()),
            }
            tracing::info!("characters the game shows: {} after a page of {name}", good.chars().count());
            self.keep_characters(good.clone());
        } else if !change.is_empty() {
            let code = u32::from_str_radix(change, 16).ok().and_then(char::from_u32);
            let Some((at, c)) = code.and_then(|c| Some((all.iter().position(|a| *a == c)?, c))) else {
                return self.refuse(login, "Use /chars");
            };
            place = at;
            match good.contains(c) {
                true => good.retain(|g| g != c),
                false => good.push(c),
            }
            tracing::info!("character {c} {:x}: {}", c as u32, good.contains(c));
            self.keep_characters(good.clone());
        }
        let show = |&c: &char| {
            let on = if name == ACCENTS { "o" } else { "" };
            let text = if good.contains(c) { format!("$0f0{on}{c}") } else { format!("{on}{c}") };
            button(text, format!("admin chars {name} {:x}", c as u32))
        };
        let rows: Vec<Row> = all.chunks(PER_ROW).map(|row| row.iter().map(show).collect()).collect();
        let window = OpenWindow::new(
            format!("{TITLE}: click those that show correctly"),
            ("Icons128x128_1", "Browse"),
            &[1.0 / PER_ROW as f32; PER_ROW],
            rows,
        );
        let page =
            Tab { text: "All on this page".into(), command: format!("admin chars {name} page"), selected: false };
        self.open(login, window.wide().rows_per_page(ROWS).at_row(place / PER_ROW).actions(vec![page]));
    }

    fn good_characters(&self) -> String {
        self.characters.clone().or_else(|| self.choice(SETTING)).unwrap_or_default()
    }

    fn keep_characters(&mut self, good: String) {
        self.choose(SETTING, good.clone());
        self.characters = Some(good);
    }

    fn characters_menu(&mut self, login: &str) {
        let good = self.good_characters();
        let group = |&(name, ranges): &(&str, Ranges)| {
            let count = good.chars().filter(|&c| ranges.iter().any(|r| (r.0..=r.1).contains(&(c as u32)))).count();
            let count = if count > 0 { format!(" $0f0{count}") } else { String::new() };
            button(format!("{name}{count}"), format!("admin chars {name}"))
        };
        let lines = GROUPS.len().div_ceil(COLUMNS);
        let row = |i: usize| -> Row {
            let cells = (0..COLUMNS).map(|c| GROUPS.get(i + c * lines).map_or_else(|| cell(""), group));
            cells.collect()
        };
        let window = OpenWindow::new(
            "Character groups",
            ("Icons128x128_1", "Browse"),
            &[0.25; COLUMNS],
            (0..lines).map(row).collect(),
        );
        self.open(login, window.wide());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_character_is_there_twice() {
        let mut all: Vec<char> = GROUPS[1..].iter().flat_map(|g| characters(g.1)).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        assert!(GROUPS.iter().all(|g| !g.0.contains(' ')));
    }

    #[test]
    fn nothing_that_was_offered_before_is_missing() {
        let known = "★☆✪✫✭✯✰✶✦✧⋆⭐※⁂٭♥♪♫☠✓∞≈∆∏⇒➤„†€™№█▓、。〃々〆〇〢〰〶のシツッ゛ー・①ⒶⓌ㊊㉿ＷＡ｜Ẁẽŵ유웃ㅇᆢაღჯ六王ʀɴɱᴡ\u{947}\u{e47}\u{308}";
        assert_eq!(
            known.chars().filter(|&c| !GROUPS.iter().any(|g| characters(g.1).any(|a| a == c))).collect::<String>(),
            ""
        );
    }
}
