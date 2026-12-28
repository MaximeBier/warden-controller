//! Names and messages of TrackMania, with their `$` codes.
//!
//! Players choose them freely: only colours, bold and italic go through, as
//! values and never as text of the page.

/// The background of the page. Colours too close to it are made lighter.
const BACKGROUND: [f32; 3] = [27.0, 28.0, 30.0];
const CONTRAST: f32 = 4.5;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    pub color: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub text: String,
    pub style: Style,
}

pub fn parts(s: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut style = Style::default();
    let mut capitals = false;
    let mut add = |c: char, style: &Style, capitals: bool| {
        if hidden(c) {
            return;
        }
        if parts.last().is_none_or(|p| p.style != *style) {
            parts.push(Part { text: String::new(), style: style.clone() });
        }
        let text = &mut parts.last_mut().unwrap().text;
        if capitals { text.extend(c.to_uppercase()) } else { text.push(c) }
    };
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c != '$' {
            add(c, &style, capitals);
            continue;
        }
        let Some(code) = rest.chars().next() else { break };
        if code.is_ascii_hexdigit() {
            // Up to three digits, the missing ones are 0.
            let digits: Vec<u8> = rest.chars().map_while(|c| c.to_digit(16)).take(3).map(|d| d as u8 * 17).collect();
            rest = &rest[digits.len()..];
            let at = |i: usize| digits.get(i).copied().unwrap_or(0);
            style.color = Some(readable([at(0), at(1), at(2)]));
            continue;
        }
        rest = &rest[code.len_utf8()..];
        match code.to_ascii_lowercase() {
            '$' => add('$', &style, capitals),
            'o' => style.bold = true,
            'i' => style.italic = !style.italic,
            't' => capitals = !capitals,
            'g' => style.color = None,
            'z' => (style, capitals) = (Style::default(), false),
            // The address of a link is dropped, its text stays.
            'l' | 'h' | 'p' => {
                if let Some(end) = rest.strip_prefix('[').and_then(|link| link.find(']')) {
                    rest = &rest[end + 2..];
                }
            }
            _ => {}
        }
    }
    parts
}

pub fn plain(s: &str) -> String {
    parts(s).into_iter().map(|p| p.text).collect()
}

/// For a search without upper case nor colours.
pub fn searchable(s: &str) -> String {
    plain(s).to_lowercase()
}

/// What would break the line, or show the text in another order than it is.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn luminance(c: [f32; 3]) -> f32 {
    let [r, g, b] = c.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn readable(color: [u8; 3]) -> [u8; 3] {
    let mut c = color.map(f32::from);
    while (luminance(c) + 0.05) / (luminance(BACKGROUND) + 0.05) < CONTRAST {
        c = c.map(|v| v + (255.0 - v) * 0.1);
    }
    c.map(|v| v as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_read_like_in_the_game() {
        for (name, text) in [
            ("$f00Re$zd $o$$5 $l[http://x.y]link$l é", "Red $5 link é"),
            ("$w$f00Big$o\n$sName", "BigName"),
            ("$fxyz", "xyz"),
            ("ab$", "ab"),
            ("$l[open", "[open"),
            ("$éa", "a"),
            ("$tup$t down", "UP down"),
            ("a\u{202e}b", "ab"),
        ] {
            assert_eq!(plain(name), text, "{name}");
        }
        let two = parts("$o$fffA$zB");
        assert_eq!(two[0].style, Style { color: Some([255; 3]), bold: true, italic: false });
        assert_eq!(two[1].style, Style::default());
    }

    #[test]
    fn dark_colours_can_be_read() {
        for c in [[0, 0, 0], [0, 0, 255], [51, 0, 0]] {
            let c = readable(c).map(f32::from);
            assert!((luminance(c) + 0.05) / (luminance(BACKGROUND) + 0.05) >= CONTRAST - 0.1);
        }
        assert_eq!(readable([255, 136, 0]), [255, 136, 0]);
    }
}
