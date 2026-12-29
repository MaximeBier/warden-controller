//! What the dashboard and Discord ask for, in the name of a master admin who may
//! not be in the game. It goes through the same commands and rights as in the chat.
//! What would have been told to them, or asked in a window, goes back instead.

use super::{
    commands::{ADMIN_COMMANDS, NO_RIGHT, PLAYER_COMMANDS, find, split},
    rank::Rank,
    session::{Action, Session},
    text,
};
use crate::rpc::xml::LAST;
use serde::Serialize;

/// Where a request comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Dashboard,
    Discord,
}

impl Origin {
    pub(super) fn name(self) -> &'static str {
        match self {
            Origin::Dashboard => "dashboard",
            Origin::Discord => "Discord",
        }
    }

    fn place(self) -> &'static str {
        match self {
            Origin::Dashboard => "the dashboard",
            Origin::Discord => "Discord",
        }
    }

    fn allows(self, command: &str) -> bool {
        match self {
            Origin::Dashboard => FROM_DASHBOARD.contains(&command),
            Origin::Discord => FROM_DISCORD.contains(&command),
        }
    }
}

const FROM_DISCORD: [&str; 3] = ["nextweek", "say", "thisweek"];
/// Nothing else comes from there: neither passwords nor private messages.
const FROM_DASHBOARD: [&str; 16] = [
    "add", "remove", "juke", "drop", "next", "relaunch", "warn", "kick", "mute", "unmute", "ban", "unban", "friend",
    "unfriend", "mod", "unmod",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Reply {
    pub ok: bool,
    pub text: Vec<String>,
    /// To be asked again with `confirm` at its end.
    pub confirm: Option<Question>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Question {
    pub question: String,
    pub warning: String,
    pub yes: String,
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
        self.asked = Some(Asked { id, by, origin, failed: false, awaits: None, reply: Reply::default() });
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
        let (name, arguments) = split(line);
        if self.rank_of(by) != Rank::MasterAdmin {
            tracing::warn!("{} asked for {name} in the name of {by}, who is not a master admin", origin.name());
            return self.refuse(by, NO_RIGHT);
        }
        if name == "say" {
            return self.say_as(by, origin, arguments);
        }
        let known = find(ADMIN_COMMANDS, name).map(|c| (c.1, true));
        let known = known.or_else(|| find(PLAYER_COMMANDS, name).map(|c| (c.1, false)));
        let Some((command, admin)) = known.filter(|(c, _)| origin.allows(name) && self.is_here(c)) else {
            return self.refuse(by, format!("This is not possible from {}!", origin.place()));
        };
        // In the game, these would open a window to choose from.
        let clear = match name {
            "nextweek" | "thisweek" if arguments == "auto" => true,
            "thisweek" if arguments == "off" => true,
            "juke" | "drop" | "remove" | "nextweek" | "thisweek" => arguments.starts_with("uid:"),
            "ban" => {
                let length = split(split(arguments).1).0;
                length == "forever" || length.parse::<i64>().is_ok()
            }
            _ => true,
        };
        if !clear {
            return self.refuse(by, "This command is not complete!");
        }
        tracing::info!(by, "/{line} from {}", origin.place());
        let line = if admin { format!("admin {line}") } else { line.to_owned() };
        self.recorded(by, &line, |s| {
            if admin {
                s.note_admin_command();
            }
            if !s.allows(by, command) {
                return s.refuse(by, NO_RIGHT);
            }
            (command.run)(s, by, arguments);
            let silent = |a: &Asked| a.reply.text.is_empty() && a.reply.confirm.is_none();
            if s.asked.as_ref().is_some_and(silent) {
                s.refuse(by, "There was nothing to change!");
            }
        });
    }

    /// The same as if they wrote it in the game.
    fn say_as(&mut self, by: &str, origin: Origin, words: &str) {
        if words.is_empty() {
            return self.refuse(by, "There is nothing to say!");
        }
        let shown: String = words.chars().filter(|&c| c <= LAST).collect();
        if shown.trim().is_empty() {
            return self.refuse(by, "The game cannot show emojis!");
        }
        if shown.len() < words.len() {
            self.tell(by, "Sent without the emojis: the game cannot show them.");
        }
        let words = shown.trim();
        if words.starts_with('/') {
            return self.refuse(by, format!("Commands are not possible in the chat of {}!", origin.place()));
        }
        let name = self.name_of(by);
        let (from, words) = match origin {
            Origin::Dashboard => ("", words.to_owned()),
            // Discord knows nothing of the codes of the game.
            Origin::Discord => ("[Discord] ", words.replace('$', "$$")),
        };
        self.act(Action::Chat { to: None, text: format!("$z$s{from}[{name}$z$s] {words}") });
        self.keep_chat(by, name, &words);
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
    pub(super) fn asked_dashboard(&mut self, login: &str, question: &str, warning: Option<&str>, yes: &str) -> bool {
        let Some(asked) = self.request_of(login) else { return false };
        asked.reply.confirm = Some(Question {
            question: text::plain(question),
            warning: warning.map(text::plain).unwrap_or_default(),
            yes: yes.to_owned(),
        });
        true
    }
}
