//! What the dashboard and Discord ask for, in the name of a master admin who may
//! not be in the game. It goes through the same commands and rights as in the chat.
//! What would have been told to them, or asked in a window, goes back instead.

use super::{
    commands::{ADMIN_COMMANDS, Command, NO_RIGHT, PLAYER_COMMANDS, find, not_here, split},
    events::Action,
    rank::Rank,
    session::Session,
    text,
    windows::OpenWindow,
};
use crate::rpc::xml::LAST;
use serde::Serialize;

/// Where a request comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Dashboard,
    Discord,
    /// Somebody of the Discord server, who only talks: what they write is never
    /// a command, and they are known by their name there.
    Member,
}

impl Origin {
    pub(super) fn name(self) -> &'static str {
        match self {
            Origin::Dashboard => "dashboard",
            Origin::Discord | Origin::Member => "Discord",
        }
    }

    fn place(self) -> &'static str {
        match self {
            Origin::Dashboard => "the dashboard",
            Origin::Discord | Origin::Member => "Discord",
        }
    }

    fn allows(self, command: &Command) -> bool {
        match self {
            Origin::Dashboard => FROM_DASHBOARD.contains(&command.names[0]),
            Origin::Discord => FROM_DISCORD.contains(&command.names[0]),
            Origin::Member => false,
        }
    }
}

/// By the first name of each command.
const FROM_DISCORD: [&str; 6] = ["next", "restart", "kick", "relaunch", "nextweek", "thisweek"];
/// These ones need a track that was found before.
const OF_THE_WEEK: [&str; 2] = ["nextweek", "thisweek"];
/// What helps the players of a server without being there. The others only
/// change the screen of the one who writes them, and expect them in the game.
const FROM_DASHBOARD: [&str; 42] = [
    "extend",
    "timeleft",
    "timelimit",
    "next",
    "previous",
    "replay",
    "restart",
    "pass",
    "cancel",
    "list",
    "juke",
    "drop",
    "clearqueue",
    "add",
    "remove",
    "shuffle",
    "nextweek",
    "thisweek",
    "prizes",
    "delsec",
    "delrec",
    "players",
    "warn",
    "kick",
    "mute",
    "unmute",
    "ban",
    "unban",
    "bans",
    "friend",
    "unfriend",
    "mod",
    "unmod",
    "ranks",
    "name",
    "names",
    "comment",
    "maxplayers",
    "maxspecs",
    "mode",
    "endround",
    "relaunch",
];
/// Asked twice, unlike in the game: from afar nobody sees who is driving.
const LOSSES: [(&str, &str); 6] = [
    ("next", RUNS),
    ("previous", RUNS),
    ("restart", RUNS),
    ("mode", RUNS),
    ("endround", RUNS),
    ("clearqueue", "The tracks the players chose will be lost."),
];
const RUNS: &str = "Everybody on the track will lose their run.";
/// The dashboard asks by itself, with its own words.
const RELAUNCH: &str = "The game goes on without its panels for a few seconds, on all servers.";
/// Lines of a list that go back.
const LINES: usize = 40;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Reply {
    pub ok: bool,
    pub text: Vec<String>,
    /// Nothing is done until its command comes.
    pub confirm: Option<Question>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Question {
    pub question: String,
    pub warning: String,
    pub yes: String,
    /// What to ask for instead, to say yes.
    pub command: String,
}

impl Reply {
    pub fn refused(why: impl Into<String>) -> Self {
        Self { text: vec![why.into()], ..Self::default() }
    }
}

/// The request being carried out.
pub(super) struct Asked {
    id: u64,
    by: String,
    pub origin: Origin,
    failed: bool,
    /// The game would have asked for what is missing.
    incomplete: bool,
    /// The track of TMX that the reply waits for.
    pub awaits: Option<i64>,
    reply: Reply,
}

/// A request that waits for a track of TMX.
pub(super) struct Awaited {
    tmx_id: i64,
    id: u64,
    by: String,
}

/// The command and what follows, however it is written in the game:
/// `/kick bob`, `/admin kick bob`, `/w relaunch`.
fn named(line: &str) -> (&str, &str) {
    let line = line.trim();
    let (name, arguments) = split(line.strip_prefix('/').unwrap_or(line));
    match name.to_lowercase().as_str() {
        "admin" | "ad" => split(arguments),
        "w" | "warden" if matches!(split(arguments).0, "relaunch" | "names") => split(arguments),
        _ => (name, arguments),
    }
}

/// What players lose with this command, for those that ask first.
fn loss(origin: Origin, command: &Command) -> Option<&'static str> {
    let name = command.names[0];
    if name == "relaunch" {
        return (origin == Origin::Discord).then_some(RELAUNCH);
    }
    LOSSES.iter().find(|(loses, _)| *loses == name).map(|(_, warning)| *warning)
}

