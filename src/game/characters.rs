//! `/chars`: which characters the game can show. Its font is not documented, so
//! the master admin clicks those that look right.

use super::{
    character_families::FAMILIES,
    commands::split,
    session::Session,
    windows::{OpenWindow, Row, Tab, button, cell},
};

use std::collections::{BTreeSet, HashSet};

const SETTING: &str = "characters";
/// Those the master admin has judged, shown or not.
const CHECKED: &str = "characters_checked";
const TITLE: &str = "Characters";
const PER_ROW: usize = 12;
const ROWS: usize = 10;
const PER_PAGE: usize = PER_ROW * ROWS;

pub(super) type Ranges = &'static [(u32, u32)];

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
    // Longer codes. The game may refuse the whole page.
    ("Emoji", &[(0x1f600, 0x1f60b), (0x1f3c1, 0x1f3c6), (0x1d400, 0x1d40b)]),
];
/// The best of the others, for names.
const DECORATION: &str = "Decoration";
/// They need a letter to stand on.
const ACCENTS: &str = "Accents";
/// A few of each family.
const NEW: &str = "New";
/// Guesses that no other group has.
const OTHERS: &str = "Others";
/// Guesses that the master admin has not judged yet.
const LEFT: &str = "Guesses";
const TICKED: &str = "$0f0";
const GUESSED: &str = "$ff0";
const UNSURE: &str = "$f80";
/// Groups next to each other in the menu.
const COLUMNS: usize = 4;

fn characters(ranges: Ranges) -> impl Iterator<Item = char> {
    ranges.iter().flat_map(|&(first, last)| first..=last).filter_map(char::from_u32)
}

/// Those of a group or a family, with its name.
fn characters_of(name: &str) -> Option<(&'static str, Vec<char>)> {
    let is = |other: &str| other.eq_ignore_ascii_case(name);
    if is(NEW) {
        let samples = FAMILIES.iter().flat_map(|f| f.samples);
        return Some((NEW, samples.filter_map(|&c| char::from_u32(c)).collect()));
    }
    let families = FAMILIES.iter().map(|f| (f.name, f.all));
    let (name, ranges) = GROUPS.iter().copied().chain(families).find(|g| is(g.0))?;
    Some((name, characters(ranges).collect()))
}

/// What is known without the master admin, who has the last word. From the
/// file `characters.json` next to the database, as in `4E00-4E01,4E03`.
#[derive(Debug, Default, serde::Deserialize)]
pub(super) struct Guess {
    visible: String,
    #[serde(default)]
    unsure: String,
}

/// What is known of each character.
struct Known {
    /// Those that the master admin ticked, in this order.
    good: String,
    ticked: HashSet<char>,
    /// Those that the master admin has the last word on.
    checked: BTreeSet<char>,
    visible: BTreeSet<char>,
    unsure: BTreeSet<char>,
}

impl Known {
    /// Only a guess, that nobody confirmed.
    fn is_guess(&self, c: char) -> bool {
        self.visible.contains(&c) && !self.checked.contains(&c) && !self.ticked.contains(&c)
    }

    fn is_on(&self, c: char) -> bool {
        self.ticked.contains(&c) || self.is_guess(c)
    }

    fn is_left(&self, c: char) -> bool {
        !self.ticked.contains(&c) && !self.checked.contains(&c)
    }

    /// As the master admin says from now on.
    fn set(&mut self, all: &[char], on: impl Fn(&Self, char) -> bool) {
        let on: HashSet<char> = all.iter().copied().filter(|&c| on(self, c)).collect();
        let off: HashSet<char> = all.iter().copied().filter(|c| !on.contains(c)).collect();
        self.good.retain(|c| !off.contains(&c));
        self.good.extend(all.iter().filter(|c| on.contains(c) && !self.ticked.contains(c)));
        self.ticked = self.good.chars().collect();
        self.checked.extend(all);
    }

    /// The least sure ones first.
    fn left(&self, touched: &HashSet<char>) -> Vec<char> {
        let sure = self.visible.iter().filter(|c| !self.unsure.contains(c));
        let all = self.unsure.iter().chain(sure).copied();
        all.filter(|&c| self.is_left(c) || touched.contains(&c)).collect()
    }

    /// Guesses that no group has.
    fn others(&self) -> Vec<char> {
        let families = FAMILIES.iter().map(|f| f.all);
        let elsewhere: HashSet<char> = GROUPS.iter().map(|g| g.1).chain(families).flat_map(characters).collect();
        self.visible.union(&self.unsure).copied().filter(|c| !elsewhere.contains(c)).collect()
    }

