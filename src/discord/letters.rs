//! The game draws letters one after the other, whatever they are. Discord
//! follows the rules of each writing: a Hebrew letter in a name of the game
//! turns the whole line round, and an accent of Hindi has no letter to sit on.

/// Not seen. What follows it goes on from left to right.
const LEFT_TO_RIGHT: char = '\u{200e}';
/// What is between them has a direction of its own: the one of its first letter.
const ALONE: (char, char) = ('\u{2068}', '\u{2069}');
/// Accents on the same letter. More would cover the lines around.
const ACCENTS: usize = 2;

/// Not seen, or only there to change what is around.
pub fn is_hidden(c: char) -> bool {
    let empty =
        matches!(c, '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}');
    let direction =
        matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}');
    let special =
        matches!(c, '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}');
    c.is_control() || empty || direction || special
}

/// Hebrew, Arabic and the like, with their accents.
fn is_right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// Drawn on the letter before.
fn is_accent(c: char) -> bool {
    let latin = matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}');
    let hebrew =
        matches!(c, '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c1}' | '\u{5c2}' | '\u{5c4}' | '\u{5c5}' | '\u{5c7}');
    let arabic = matches!(c, '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6dc}' | '\u{6df}'..='\u{6e4}' | '\u{6e7}' | '\u{6e8}' | '\u{6ea}'..='\u{6ed}');
    latin || hebrew || arabic
}

/// The accents of Hindi. Players put them on any letter.
fn is_hindi_accent(c: char) -> bool {
    matches!(c, '\u{900}'..='\u{903}' | '\u{93a}'..='\u{93c}' | '\u{93e}'..='\u{94f}' | '\u{951}'..='\u{957}' | '\u{962}' | '\u{963}')
}

/// The one of Latin letters that looks the same. The others have none.
fn same_accent(c: char) -> Option<char> {
    Some(match c {
        '\u{945}' => '\u{306}',
        '\u{946}' => '\u{309}',
        '\u{947}' | '\u{953}' => '\u{300}',
        '\u{948}' => '\u{30f}',
        '\u{952}' => '\u{331}',
        '\u{954}' => '\u{301}',
        _ => return None,
    })
}

/// Accents without their letter get a dotted circle from Discord: they become
/// those of Latin letters, or go. Letters stay what they are.
pub fn on_their_letters(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let (mut hindi, mut accents) = (false, 0);
    for c in words.chars() {
        let c = match c {
            c if !is_hindi_accent(c) => {
                hindi = matches!(c, '\u{904}'..='\u{97f}');
                c
            }
            c if hindi => {
                out.push(c);
                continue;
            }
            c => match same_accent(c) {
                Some(same) => same,
                None => continue,
            },
        };
        accents = if is_accent(c) { accents + 1 } else { 0 };
        // Letters of Hebrew and Arabic may need more, and have their own places for them.
        if accents <= ACCENTS || is_right_to_left(c) {
            out.push(c);
        }
    }
    out
}

/// A word that mixes writings is a drawing, and goes from left to right as in
/// the game. A word of Hebrew or Arabic alone is one, and stays readable.
pub fn in_their_order(words: &str) -> String {
    if !words.contains(is_right_to_left) {
        return words.to_owned();
    }
    let mut out = String::with_capacity(words.len() + 16);
    for word in words.split_inclusive(char::is_whitespace) {
        if !word.contains(is_right_to_left) || !word.contains(|c: char| c.is_alphabetic() && !is_right_to_left(c)) {
            out.push_str(word);
            continue;
        }
        let mut before = false;
        for c in word.chars() {
            if !is_accent(c) {
                if before || is_right_to_left(c) {
                    out.push(LEFT_TO_RIGHT);
                }
                before = is_right_to_left(c);
            }
            out.push(c);
        }
        if before {
            out.push(LEFT_TO_RIGHT);
        }
    }
    // What comes next is not a part of it.
    out.push(LEFT_TO_RIGHT);
    out
}

/// A message in Hebrew or Arabic begins on the right, whatever is before it.
pub fn message(words: String) -> String {
    let first = words.chars().find(|c| c.is_alphabetic() || *c == LEFT_TO_RIGHT);
    if first.is_some_and(is_right_to_left) { format!("{}{words}{}", ALONE.0, ALONE.1) } else { words }
}

/// A line of Warden begins on the left, even with a name that does not.
pub fn line(line: String) -> String {
    if line.contains(is_right_to_left) { format!("{LEFT_TO_RIGHT}{line}") } else { line }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: &str = "\u{200e}";

    #[test]
    fn names_are_drawn_as_in_the_game() {
        let name = |s: &str| in_their_order(&on_their_letters(s));
        assert_eq!(name("Ann"), "Ann");
        assert_eq!(name("הab"), format!("{L}ה{L}ab{L}"));
        assert_eq!(name("aאבb"), format!("a{L}א{L}ב{L}b{L}"));
        assert_eq!(name("aהָ"), format!("a{L}הָ{L}{L}"), "the accent stays on its letter");
        assert_eq!(name("שלום ann"), format!("שלום ann{L}"));
        assert_eq!(name("wै.°ॅ"), "w\u{30f}.°\u{306}");
        assert_eq!(name("aॢb हिन्दी"), "ab हिन्दी");
        assert_eq!(name("e\u{301}\u{302}\u{303}\u{304}x"), "e\u{301}\u{302}x");
        assert_eq!(name("שָּׁ"), format!("שָּׁ{L}"), "three are usual there");
    }

    #[test]
    fn messages_stay_readable() {
        assert_eq!(message("gg".into()), "gg");
        let hebrew = message(in_their_order("שלום לכולם?"));
        assert_eq!(hebrew, format!("\u{2068}שלום לכולם?{L}\u{2069}"));
        assert_eq!(message(in_their_order("gg שלום")), format!("gg שלום{L}"));
        assert_eq!(line("**ann**: gg".into()), "**ann**: gg");
        assert!(line(hebrew).starts_with(L));
    }
}
