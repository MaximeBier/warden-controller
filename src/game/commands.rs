//! Chat commands. The tables below also make the help windows.

use super::{
    MapInfo, Remote,
    rank::{Rank, Right},
    session::{Action, Queued, Session, TmxResult},
    text::{self, color::*},
    windows::{OpenWindow, Row, button, cell},
};
use crate::{store::Write, ui};

struct Command {
    /// The first name is the one shown in the help.
    names: &'static [&'static str],
    arguments: &'static str,
    help: &'static str,
    /// Right needed, if any.
    right: Option<Right>,
    run: fn(&mut Session, &str, &str),
}

const fn player(
    names: &'static [&'static str],
    arguments: &'static str,
    help: &'static str,
    run: fn(&mut Session, &str, &str),
) -> Command {
    Command { names, arguments, help, right: None, run }
}

const fn admin(
    names: &'static [&'static str],
    arguments: &'static str,
    help: &'static str,
    right: Right,
    run: fn(&mut Session, &str, &str),
) -> Command {
    Command { names, arguments, help, right: Some(right), run }
}

static PLAYER_COMMANDS: &[Command] = &[
    player(&["help", "menu"], "", "This window", |s, l, _| s.help(l)),
    player(&["list", "maps"], "[nofin|finished] [words]", "Maps of the server; click one to queue it", |s, l, a| {
        s.maps_window(l, a)
    }),
    player(&["juke", "jukebox"], "[number]", "Queue a map by its number in /list, or show the queue", Session::juke),
    player(&["drop"], "[map]", "Take your last map out of the queue", Session::drop_map),
    player(&["skip"], "", "Vote for the next map", |s, l, _| s.skip(l)),
    player(&["y", "yes"], "", "Vote yes (F5)", |s, l, _| s.cast(l, true)),
    player(&["n", "no"], "", "Vote no (F6)", |s, l, _| s.cast(l, false)),
    player(&["recs", "records"], "", "Records of this server", |s, l, _| s.records_window(l)),
    player(&["rpgrecs"], "", "Records on tmrpg.com", |s, l, _| s.remote_window(l, Remote::Rpg)),
    player(&["dedirecs"], "", "Records on Dedimania", |s, l, _| s.remote_window(l, Remote::Dedimania)),
    player(
        &["compare", "c", "ztrack"],
        "[rank|rpg|dedi|local <rank>|me|next|off]",
        "Your run against a record, at each checkpoint",
        Session::compare,
    ),
    player(&["map", "track"], "", "About the current map", |s, l, _| s.map_window(l)),
    player(&["players"], "", "Who is here", |s, l, _| s.players_window(l)),
    player(&["pm"], "<login> <message>", "Private message", Session::private_message),
    player(&["warden", "w"], "[style <name>|panels]", "Warden settings, only for you", Session::warden),
];

