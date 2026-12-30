//! `/logs`: what happened on the server, commands first of all.
//!
//! Every choice is part of the command, like in `/list`:
//! `/logs type:admin,votes player:bob failed words`. Private messages, passwords
//! and what looks like a mistyped one of them are never kept.

use super::{
    commands::{ADMIN_COMMANDS, NO_RIGHT, PLAYER_COMMANDS, find, split},
    news::{News, words},
    session::Session,
    text,
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::store::{ActivityFilter, Write};

const ICON: (&str, &str) = ("Icons128x128_1", "Browse");
const CHOSEN: &str = "$ff0";
const FAILED: &str = "$f44";
/// Events shown at once. Older ones are one click away.
const SHOWN: usize = 300;
/// Characters kept of one event.
const LONGEST: usize = 300;
/// Characters on one row of the window.
const WIDTH: usize = 62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Command,
    Admin,
    Player,
    Vote,
    Track,
    Warden,
}

const KINDS: [(Kind, &str, &str); 6] = [
    (Kind::Command, "command", "Commands"),
    (Kind::Admin, "admin", "Admin"),
    (Kind::Player, "player", "Players"),
    (Kind::Vote, "vote", "Votes"),
    (Kind::Track, "track", "Tracks"),
    (Kind::Warden, "warden", "Warden"),
];

impl Kind {
    pub fn key(self) -> &'static str {
        KINDS.iter().find(|(k, ..)| *k == self).map_or("", |(_, key, _)| key)
    }
}

/// A command being run, with what it turns out to be.
pub(super) struct Running {
    kind: Kind,
    login: String,
    text: String,
    failure: String,
    /// The reasons of failures repeat what was written.
    private: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Query {
    kinds: Vec<&'static str>,
    player: String,
    failed: bool,
    words: String,
    /// Only events older than this one.
    before: i64,
}

impl Query {
    fn read(text: &str) -> Self {
        let mut query = Self::default();
        for word in text.split_whitespace() {
            let word = word.to_lowercase();
            match word.split_once(':') {
                Some(("type", v)) => {
                    let wanted = |key: &str| v.split(',').any(|w| w.trim_end_matches('s') == key);
                    query.kinds = KINDS.iter().map(|(_, key, _)| *key).filter(|key| wanted(key)).collect();
                }
                Some(("player", v)) => query.player = v.into(),
                Some(("before", v)) => query.before = v.parse().unwrap_or(0),
                None if word == "failed" => query.failed = true,
                _ if query.words.is_empty() => query.words = word,
                _ => query.words += &format!(" {word}"),
            }
        }
        query
    }

    /// The command that gives this list again.
    fn command(&self) -> String {
        let mut line = "logs".to_owned();
        if !self.kinds.is_empty() {
            line += &format!(" type:{}", self.kinds.join(","));
        }
        if !self.player.is_empty() {
            line += &format!(" player:{}", self.player);
        }
        if self.failed {
            line += " failed";
        }
        if self.before > 0 {
            line += &format!(" before:{}", self.before);
        }
        if !self.words.is_empty() {
            line += &format!(" {}", self.words);
        }
        line
    }

