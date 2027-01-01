//! What a line looks like in Discord. Names, chat and tracks come from players:
//! they can neither call anybody, nor change the look of the rest.

use super::{Room, emojis::Emojis, letters};
use crate::{
    config::Shown,
    game::{News, text},
    log::without_addresses,
};

/// Discord takes 2000 characters in one message.
pub const LONGEST: usize = 1900;

/// An emoji written as `:red_car:` at the start of these words, without its
/// last sign. Discord draws it, but not with a `\` inside. A `_` with a letter
/// after it never ends what another one began, so it changes no look.
fn emoji(words: &str) -> Option<&str> {
    let name = words.strip_prefix(':')?.split_once(':')?.0;
    let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric());
    name.split('_').all(part).then(|| &words[..=name.len()])
}

/// An emoji of the Discord server at the start of these words, as Discord wants
/// it, and what is left after it. Its name counts letter by letter.
fn own<'a, 'b>(words: &'a str, emojis: &'b Emojis) -> Option<(&'b str, &'a str)> {
    let (name, rest) = words.strip_prefix(':')?.split_once(':')?;
    Some((emojis.get(name)?, rest))
}

/// Shows these words as they are, but for the emojis.
pub fn safe(words: &str) -> String {
    with_emojis(words, &Emojis::new())
}

/// The same, with the emojis of the Discord server too.
pub fn with_emojis(words: &str, emojis: &Emojis) -> String {
    let mut out = String::with_capacity(words.len() + 8);
    let words = letters::on_their_letters(words);
    let mut rest = &words[..];
    while let Some(c) = rest.chars().next() {
        if let Some((own, after)) = own(rest, emojis) {
            out.push_str(own);
            rest = after;
            continue;
        }
        if let Some(emoji) = emoji(rest) {
            out.push_str(emoji);
            rest = &rest[emoji.len()..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            // They break the line, or write it backwards.
            c if letters::is_hidden(c) => {}
            '\\' | '*' | '_' | '~' | '`' | '|' | '<' | '>' | '[' | ']' | '#' => out.extend(['\\', c]),
            // Nobody is called, even by a client that shows it as a call.
            '@' => out.extend(['@', '\u{200b}']),
            // The addresses players write do not become links.
            ':' if rest.starts_with('/') => out.extend(['\\', ':']),
            c => out.push(c),
        }
    }
    letters::in_their_order(&out)
}

/// Which server it is about.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tag {
    /// Its place in the configuration.
    pub server: usize,
    /// Whether the logs, which are the same for all servers, have to name it.
    pub named: bool,
}

