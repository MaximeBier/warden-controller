//! `/help`: every command in sub-menus. A click runs it, after asking for what
//! it needs.
//!
//! The menu is made from the tables of commands, so a new command is in it at
//! once. All steps are commands too: `/help do kick bob` goes on from there.
//!
//! The game sends the number of a button, never a text. What cannot be chosen
//! from a list is written in the chat after `/`, which others do not see.

use super::{
    commands::{ADMIN_COMMANDS, Command, Group, NO_RIGHT, PLAYER_COMMANDS, find, split},
    rank::{Rank, Right},
    session::Session,
    text::{self, color::IN_WINDOW},
    windows::{OpenWindow, Question, Row, Tab, button, cell},
};

const ICON: (&str, &str) = ("BgRaceScore2", "Warmup");
/// Starts the words to look for in a list of tracks.
const WORDS: &str = "?";

/// Something a command needs.
pub(super) struct Param {
    pub title: &'static str,
    from: Pick,
    /// What a choice without any value is called, when there can be none.
    none: Option<&'static str>,
    /// It may be written instead, as in this example. Only for the last one of a command.
    pub written: Option<&'static str>,
}

/// Where the choices come from.
#[derive(Clone, Copy)]
pub(super) enum Pick {
    Nowhere,
    /// Texts and values.
    List(&'static [(&'static str, &'static str)]),
    Players,
    Muted,
    Banned,
    Linked,
    Ranked(Rank),
    Tracks,
    Jukebox,
    LocalRecords,
}

pub(super) const fn choose(title: &'static str, from: Pick) -> Param {
    Param { title, from, none: None, written: None }
}

pub(super) const fn write(title: &'static str, example: &'static str) -> Param {
    Param { title, from: Pick::Nowhere, none: None, written: Some(example) }
}

impl Param {
    pub const fn or(mut self, none: &'static str) -> Self {
        self.none = Some(none);
        self
    }

    pub const fn or_write(mut self, example: &'static str) -> Self {
        self.written = Some(example);
        self
    }
}

struct Choice {
    text: String,
    detail: String,
    value: String,
}

/// The command of a line such as `admin kick bob`, and what follows its name.
fn read(line: &str) -> Option<(&'static Group, &'static Command, &str)> {
    let (name, rest) = split(line);
    let (table, name, rest) = match name {
        "admin" => (ADMIN_COMMANDS, split(rest).0, split(rest).1),
        _ => (PLAYER_COMMANDS, name, rest),
    };
    find(table, name).map(|(group, command)| (group, command, rest))
}

/// The way players write it: `/admin` is not needed.
pub(super) fn typed(line: &str) -> &str {
    line.strip_prefix("admin ").unwrap_or(line)
}

/// The right this command asks for.
pub(super) fn right_of(line: &str) -> Option<Right> {
    read(line).and_then(|(_, command, _)| command.right)
}

/// The first name of an admin command.
pub(super) fn admin_name(line: &str) -> Option<&'static str> {
    read(line).filter(|(_, command, _)| command.right.is_some()).map(|(_, command, _)| command.names[0])
}

/// Whether this command cannot run without something more.
pub(super) fn needs_more(line: &str) -> bool {
    let Some((_, command, given)) = read(line) else { return false };
    command.params.get(given.split_whitespace().count()).is_some_and(|p| p.none.is_none())
}

/// `admin kick bob` for `kick bob`, when there is such a command.
pub(super) fn full_name(line: &str) -> Option<String> {
    let line = line.trim();
    if read(line).is_some() {
        return Some(line.to_owned());
    }
    Some(format!("admin {line}")).filter(|l| read(l).is_some())
}

/// Every command there is, in the words the menu takes. `/buttons` and `/help` show this very list.
pub(super) fn every_command() -> impl Iterator<Item = (String, &'static Command)> {
    let all = ADMIN_COMMANDS.iter().chain(PLAYER_COMMANDS).flat_map(|g| g.commands);
    all.map(|c| (format!("{}{}", if c.right.is_some() { "admin " } else { "" }, c.names[0]), c))
}