    fn all_of(&self, name: &str, touched: &HashSet<char>) -> Option<(&'static str, Vec<char>)> {
        match name {
            _ if name.eq_ignore_ascii_case(LEFT) => Some((LEFT, self.left(touched))),
            _ if name.eq_ignore_ascii_case(OTHERS) => Some((OTHERS, self.others())),
            _ => characters_of(name),
        }
    }
}

/// `4E00-4E01,4E03`
pub(super) fn read(ranges: &str) -> BTreeSet<char> {
    let code = |text: &str| u32::from_str_radix(text.trim(), 16).ok();
    let range = |text: &str| {
        let (first, last) = text.split_once('-').unwrap_or((text, text));
        Some(code(first)?..=code(last)?)
    };
    ranges.split(',').filter_map(range).flatten().filter_map(char::from_u32).collect()
}

fn write(characters: &BTreeSet<char>) -> String {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for code in characters.iter().map(|&c| c as u32) {
        match ranges.last_mut() {
            Some(range) if range.1 + 1 == code => range.1 = code,
            _ => ranges.push((code, code)),
        }
    }
    let text = |&(a, b): &(u32, u32)| if a == b { format!("{a:X}") } else { format!("{a:X}-{b:X}") };
    ranges.iter().map(text).collect::<Vec<_>>().join(",")
}

impl Session {
    /// The menu, one group with `group`, `group code` to change one of its
    /// characters, `group page 3` to change a whole page, `group ok` to agree
    /// with the page, `group allok` with the group, `film` for all of them.
    pub(super) fn characters(&mut self, login: &str, arguments: &str) {
        let (group, change) = split(arguments);
        if group.is_empty() {
            self.touched.clear();
            return self.characters_menu(login);
        }
        if group == "film" {
            return self.film(login, change);
        }
        let mut known = self.known_characters();
        let Some((name, mut all)) = known.all_of(group, &self.touched) else {
            return self.refuse(login, "Use /chars");
        };
        // The page they see.
        let here = self.players.get(login).and_then(|p| p.window.as_ref()).map_or(0, OpenWindow::page);
        let page_of = |page: usize| -> Vec<char> {
            all.iter().skip(page.saturating_mul(PER_PAGE)).take(PER_PAGE).copied().collect()
        };
        let mut place = 0;
        if change == "ok" {
            let shown = page_of(here);
            known.set(&shown, Known::is_on);
            self.touched.retain(|c| !shown.contains(c));
            tracing::info!("characters: agreed with {} of {name}, {} shown", shown.len(), known.ticked.len());
            // Those of the list are gone from it: the next ones took their place.
            let next = if name == LEFT { here } else { here + 1 };
            place = (next * PER_PAGE).min(all.len().saturating_sub(1));
            self.keep_characters(&known);
        } else if change == "allok" {
            let left: Vec<char> = all.iter().copied().filter(|&c| known.is_left(c)).collect();
            known.set(&left, Known::is_on);
            self.touched.clear();
            tracing::info!("characters: agreed with all {} left of {name}, {} shown", left.len(), known.ticked.len());
            self.keep_characters(&known);
            return self.characters_menu(login);
        } else if let Some(page) = change.strip_prefix("page") {
            // Unless they wrote another one.
            let page = page.trim().parse::<usize>().map_or(here, |p| p.saturating_sub(1));
            place = page.saturating_mul(PER_PAGE);
            let shown = page_of(page);
            let on = !shown.iter().all(|&c| known.is_on(c));
            known.set(&shown, |_, _| on);
            self.touched.extend(shown);
            tracing::info!("characters the game shows: {} after a page of {name}", known.ticked.len());
            self.keep_characters(&known);
        } else if !change.is_empty() {
            let code = u32::from_str_radix(change, 16).ok().and_then(char::from_u32);
            let Some((at, c)) = code.and_then(|c| Some((all.iter().position(|a| *a == c)?, c))) else {
                return self.refuse(login, "Use /chars");
            };
            place = at;
            known.set(&[c], |known, c| !known.is_on(c));
            self.touched.insert(c);
            tracing::info!("character {c} {:x}: {}", c as u32, known.is_on(c));
            self.keep_characters(&known);
        }
        if name == LEFT {
            all = known.left(&self.touched);
            if all.is_empty() {
                return self.characters_menu(login);
            }
        }
        let show = |&c: &char| {
            let on = if name == ACCENTS { "o" } else { "" };
            let colour = match () {
                () if known.ticked.contains(&c) => TICKED,
                () if known.is_guess(c) => GUESSED,
                () if known.unsure.contains(&c) && known.is_left(c) => UNSURE,
                () => "",
            };
            button(format!("{colour}{on}{c}"), format!("admin chars {name} {:x}", c as u32))
        };
        let rows: Vec<Row> = all.chunks(PER_ROW).map(|row| row.iter().map(show).collect()).collect();
        let window = OpenWindow::new(
            format!("{TITLE}: {TICKED}yes$z$s  {GUESSED}I think so$z$s  {UNSURE}not sure"),
            ("Icons128x128_1", "Browse"),
            &[1.0 / PER_ROW as f32; PER_ROW],
            rows,
        );
        let tab = |text: &str, what: &str| Tab {
            text: text.into(),
            command: format!("admin chars {name} {what}"),
            selected: false,
        };
        let mut tabs = vec![tab("All on this page", "page")];
        if all.iter().any(|&c| known.is_left(c)) {
            tabs = vec![tab("Page OK", "ok"), tabs.remove(0), tab("Everything OK", "allok")];
        }
        self.open(login, window.wide().rows_per_page(ROWS).at_row(place / PER_ROW).actions(tabs));
    }

