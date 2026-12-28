//! What a line looks like in Discord. Names, chat and tracks come from players:
//! they can neither call anybody, nor change the look of the rest.

use super::Room;
use crate::{
    config::Shown,
    game::{News, text},
    log::without_addresses,
};

/// Discord takes 2000 characters in one message.
pub const LONGEST: usize = 1900;

/// Shows these words as they are.
pub fn safe(words: &str) -> String {
    let mut out = String::with_capacity(words.len() + 8);
    let mut rest = words.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            // They break the line, or write it backwards.
            '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' => {}
            c if c.is_control() => {}
            '\\' | '*' | '_' | '~' | '`' | '|' | '<' | '>' | '[' | ']' | '#' => out.extend(['\\', c]),
            // Nobody is called, even by a client that shows it as a call.
            '@' => out.extend(['@', '\u{200b}']),
            // The addresses players write do not become links.
            ':' if rest.peek() == Some(&'/') => out.extend(['\\', ':']),
            c => out.push(c),
        }
    }
    out
}

/// Which server it is about, and whether the lines need its name.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tag {
    /// Its place in the configuration.
    pub server: usize,
    /// Where everybody reads.
    pub open: bool,
    /// Where only the owner does.
    pub hidden: bool,
}

fn bold(name: &str) -> String {
    match safe(name).trim() {
        "" => "?".to_owned(),
        name => format!("**{name}**"),
    }
}

/// Discord counts as JavaScript does.
pub fn size(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Cuts a line that is too long for one message.
fn cut(line: String) -> String {
    if size(&line) <= LONGEST {
        return line;
    }
    let mut left = LONGEST - 1;
    let short: String =
        line.chars().take_while(|c| left.checked_sub(c.len_utf16()).map(|n| left = n).is_some()).collect();
    // Half of an escape would change what follows.
    short.trim_end_matches('\\').to_owned() + "…"
}

/// `server` is the name to show, and `tag` whether others are told of in the same place.
pub fn line(shown: Shown, server: &str, tag: Tag, at: i64, news: &News) -> Option<(Room, String)> {
    let hidden = shown == Shown::Hidden || matches!(news, News::Log { .. });
    let server_place = tag.server;
    let tag = if hidden { tag.hidden } else { tag.open };
    let of = if tag && !server.is_empty() { format!("\\[{}\\] ", safe(server)) } else { String::new() };
    let (room, line) = match news {
        News::Joined { name, first_visit } if shown == Shown::All => {
            let first = if *first_visit { " for the first time" } else { "" };
            (Room::Joins, format!("{} joined {}{first}.", bold(name), bold(server)))
        }
        News::Chat { name, text } if shown == Shown::All => {
            (Room::Chat(server_place), format!("{}: {}", bold(name), safe(text)))
        }
        News::Joined { .. } | News::Chat { .. } => return None,
        News::Record { name, map, time, gain, ranks } => {
            let room = if shown == Shown::Hidden { Room::Logs } else { Room::Records };
            let gain = gain.map_or_else(String::new, |g| format!(" (-{})", text::time(g)));
            let ranks = if ranks.is_empty() { String::new() } else { format!(": {}", safe(ranks)) };
            (room, format!("{of}{} finished {} in **{}**{gain}{ranks}", bold(name), bold(map), text::time(*time)))
        }
        News::Log { login, name, text, failure, .. } => {
            let clean = |s: &str| safe(&without_addresses(s));
            let who = match (login.as_str(), name.as_str()) {
                ("", _) => String::new(),
                (login, name) if login == name || name.is_empty() => format!("**{}** ", clean(login)),
                (login, name) => format!("**{}** ({}) ", clean(name), clean(login)),
            };
            let failure = if failure.is_empty() { String::new() } else { format!(" - *{}*", clean(failure)) };
            // Everybody reads their own time.
            (Room::Logs, format!("<t:{at}:T> {of}{who}{}{failure}", clean(text)))
        }
    };
    Some((room, cut(line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(name: &str, text: &str) -> String {
        line(Shown::All, "RPG", Tag::default(), 0, &News::Chat { name: name.into(), text: text.into() }).unwrap().1
    }

    #[test]
    fn players_cannot_call_anybody_or_change_the_look() {
        assert_eq!(chat("ann", "@everyone <@12> hi"), "**ann**: @\u{200b}everyone \\<@\u{200b}12\\> hi");
        assert_eq!(
            chat("*a*", "**b** `c` ||d|| [e](http://f)"),
            "**\\*a\\***: \\*\\*b\\*\\* \\`c\\` \\|\\|d\\|\\| \\[e\\](http\\://f)"
        );
        assert_eq!(chat("a\u{202e}b", "x\u{2028}y\nz\\"), "**ab**: xyz\\\\");
        assert_eq!(chat("  ", "1:02:03 :)"), "?: 1:02:03 :)");
    }

    #[test]
    fn long_lines_are_cut_where_nothing_breaks() {
        for text in ["*".repeat(3000), "😀".repeat(3000), format!("a{}", "\\".repeat(3000))] {
            let line = chat("ann", &text);
            assert!(size(&line) <= LONGEST && line.ends_with('…'));
            let slashes = line.trim_end_matches('…').chars().rev().take_while(|c| *c == '\\').count();
            assert_eq!(slashes, 0);
        }
    }

    #[test]
    fn a_private_server_only_shows_in_the_hidden_room() {
        let joined = News::Joined { name: "ann".into(), first_visit: true };
        let chat = News::Chat { name: "ann".into(), text: "hi".into() };
        let record = News::Record {
            name: "ann".into(),
            map: "A".into(),
            time: 29_000,
            gain: Some(1_000),
            ranks: "1. Local".into(),
        };
        let log = News::Log {
            login: "ann_l".into(),
            name: "ann".into(),
            text: "Joined from 10.0.0.1".into(),
            failure: "Not allowed".into(),
        };
        let both = Tag { server: 3, open: true, hidden: true };
        let room = |shown, news| line(shown, "RPG", both, 5, news).map(|(room, _)| room);
        let rooms = |shown| [&joined, &chat, &record, &log].map(|n| room(shown, n));
        assert_eq!(rooms(Shown::All), [Some(Room::Joins), Some(Room::Chat(3)), Some(Room::Records), Some(Room::Logs)]);
        assert_eq!(rooms(Shown::Records), [None, None, Some(Room::Records), Some(Room::Logs)]);
        assert_eq!(rooms(Shown::Hidden), [None, None, Some(Room::Logs), Some(Room::Logs)]);

        let text = |news| line(Shown::All, "RPG", both, 5, news).unwrap().1;
        assert_eq!(text(&joined), "**ann** joined **RPG** for the first time.");
        assert_eq!(text(&record), "\\[RPG\\] **ann** finished **A** in **29.00** (-1.00): 1. Local");
        assert_eq!(text(&log), "<t:5:T> \\[RPG\\] **ann** (ann\\_l) Joined from \\*\\*\\* - *Not allowed*");
        // Each chat has its own channel.
        let line = line(Shown::All, "RPG", Tag { server: 0, hidden: true, open: true }, 5, &chat).unwrap().1;
        assert_eq!(line, "**ann**: hi");
    }
}