impl Session {
    /// The command that the menu will not run for this player.
    pub(super) fn refused_by_help<'a>(&self, login: &str, line: &'a str) -> Option<&'a str> {
        let (name, rest) = split(line);
        let (step, command) = split(rest);
        let runs = matches!(name, "help" | "menu") && matches!(step, "do" | "run");
        (runs && read(command).is_some() && !self.may_run(login, command)).then_some(command)
    }

    pub(super) fn may_run(&self, login: &str, line: &str) -> bool {
        read(line).is_some_and(|(_, command, _)| self.allows(login, command))
    }

    pub(super) fn help(&mut self, login: &str, arguments: &str) {
        let (step, line) = split(arguments);
        match step {
            "all" => self.help_all(login),
            "in" => self.help_group(login, line),
            "do" => self.help_do(login, line),
            "run" => self.help_run(login, line),
            "write" | "search" => self.help_ask(login, step, line),
            _ if read(arguments).is_some() => self.help_do(login, arguments),
            _ => self.help_home(login),
        }
    }

    pub(super) fn allows(&self, login: &str, command: &Command) -> bool {
        self.is_here(command)
            && command.right.is_none_or(|r| self.can(login, r) || self.given_to_friends(login, command.names[0]))
    }

    /// Whether this server has what the command is about.
    pub(super) fn is_here(&self, command: &Command) -> bool {
        match command.names[0] {
            "week" => self.settings.weekly_track && !self.week_is_off(),
            "thisweek" | "nextweek" => self.settings.weekly_track,
            "prizes" => self.has_prizes(),
            "weekprizes" => self.settings.weekly_track && !self.settings.weekly_prizes.coppers.is_empty(),
            "donate" | "topdons" => self.settings.donations,
            "cleared" => self.settings.rpg,
            "extend" => self.settings.time_limit > 0 || self.time_left().is_some(),
            _ => true,
        }
    }

    fn help_home(&mut self, login: &str) {
        let rows = PLAYER_COMMANDS
            .iter()
            .chain(ADMIN_COMMANDS)
            .filter_map(|group| {
                let names: Vec<_> =
                    group.commands.iter().filter(|c| self.allows(login, c)).map(|c| c.title()).collect();
                let row = vec![button(group.title, format!("help in {}", group.title)), cell(names.join(", "))];
                (!names.is_empty()).then_some(row)
            })
            .collect();
        let window = OpenWindow::new("Commands", ICON, &[0.3, 0.7], rows).wide();
        self.open(login, window.tabs(Self::help_tabs(false)));
    }

    fn help_tabs(all: bool) -> Vec<Tab> {
        let tab = |text: &str, command: &str, selected| Tab { text: text.into(), command: command.into(), selected };
        vec![tab("By subject", "help", !all), tab("All commands", "help all", all)]
    }

    /// All those this player may use, in one list.
    fn help_all(&mut self, login: &str) {
        let allowed = every_command().filter(|(_, c)| self.allows(login, c));
        let rows = allowed.map(|(line, c)| Self::help_row(&line, c)).collect();
        let window = OpenWindow::new("Commands", ICON, &[0.45, 0.55], rows).wide();
        self.open(login, window.tabs(Self::help_tabs(true)));
    }

    fn help_row(line: &str, command: &Command) -> Row {
        let text = format!("{IN_WINDOW}/{} {}", command.title(), command.arguments);
        vec![button(text, format!("help do {line}")), cell(command.help)]
    }

    fn help_rows(&self, login: &str, group: &'static Group) -> Vec<Row> {
        let allowed = group.commands.iter().filter(|c| self.allows(login, c));
        let row = |c: &Command| {
            let prefix = if c.right.is_some() { "admin " } else { "" };
            Self::help_row(&format!("{prefix}{}", c.names[0]), c)
        };
        allowed.map(row).collect()
    }

    fn help_group(&mut self, login: &str, title: &str) {
        let Some(group) = PLAYER_COMMANDS.iter().chain(ADMIN_COMMANDS).find(|g| g.title == title) else {
            return self.help_home(login);
        };
        let rows = self.help_rows(login, group);
        if rows.is_empty() {
            return self.help_home(login);
        }
        self.open(login, OpenWindow::new(title, ICON, &[0.45, 0.55], rows).wide());
    }

    /// `/admin help`: all of them in one list.
    pub(super) fn admin_help(&mut self, login: &str) {
        let rows: Vec<Row> = ADMIN_COMMANDS.iter().flat_map(|g| self.help_rows(login, g)).collect();
        if rows.is_empty() {
            return self.refuse(login, NO_RIGHT);
        }
        let title = format!("{} commands", self.rank_of(login).title());
        let window = OpenWindow::new(title, ("Icons128x128_1", "ProfileAdvanced"), &[0.45, 0.55], rows);
        self.open(login, window.wide());
    }

    /// Asks for the next thing the command needs, or runs it.
    fn help_do(&mut self, login: &str, line: &str) {
        let Some((_, command, given)) = read(line) else { return self.help_home(login) };
        if !self.allows(login, command) {
            return self.refuse(login, NO_RIGHT);
        }
        let words = given.split_once(WORDS).map(|(_, words)| words.trim());
        let given = given.split(WORDS).next().unwrap_or_default().trim();
        let Some(param) = command.params.get(given.split_whitespace().count()) else {
            return self.help_run(login, line);
        };
        let prefix = if command.right.is_some() { "admin " } else { "" };
        let line = format!("{prefix}{} {given}", command.names[0]).trim_end().to_owned();

        let choices = self.choices(login, param.from, words.unwrap_or_default());
        let title = format!("/{}: {}", typed(&line), param.title);
        if let Some(example) = param.written.filter(|_| param.none.is_none() && choices.is_empty()) {
            return self.help_write(login, title, param.title, example, format!("help run {line}"));
        }
        let mut rows: Vec<Row> = Vec::new();
        if let Some(none) = param.none.filter(|_| words.is_none()) {
            rows.push(vec![button(none, format!("help run {line}")), cell("")]);
        }
        rows.extend(
            choices.into_iter().map(|c| vec![button(c.text, format!("help do {line} {}", c.value)), cell(c.detail)]),
        );
        if param.written.is_some() {
            rows.push(vec![button("Write it...", format!("help write {line}")), cell("")]);
        }
        if rows.is_empty() {
            return self.refuse(login, if words.is_some() { "No tracks found!" } else { "Nothing to choose from!" });
        }
        let mut tabs = Vec::new();
        if matches!(param.from, Pick::Tracks) {
            tabs.push(Tab { text: "Search".into(), command: format!("help search {line}"), selected: words.is_some() });
        }
        let mut word = |text: &str, value: &str| {
            tabs.push(Tab { text: text.into(), command: format!("{line} {value}"), selected: false });
        };
        if matches!(command.names[0], "thisweek" | "nextweek") {
            word("Chosen by Warden", "auto");
        }
        if command.names[0] == "thisweek" {
            word("Off", "off");
        }
        self.open(login, OpenWindow::new(title, ICON, &[0.6, 0.4], rows).wide().actions(tabs).passing());
    }

    pub(super) fn help_write(&mut self, login: &str, title: String, what: &str, example: &str, prefix: String) {
        let rows = [
            "Write in the chat:".to_owned(),
            String::new(),
            format!("$o$ff0\"/ [your {}]\"", what.to_lowercase()),
            String::new(),
            format!("Example:  $ff0/ {example}"),
        ]
        .map(|line| vec![cell(line)])
        .to_vec();
        let question = Question { prefix, until: 0 };
        self.open(login, OpenWindow::new(title, ICON, &[1.0], rows).passing().question(question));
    }

    /// The command somebody finished by writing `/ ...`.
    pub(super) fn answered(&self, login: &str, line: &str) -> Option<String> {
        let question = self.players.get(login)?.window.as_ref()?.question.as_ref()?;
        // Other commands still work, unless a space follows the slash.
        let name = split(line).0.to_lowercase();
        let command = !line.starts_with(' ')
            && (matches!(name.as_str(), "admin" | "ad" | "close")
                || find(PLAYER_COMMANDS, &name).is_some()
                || find(ADMIN_COMMANDS, &name).is_some_and(|(_, c)| self.allows(login, c)));
        (!command && !line.trim().is_empty()).then(|| format!("{} {}", question.prefix, line.trim()))
    }

    pub(super) fn end_questions(&mut self) {
        let late = |s: &Self, l: &String| {
            s.players[l].window.as_ref().and_then(|w| w.question.as_ref()).is_some_and(|q| q.until <= s.now)
        };
        for login in self.logins() {
            if late(self, &login) {
                self.leave_choice(&login);
            }
        }
    }

    /// Everything is known. Asks once more before what others would notice.
    fn help_run(&mut self, login: &str, line: &str) {
        let Some((_, command, given)) = read(line) else { return self.help_home(login) };
        if !self.allows(login, command) {
            return self.refuse(login, NO_RIGHT);
        }
        let Some(sure) = command.sure else { return self.command(login, line) };
        let (first, rest) = split(given);
        let first = if first.is_empty() { String::new() } else { format!(" {}$z", self.name_of(first)) };
        // `1 day` rather than the 24 that the command takes.
        let (value, more) = split(rest);
        let label = match command.params.get(1).map(|p| p.from) {
            Some(Pick::List(list)) => list.iter().find(|(_, v)| *v == value).map(|(text, _)| *text),
            _ => None,
        };
        let rest = label.map_or_else(|| rest.to_owned(), |text| format!("{text} {more}").trim_end().to_owned());
        let rest = if rest.is_empty() { String::new() } else { format!(": {}", text::plain(&rest)) };
        self.ask(login, &format!("{sure}{first}{rest}"), "Yes", line.to_owned());
    }

    fn choices(&self, login: &str, from: Pick, words: &str) -> Vec<Choice> {
        let choice =
            |text: String, detail: &str, value: &str| Choice { text, detail: detail.into(), value: value.into() };
        let known = |target: &String| choice(self.name_of(target), target, target);
        let sorted = |mut choices: Vec<Choice>| {
            choices.sort_by(|a, b| a.value.cmp(&b.value));
            choices
        };
        match from {
            Pick::Nowhere => Vec::new(),
            Pick::List(list) => list.iter().map(|(text, value)| choice((*text).into(), "", value)).collect(),
            Pick::Players => self.players.keys().filter(|l| *l != login).map(known).collect(),
            Pick::Muted => {
                sorted(self.muted.keys().filter(|target| self.may_unmute(login, target)).map(known).collect())
            }
            Pick::Banned => {
                let bans = self.store.bans(self.now);
                bans.iter().filter(|b| self.may_undo(login, &b.by)).map(|b| known(&b.login)).collect()
            }
            Pick::Linked => self.linked_accounts().map(|(other, main)| choice(other.clone(), main, other)).collect(),
            Pick::Ranked(rank) => {
                sorted(self.ranks.iter().filter(|(_, r)| **r == rank).map(|(l, _)| known(l)).collect())
            }
            Pick::Tracks => {
                let found = self.maps.iter().filter(|m| m.matches(words));
                found.map(|m| choice(text::colored(&m.name), &m.author, &format!("uid:{}", m.uid))).collect()
            }
            Pick::Jukebox => {
                let manager = self.can(login, super::rank::Right::ManageQueue);
                let queued = self.queue.iter().filter(|q| manager || q.login == login);
                queued
                    .filter_map(|q| Some((q, self.find_map(&q.uid)?)))
                    .map(|(q, m)| choice(text::colored(&m.name), &self.name_of(&q.login), &q.uid))
                    .collect()
            }
            Pick::LocalRecords => {
                let records = self.local.all().iter().take(super::driving::LOCAL_TOP).enumerate();
                records
                    .map(|(i, r)| {
                        let text = format!("{}. {}", i + 1, text::colored(&r.nickname));
                        choice(text, &text::time(r.time), &(i + 1).to_string())
                    })
                    .collect()
            }
        }
    }

    /// A button that leads to writing: `write` for the value, `search` for words.
    pub(super) fn help_ask(&mut self, login: &str, step: &str, line: &str) {
        let Some((_, command, given)) = read(line) else { return self.help_home(login) };
        if !self.allows(login, command) {
            return self.refuse(login, NO_RIGHT);
        }
        let param = command.params.get(given.split_whitespace().count());
        let (what, example, prefix) = match param {
            Some(Param { title, written: Some(example), .. }) if step == "write" => {
                (*title, *example, format!("help run {line}"))
            }
            _ => ("Words", "short rpg", format!("help do {line} {WORDS}")),
        };
        self.help_write(login, format!("/{}: {what}", typed(line)), what, example, prefix);
    }
}