    /// With one more kind of events, or without it.
    fn toggled(&self, key: &'static str) -> Self {
        let mut query = Self { before: 0, ..self.clone() };
        match query.kinds.iter().position(|k| *k == key) {
            Some(i) => drop(query.kinds.remove(i)),
            None => query.kinds.push(key),
        }
        query
    }
}

/// What to keep of a command, or `None` when it only leads to another one.
fn describe(
    line: &str,
    map_name: impl Fn(&str) -> Option<String>,
    is_player: impl Fn(&str) -> bool,
) -> Option<(String, bool)> {
    let (name, arguments) = split(line);
    let mut name = name.to_lowercase();
    let mut arguments = arguments;
    match name.as_str() {
        "close" => return None,
        "help" | "menu" if matches!(split(arguments).0, "in" | "all" | "do" | "run" | "write" | "search") => {
            return None;
        }
        "list" if arguments.starts_with("pick:") => return None,
        _ => {}
    }
    let admin = matches!(name.as_str(), "admin" | "ad");
    if admin {
        let (first, rest) = split(arguments);
        (name, arguments) = (first.to_lowercase(), rest);
    }
    let known = if admin { None } else { find(PLAYER_COMMANDS, &name) }.or_else(|| find(ADMIN_COMMANDS, &name));
    let shown = if admin { format!("/admin {name}") } else { format!("/{name}") };
    // The arguments of an unknown command may be a private message.
    let Some((_, command)) = known else { return Some((shown.trim_end().to_owned(), true)) };
    let (text, private) = match command.names[0] {
        "pm" => {
            let to = split(arguments).0;
            (if is_player(to) { format!("{shown} {to}") } else { shown }, true)
        }
        "reply" => (shown, true),
        // What was written after it may be anything.
        "help" => (shown, true),
        "password" | "specpassword" => (format!("{shown}{}", if arguments.is_empty() { "" } else { " ***" }), true),
        // Its other words only say which button was pressed.
        "buttons" => (format!("{shown} {}", arguments.split(' ').take(2).collect::<Vec<_>>().join(" ")), false),
        _ => {
            let word = |w: &str| w.strip_prefix("uid:").and_then(&map_name).unwrap_or_else(|| w.to_owned());
            let arguments: Vec<_> = arguments.split_whitespace().map(word).collect();
            (format!("{shown} {}", arguments.join(" ")), false)
        }
    };
    Some((text.trim_end().to_owned(), private))
}

fn short(s: &str) -> String {
    text::plain(s).chars().take(LONGEST).collect()
}

impl Session {
    /// Runs a command, and keeps it with how it ended. What it runs itself is part of it.
    pub(super) fn recorded(&mut self, login: &str, line: &str, run: impl FnOnce(&mut Self)) {
        if self.settings.activity_days == 0 || self.running.is_some() {
            return run(self);
        }
        let map_name = |uid: &str| self.find_map(uid).map(|m| m.name.clone());
        let refused = self.refused_by_help(login, line);
        // The pages and filters of `/logs` itself say nothing, nor does each character of `/chars`.
        let words = line.strip_prefix("admin ").unwrap_or(line);
        let own = self.click.is_some() && matches!(split(words).0, "logs" | "chars");
        let what = describe(refused.unwrap_or(line), map_name, |l| self.players.contains_key(l)).filter(|_| !own);
        let from = self.asked.as_ref().map_or_else(String::new, |a| format!(" ({})", a.origin.name()));
        self.running = what.map(|(text, private)| Running {
            kind: Kind::Command,
            login: login.to_owned(),
            text: text + &from,
            failure: String::new(),
            private,
        });
        run(self);
        if let Some(done) = self.running.take() {
            self.keep(done.kind, &done.login, &done.text, &done.failure);
        }
    }

    /// Something that happened. The command that did it stands for it.
    pub(super) fn note(&mut self, kind: Kind, login: &str, what: impl AsRef<str>) {
        match self.running.as_mut().filter(|r| r.login == login) {
            Some(running) => running.kind = kind,
            None => self.keep(kind, login, what.as_ref(), ""),
        }
    }

    pub(super) fn note_admin_command(&mut self) {
        if let Some(running) = &mut self.running {
            running.kind = Kind::Admin;
        }
    }

    pub(super) fn note_failure(&mut self, login: &str, why: &str) {
        if let Some(running) = self.running.as_mut().filter(|r| r.login == login && r.failure.is_empty()) {
            running.failure = match why {
                NO_RIGHT => "Not allowed".to_owned(),
                _ if running.private => "Refused".to_owned(),
                _ => why.to_owned(),
            };
        }
    }