    fn known_characters(&self) -> Known {
        let good = self.characters.clone().or_else(|| self.choice(SETTING)).unwrap_or_default();
        let guess = self.settings.characters_file.as_ref().and_then(|file| {
            let text = std::fs::read(file).ok()?;
            let guess = serde_json::from_slice::<Guess>(&text);
            guess.inspect_err(|e| tracing::warn!("cannot read {}: {e}", file.display())).ok()
        });
        let guess = guess.unwrap_or_default();
        Known {
            ticked: good.chars().collect(),
            good,
            checked: read(&self.checked.clone().or_else(|| self.choice(CHECKED)).unwrap_or_default()),
            visible: read(&guess.visible),
            unsure: read(&guess.unsure),
        }
    }

    fn keep_characters(&mut self, known: &Known) {
        let checked = write(&known.checked);
        self.choose(SETTING, known.good.clone());
        self.choose(CHECKED, checked.clone());
        (self.characters, self.checked) = (Some(known.good.clone()), Some(checked));
    }

    fn characters_menu(&mut self, login: &str) {
        let known = self.known_characters();
        let is_good = |&code: &u32| char::from_u32(code).is_some_and(|c| known.is_on(c));
        let families = FAMILIES.iter().filter(|f| f.samples.iter().any(is_good)).map(|f| f.name);
        let nothing = HashSet::new();
        let guessed = [OTHERS, LEFT].into_iter().filter(|g| known.all_of(g, &nothing).is_some_and(|g| !g.1.is_empty()));
        let groups: Vec<&str> = GROUPS.iter().map(|g| g.0).chain([NEW]).chain(families).chain(guessed).collect();
        let group = |name: &&str| {
            let all = known.all_of(name, &nothing).map_or_else(Vec::new, |(_, all)| all);
            let count =
                |colour: &str, count: usize| if count > 0 { format!(" {colour}{count}") } else { String::new() };
            let ticked = count(TICKED, all.iter().filter(|c| known.ticked.contains(c)).count());
            let guessed = count(GUESSED, all.iter().filter(|&&c| known.is_guess(c)).count());
            button(format!("{name}{ticked}{guessed}"), format!("admin chars {name}"))
        };
        let lines = groups.len().div_ceil(COLUMNS);
        let row = |i: usize| -> Row {
            let cells = (0..COLUMNS).map(|c| groups.get(i + c * lines).map_or_else(|| cell(""), group));
            cells.collect()
        };
        let window = OpenWindow::new(
            "Character groups",
            ("Icons128x128_1", "Browse"),
            &[0.25; COLUMNS],
            (0..lines).map(row).collect(),
        );
        let film = Tab { text: "Film".into(), command: "admin chars film".into(), selected: false };
        self.open(login, window.wide().actions(vec![film]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_character_is_there_twice() {
        let families = FAMILIES.iter().map(|f| f.all);
        let mut all: Vec<char> = GROUPS[1..].iter().map(|g| g.1).chain(families).flat_map(characters).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        assert!(GROUPS.iter().all(|g| !g.0.contains(' ')));
    }

    #[test]
    fn ranges_are_read_and_written() {
        let text = "41-43,45,4E00-4E01";
        assert_eq!(read(text).iter().collect::<String>(), "ABCE一丁");
        assert_eq!(write(&read(text)), text);
        assert!(read("").is_empty() && read("x,1-").is_empty() && write(&read("")).is_empty());
    }

    #[test]
    fn every_family_has_samples_of_its_own() {
        for family in FAMILIES {
            let all: Vec<char> = characters(family.all).collect();
            let samples: Vec<char> = family.samples.iter().filter_map(|&c| char::from_u32(c)).collect();
            assert!(samples.len() >= 2 && samples.iter().all(|c| all.contains(c)), "{}", family.name);
        }
        assert!(characters_of(NEW).unwrap().1.len() <= PER_PAGE, "one page");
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