fn bold(name: &str, emojis: &Emojis) -> String {
    match with_emojis(name, emojis).trim() {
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
    // Half of an escape, or of an emoji, would change what follows.
    short.trim_end_matches(['\\', '_']).to_owned() + "…"
}

/// `server` is the name to show in the logs.
pub fn line(shown: Shown, server: &str, tag: Tag, at: i64, news: &News, emojis: &Emojis) -> Option<(Room, String)> {
    let bold = |name: &str| bold(name, emojis);
    let hidden = shown == Shown::Hidden || matches!(news, News::Log { .. } | News::Alert { .. });
    let of = if hidden && tag.named && !server.is_empty() { format!("\\[{}\\] ", safe(server)) } else { String::new() };
    let (room, line) = match news {
        News::Joined { name, first_visit } if shown == Shown::All => {
            let first = if *first_visit { " for the first time" } else { "" };
            (Room::Joins(tag.server), format!("{} joined{first}.", bold(name)))
        }
        News::Chat { name, text } if shown == Shown::All => {
            (Room::Chat(tag.server), format!("{}: {}", bold(name), letters::message(with_emojis(text, emojis))))
        }
        News::Joined { .. } | News::Chat { .. } => return None,
        News::Record { name, map, time, gain, ranks } => {
            let room = if shown == Shown::Hidden { Room::Logs } else { Room::Records(tag.server) };
            let gain = gain.map_or_else(String::new, |g| format!(" (-{})", text::time(g)));
            let ranks = if ranks.is_empty() { String::new() } else { format!(": {}", safe(ranks)) };
            (room, format!("{of}{} finished {} in **{}**{gain}{ranks}", bold(name), bold(map), text::time(*time)))
        }
        News::Log { login, name, text, failure } | News::Alert { login, name, text, failure } => {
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
    Some((room, letters::line(cut(line))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(name: &str, text: &str) -> String {
        with(name, text, &Emojis::new())
    }

    fn with(name: &str, text: &str, emojis: &Emojis) -> String {
        let news = News::Chat { name: name.into(), text: text.into() };
        line(Shown::All, "RPG", Tag::default(), 0, &news, emojis).unwrap().1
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
    fn emojis_written_as_words_stay_whole() {
        assert_eq!(chat(":cat::red_car:", ""), "**:cat::red_car:**: ");
        for whole in [":man_in_lotus_position:", ":flag_fr: :100:", "a:kiss:b", ":cat:red_car:", "1:20:e_mail:"] {
            assert_eq!(safe(whole), whole);
        }
        // Nothing else gets through: no look, no call, no link, no emoji of a server.
        for (words, shown) in [
            ("snake_case _a_", "snake\\_case \\_a\\_"),
            (":_a_: :a__b__c: :a_:", ":\\_a\\_: :a\\_\\_b\\_\\_c: :a\\_:"),
            (":a_b*c*:", ":a\\_b\\*c\\*:"),
            (":a_é: :a b_c:", ":a\\_é: :a b\\_c:"),
            ("<:a_b:12>", "\\<:a_b:12\\>"),
            (":a_b:@everyone", ":a_b:@\u{200b}everyone"),
            (":http://a_b:", ":http\\://a\\_b:"),
        ] {
            assert_eq!(safe(words), shown);
        }
    }

    #[test]
    fn emojis_of_the_discord_server_are_drawn() {
        let own = |name: &str, shown: &str| (name.to_owned(), shown.to_owned());
        let emojis = [own("my_car", "<:my_car:7>"), own("_Wave_", "<a:_Wave_:8>")].into();
        let shown = with(":my_car:ann", "hi:_Wave_::my_car: :red_car:", &emojis);
        assert_eq!(shown, "**<:my_car:7>ann**: hi<a:_Wave_:8><:my_car:7> :red_car:");
        // Another name, or a number that a player gives.
        let shown = with("ann", ":My_car: :_wave_: <:my_car:9> <@7>:my_car:", &emojis);
        assert_eq!(shown, "**ann**: :My_car: :\\_wave\\_: \\<<:my_car:7>9\\> \\<@\u{200b}7\\><:my_car:7>");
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
        let both = Tag { server: 3, named: true };
        let room = |shown, news| line(shown, "RPG", both, 5, news, &Emojis::new()).map(|(room, _)| room);
        let rooms = |shown| [&joined, &chat, &record, &log].map(|n| room(shown, n));
        assert_eq!(
            rooms(Shown::All),
            [Some(Room::Joins(3)), Some(Room::Chat(3)), Some(Room::Records(3)), Some(Room::Logs)]
        );
        assert_eq!(rooms(Shown::Records), [None, None, Some(Room::Records(3)), Some(Room::Logs)]);
        assert_eq!(rooms(Shown::Hidden), [None, None, Some(Room::Logs), Some(Room::Logs)]);

        let text = |news| line(Shown::All, "RPG", both, 5, news, &Emojis::new()).unwrap().1;
        assert_eq!(text(&joined), "**ann** joined for the first time.");
        assert_eq!(text(&record), "**ann** finished **A** in **29.00** (-1.00): 1. Local");
        assert_eq!(text(&log), "<t:5:T> \\[RPG\\] **ann** (ann\\_l) Joined from \\*\\*\\* - *Not allowed*");
        assert_eq!(text(&chat), "**ann**: hi");
        let hidden = line(Shown::Hidden, "RPG", both, 5, &record, &Emojis::new()).unwrap().1;
        assert!(hidden.starts_with("\\[RPG\\] **ann** finished"));
    }
}