    pub(super) fn keep(&mut self, kind: Kind, login: &str, what: &str, failure: &str) {
        if self.settings.activity_days == 0 {
            return;
        }
        self.write_down(kind, login, what, failure);
        self.tell_outside(|s| News::Log {
            login: login.to_owned(),
            name: s.name_outside(login),
            text: words(&short(what)),
            failure: words(&short(failure)),
        });
    }

    /// Something that a master admin has to do, whether logs are kept or not.
    /// It is never said to the players.
    pub(super) fn alert(&mut self, login: &str, what: &str, why: &str) {
        tracing::warn!("{}: {login}: {what}, {why}", self.settings.key);
        if self.settings.activity_days > 0 {
            self.write_down(Kind::Warden, login, what, why);
        }
        self.tell_outside(|s| News::Alert {
            login: login.to_owned(),
            name: s.name_outside(login),
            text: words(&short(what)),
            failure: words(&short(why)),
        });
    }

    fn name_outside(&self, login: &str) -> String {
        if login.is_empty() { String::new() } else { words(&self.name_of(login)) }
    }

    fn write_down(&mut self, kind: Kind, login: &str, what: &str, failure: &str) {
        self.save(Write::Activity {
            server: Some(self.settings.key.clone()),
            at: self.now,
            kind,
            login: login.to_owned(),
            text: short(what),
            failure: short(failure),
        });
    }

    pub(super) fn logs(&mut self, login: &str, arguments: &str) {
        if self.settings.activity_days == 0 {
            return self.refuse(login, "Logs are disabled on this server!");
        }
        let (step, rest) = split(arguments);
        match step {
            "pick:player" => self.pick_log_player(login, &Query::read(rest)),
            "pick:words" => {
                let query = Query { words: String::new(), before: 0, ..Query::read(rest) };
                self.help_write(login, "/logs: Search".into(), "Words", "kick", query.command());
            }
            _ => self.logs_window(login, &Query::read(arguments)),
        }
    }

    fn logs_window(&mut self, login: &str, query: &Query) {
        let filter = ActivityFilter {
            kinds: &query.kinds,
            player: &query.player,
            failed: query.failed,
            words: &query.words,
            before: query.before,
        };
        let mut events = self.store.activity(&self.settings.key, &filter, SHOWN + 1);
        let more = events.len() > SHOWN;
        events.truncate(SHOWN);
        let mut rows: Vec<Row> = Vec::new();
        let mut day = String::new();
        for event in &events {
            if event.day != day {
                day.clone_from(&event.day);
                rows.push(vec![cell(format!("$ccc{day}"))]);
            }
            let text = match event.failure.as_str() {
                "" => event.text.clone(),
                why => format!("{} - {why}", event.text),
            };
            let colour = if event.failure.is_empty() { "" } else { FAILED };
            for (i, part) in super::chatlog::wrap(&text, WIDTH).into_iter().enumerate() {
                let part = cell(format!("{colour}{part}"));
                if i > 0 {
                    rows.push(vec![cell(""), cell(""), part]);
                    continue;
                }
                let name = match (event.login.as_str(), event.nickname.as_str()) {
                    ("", _) => cell(""),
                    (of, name) => {
                        let one = Query { player: of.to_lowercase(), before: 0, ..query.clone() };
                        button(text::colored(if name.is_empty() { of } else { name }), one.command())
                    }
                };
                rows.push(vec![cell(event.time.clone()), name, part]);
            }
        }
        if rows.is_empty() {
            rows.push(vec![cell("Nothing found!")]);
        }
        if let Some(last) = events.last().filter(|_| more) {
            rows.push(vec![button("Older...", Query { before: last.id, ..query.clone() }.command())]);
        }

        let tab = |text: &str, command, selected| Tab { text: text.into(), command, selected };
        let pick = |what: &str| query.command().replacen("logs", &format!("logs pick:{what}"), 1);
        let kinds: Vec<Tab> = KINDS
            .iter()
            .map(|(_, key, text)| tab(text, query.toggled(key).command(), query.kinds.contains(key)))
            .collect();
        let failed = Query { failed: !query.failed, before: 0, ..query.clone() };
        let failed = vec![tab("Failed", failed.command(), query.failed)];
        let mut chosen = Vec::new();
        let mut choose = |text: String, without: Query| {
            chosen.push(tab(&format!("{CHOSEN}{text}  $f44x"), without.command(), false));
        };
        if !query.player.is_empty() {
            choose(
                text::plain(&self.name_of(&query.player)),
                Query { player: String::new(), before: 0, ..query.clone() },
            );
        }
        if !query.words.is_empty() {
            choose(format!("\"{}\"", query.words), Query { words: String::new(), before: 0, ..query.clone() });
        }
        if query.before > 0 {
            choose("Older".into(), Query { before: 0, ..query.clone() });
        }
        let mut narrow = Vec::new();
        if query.player.is_empty() {
            narrow.push(tab("Player", pick("player"), false));
        }
        if query.words.is_empty() {
            narrow.push(tab("Search", pick("words"), false));
        }
        if *query != Query::default() {
            narrow.push(tab("Clear all", "logs".into(), false));
        }
        let since = self.store.activity_since().map_or_else(String::new, |day| format!(": since {day}"));
        let window = OpenWindow::new(format!("Logs{since}"), ICON, &[0.11, 0.22, 0.89], rows)
            .wide()
            .heading(&["Time", "Player", "What"])
            .tabs(kinds)
            .tabs(failed)
            .below(chosen)
            .below(narrow);
        self.open(login, window);
    }