static ADMIN_COMMANDS: &[Command] = &[
    admin(&["next", "skip"], "", "Go to the next map", Right::SkipMap, |s, l, _| s.force_skip(l)),
    admin(&["previous", "prev"], "", "Go back to the previous map", Right::ReplayMap, |s, l, _| s.force_previous(l)),
    admin(&["replay", "restart", "res"], "", "Start the map again", Right::ReplayMap, |s, l, _| s.force_replay(l)),
    admin(&["pass"], "", "Accept the current vote", Right::DecideVote, |s, l, _| s.decide(l, true)),
    admin(&["cancel", "can"], "", "Cancel the current vote", Right::DecideVote, |s, l, _| s.decide(l, false)),
    admin(&["clearqueue", "cjb"], "", "Empty the queue", Right::ManageQueue, |s, l, _| s.clear_queue(l)),
    admin(&["add"], "<TMX id>", "Add a map from TMX and queue it", Right::ManageMaps, Session::add_map),
    admin(&["remove"], "[number]", "Remove a map from the server", Right::ManageMaps, Session::remove_map),
    admin(&["warn"], "<login>", "Show a warning", Right::Moderate, Session::warn),
    admin(&["kick"], "<login> [reason]", "Send a player away", Right::Moderate, Session::kick),
    admin(&["mute"], "<login>", "Hide what a player writes", Right::Moderate, Session::mute),
    admin(&["unmute"], "<login>", "Let a player write again", Right::Moderate, Session::unmute),
    admin(&["ban"], "<login> [hours|forever] [reason]", "Keep a player out", Right::Moderate, Session::ban),
    admin(&["unban"], "<login>", "Let a player come back", Right::Moderate, Session::unban),
    admin(&["bans"], "", "Banned players", Right::Moderate, |s, l, _| s.bans_window(l)),
    admin(&["friend"], "<login>", "Make somebody a friend", Right::ManageFriends, |s, l, a| {
        s.give_rank(l, a, Rank::Friend)
    }),
    admin(&["unfriend"], "<login>", "Take the friend rank away", Right::ManageFriends, |s, l, a| {
        s.take_rank(l, a, Rank::Friend)
    }),
    admin(&["ranks", "friends"], "", "Friends and moderators", Right::ManageFriends, |s, l, _| s.ranks_window(l)),
    admin(&["mod"], "<login>", "Make somebody a moderator", Right::ManageModerators, |s, l, a| {
        s.give_rank(l, a, Rank::Moderator)
    }),
    admin(&["unmod"], "<login>", "Take the moderator rank away", Right::ManageModerators, |s, l, a| {
        s.take_rank(l, a, Rank::Moderator)
    }),
    admin(&["delrec"], "<rank>", "Delete a local record", Right::DeleteRecord, Session::delete_record),
    admin(&["name"], "<text>", "Rename the server", Right::ServerSettings, |s, l, a| {
        s.set_text(l, "SetServerName", a, false)
    }),
    admin(&["comment"], "[text]", "Change the comment", Right::ServerSettings, |s, l, a| {
        s.set_text(l, "SetServerComment", a, true)
    }),
    admin(&["password"], "[text]", "Change or remove the password", Right::ServerSettings, |s, l, a| {
        s.set_text(l, "SetServerPassword", a, true)
    }),
    admin(&["specpassword"], "[text]", "Change or remove the spectator password", Right::ServerSettings, |s, l, a| {
        s.set_text(l, "SetServerPasswordForSpectator", a, true)
    }),
    admin(&["maxplayers"], "<number>", "Player slots, from the next map", Right::ServerSettings, |s, l, a| {
        s.set_number(l, "SetMaxPlayers", a)
    }),
    admin(&["maxspecs"], "<number>", "Spectator slots, from the next map", Right::ServerSettings, |s, l, a| {
        s.set_number(l, "SetMaxSpectators", a)
    }),
    admin(&["relaunch"], "", "Restart Warden; nobody is disconnected", Right::Restart, |s, l, _| s.restart(l)),
];

