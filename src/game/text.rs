//! Times, nicknames and chat colours.

/// Chat colours, the same as in XAseco.
pub mod color {
    pub const SERVER: &str = "$ff0";
    pub const HIGHLIGHT: &str = "$fff";
    /// What stands out in a window, a little warmer than its white text.
    pub const IN_WINDOW: &str = "$ffc";
    /// The record a player compares with, in a list.
    pub const COMPARED: &str = "$ff0";
    pub const MESSAGE: &str = "$39f";
    pub const RECORD: &str = "$0f3";
    pub const RANK: &str = "$ff3";
    pub const ERROR: &str = "$f00$i";
    pub const ADMIN: &str = "$ff0";
    pub const JUKEBOX: &str = "$fa0";
    pub const VOTE: &str = "$f8f";
    pub const KARMA: &str = "$ff0";
    /// Gaps of a run: faster, slower.
    pub const AHEAD: &str = "$6bf";
    pub const BEHIND: &str = "$f76";
}

/// `12:34.56`, or `1:02:03.45` from one hour. Hundredths are cut, not rounded.
pub fn time(ms: u32) -> String {
    let (h, m, s, c) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms / 10 % 100);
    match (h, m) {
        (0, 0) => format!("{s}.{c:02}"),
        (0, _) => format!("{m}:{s:02}.{c:02}"),
        _ => format!("{h}:{m:02}:{s:02}.{c:02}"),
    }
}

/// `+1.23`, `-1:02.30`. Negative is faster.
pub fn gap(ms: i64) -> String {
    let (sign, ms) = (["-", "", "+"][(ms.signum() + 1) as usize], ms.unsigned_abs());
    format!("{sign}{}", time(u32::try_from(ms).unwrap_or(u32::MAX)))
}

/// `3h 05min` or `12min`, for play time.
pub fn duration(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    if minutes >= 60 { format!("{}h {:02}min", minutes / 60, minutes % 60) } else { format!("{minutes}min") }
}