fn why_not(origin: Origin, command: Option<&Command>) -> String {
    let why = match command.map(|c| c.names[0]) {
        _ if origin == Origin::Discord => "This is not possible from Discord!",
        None => "Unknown command!",
        Some("password" | "specpassword" | "pm" | "reply") => "Passwords and private messages only work in the game!",
        Some("y" | "n") => "Only players in the game can vote! Use /pass or /cancel to decide.",
        Some(_) => "This command only works in the game!",
    };
    why.to_owned()
}

impl Session {
    pub(super) fn remote_request(&mut self, id: u64, by: &str, origin: Origin, line: &str) {
        self.begin_request(id, by, origin);
        self.remote_command(by, origin, line);
        self.end_request();
    }

    /// The track of TMX that somebody asked for, here or in the game.
    pub(super) fn tmx_answered(&mut self, by: &str, tmx_id: i64, result: Result<super::TmxResult, String>) {
        match self.awaited.iter().position(|a| a.by == by && a.tmx_id == tmx_id) {
            Some(i) => {
                let id = self.awaited.remove(i).id;
                self.begin_request(id, by, Origin::Dashboard);
                self.tmx_done(by, tmx_id, result);
                self.end_request();
            }
            None => self.tmx_done(by, tmx_id, result),
        }
    }

    fn begin_request(&mut self, id: u64, by: &str, origin: Origin) {
        let by = by.to_owned();
        self.asked =
            Some(Asked { id, by, origin, failed: false, incomplete: false, awaits: None, reply: Reply::default() });
    }

    fn end_request(&mut self) {
        let Some(Asked { id, by, failed, awaits, mut reply, .. }) = self.asked.take() else { return };
        if let Some(tmx_id) = awaits {
            return self.awaited.push(Awaited { tmx_id, id, by });
        }
        reply.ok = !failed && reply.confirm.is_none();
        self.act(Action::Reply { id, reply });
    }

    fn remote_command(&mut self, by: &str, origin: Origin, line: &str) {
        let drawn: String = line.chars().filter(|&c| c <= LAST).collect();
        let (name, arguments) = named(&drawn);
        let name = name.to_lowercase();
        if self.rank_of(by) != Rank::MasterAdmin {
            tracing::warn!("{} asked for {name} in the name of {by}, who is not a master admin", origin.name());
            return self.refuse(by, NO_RIGHT);
        }
        let pictures = drawn != line;
        if pictures && arguments.is_empty() {
            return self.refuse(by, "The game cannot show emojis!");
        }
        if name == "say" {
            self.say_as(by, origin, arguments);
        } else {
            self.run_remote(by, origin, &name, arguments);
        }
        if let Some(asked) = self.asked.as_mut().filter(|a| pictures && !a.failed) {
            asked.reply.text.push("Sent without the emojis: the game cannot show them.".into());
        }
    }

    fn run_remote(&mut self, by: &str, origin: Origin, name: &str, arguments: &str) {
        // `/skip` is a vote in the game, where they would take part in it.
        let known = find(ADMIN_COMMANDS, name).map(|c| (c.1, true));
        let known = known.or_else(|| find(PLAYER_COMMANDS, name).map(|c| (c.1, false)));
        let Some((command, admin)) = known.filter(|(c, _)| origin.allows(c)) else {
            return self.refuse(by, why_not(origin, known.map(|k| k.0)));
        };
        if !self.is_here(command) {
            return self.refuse(by, not_here(command));
        }
        let chosen = || ["auto", "off"].contains(&arguments) || arguments.starts_with("uid:");
        if origin == Origin::Discord && OF_THE_WEEK.contains(&command.names[0]) && !chosen() {
            return self.refuse(by, "This command is not complete!");
        }
        let line = format!("{name} {arguments}");
        if let Some(question) = self.doubt(origin, command, &line) {
            if let Some(asked) = &mut self.asked {
                asked.reply.confirm = Some(question);
            }
            return;
        }
        // The game knows no such word for them.
        let asks = loss(origin, command).is_some();
        let arguments = arguments.strip_suffix("confirm").filter(|_| asks).map_or(arguments, str::trim_end);
        let line = format!("{name} {arguments}");
        tracing::info!(by, "/{line} from {}", origin.place());
        let line = if admin { format!("admin {line}") } else { line };
        self.recorded(by, line.trim_end(), |s| {
            if admin {
                s.note_admin_command();
            }
            if !s.allows(by, command) {
                return s.refuse(by, NO_RIGHT);
            }
            (command.run)(s, by, arguments);
            let Some(asked) = &s.asked else { return };
            if asked.incomplete {
                return s.refuse(by, format!("This command is not complete! Use /{name} {}", command.arguments));
            }
            if asked.reply.text.is_empty() && asked.reply.confirm.is_none() && asked.awaits.is_none() {
                s.refuse(by, "There was nothing to change!");
            }
        });
    }