fn find(table: &'static [Command], name: &str) -> Option<&'static Command> {
    table.iter().find(|c| c.names.contains(&name))
}

/// First word and the rest.
fn split(line: &str) -> (&str, &str) {
    let line = line.trim();
    line.split_once(char::is_whitespace).map_or((line, ""), |(a, b)| (a, b.trim()))
}

impl Session {
    pub(super) fn command(&mut self, login: &str, line: &str) {
        if !self.players.contains_key(login) {
            return;
        }
        let (name, arguments) = split(line);
        let name = name.to_lowercase();
        match name.as_str() {
            "close" => self.close_window(login),
            "admin" | "ad" => self.admin_command(login, arguments),
            _ => match find(PLAYER_COMMANDS, &name) {
                Some(command) => (command.run)(self, login, arguments),
                None if name == "cps" => self.tell(login, format!("Use {HIGHLIGHT}/compare")),
                None => self.refuse(login, format!("Unknown command. See {HIGHLIGHT}/help")),
            },
        }
    }

    fn admin_command(&mut self, login: &str, line: &str) {
        let (name, arguments) = split(line);
        let name = name.to_lowercase();
        if name.is_empty() || name == "help" {
            return self.admin_help(login);
        }
        let Some(command) = find(ADMIN_COMMANDS, &name) else {
            return self.refuse(login, format!("Unknown command. See {HIGHLIGHT}/admin help"));
        };
        if command.right.is_some_and(|r| !self.can(login, r)) {
            return self.refuse(login, "You do not have the right to do that.");
        }
        tracing::info!(by = login, "/admin {name} {}", if name.contains("password") { "***" } else { arguments });
        (command.run)(self, login, arguments);
    }

    fn help(&mut self, login: &str) {
        let mut rows: Vec<Row> = Vec::new();
        if ADMIN_COMMANDS.iter().any(|c| c.right.is_some_and(|r| self.can(login, r))) {
            rows.push(vec![button("Your admin commands", "admin help"), cell("")]);
        }
        rows.extend(PLAYER_COMMANDS.iter().map(|c| help_row("/", c)));
        self.open(login, OpenWindow::new("Commands", ("BgRaceScore2", "Warmup"), &[0.5, 0.5], rows).wide());
    }

    fn admin_help(&mut self, login: &str) {
        let allowed = |c: &&Command| c.right.is_some_and(|r| self.can(login, r));
        let rows: Vec<Row> = ADMIN_COMMANDS.iter().filter(allowed).map(|c| help_row("/admin ", c)).collect();
        if rows.is_empty() {
            return self.refuse(login, "You do not have the right to do that.");
        }
        let title = format!("{} commands", self.rank_of(login).title());
        self.open(login, OpenWindow::new(title, ("Icons128x128_1", "ProfileAdvanced"), &[0.5, 0.5], rows).wide());
    }

    // ---- maps -------------------------------------------------------------

    fn juke(&mut self, login: &str, arguments: &str) {
        if arguments.is_empty() {
            return self.queue_window(login);
        }
        let Some(map) = self.pick_map(login, arguments) else { return };
        if map.uid == self.map.uid {
            return self.refuse(login, "This map is being played.");
        }
        if self.queue.iter().any(|q| q.uid == map.uid) {
            return self.refuse(login, "This map is already in the queue.");
        }
        self.enqueue(login, &map);
    }

    fn enqueue(&mut self, login: &str, map: &MapInfo) {
        self.queue.push(Queued { uid: map.uid.clone(), login: login.to_owned() });
        self.save_queue();
        let (who, name, place) = (self.name_of(login), text::colored(&map.name), self.queue.len());
        self.say(format!("{HIGHLIGHT}{who}$z$s{MESSAGE} queued {HIGHLIGHT}{name}$z$s{MESSAGE} (place {place})"));
    }

    /// A map given by its number in `/list`, or by UID from a button.
    fn pick_map(&mut self, login: &str, argument: &str) -> Option<MapInfo> {
        let map = match argument.strip_prefix("uid:") {
            Some(uid) => self.find_map(uid).cloned(),
            None => argument.parse::<usize>().ok().and_then(|n| self.maps.get(n.checked_sub(1)?)).cloned(),
        };
        if map.is_none() {
            self.refuse(login, format!("Unknown map. Use a number from {HIGHLIGHT}/list"));
        }
        map
    }

    fn drop_map(&mut self, login: &str, uid: &str) {
        let index = if uid.is_empty() {
            self.queue.iter().rposition(|q| q.login == login)
        } else {
            self.queue.iter().position(|q| q.uid == uid)
        };
        let Some(index) = index else { return self.refuse(login, "This map is not in the queue.") };
        if self.queue[index].login != login && !self.can(login, Right::ManageQueue) {
            return self.refuse(login, "Somebody else queued this map.");
        }
        let removed = self.queue.remove(index);
        self.save_queue();
        let name = self.find_map(&removed.uid).map(|m| text::colored(&m.name)).unwrap_or_default();
        let who = self.name_of(login);
        self.say(format!("{HIGHLIGHT}{who}$z$s{MESSAGE} took {HIGHLIGHT}{name}$z$s{MESSAGE} out of the queue"));
        if self.players[login].window.is_some() {
            if self.queue.is_empty() {
                self.close_window(login);
            } else {
                self.queue_window(login);
            }
        }
    }

    fn skip(&mut self, login: &str) {
        if self.can(login, Right::SkipMap) { self.force_skip(login) } else { self.start_vote(login) }
    }

    /// `MasterAdmin Name`, for actions everybody sees.
    fn signed(&self, login: &str) -> String {
        format!("{ADMIN}{} {HIGHLIGHT}{}$z$s{ADMIN}", self.rank_of(login).title(), self.name_of(login))
    }

    fn force_skip(&mut self, login: &str) {
        let who = self.signed(login);
        self.say(format!("{who} skips the map"));
        self.next_map();
    }

    fn force_previous(&mut self, login: &str) {
        if self.previous_map() {
            let who = self.signed(login);
            self.say(format!("{who} goes back to the previous map"));
        } else {
            self.refuse(login, "No previous map is known.");
        }
    }

    fn force_replay(&mut self, login: &str) {
        let who = self.signed(login);
        self.say(format!("{who} starts the map again"));
        self.replay_map();
    }

    fn decide(&mut self, login: &str, pass: bool) {
        if self.vote.is_none() {
            return self.refuse(login, "There is no vote right now.");
        }
        let who = self.signed(login);
        if pass {
            self.say(format!("{who} accepts the vote"));
            self.next_map();
        } else {
            self.say(format!("{who} cancels the vote"));
            self.end_vote();
        }
    }

    fn clear_queue(&mut self, login: &str) {
        self.queue.clear();
        self.save_queue();
        let who = self.signed(login);
        self.say(format!("{who} empties the queue"));
    }

    fn add_map(&mut self, login: &str, arguments: &str) {
        let (id, option) = split(arguments);
        let Some(id) = id.parse::<i64>().ok().filter(|&id| id > 0) else {
            return self.refuse(login, "Give the number of the map on TMX: /admin add 1234567");
        };
        self.close_window(login);
        self.tell(login, format!("Getting map {id} from TMX..."));
        self.act(Action::AddFromTmx { by: login.to_owned(), id, confirmed: option == "confirm" });
    }

    pub(super) fn tmx_done(&mut self, login: &str, id: i64, result: Result<TmxResult, String>) {
        match result {
            Err(e) => self.refuse(login, format!("Map {id} was not added. {e}")),
            Ok(TmxResult::NeedsConfirmation { name }) => {
                let question = format!("{} is not known on tmrpg.com. Add it anyway?", text::plain(&name));
                self.ask(login, &question, "Add it", format!("admin add {id} confirm"));
            }
            Ok(TmxResult::Added(map)) => {
                self.save(Write::Map(map.clone()));
                self.save(Write::MapTmxId { uid: map.uid.clone(), tmx_id: id });
                self.maps.retain(|m| m.uid != map.uid);
                self.maps.push(map.clone());
                self.save_map_list();
                let (who, name) = (self.signed(login), text::colored(&map.name));
                self.say(format!("{who} added {HIGHLIGHT}{name}"));
                if map.uid != self.map.uid && !self.queue.iter().any(|q| q.uid == map.uid) {
                    self.enqueue(login, &map);
                }
            }
        }
    }

    fn remove_map(&mut self, login: &str, arguments: &str) {
        let (which, option) = split(arguments);
        let current = format!("uid:{}", self.map.uid);
        let Some(map) = self.pick_map(login, if which.is_empty() { &current } else { which }) else { return };
        let name = text::colored(&map.name);
        if option != "confirm" {
            let question = format!("Remove {name}$z from the server? Its records are kept.");
            return self.ask(login, &question, "Remove it", format!("admin remove uid:{} confirm", map.uid));
        }
        self.close_window(login);
        if self.maps.len() <= 1 {
            return self.refuse(login, "This is the last map of the server.");
        }
        self.maps.retain(|m| m.uid != map.uid);
        self.queue.retain(|q| q.uid != map.uid);
        self.save_queue();
        self.call("RemoveChallenge", vec![map.file.into()]);
        self.save_map_list();
        let who = self.signed(login);
        self.say(format!("{who} removed {HIGHLIGHT}{name}"));
    }

    fn delete_record(&mut self, login: &str, arguments: &str) {
        let (which, option) = split(arguments);
        let target = match option {
            "confirm" => self.local.of(which),
            _ => which.parse::<usize>().ok().and_then(|n| Some((n, self.local.all().get(n.checked_sub(1)?)?))),
        };
        let Some((rank, record)) = target else {
            return self.refuse(login, "Give the rank of the record on this map, as shown by /recs");
        };
        let (owner, name, time) = (record.login.clone(), text::colored(&record.nickname), record.time);
        if option != "confirm" {
            let question = format!("Delete record {rank} by {name}$z ({}) and all their times here?", text::time(time));
            return self.ask(login, &question, "Delete it", format!("admin delrec {owner} confirm"));
        }
        self.close_window(login);
        self.local.remove(&owner);
        self.save(Write::DeleteRecord { uid: self.map.uid.clone(), login: owner.clone() });
        let name_key = format!("deleted:{}", self.map.uid);
        self.save(Write::Preference { login: owner, name: name_key, value: time.to_string() });
        let who = self.signed(login);
        self.say(format!("{who} deleted the record of {HIGHLIGHT}{name}"));
        self.refresh_records_panels();
    }

    // ---- players ----------------------------------------------------------

    fn private_message(&mut self, login: &str, arguments: &str) {
        let (to, message) = split(arguments);
        if message.is_empty() {
            return self.refuse(login, "Use /pm <login> <message>");
        }
        if !self.players.contains_key(to) {
            return self.refuse(login, format!("{} is not here.", text::plain(to)));
        }
        if self.muted.contains(login) {
            return self.refuse(login, "You are muted.");
        }
        let (from, dest) = (self.name_of(login), self.name_of(to));
        let line = format!(
            "[{HIGHLIGHT}{from}$z$s{MESSAGE} to {HIGHLIGHT}{dest}$z$s{MESSAGE}] {HIGHLIGHT}{}",
            text::colored(message)
        );
        self.tell(to, &line);
        self.tell(login, &line);
    }

    /// A player who is here, the only valid target of some commands.
    fn present<'a>(&mut self, login: &str, arguments: &'a str) -> Option<(&'a str, &'a str)> {
        let (target, rest) = split(arguments);
        if self.players.contains_key(target) {
            return Some((target, rest));
        }
        self.refuse(login, format!("Give the login of a player who is here, as shown by {HIGHLIGHT}/players"));
        None
    }

    /// Nobody can act against a rank equal to or above their own.
    fn outranks(&mut self, login: &str, target: &str) -> bool {
        let allowed = self.rank_of(login) > self.rank_of(target);
        if !allowed {
            self.refuse(login, format!("{} is a {}.", self.name_of(target), self.rank_of(target).title()));
        }
        allowed
    }

    fn warn(&mut self, login: &str, arguments: &str) {
        let Some((target, _)) = self.present(login, arguments) else { return };
        if !self.outranks(login, target) {
            return;
        }
        let rows = ["A moderator asks you to respect the other players.", "", "Next time you may be kicked or banned."]
            .map(|line| vec![cell(line)])
            .to_vec();
        self.open(target, OpenWindow::new("Warning", ("Icons64x64_1", "TrackInfo"), &[1.0], rows));
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} warns {HIGHLIGHT}{name}"));
    }

    fn kick(&mut self, login: &str, arguments: &str) {
        let Some((target, reason)) = self.present(login, arguments) else { return };
        if !self.outranks(login, target) {
            return;
        }
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} kicks {HIGHLIGHT}{name}"));
        let reason = if reason.is_empty() { "You were kicked." } else { reason };
        self.call("Kick", vec![target.into(), reason.into()]);
    }

    fn mute(&mut self, login: &str, arguments: &str) {
        let Some((target, _)) = self.present(login, arguments) else { return };
        if !self.outranks(login, target) || !self.muted.insert(target.to_owned()) {
            return;
        }
        self.save(Write::Mute { login: target.into(), by: login.into(), at: self.now });
        self.call("Ignore", vec![target.into()]);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} mutes {HIGHLIGHT}{name}"));
    }

    fn unmute(&mut self, login: &str, arguments: &str) {
        let (target, _) = split(arguments);
        if !self.muted.remove(target) {
            return self.refuse(login, "This player is not muted.");
        }
        self.save(Write::Unmute { login: target.into() });
        self.call("UnIgnore", vec![target.into()]);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} unmutes {HIGHLIGHT}{name}"));
    }

    fn ban(&mut self, login: &str, arguments: &str) {
        let (target, rest) = split(arguments);
        if target.is_empty() {
            return self.refuse(login, "Use /admin ban <login> <hours|forever> [reason]");
        }
        if !self.outranks(login, target) {
            return;
        }
        let (length, reason) = split(rest);
        let hours = length.parse::<i64>().ok().filter(|h| (1..=24 * 365).contains(h));
        if hours.is_none() && length != "forever" {
            // No length given: let the moderator choose.
            let name = self.name_of(target);
            let choices = [("1 hour", "1"), ("1 day", "24"), ("1 week", "168"), ("For good", "forever")];
            let mut row: Row = choices.map(|(t, v)| button(t, format!("admin ban {target} {v}"))).to_vec();
            row.push(button("Cancel", "close"));
            let rows = vec![vec![cell(format!("Ban {name}$z ({target}) for how long?"))], vec![], row];
            return self.open(login, OpenWindow::new("Ban", ("Icons64x64_1", "TrackInfo"), &[0.2; 5], rows));
        }
        self.close_window(login);
        let until = hours.map(|h| self.now + h * 3600);
        self.save(Write::Ban { login: target.into(), until, reason: reason.into(), by: login.into(), at: self.now });
        let length = hours.map_or("for good".into(), |h| format!("for {h} h"));
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} bans {HIGHLIGHT}{name}$z$s{ADMIN} {length}"));
        if self.players.contains_key(target) {
            self.call("Kick", vec![target.into(), format!("You are banned {length}. {reason}").into()]);
        }
    }

    fn unban(&mut self, login: &str, arguments: &str) {
        let (target, _) = split(arguments);
        let banned = self.store.bans(self.now).iter().any(|b| b.login == target);
        if !banned && !self.store.on_shared_blacklist(target) {
            return self.refuse(login, "This login is not banned.");
        }
        self.save(Write::Unban { login: target.into() });
        self.close_window(login);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} lifts the ban of {HIGHLIGHT}{name}"));
    }

    fn bans_window(&mut self, login: &str) {
        let rows: Vec<Row> = self
            .store
            .bans(self.now)
            .into_iter()
            .map(|b| {
                let left = b.until.map_or_else(|| "for good".into(), |u| text::duration(u - self.now + 59));
                vec![
                    cell(self.name_of(&b.login)),
                    cell(left),
                    cell(text::colored(&b.reason)),
                    cell(self.name_of(&b.by)),
                    button("Unban", format!("admin unban {}", b.login)),
                ]
            })
            .collect();
        if rows.is_empty() {
            return self.tell(login, "Nobody is banned.");
        }
        self.open(
            login,
            OpenWindow::new("Banned players", ("Icons64x64_1", "Close"), &[0.27, 0.16, 0.25, 0.2, 0.12], rows),
        );
    }

    fn give_rank(&mut self, login: &str, arguments: &str, rank: Rank) {
        let (target, _) = split(arguments);
        if target.is_empty() || (!self.players.contains_key(target) && self.store.player(target).is_none()) {
            return self.refuse(login, "Unknown login. The player must have come at least once.");
        }
        if self.rank_of(target) >= rank {
            return self
                .refuse(login, format!("{} is already a {}.", self.name_of(target), self.rank_of(target).title()));
        }
        self.set_rank(target, rank, login);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} makes {HIGHLIGHT}{name}$z$s{ADMIN} a {}", rank.title()));
    }

    fn take_rank(&mut self, login: &str, arguments: &str, rank: Rank) {
        let (target, _) = split(arguments);
        if self.rank_of(target) != rank {
            return self.refuse(login, format!("This login is not a {}.", rank.title()));
        }
        self.set_rank(target, Rank::Player, login);
        self.close_window(login);
        let name = self.name_of(target);
        self.tell(login, format!("{HIGHLIGHT}{name}$z$s{MESSAGE} is no longer a {}", rank.title()));
    }

    fn ranks_window(&mut self, login: &str) {
        let mut ranks: Vec<_> = self.ranks.iter().map(|(l, r)| (l.clone(), *r)).collect();
        ranks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if ranks.is_empty() {
            return self.tell(login, "No friend or moderator yet.");
        }
        let rows = ranks
            .into_iter()
            .map(|(target, rank)| {
                let (command, right) = match rank {
                    Rank::Moderator => ("unmod", Right::ManageModerators),
                    _ => ("unfriend", Right::ManageFriends),
                };
                let remove = if self.can(login, right) {
                    button("Remove", format!("admin {command} {target}"))
                } else {
                    cell("")
                };
                vec![cell(self.name_of(&target)), cell(target), cell(rank.title()), remove]
            })
            .collect();
        self.open(
            login,
            OpenWindow::new("Friends and moderators", ("Icons128x128_1", "Buddies"), &[0.4, 0.25, 0.2, 0.15], rows),
        );
    }

    // ---- server and preferences -------------------------------------------

    fn set_text(&mut self, login: &str, method: &str, value: &str, may_be_empty: bool) {
        if value.is_empty() && !may_be_empty {
            return self.refuse(login, "Give the new text.");
        }
        self.call(method, vec![value.into()]);
        self.tell(login, "Setting changed.");
    }

    fn set_number(&mut self, login: &str, method: &str, value: &str) {
        let Some(n) = value.parse::<i32>().ok().filter(|n| (0..=250).contains(n)) else {
            return self.refuse(login, "Give a number from 0 to 250.");
        };
        self.call(method, vec![n.into()]);
        self.tell(login, "Setting changed.");
    }

    fn restart(&mut self, login: &str) {
        let who = self.signed(login);
        self.say(format!("{who} restarts Warden. Your run goes on."));
        self.act(Action::Restart);
    }

    fn warden(&mut self, login: &str, arguments: &str) {
        let (what, value) = split(arguments);
        match what {
            "panels" => {
                self.toggle_panels(login);
                self.warden_window(login);
            }
            "style" => {
                let Some(theme) = ui::themes().iter().find(|t| t.name().eq_ignore_ascii_case(value)) else {
                    return self.warden_window(login);
                };
                self.save(Write::Preference { login: login.into(), name: "theme".into(), value: theme.name().into() });
                if let Some(player) = self.players.get_mut(login) {
                    player.theme = theme.name().to_owned();
                }
                self.show_panels(login);
                self.warden_window(login);
            }
            _ => self.warden_window(login),
        }
    }

    fn warden_window(&mut self, login: &str) {
        let player = &self.players[login];
        let panels = if player.panels_hidden { "Show the panels (F7)" } else { "Hide the panels (F7)" };
        let mut rows = vec![
            vec![cell(concat!("Warden Controller ", env!("CARGO_PKG_VERSION")))],
            vec![],
            vec![button(panels, "warden panels"), cell("")],
        ];
        // Nothing to choose from while there is only one.
        for theme in ui::themes().iter().filter(|_| ui::themes().len() > 1) {
            let mark = if player.theme == theme.name() { " (in use)" } else { "" };
            rows.push(vec![
                button(format!("Style: {}{mark}", theme.name()), format!("warden style {}", theme.name())),
                cell(""),
            ]);
        }
        self.open(login, OpenWindow::new("Warden", ("Icons128x128_1", "Options"), &[0.5, 0.5], rows));
    }
}

fn help_row(prefix: &str, command: &Command) -> Row {
    vec![cell(format!("{HIGHLIGHT}{prefix}{} {}", command.names[0], command.arguments)), cell(command.help)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        for table in [PLAYER_COMMANDS, ADMIN_COMMANDS] {
            let mut names: Vec<_> = table.iter().flat_map(|c| c.names).collect();
            let count = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), count);
        }
        assert!(ADMIN_COMMANDS.iter().all(|c| c.right.is_some()), "every admin command needs a right");
    }
}