/// `01:11:55`, or `11:55` in the last hour.
pub fn countdown(seconds: i64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// `5 min ago`, `3 days ago`.
pub fn ago(seconds: i64) -> String {
    let (count, unit) = match seconds.max(0) {
        s @ ..3600 => return format!("{} min ago", s / 60),
        s @ ..86_400 => (s / 3600, "hour"),
        s => (s / 86_400, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

/// `28/12/2026`, from a number of days since 1970.
pub fn date(days: i64) -> String {
    let day =
        i32::try_from(days).ok().and_then(|days| ::time::Date::from_julian_day(days.checked_add(2_440_588)?).ok());
    day.map_or_else(String::new, |d| format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year()))
}

/// What a `$` code does.
enum Code<'a> {
    Text(char),
    Format(&'a str),
}

fn codes(s: &str) -> impl Iterator<Item = Code<'_>> {
    let mut rest = s;
    std::iter::from_fn(move || {
        let c = rest.chars().next()?;
        if c != '$' {
            rest = &rest[c.len_utf8()..];
            return Some(Code::Text(c));
        }
        let after = &rest[1..];
        let len = match after.chars().next() {
            None => 1,
            Some('$') => {
                rest = &rest[2..];
                return Some(Code::Text('$'));
            }
            // A colour takes up to three hexadecimal digits.
            Some(c) if c.is_ascii_hexdigit() => 1 + after.chars().take(3).take_while(char::is_ascii_hexdigit).count(),
            Some('l' | 'L' | 'h' | 'H' | 'p' | 'P') => {
                let link = after[1..].strip_prefix('[').and_then(|l| l.find(']'));
                2 + link.map_or(0, |end| end + 2)
            }
            Some(c) => 1 + c.len_utf8(),
        };
        let (code, tail) = rest.split_at(len);
        rest = tail;
        Some(Code::Format(code))
    })
}

pub fn capitalised(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The text alone, without colours, styles and links. Safe to show again.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for code in codes(s) {
        match code {
            Code::Text('$') => out.push_str("$$"),
            Code::Text(c) if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

/// A name somebody chose. Keeps colours, drops what breaks the layout: size,
/// links, line breaks. The colours are in capitals, so that a theme knows them
/// from those of Warden and leaves them alone.
pub fn colored(s: &str) -> String {
    dressed(s, false)
}

/// The same with its bold and narrow letters: the name of a server as in the list of the game.
pub fn styled(s: &str) -> String {
    dressed(s, true)
}

fn dressed(s: &str, letters: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for code in codes(s) {
        match code {
            Code::Text('$') => out.push_str("$$"),
            Code::Text(c) if !c.is_control() => out.push(c),
            Code::Format(f) => match f.as_bytes().get(1).map(u8::to_ascii_lowercase) {
                Some(b'n' | b'o') if letters => out.push_str(f),
                Some(b'w' | b'n' | b'l' | b'h' | b'p' | b'o' | b'm') | None => {}
                Some(c) if c.is_ascii_hexdigit() => out.push_str(&f.to_ascii_uppercase()),
                _ => out.push_str(f),
            },
            _ => {}
        }
    }
    out
}

/// With what `value` knows in the place of each `{word}`. `None` when it misses one.
pub fn filled<'a>(s: &str, value: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some((before, (word, after))) = rest.split_once('{').and_then(|(b, a)| Some((b, a.split_once('}')?))) {
        out.push_str(before);
        out.push_str(value(word)?);
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

/// With other colours. `ink` is the one of the text without any.
/// The colours of a name never change.
pub fn recoloured(s: &str, ink: &str, change: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(s.len());
    for code in codes(s) {
        match code {
            Code::Text('$') => out.push_str("$$"),
            Code::Text(c) => out.push(c),
            Code::Format(f) if f.len() == 4 && f[1..].chars().all(|c| c.is_ascii_hexdigit()) => {
                out.push('$');
                if of_warden(&f[1..]) { out.push_str(&change(&f[1..])) } else { out.push_str(&f[1..]) }
            }
            Code::Format(f @ ("$z" | "$Z")) => out.extend([f, "$", ink]),
            Code::Format("$g" | "$G") => out.extend(["$", ink]),
            Code::Format(f) => out.push_str(f),
        }
    }
    out
}

/// Not chosen by somebody for a name. Warden has none of only digits in its lists.
fn of_warden(colour: &str) -> bool {
    colour.chars().any(|c| c.is_ascii_lowercase())
}

/// The colours of the names in a text, as in `F00`.
pub fn name_colours(s: &str) -> impl Iterator<Item = &str> {
    codes(s)
        .filter_map(|code| match code {
            Code::Format(f) if f.len() == 4 && f[1..].chars().all(|c| c.is_ascii_hexdigit()) => Some(&f[1..]),
            _ => None,
        })
        .filter(|c| !of_warden(c))
}

/// With a full stop at the end, unless it has its own or ends with a value,
/// such as a time, that a point would change.
pub fn sentence(s: &str) -> String {
    let ends_with_a_word = plain(s).trim_end().chars().last().is_some_and(|c| c.is_alphabetic() || c == ')');
    format!("{s}{}", if ends_with_a_word { "." } else { "" })
}

/// Text for a case-insensitive search.
/// Accents and look-alikes become simple letters: names are full of them.
pub fn searchable(s: &str) -> String {
    plain(s).to_lowercase().chars().map(simple).collect()
}

fn simple(c: char) -> char {
    match c {
        _ if c.is_ascii() => c,
        // Letters as wide as Chinese ones.
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c).to_ascii_lowercase(),
        _ => LOOK_ALIKES.iter().find(|(_, like)| like.contains(c)).map_or(c, |(letter, _)| *letter),
    }
}

#[rustfmt::skip]
const LOOK_ALIKES: &[(char, &str)] = &[
    ('a', "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặαλдⱥª"),
    ('b', "ḃḅḇβßвьƀ"),
    ('c', "çćĉċčḉ¢©ςсↄƈ"),
    ('d', "ďḋḍḏḑḓđðδ∂ɗ"),
    ('e', "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệεєзе€ɛə"),
    ('f', "ḟƒ"),
    ('g', "ĝğġģǧǵḡɠ"),
    ('h', "ĥȟḣḥḧḩḫẖнħђ"),
    ('i', "ìíîïĩīĭįǐȉȋḭḯỉịιıіɨ¡"),
    ('j', "ĵǰјʝ"),
    ('k', "ķǩḱḳḵκкƙ"),
    ('l', "ĺļľḷḹḻḽłℓ£ɭ"),
    ('m', "ḿṁṃмϻ"),
    ('n', "ñńņňǹṅṇṉṋηпийŋɳ"),
    ('o', "òóôõöōŏőơǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợøοσөθоф"),
    ('p', "ṕṗρрþ"),
    ('q', "ҩ"),
    ('r', "ŕŗřȑȓṙṛṝṟягʀ®"),
    ('s', "śŝşšșṡṣṥṧṩ§ѕ"),
    ('t', "ţťțṫṭṯṱẗτтŧƭ†"),
    ('u', "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữựυμцµ"),
    ('v', "ṽṿν√ѵ"),
    ('w', "ŵẁẃẅẇẉẘωшщψ"),
    ('x', "ẋẍχж×х"),
    ('y', "ýÿŷȳẏẙỳỵỷỹүу¥γч"),
    ('z', "źżžẑẓẕƶ"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_end_with_a_full_stop() {
        assert_eq!(
            ["left after $fff7 min", "Skipped!", "ann 28.00", "(done)"].map(sentence),
            ["left after $fff7 min.", "Skipped!", "ann 28.00", "(done)."]
        );
    }

    #[test]
    fn searches_do_not_need_the_exact_letters() {
        assert_eq!(searchable("$f00É$0f0xαltátiøn Ł ｒPG 夜"), "exaltation l rpg 夜");
    }

    #[test]
    fn times() {
        assert_eq!((time(8_990), time(59_999)), ("8.99".into(), "59.99".into()));
        assert_eq!(time(754_560), "12:34.56");
        assert_eq!(time(5_400_010), "1:30:00.01");
        assert_eq!([gap(-1_230), gap(62_300), gap(50), gap(0)], ["-1.23", "+1:02.30", "+0.05", "0.00"]);
        assert_eq!(gap(3_750_000), "+1:02:30.00");
        assert_eq!([ago(90), ago(3600), ago(3 * 86_400)], ["1 min ago", "1 hour ago", "3 days ago"]);
        assert_eq!(duration(3 * 3600 + 5 * 60 + 59), "3h 05min");
    }

    #[test]
    fn nicknames() {
        assert_eq!(plain("$f00Re$zd $o$$5 $l[http://x.y]link$l é"), "Red $$5 link é");
        assert_eq!(colored("$w$f00Big$o\n$sName"), "$F00Big$sName");
        assert_eq!(styled("$o$n$9a0Big$w$iName"), "$o$n$9A0Big$iName");
        // Short colours, and codes cut at the end of the name.
        assert_eq!(plain("$fxyz"), "xyz");
        assert_eq!(plain("ab$"), "ab");
        assert_eq!(plain("$l[open"), "[open");
        assert_eq!(plain("$éa"), "a");
    }
}