    fn pick_log_player(&mut self, login: &str, query: &Query) {
        let rows = self
            .store
            .activity_players(&self.settings.key)
            .into_iter()
            .map(|(of, nickname, count)| {
                let one = Query { player: of.to_lowercase(), before: 0, ..query.clone() };
                let name = if nickname.is_empty() { &of } else { &nickname };
                vec![button(text::colored(name), one.command()), cell(&*of), cell(count.to_string())]
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return self.refuse(login, "Nothing found!");
        }
        let window = OpenWindow::new("Logs of a player", ICON, &[0.45, 0.35, 0.2], rows)
            .heading(&["Player", "Login", "Events"])
            .passing();
        self.open(login, window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_can_be_asked_for_again() {
        for line in ["logs", "logs type:admin,vote player:bob failed before:12 some words", "logs failed"] {
            assert_eq!(Query::read(line.trim_start_matches("logs")).command(), line);
        }
        assert_eq!(Query::read("type:votes,commands").kinds, ["command", "vote"]);
        assert_eq!(Query::read("type:admin").toggled("admin"), Query::default());
    }

    #[test]
    fn private_words_are_left_out() {
        let kept = |line: &str| {
            let map = |uid: &str| (uid == "1").then(|| "Map 1".to_owned());
            describe(line, map, |l| l == "bob").map(|(text, _)| text)
        };
        for (line, text) in [
            ("pm bob s3cret", "/pm bob"),
            ("pm s3cret words", "/pm"),
            ("r s3cret", "/r"),
            ("pn bob s3cret", "/pn"),
            ("help s3cret", "/help"),
            ("admin password s3cret", "/admin password ***"),
            ("password s3cret", "/password ***"),
            ("admin pasword s3cret", "/admin pasword"),
            ("admin kick bob being rude", "/admin kick bob being rude"),
            ("juke uid:1", "/juke Map 1"),
            ("RECS", "/recs"),
        ] {
            assert_eq!(kept(line).as_deref(), Some(text));
        }
        for line in ["close", "help run admin kick bob", "help do kick", "list pick:filter new"] {
            assert_eq!(kept(line), None, "{line}");
        }
    }
}