    /// What to ask first, for a command that takes something from the players there.
    fn doubt(&self, origin: Origin, command: &Command, line: &str) -> Option<Question> {
        let warning = loss(origin, command)?;
        let last = line.split_whitespace().last()?;
        // A mode only takes effect at once with `now`.
        let harmless = command.names[0] == "mode" && last != "now";
        let nobody = self.players.is_empty() && command.names[0] != "relaunch";
        if nobody || last == "confirm" || harmless {
            return None;
        }
        Some(Question {
            question: command.sure.unwrap_or("Restart this track in another mode").to_owned(),
            warning: warning.to_owned(),
            yes: "Yes".to_owned(),
            command: format!("{} confirm", line.trim_end()),
        })
    }

    /// The same as if they wrote it in the game.
    fn say_as(&mut self, by: &str, origin: Origin, words: &str) {
        if words.is_empty() {
            return self.refuse(by, "Your message is empty!");
        }
        if words.starts_with('/') {
            return self.refuse(
                by,
                format!("Commands do not work in the {} chat!", origin.place().trim_start_matches("the ")),
            );
        }
        let name = self.name_of(by);
        let (from, words) = match origin {
            Origin::Dashboard => ("", words.to_owned()),
            // Discord knows nothing of the codes of the game.
            Origin::Discord | Origin::Member => ("[Discord] ", words.replace('$', "$$")),
        };
        self.act(Action::Chat { to: None, text: format!("$z$s{from}[{name}$z$s] {words}") });
        self.keep_chat(by, name, &words);
    }

    /// Words of somebody who is not in the game, and has no rights there.
    pub(super) fn member_says(&mut self, id: u64, name: &str, words: &str) {
        let reply = match words.trim() {
            "" => Reply::refused("Your message is empty!"),
            w if w.starts_with('/') => Reply::refused("Commands do not work in the Discord chat!"),
            words => {
                // Neither codes of the game, nor the end of the name before its time.
                let name = name.replace('$', "$$").replace('[', "(").replace(']', ")");
                let words = words.replace('$', "$$");
                self.act(Action::Chat { to: None, text: format!("$z$s[Discord] [{name}$z$s] {words}") });
                self.keep_line(name, &words);
                Reply { ok: true, ..Reply::default() }
            }
        };
        self.act(Action::Reply { id, reply });
    }

    fn request_of(&mut self, login: &str) -> Option<&mut Asked> {
        self.asked.as_mut().filter(|a| a.by == login)
    }

    /// Whether this was for the one who asked, and needs no line in the chat.
    pub(super) fn told_dashboard(&mut self, login: &str, message: &str) -> bool {
        self.request_of(login).map(|a| a.reply.text.push(text::plain(message))).is_some()
    }

    pub(super) fn tell_dashboard_too(&mut self, message: &str) {
        if let Some(asked) = &mut self.asked {
            asked.reply.text.push(text::plain(message));
        }
    }

    pub(super) fn fail_request(&mut self, login: &str) {
        if let Some(asked) = self.request_of(login) {
            asked.failed = true;
        }
    }

    /// Whether the question went there instead of a window in the game.
    pub(super) fn asked_dashboard(
        &mut self,
        login: &str,
        question: &str,
        warning: Option<&str>,
        yes: &str,
        command: &str,
    ) -> bool {
        let Some(asked) = self.request_of(login) else { return false };
        asked.reply.confirm = Some(Question {
            question: text::plain(question),
            warning: warning.map(text::plain).unwrap_or_default(),
            yes: yes.to_owned(),
            command: command.to_owned(),
        });
        true
    }

    /// Whether a window went there as text. One that only shows what a command
    /// has done stays in the game.
    pub(super) fn opened_for_dashboard(&mut self, login: &str, window: &OpenWindow) -> bool {
        let Some(asked) = self.request_of(login).filter(|a| a.reply.text.is_empty()) else { return false };
        if window.passing {
            asked.incomplete = true;
            return true;
        }
        let lines = window.lines();
        let more = lines.len().saturating_sub(LINES);
        asked.reply.text.push(text::plain(&window.title));
        asked.reply.text.extend(lines.iter().take(LINES).map(|l| text::plain(l)));
        if more > 0 {
            asked.reply.text.push(format!("and {more} more"));
        }
        true
    }
}
