//! Chat commands. The tables below also make the help windows.

use super::{
    MapInfo, Remote, ServerDetails,
    activity::Kind,
    events::{Action, TmxResult},
    hud::Extra,
    leaderboard,
    limit::NO_LIMIT,
    menu::{Param, Pick, choose, write},
    rank::{Rank, Right},
    session::{Queued, Session},
    text::{self, color::*},
    windows::{Cell, OpenWindow, RANKS, Row, button, cell, link},
};
use crate::{
    store::Write,
    ui::{self, DiscordButton, LOGO},
};

pub(super) struct Command {
    /// The first name is the one shown in the help.
    /// Written in the help instead of the first name.
    pub shown: Option<&'static str>,
    pub names: &'static [&'static str],
    pub arguments: &'static str,
    pub help: &'static str,
    /// Right needed, if any.
    pub right: Option<Right>,
    /// What the menu asks for, in this order.
    pub params: &'static [Param],
    /// What it does, when the menu must ask before.
    pub sure: Option<&'static str>,
    pub run: fn(&mut Session, &str, &str),
}

impl Command {
    /// What to type instead of its name.
    fn shortest(&self) -> Option<&'static str> {
        self.shown.or_else(|| self.names.iter().copied().min_by_key(|n| n.len()))
    }
}

/// A sub-menu of `/help`.
pub(super) struct Group {
    pub title: &'static str,
    pub commands: &'static [Command],
}

const fn player(
    names: &'static [&'static str],
    arguments: &'static str,
    help: &'static str,
    run: fn(&mut Session, &str, &str),
) -> Command {
    Command { shown: None, names, arguments, help, right: None, params: &[], sure: None, run }
}

const fn admin(
    names: &'static [&'static str],
    arguments: &'static str,
    help: &'static str,
    right: Right,
    run: fn(&mut Session, &str, &str),
) -> Command {
    Command { shown: None, names, arguments, help, right: Some(right), params: &[], sure: None, run }
}

impl Command {
    const fn asks(mut self, params: &'static [Param]) -> Self {
        self.params = params;
        self
    }

    const fn shown(mut self, name: &'static str) -> Self {
        self.shown = Some(name);
        self
    }

    pub fn title(&self) -> &'static str {
        self.shown.unwrap_or(self.names[0])
    }

    const fn sure(mut self, what: &'static str) -> Self {
        self.sure = Some(what);
        self
    }
}

const PLAYER: Param = choose("Player", Pick::Players);
const REASON: Param = write("Reason", "being rude").or("No reason");
pub(super) const WARDEN: &str = "Warden";
const LENGTHS: &[(&str, &str)] = &[
    ("1 hour", "1"),
    ("3 hours", "3"),
    ("1 day", "24"),
    ("1 week", "168"),
    ("30 days", "720"),
    ("Forever", "forever"),
];
const PLACES: Pick = Pick::List(&[
    ("1", "1"),
    ("2", "2"),
    ("4", "4"),
    ("8", "8"),
    ("12", "12"),
    ("16", "16"),
    ("20", "20"),
    ("30", "30"),
    ("40", "40"),
    ("50", "50"),
    ("100", "100"),
]);
const LIMITS: Pick =
    Pick::List(&[("No limit", "0"), ("30 minutes", "30"), ("1 hour", "60"), ("2 hours", "120"), ("3 hours", "180")]);
const NO_WEEK: &str = "This server has no track of the week!";
/// For a command that this server has nothing for.
pub(super) fn not_here(command: &Command) -> &'static str {
    match command.names[0] {
        "extend" => NO_LIMIT,
        "prizes" | "weekprizes" => "This server has no weekly prizes!",
        _ => NO_WEEK,
    }
}
const TIMES: Pick =
    Pick::List(&[("5 minutes", "5"), ("15 minutes", "15"), ("30 minutes", "30"), ("1 hour", "1h"), ("2 hours", "2h")]);
const AMOUNTS: Pick = Pick::List(&[
    ("20", "20"),
    ("50", "50"),
    ("100", "100"),
    ("200", "200"),
    ("500", "500"),
    ("1000", "1000"),
    ("2000", "2000"),
]);
const TARGETS: Pick = Pick::List(&[
    ("Record just ahead", "next"),
    ("My best time", "me"),
    ("RPG 1", "rpg 1"),
    ("Dedi 1", "dedi 1"),
    ("Local 1", "local 1"),
    ("TMX 1", "tmx 1"),
    ("Off", "off"),
]);

const HOLDERS: Param = choose("Records", Pick::List(&[("Local", "local")])).or("RPG");
const BOARDS: Pick = Pick::List(&[("RPG", "rpg"), ("Dedi", "dedi"), ("TMX", "tmx")]);

pub(super) static PLAYER_COMMANDS: &[Group] = &[
    Group {
        title: "Records",
        commands: &[
            player(&["recs", "records"], "", "Displays all records on current track", |s, l, _| s.records_window(l)),
            player(&["rpgrecs"], "", "Displays all RPG records on current track", |s, l, _| {
                s.remote_window(l, Remote::Rpg)
            }),
            player(&["dedirecs"], "", "Displays all Dedimania records on current track", |s, l, _| {
                s.remote_window(l, Remote::Dedimania)
            }),
            player(&["tmxrecs"], "", "Displays all TMX records on current track", |s, l, _| s.tmx_window(l)),
            player(
                &["compare", "c", "ztrack"],
                "[rank|rpg|dedi|local|tmx <rank>|me|next|off]",
                "Compares your run with a record",
                Session::compare,
            )
            .asks(&[choose("Rank", TARGETS).or("Show all checkpoints").or_write("5")]),
            player(
                &["cptms"],
                "[rpg|dedi|local|tmx] [rank]",
                "Displays all checkpoint times of the records",
                Session::times,
            )
            .asks(&[choose("Records", BOARDS).or("Local").or_write("rpg 3")]),
            player(&["sectms"], "", "Displays all sector times of the records", |s, l, _| s.times(l, "sections")),
            player(&["dedicptms"], "", "Displays all checkpoint times of the Dedimania records", |s, l, _| {
                s.times(l, "dedi")
            }),
            player(&["dedisectms"], "", "Displays all sector times of the Dedimania records", |s, l, _| {
                s.times(l, "dedi sections")
            }),
            player(&["rpgcptms"], "", "Displays all checkpoint times of the RPG records", |s, l, _| s.times(l, "rpg")),
            player(&["rpgsectms"], "", "Displays all sector times of the RPG records", |s, l, _| {
                s.times(l, "rpg sections")
            }),
            player(
                &["secrecs", "s", "mysecrecs"],
                "[sector|ideal|hidden]",
                "Displays the best time of each sector",
                Session::sections,
            )
            .asks(&[write("Sector", "5").or("All sectors")]),
            player(
                &["best-cps", "bcp"],
                "[checkpoint|hidden]",
                "Displays the best time at each checkpoint",
                Session::best_cps,
            )
            .asks(&[write("Checkpoint", "5").or("All checkpoints")]),
        ],
    },
    Group {
        title: "Tracks",
        commands: &[
            player(&["map", "track"], "", "Shows info about the current track", |s, l, _| s.map_window(l)),
            player(&["playtime"], "", "Shows how long this track has been played", |s, l, _| s.tell_play_time(l)),
            player(&["nextmap"], "", "Shows which track comes next", |s, l, _| s.ask_next_map(l)),
            player(
                &["list", "l", "maps"],
                "[nofin|finished|new|notcleared] [words]",
                "Lists tracks currently on the server",
                Session::tracks,
            )
            .asks(&[choose(
                "Words",
                Pick::List(&[
                    ("Not finished", "nofin"),
                    ("Finished", "finished"),
                    ("Never played", "new"),
                    ("Not cleared", "notcleared"),
                ]),
            )
            .or("All tracks")
            .or_write("short rpg")]),
            player(&["juke", "j", "jukebox"], "[number|name]", "Sets track to be played next", Session::juke)
                .asks(&[choose("Track", Pick::Tracks).or("Show the jukebox")]),
            player(&["drop"], "[map]", "Drops your track from the jukebox", Session::drop_map)
                .asks(&[choose("Track", Pick::Jukebox)]),
            player(&["skip"], "", "Starts a vote to skip this track", |s, l, _| s.start_vote(l, false)),
            player(&["extend", "extends"], "", "Makes this track last longer", |s, l, _| s.ask_to_extend(l)),
            player(&["y", "yes"], "", "Votes Yes (F5)", |s, l, _| s.cast(l, true)),
            player(&["n", "no"], "", "Votes No (F6)", |s, l, _| s.cast(l, false)),
        ],
    },
    Group {
        title: "Karma",
        commands: &[
            player(&["karma"], "[details|totals] [track]", "Shows karma and who voted what", |s, l, a| {
                if a.is_empty() { s.tell_karma(l) } else { s.karma_window(l, a) }
            })
            .asks(&[choose("Karma", Pick::List(&[("Who voted what", "details"), ("Totals", "totals")]))
                .or("Karma of this track")]),
            player(&["+++"], "", "Votes fantastic", |s, l, _| s.rate(l, 3)),
            player(&["++"], "", "Votes beautiful", |s, l, _| s.rate(l, 2)),
            player(&["+"], "", "Votes good", |s, l, _| s.rate(l, 1)),
            player(&["-"], "", "Votes bad", |s, l, _| s.rate(l, -1)),
            player(&["--"], "", "Votes poor", |s, l, _| s.rate(l, -2)),
            player(&["---"], "", "Votes waste", |s, l, _| s.rate(l, -3)),
        ],
    },
    Group {
        title: "Players",
        commands: &[
            player(&["players"], "", "Displays current list of nicks/logins", |s, l, _| s.players_window(l)),
            player(&["pm"], "<login> <message>", "Sends a private message to login", Session::private_message)
                .asks(&[PLAYER, write("Message", "good luck")]),
            player(&["reply", "r"], "<message>", "Answers the last private message", Session::reply)
                .asks(&[write("Message", "thanks")]),
            player(&["donate"], "<coppers>", "Donates coppers to the server", Session::donate)
                .asks(&[choose("Coppers", AMOUNTS).or_write("150")]),
            player(&["topdons"], "", "Displays the top 100 donators", |s, l, _| s.top_donators(l)),
            player(&["afk"], "", "Tells everybody you are away, and makes you a spectator", |s, l, _| s.away(l)),
            player(&["chatlog"], "", "Displays log of recent chat messages", |s, l, _| s.chat_window(l)),
        ],
    },
    Group {
        title: "Statistics",
        commands: &[
            player(&["stats", "laston"], "[player]", "Displays all statistics, or those of a player", Session::stats)
                .asks(&[choose("Player", Pick::Players).or("All statistics").or_write("login")]),
            player(&["active"], "", "Displays the most active players", |s, l, _| s.most_active(l)),
            player(&["avg", "rank"], "[player]", "Displays your average rank", Session::average).asks(&[choose(
                "Player",
                Pick::Players,
            )
            .or("Me")
            .or_write("login")]),
            player(
                &["leaderboard", "lb", "top100"],
                "[local] [points|average|top3|tracks|cleared]",
                "Displays the best players",
                Session::leaderboard,
            )
            .asks(&[HOLDERS]),
            player(&["cleared"], "", "How many tracks you cleared, and how to clear one", |s, l, _| {
                s.cleared_window(l)
            }),
            player(&["week"], "[winners|leaderboard]", "Displays the track of the week", Session::week_window)
                .asks(&[choose("Page", Pick::List(&[("Winners", "winners"), ("Leaderboard", "leaderboard")]))
                    .or("This week")]),
            player(&["topsums"], "[local]", "Displays the players with the most top 3 records", Session::top_sums)
                .asks(&[HOLDERS]),
            player(&["toprecs"], "[local]", "Displays the players with the most tracks finished", Session::top_records)
                .asks(&[HOLDERS]),
            player(&["topplayed"], "", "Displays the most played tracks", |s, l, _| s.top_played(l)),
            player(&["played"], "[player]", "Displays the tracks a player plays most", Session::played)
                .asks(&[choose("Player", Pick::Players).or("Me").or_write("login")]),
        ],
    },
    Group {
        title: "Settings",
        commands: &[
            player(
                &["warden", "w"],
                "[edit|style|driving|chat|live|tiles|server|shortcuts|reminders]",
                "Changes your Warden settings",
                Session::warden,
            ),
            player(&["cplive"], "", "Shows or hides Checkpoints Live", |s, l, _| s.switch_live(l)),
            player(&["welcome"], "", "Shows what is special about this server", |s, l, _| s.welcome_window(l)),
            player(&["discord"], "", "Invites you to our Discord", |s, l, _| s.invite_to_discord(l)),
            player(&["help", "menu"], "", "Shows all available commands", Session::help),
        ],
    },
];

pub(super) static ADMIN_COMMANDS: &[Group] = &[
    Group {
        title: "Admin: tracks",
        commands: &[
            admin(&["next", "skip"], "", "Skips the current track without a vote", Right::SkipMap, |s, l, _| {
                s.force_skip(l)
            })
            .sure("Skip this track"),
            admin(&["previous", "prev"], "", "Loads the previous track", Right::ReplayMap, |s, l, _| {
                s.force_previous(l)
            })
            .sure("Go back to the previous track"),
            admin(&["replay"], "", "Replays the current track", Right::ReplayMap, |s, l, _| s.replay_next(l))
                .sure("Replay this track next"),
            admin(&["restart", "res"], "", "Restarts the current track", Right::RestartMap, |s, l, _| {
                s.force_restart(l)
            })
            .sure("Restart this track"),
            admin(&["pass"], "", "Passes the current vote", Right::DecideVote, |s, l, _| s.decide(l, true)),
            admin(&["cancel", "can"], "", "Cancels the current vote", Right::DecideVote, |s, l, _| s.decide(l, false)),
            admin(&["clearqueue", "cjb"], "", "Clears the entire jukebox", Right::ManageQueue, |s, l, _| {
                s.clear_queue(l)
            })
            .sure("Clear the jukebox"),
            admin(&["add"], "<TMX id>", "Adds a track from TMX", Right::ManageMaps, Session::add_map)
                .asks(&[write("TMX id", "1234567")]),
            // These two and the deletion of a record ask by themselves.
            admin(&["remove"], "[number]", "Removes a track from rotation", Right::ManageMaps, Session::remove_map)
                .asks(&[choose("Track", Pick::Tracks).or("This track")]),
            admin(
                &["shuffle", "shufflemaps"],
                "",
                "Randomizes the order of the tracks",
                Right::ManageMaps,
                |s, l, a| s.shuffle_maps(l, a),
            ),
            admin(
                &["nextweek"],
                "[number|auto]",
                "Chooses the next track of the week",
                Right::ServerSettings,
                |s, l, a| s.choose_week(l, a, false),
            )
            .asks(&[choose("Track", Pick::Tracks)]),
            admin(
                &["thisweek"],
                "[number|auto|off]",
                "Changes the track of this week",
                Right::ServerSettings,
                |s, l, a| s.choose_week(l, a, true),
            )
            .asks(&[choose("Track", Pick::Tracks)]),
            admin(
                &["weekprizes"],
                "[this|next] [coppers|usual]",
                "Changes the weekly prizes of one week",
                Right::ServerSettings,
                Session::choose_prizes,
            ),
            admin(&["prizes"], "", "Displays weekly prizes to pay by hand", Right::ServerSettings, Session::prizes),
            admin(
                &["pay"],
                "<login> <coppers>",
                "Sends coppers from the server to a player",
                Right::ServerSettings,
                Session::pay,
            )
            .asks(&[PLAYER, choose("Coppers", AMOUNTS).or_write("5")]),
            admin(&["delsec"], "<sector>", "Hides the best time of a sector", Right::Moderate, Session::delete_section)
                .asks(&[write("Sector", "5")]),
            admin(&["delrec"], "<rank>", "Deletes a local record", Right::DeleteRecord, Session::delete_record)
                .asks(&[choose("Record", Pick::LocalRecords)]),
        ],
    },
    Group {
        title: "Admin: players",
        commands: &[
            admin(&["warn"], "<login>", "Sends a kick/ban warning to a player", Right::Moderate, Session::warn)
                .asks(&[PLAYER])
                .sure("Warn"),
            admin(&["kick"], "<login> [reason]", "Kicks a player from server", Right::Moderate, Session::kick)
                .asks(&[PLAYER, REASON])
                .sure("Kick"),
            admin(&["mute"], "<login>", "Mutes a player", Right::Moderate, Session::mute).asks(&[PLAYER]).sure("Mute"),
            admin(&["unmute"], "<login>", "UnMutes a player", Right::Moderate, Session::unmute)
                .asks(&[choose("Player", Pick::Muted)]),
            admin(
                &["ban"],
                "<login> [hours|forever] [reason]",
                "Bans a player from server",
                Right::Moderate,
                Session::ban,
            )
            .asks(&[PLAYER, choose("Hours", Pick::List(LENGTHS)), REASON])
            .sure("Ban"),
            admin(&["unban"], "<login>", "UnBans a player from server", Right::Moderate, Session::unban)
                .asks(&[choose("Player", Pick::Banned)]),
            admin(&["bans"], "", "Displays current ban list", Right::Moderate, |s, l, _| s.bans_window(l)),
            admin(&["friend"], "<login>", "Adds a new friend", Right::ManageRanks, |s, l, a| {
                s.give_rank(l, a, Rank::Friend)
            })
            .asks(&[PLAYER]),
            admin(&["unfriend"], "<login>", "Removes a friend", Right::ManageRanks, |s, l, a| {
                s.take_rank(l, a, Rank::Friend)
            })
            .asks(&[choose("Player", Pick::Ranked(Rank::Friend))])
            .sure("Remove friend"),
            admin(&["ranks", "friends"], "", "Displays friends and moderators", Right::Moderate, |s, l, _| {
                s.ranks_window(l)
            }),
            admin(&["mod"], "<login>", "Adds a new moderator", Right::ManageRanks, |s, l, a| {
                s.give_rank(l, a, Rank::Moderator)
            })
            .asks(&[PLAYER])
            .sure("Add moderator"),
            admin(&["unmod"], "<login>", "Removes a moderator", Right::ManageRanks, |s, l, a| {
                s.take_rank(l, a, Rank::Moderator)
            })
            .asks(&[choose("Player", Pick::Ranked(Rank::Moderator))])
            .sure("Remove moderator"),
            admin(
                &["link"],
                "<login> <main login>",
                "Links another account of a player to the main one",
                Right::ManageRanks,
                Session::link_account,
            )
            .asks(&[PLAYER, write("Main login", "bob")]),
            admin(
                &["unlink"],
                "<login>",
                "Unlinks an account of a player",
                Right::ManageRanks,
                Session::unlink_account,
            )
            .asks(&[choose("Login", Pick::Linked)]),
            admin(
                &["accounts"],
                "[check]",
                "Displays linked accounts, or those to check",
                Right::ManageRanks,
                Session::accounts_window,
            ),
        ],
    },
    Group {
        title: "Admin: server",
        commands: &[
            admin(&["name"], "<text>", "Changes the name of the server", Right::ServerSettings, |s, l, a| {
                s.set_text(l, "SetServerName", a, false)
            })
            .asks(&[write("Name", "My RPG server")]),
            admin(&["comment"], "[text]", "Changes the server comment", Right::ServerSettings, |s, l, a| {
                s.set_text(l, "SetServerComment", a, true)
            })
            .asks(&[write("Comment", "Have fun").or("No comment")]),
            admin(&["password"], "[text]", "Changes the player password", Right::ServerSettings, |s, l, a| {
                s.set_text(l, "SetServerPassword", a, true)
            })
            .asks(&[write("Password", "abcd").or("No password")]),
            admin(&["specpassword"], "[text]", "Changes the spectator password", Right::ServerSettings, |s, l, a| {
                s.set_text(l, "SetServerPasswordForSpectator", a, true)
            })
            .asks(&[write("Password", "abcd").or("No password")]),
            admin(&["maxplayers"], "<number>", "Sets a new maximum of players", Right::ServerSettings, |s, l, a| {
                s.set_number(l, "SetMaxPlayers", a)
            })
            .asks(&[choose("Number", PLACES).or_write("24")]),
            admin(&["maxspecs"], "<number>", "Sets a new maximum of spectators", Right::ServerSettings, |s, l, a| {
                s.set_number(l, "SetMaxSpectators", a)
            })
            .asks(&[choose("Number", PLACES).or_write("24")]),
            admin(
                &["timeleft"],
                "<time>",
                "Changes the time left on this track",
                Right::DecideVote,
                Session::choose_time_left,
            )
            .asks(&[choose("Time", TIMES).or_write("45, 1h30 or 90s")]),
            admin(
                &["timelimit"],
                "<minutes> [extension]",
                "Changes how long every track lasts",
                Right::ServerSettings,
                Session::choose_limit,
            )
            .asks(&[choose("Minutes", LIMITS).or_write("180 60")]),
            admin(
                &["names"],
                "[minutes|off]",
                "Changes how often the server names change",
                Right::ServerSettings,
                Session::choose_names,
            ),
            admin(&["relaunch"], "", "Relaunches Warden", Right::Restart, |s, l, _| s.restart(l))
                .shown("w relaunch")
                .sure("Relaunch Warden"),
            admin(&["buttons"], "", "Changes the buttons below the chat", Right::ServerSettings, Session::buttons),
            admin(&["mode"], "", "Changes the game mode", Right::ServerSettings, Session::game_mode),
            admin(&["endround", "er"], "", "Ends the current round", Right::ServerSettings, |s, l, _| s.end_round(l))
                .sure("End this round"),
            admin(&["chars"], "", "Finds the characters the game can show", Right::ServerSettings, Session::characters),
            admin(
                &["image"],
                "[address]",
                "Tests whether your game shows a picture",
                Right::ServerSettings,
                |s, l, a| match a.trim() {
                    "" => s.hide(l, ui::Slot::Image),
                    a if a.starts_with("http://") => {
                        // The same one again is sent again.
                        s.hide(l, ui::Slot::Image);
                        s.show(l, ui::View::Image(a.to_owned()));
                    }
                    _ => s.refuse(l, "The address must start with http://, not https!"),
                },
            )
            .asks(&[write("Address", "http://...").or("Hide it")]),
            admin(&["logs"], "[words]", "Displays what happened on the server", Right::ReadLogs, Session::logs)
                .asks(&[write("Words", "kick").or("Everything")]),
        ],
    },
];

pub(super) const NO_RIGHT: &str = "You don't have the required admin rights to do that!";

pub(super) fn find(table: &'static [Group], name: &str) -> Option<(&'static Group, &'static Command)> {
    table.iter().find_map(|g| g.commands.iter().find(|c| c.names.contains(&name)).map(|c| (g, c)))
}

/// First word and the rest.
pub(super) fn split(line: &str) -> (&str, &str) {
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
        self.log_command(login, &name, arguments);
        self.recorded(login, line, |s| s.run_command(login, line, &name, arguments));
    }

    fn run_command(&mut self, login: &str, line: &str, name: &str, arguments: &str) {
        if matches!(name, "close" | "admin" | "ad" | "cps")
            || find(PLAYER_COMMANDS, name).is_some_and(|(_, c)| self.is_here(c))
            || find(ADMIN_COMMANDS, name).is_some()
        {
            self.knows_commands(login);
        }
        match name {
            "close" => self.close_window(login),
            "admin" | "ad" => self.admin_command(login, arguments),
            _ => match find(PLAYER_COMMANDS, name).filter(|(_, c)| self.is_here(c)) {
                Some((_, command)) if Self::is_misused(command, arguments) => {
                    self.refuse(login, format!("Use /{name} {}", command.arguments));
                }
                Some((_, command)) => (command.run)(self, login, arguments),
                None if name == "week" => self.refuse(login, NO_WEEK),
                None if matches!(name, "donate" | "topdons") => {
                    self.refuse(login, "Donations are disabled on this server!");
                }
                None if name == "cps" => self.tell(login, format!("Use {HIGHLIGHT}/compare{MESSAGE}.")),
                None if find(ADMIN_COMMANDS, name).is_some() => self.admin_command(login, line),
                None => self.refuse(login, "Unknown command!"),
            },
        }
    }

    /// Words these commands do not know. The others say so themselves.
    fn is_misused(command: &Command, arguments: &str) -> bool {
        let (first, rest) = split(arguments);
        let is = |words: &[&str]| words.iter().any(|w| w.eq_ignore_ascii_case(first));
        let extra = |word: &str| Extra::named(word).is_some();
        let known = match command.names[0] {
            _ if first.is_empty() => true,
            "karma" => is(&["details", "totals"]),
            "week" => is(&["winners", "leaderboard"]),
            "leaderboard" | "topsums" | "toprecs" => leaderboard::is_known(arguments),
            "warden" => match first {
                "theme" | "style" => rest.is_empty() || Self::theme_named(rest).is_some(),
                "panels" => rest.is_empty() || extra(rest),
                _ => {
                    extra(first)
                        || is(&[
                            "relaunch",
                            "names",
                            "f7",
                            "edit",
                            "driving",
                            "chat",
                            "reset",
                            "shortcuts",
                            "reminders",
                        ])
                }
            },
            _ => true,
        };
        !known
    }

    fn theme_named(name: &str) -> Option<&'static dyn ui::Theme> {
        ui::themes().find(|t| t.name().eq_ignore_ascii_case(name))
    }

    /// Never the text of a private message, nor what may be one with a wrong name.
    fn log_command(&self, login: &str, name: &str, arguments: &str) {
        match name {
            // Written once it is allowed.
            "admin" | "ad" => {}
            // The menu may hold one too, and what it runs is logged as well.
            _ if !matches!(name, "pm" | "reply" | "r" | "help" | "menu") && find(PLAYER_COMMANDS, name).is_some() => {
                tracing::debug!("{login}: /{name} {arguments}");
            }
            _ => tracing::debug!("{login}: /{name} ({} characters)", arguments.chars().count()),
        }
    }

    /// Tells the player that what they wrote has a shorter name.
    pub(super) fn suggest_short(&mut self, login: &str, line: &str) {
        let (first, rest) = split(line);
        let admin = matches!(first.to_lowercase().as_str(), "admin" | "ad");
        let name = if admin { split(rest).0 } else { first }.to_lowercase();
        let player_command = find(PLAYER_COMMANDS, &name);
        let Some((_, command)) = player_command.filter(|_| !admin).or_else(|| find(ADMIN_COMMANDS, &name)) else {
            return;
        };
        let Some(short) = command.shortest() else { return };
        if !admin && short.len() >= name.len() || !self.allows(login, command) {
            return;
        }
        if self.players.get(login).is_some_and(|p| !p.shortcuts_hidden) {
            self.tell(
                login,
                format!(
                    "Shortcut for {HIGHLIGHT}/{}{name}{MESSAGE}: {HIGHLIGHT}/{short}{MESSAGE}. All shortcuts: {HIGHLIGHT}/w shortcuts{MESSAGE}. Turn off shortcut reminders: {HIGHLIGHT}/w reminders{MESSAGE}.",
                    if admin { "admin " } else { "" }
                ),
            );
        }
    }

    fn admin_command(&mut self, login: &str, line: &str) {
        let (name, arguments) = split(line);
        let name = name.to_lowercase();
        self.note_admin_command();
        if name.is_empty() || name == "help" {
            return self.admin_help(login);
        }
        let Some((_, command)) = find(ADMIN_COMMANDS, &name) else {
            return self.refuse(login, "Unknown admin command!");
        };
        if !self.is_here(command) {
            return self.refuse(login, not_here(command));
        }
        if !self.allows(login, command) {
            tracing::info!(by = login, "/admin {} refused to a {}", command.names[0], self.rank_of(login).title());
            return self.refuse(login, NO_RIGHT);
        }
        tracing::info!(by = login, "/admin {name} {}", if name.contains("password") { "***" } else { arguments });
        (command.run)(self, login, arguments);
    }

    // ---- maps -------------------------------------------------------------

    fn juke(&mut self, login: &str, arguments: &str) {
        if arguments.is_empty() {
            return self.queue_window(login);
        }
        // A number of the list first, then words of the name.
        let by_number = arguments.parse::<usize>().ok().and_then(|n| self.maps.get(n.checked_sub(1)?)).cloned();
        let map = match by_number {
            Some(map) => map,
            None if arguments.starts_with("uid:") => match self.pick_map(login, arguments) {
                Some(map) => map,
                None => return,
            },
            None => match self.named(arguments).as_slice() {
                [map] => map.clone(),
                _ if self.search(login, arguments) => return,
                _ => return self.refuse(login, "Track not found!"),
            },
        };
        if map.uid == self.map.uid {
            return self.refuse(login, "This is the current track!");
        }
        if self.queue.iter().any(|q| q.uid == map.uid) {
            return self.refuse(login, "This track has already been added to the jukebox!");
        }
        self.enqueue(login, &map);
        self.note(Kind::Track, login, "");
        let (who, name) = (self.name_of(login), text::colored(&map.name));
        self.say(format!("{HIGHLIGHT}{name}$z$s{JUKEBOX} was added to the jukebox by {HIGHLIGHT}{who}$z$s{JUKEBOX}."));
    }

    fn enqueue(&mut self, login: &str, map: &MapInfo) {
        self.queue.push(Queued { uid: map.uid.clone(), login: login.to_owned() });
        self.save_queue();
    }

    /// A map given by its number in `/list`, or by UID from a button.
    pub(super) fn pick_map(&mut self, login: &str, argument: &str) -> Option<MapInfo> {
        let map = match argument.strip_prefix("uid:") {
            Some(uid) => self.find_map(uid).cloned(),
            None => argument.parse::<usize>().ok().and_then(|n| self.maps.get(n.checked_sub(1)?)).cloned(),
        };
        if map.is_none() {
            self.refuse(login, "Track not found!");
        }
        map
    }

    fn drop_map(&mut self, login: &str, uid: &str) {
        let uid = uid.strip_prefix("uid:").unwrap_or(uid);
        let index = if uid.is_empty() {
            self.queue.iter().rposition(|q| q.login == login)
        } else {
            self.queue.iter().position(|q| q.uid == uid)
        };
        let Some(index) = index else { return self.refuse(login, "You don't have a track in the jukebox!") };
        if self.queue[index].login != login && !self.can(login, Right::ManageQueue) {
            return self.refuse(login, NO_RIGHT);
        }
        let removed = self.queue.remove(index);
        self.save_queue();
        let name = self.find_map(&removed.uid).map(|m| text::colored(&m.name)).unwrap_or_default();
        let who = self.name_of(login);
        self.say(format!("{HIGHLIGHT}{who}$z$s{JUKEBOX} dropped {HIGHLIGHT}{name}$z$s{JUKEBOX} from the jukebox!"));
        if self.players.get(login).is_some_and(|p| p.window.is_some()) {
            if self.queue.is_empty() {
                self.close_list(login);
            } else {
                self.queue_window(login);
            }
        }
    }

    /// `MasterAdmin Name`, for actions everybody sees.
    pub(super) fn signed(&self, login: &str) -> String {
        format!("{ADMIN}{} {HIGHLIGHT}{}$z$s{ADMIN}", self.rank_of(login).title(), self.name_of(login))
    }

    fn force_skip(&mut self, login: &str) {
        let who = self.signed(login);
        self.say(format!("{who} skips challenge!"));
        self.change_reason = Some(format!("skipped by {login}"));
        self.next_map();
    }

    fn force_previous(&mut self, login: &str) {
        if self.previous_map() {
            let who = self.signed(login);
            self.say(format!("{who} revisits previous challenge!"));
            self.change_reason = Some(format!("previous track, by {login}"));
        } else {
            self.refuse(login, "No previous challenge!");
        }
    }

    /// At the start of the queue: nobody loses their run.
    fn replay_next(&mut self, login: &str) {
        if self.queue.iter().any(|q| q.uid == self.map.uid) {
            return self.refuse(login, "Track is already getting replayed!");
        }
        self.queue.insert(0, Queued { uid: self.map.uid.clone(), login: login.to_owned() });
        self.save_queue();
        let who = self.signed(login);
        self.say(format!("{who} queues challenge for replay!"));
    }

    fn force_restart(&mut self, login: &str) {
        let who = self.signed(login);
        self.say(format!("{who} restarts challenge!"));
        self.change_reason = Some(format!("restarted by {login}"));
        self.replay_map();
    }

    fn decide(&mut self, login: &str, pass: bool) {
        if self.vote.is_none() {
            return self.refuse(login, "There is no vote right now!");
        }
        let who = self.signed(login);
        if pass && self.vote.as_ref().is_some_and(|v| v.extends) {
            self.say(format!("{who} passes vote!"));
            self.end_vote();
            self.extend();
        } else if pass {
            self.say(format!("{who} passes vote!"));
            self.change_reason = Some(format!("vote passed by {login}"));
            self.next_map();
        } else {
            self.say(format!("{who} cancels vote!"));
            self.end_vote();
        }
    }

    fn clear_queue(&mut self, login: &str) {
        self.queue.clear();
        self.save_queue();
        let who = self.signed(login);
        self.say(format!("{who} clears jukebox!"));
    }

    fn add_map(&mut self, login: &str, arguments: &str) {
        let (id, option) = split(arguments);
        let Some(id) = id.parse::<i64>().ok().filter(|&id| id > 0) else {
            return self.refuse(login, "You must include a TMX Track_ID!");
        };
        self.close_window(login);
        self.tell(login, format!("Getting track {id} from TMX..."));
        if let Some(asked) = &mut self.asked {
            asked.awaits = Some(id);
        }
        self.act(Action::AddFromTmx { by: login.to_owned(), id, confirmed: option == "confirm" });
    }

    pub(super) fn tmx_done(&mut self, login: &str, id: i64, result: Result<TmxResult, String>) {
        match result {
            Err(e) => {
                self.keep(Kind::Track, login, &format!("Track {id} of TMX"), &e);
                self.refuse(login, e);
            }
            Ok(TmxResult::NeedsConfirmation { name }) => {
                let question = format!("{} is not on tmrpg.com", text::plain(&name));
                self.ask(login, &question, "Add", format!("admin add {id} confirm"));
            }
            Ok(TmxResult::Added(map)) => {
                self.save(Write::Map(map.clone()));
                self.save(Write::MapTmxId { uid: map.uid.clone(), tmx_id: id });
                self.maps.retain(|m| m.uid != map.uid);
                self.maps.push(map.clone());
                self.save_map_list();
                let (who, name) = (self.signed(login), text::colored(&map.name));
                self.say(format!("{who} adds track: {HIGHLIGHT}{name}"));
                self.note(Kind::Track, login, format!("Added {} from TMX", map.name));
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
        if self.maps.len() <= 1 {
            return self.refuse(login, "This is the last track of the server!");
        }
        if option != "confirm" {
            let on_tmrpg = self.settings.rpg && self.store.on_tmrpg(&map.uid) == Some(true);
            let warning = on_tmrpg.then_some("This track is on tmrpg.com!");
            let command = format!("admin remove uid:{} confirm", map.uid);
            return self.ask_warned(login, &format!("Remove {name}$z from the server"), warning, "Remove", command);
        }
        self.close_window(login);
        self.maps.retain(|m| m.uid != map.uid);
        self.drop_track(login, &format!("admin remove uid:{}", map.uid));
        self.queue.retain(|q| q.uid != map.uid);
        self.save_queue();
        self.call("RemoveChallenge", vec![map.file.into()]);
        self.save_map_list();
        let who = self.signed(login);
        self.say(format!("{who} removes track: {HIGHLIGHT}{name}"));
    }

    fn delete_record(&mut self, login: &str, arguments: &str) {
        let (which, option) = split(arguments);
        let target = match option {
            "confirm" => self.local.of(which),
            _ => which.parse::<usize>().ok().and_then(|n| Some((n, self.local.all().get(n.checked_sub(1)?)?))),
        };
        let Some((rank, record)) = target else {
            return self.refuse(login, "You must include a record number!");
        };
        let (owner, name, time) = (record.login.clone(), text::colored(&record.nickname), record.time);
        if option != "confirm" {
            let question =
                format!("Delete record {rank} ({}) and all other times of {name}$z on this track", text::time(time));
            return self.ask(login, &question, "Delete", format!("admin delrec {owner} confirm"));
        }
        self.close_window(login);
        self.local.remove(&owner);
        self.save(Write::DeleteRecord { uid: self.map.uid.clone(), login: owner.clone() });
        let name_key = format!("deleted:{}", self.map.uid);
        self.save(Write::Preference { login: owner, name: name_key, value: time.to_string() });
        let who = self.signed(login);
        self.say(format!("{who} removes record {HIGHLIGHT}{rank}{ADMIN} by {HIGHLIGHT}{name}$z$s{ADMIN}!"));
        self.refresh_records_panels();
    }

    // ---- players ----------------------------------------------------------

    fn private_message(&mut self, login: &str, arguments: &str) {
        let (to, message) = split(arguments);
        if message.is_empty() {
            return self.refuse(login, "Use /pm <login> <message>");
        }
        if !self.players.contains_key(to) {
            return self.refuse(login, not_a_player(to));
        }
        if self.muted.contains_key(login) {
            return self.refuse(login, "You are muted!");
        }
        if let Some(player) = self.players.get_mut(to) {
            player.answers_to = Some(login.to_owned());
        }
        let (from, dest) = (self.name_of(login), self.name_of(to));
        let line = format!(
            "[{HIGHLIGHT}{from}$z$s{MESSAGE} to {HIGHLIGHT}{dest}$z$s{MESSAGE}] {HIGHLIGHT}{}",
            text::colored(message)
        );
        self.whisper(to, &line);
        self.whisper(login, &line);
    }

    fn reply(&mut self, login: &str, message: &str) {
        let Some(to) = self.players[login].answers_to.clone() else {
            return self.refuse(login, "Nobody sent you a private message!");
        };
        if message.is_empty() {
            return self.refuse(login, "Use /r <message>");
        }
        self.private_message(login, &format!("{to} {message}"));
    }

    /// A player who is here, the only valid target of some commands.
    fn present<'a>(&mut self, login: &str, arguments: &'a str) -> Option<(&'a str, &'a str)> {
        let (target, rest) = split(arguments);
        if self.players.contains_key(target) {
            return Some((target, rest));
        }
        self.refuse(login, not_a_player(target));
        None
    }

    /// Nobody can act against a rank equal to or above their own.
    fn outranks(&mut self, login: &str, target: &str) -> bool {
        let allowed = self.rank_of(login) > self.rank_of(target);
        if !allowed {
            self.refuse(login, format!("{} is a {}!", self.name_of(target), self.rank_of(target).title()));
        }
        allowed
    }

    /// What somebody with a higher rank did stays.
    pub(super) fn may_undo(&self, login: &str, by: &str) -> bool {
        self.rank_of(login) >= self.rank_of(by)
    }

    pub(super) fn may_unmute(&self, login: &str, target: &str) -> bool {
        target != login && self.muted.get(target).is_some_and(|by| self.may_undo(login, by))
    }

    fn refuse_undo(&mut self, login: &str, by: &str) {
        self.refuse(login, format!("Only a {} can undo this!", self.rank_of(by).title()));
    }

    fn warn(&mut self, login: &str, arguments: &str) {
        let Some((target, _)) = self.present(login, arguments) else { return };
        if !self.outranks(login, target) {
            return;
        }
        let rows = [
            "This is an administrative warning.",
            "",
            "Whatever you wrote is against our server's policy.",
            "Not respecting other players, or using offensive",
            "language might result in a kick, or ban the next time.",
            "",
            "The server administrators.",
        ]
        .map(|line| vec![cell(line)])
        .to_vec();
        self.open(target, OpenWindow::new("Warning", ("Icons64x64_1", "TrackInfo"), &[1.0], rows));
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} warned {HIGHLIGHT}{name}$z$s{ADMIN}!"));
    }

    fn kick(&mut self, login: &str, arguments: &str) {
        let Some((target, reason)) = self.present(login, arguments) else { return };
        if !self.outranks(login, target) {
            return;
        }
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} kicked {HIGHLIGHT}{name}$z$s{ADMIN}!"));
        let reason = if reason.is_empty() { "" } else { reason };
        self.call("Kick", vec![target.into(), reason.into()]);
    }

    fn mute(&mut self, login: &str, arguments: &str) {
        let Some((target, _)) = self.present(login, arguments) else { return };
        if !self.outranks(login, target) || self.muted.contains_key(target) {
            return;
        }
        self.ranks_at = self.now;
        self.muted.insert(target.to_owned(), login.to_owned());
        self.save(Write::Mute { login: target.into(), by: login.into(), at: self.now });
        self.call("Ignore", vec![target.into()]);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} mutes {HIGHLIGHT}{name}$z$s{ADMIN}!"));
        // The game server may keep what they write to itself: tell them now.
        self.refuse(target, "You are muted!");
        self.refresh_players_window(login);
    }

    fn unmute(&mut self, login: &str, arguments: &str) {
        let (target, _) = split(arguments);
        let Some(by) = self.muted.get(target).cloned() else {
            return self.refuse(login, "This player is not muted!");
        };
        if target == login {
            return self.refuse(login, "You are muted!");
        }
        if !self.may_undo(login, &by) {
            return self.refuse_undo(login, &by);
        }
        self.ranks_at = self.now;
        self.muted.remove(target);
        self.save(Write::Unmute { login: target.into() });
        self.call("UnIgnore", vec![target.into()]);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} un-mutes {HIGHLIGHT}{name}$z$s{ADMIN}!"));
        self.refresh_players_window(login);
    }

    fn ban(&mut self, login: &str, arguments: &str) {
        let (target, rest) = split(arguments);
        if target.is_empty() {
            return self.refuse(login, "Use /ban <login> <hours|forever> [reason]");
        }
        if !self.outranks(login, target) {
            return;
        }
        let earlier = self.store.bans(self.now).into_iter().find(|b| b.login == target);
        if let Some(ban) = earlier.filter(|b| !self.may_undo(login, &b.by)) {
            return self.refuse_undo(login, &ban.by);
        }
        let (length, reason) = split(rest);
        let hours = length.parse::<i64>().ok().filter(|h| (1..=24 * 365).contains(h));
        if hours.is_none() && length != "forever" {
            // No length given: let the moderator choose.
            let name = self.name_of(target);
            let choices = [("1 hour", "1"), ("1 day", "24"), ("1 week", "168"), ("Forever", "forever")];
            let mut row: Row = choices.map(|(t, v)| button(t, format!("admin ban {target} {v}"))).to_vec();
            row.push(button("Cancel", "close"));
            let rows = vec![vec![cell(format!("Ban {name}$z ({target})"))], vec![], row];
            return self.open(login, OpenWindow::new("Ban", ("Icons64x64_1", "TrackInfo"), &[0.2; 5], rows).passing());
        }
        self.close_window(login);
        let until = hours.map(|h| self.now + h * 3600);
        self.save(Write::Ban { login: target.into(), until, reason: reason.into(), by: login.into(), at: self.now });
        let length = hours.map_or("forever".into(), |h| format!("for {h} h"));
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} bans {HIGHLIGHT}{name}$z$s{ADMIN} {length}!"));
        if self.players.contains_key(target) {
            self.call("Kick", vec![target.into(), ban_text(&length, reason).into()]);
        }
    }

    fn unban(&mut self, login: &str, arguments: &str) {
        let (target, _) = split(arguments);
        let ban = self.store.bans(self.now).into_iter().find(|b| b.login == target);
        if let Some(ban) = ban.as_ref().filter(|b| !self.may_undo(login, &b.by)) {
            return self.refuse_undo(login, &ban.by);
        }
        if ban.is_none() && !self.store.on_shared_blacklist(target) {
            return self.refuse(login, format!("{} is not a banned player!", text::plain(target)));
        }
        self.save(Write::Unban { login: target.into() });
        self.close_list(login);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} un-bans {HIGHLIGHT}{name}$z$s{ADMIN}!"));
    }

    fn bans_window(&mut self, login: &str) {
        let rows: Vec<Row> = self
            .store
            .bans(self.now)
            .into_iter()
            .map(|b| {
                let left = b.until.map_or_else(|| "forever".into(), |u| text::duration(u - self.now + 59));
                vec![
                    cell(self.name_of(&b.login)),
                    cell(left),
                    cell(text::colored(&b.reason)),
                    cell(self.name_of(&b.by)),
                    if self.may_undo(login, &b.by) {
                        button("Unban", format!("admin unban {}", b.login))
                    } else {
                        cell("")
                    },
                ]
            })
            .collect();
        if rows.is_empty() {
            return self.tell(login, "No banned player found!");
        }
        self.open(
            login,
            OpenWindow::new("Banned players", ("Icons64x64_1", "Close"), &[0.27, 0.16, 0.25, 0.2, 0.12], rows),
        );
    }

    fn give_rank(&mut self, login: &str, arguments: &str, rank: Rank) {
        let (target, _) = split(arguments);
        if target.is_empty() || (!self.players.contains_key(target) && self.store.player(target).is_none()) {
            return self.refuse(login, not_a_player(target));
        }
        if self.rank_of(target) >= rank {
            return self
                .refuse(login, format!("{} is already a {}!", self.name_of(target), self.rank_of(target).title()));
        }
        self.set_rank(target, rank, login);
        let (who, name) = (self.signed(login), self.name_of(target));
        self.say(format!("{who} adds {} {HIGHLIGHT}{name}$z$s{ADMIN}!", rank.title()));
        self.refresh_players_window(login);
    }

    fn take_rank(&mut self, login: &str, arguments: &str, rank: Rank) {
        let (target, _) = split(arguments);
        if self.rank_of(target) != rank {
            return self.refuse(login, format!("{} is not a {}!", text::plain(target), rank.title()));
        }
        self.set_rank(target, Rank::Player, login);
        if !self.refresh_players_window(login) {
            self.close_list(login);
        }
        let (who, name) = (self.signed(login), self.name_of(target));
        self.tell(login, format!("{who} removes {} {HIGHLIGHT}{name}$z$s{ADMIN}!", rank.title()));
    }

    fn ranks_window(&mut self, login: &str) {
        match self.ranks_list(login) {
            Some(window) => self.open(login, window),
            None => self.tell(login, "No friend or moderator found!"),
        }
    }

    pub(super) fn ranks_list(&self, login: &str) -> Option<OpenWindow> {
        let mut ranks: Vec<_> = self.ranks.iter().map(|(l, r)| (l.clone(), *r)).collect();
        ranks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if ranks.is_empty() {
            return None;
        }
        let may_remove = self.can(login, Right::ManageRanks);
        let rows = ranks
            .into_iter()
            .map(|(target, rank)| {
                let remove = match rank {
                    _ if !may_remove => cell(""),
                    Rank::Moderator => button("Remove", format!("help run admin unmod {target}")),
                    _ => button("Remove", format!("admin unfriend {target}")),
                };
                vec![cell(self.name_of(&target)), cell(target), cell(rank.title()), remove]
            })
            .collect();
        Some(OpenWindow::new(RANKS, ("Icons128x128_1", "Buddies"), &[0.4, 0.25, 0.2, 0.15], rows))
    }

    // ---- server and preferences -------------------------------------------

    fn set_text(&mut self, login: &str, method: &str, value: &str, may_be_empty: bool) {
        if value.is_empty() && !may_be_empty {
            return self.refuse(login, "You must include a name!");
        }
        self.call(method, vec![value.into()]);
        if method == "SetServerName" {
            let details = ServerDetails { name: value.to_owned(), ..self.hud.server.clone() };
            self.server_details(details);
        }
        let what = match method {
            "SetServerName" => "servername",
            "SetServerComment" => "server comment",
            "SetServerPassword" => "player password",
            _ => "spectator password",
        };
        let verb = if value.is_empty() { "clears" } else { "sets" };
        let who = self.signed(login);
        self.tell(login, format!("{who} {verb} {what}!"));
    }

    fn set_number(&mut self, login: &str, method: &str, value: &str) {
        let Some(n) = value.parse::<i32>().ok().filter(|n| (0..=250).contains(n)) else {
            return self.refuse(login, "You must include a number from 0 to 250!");
        };
        self.call(method, vec![n.into()]);
        let what = if method == "SetMaxPlayers" { "player" } else { "spectator" };
        let who = self.signed(login);
        self.tell(login, format!("{who} sets new {what} maximum to {HIGHLIGHT}{n}{ADMIN}!"));
    }

    fn restart(&mut self, login: &str) {
        let who = self.signed(login);
        self.say(format!("{who} relaunches Warden!"));
        self.act(Action::Restart);
    }

    fn warden(&mut self, login: &str, arguments: &str) {
        let (what, value) = split(arguments);
        match what {
            "relaunch" => self.command(login, "admin relaunch"),
            "names" => self.command(login, &format!("admin names {value}")),
            // The button that does the same as the key.
            "f7" => self.toggle_panels(login),
            "edit" => self.start_arranging(login),
            "driving" => {
                self.toggle_clearing(login);
                self.refresh_warden_window(login);
            }
            "chat" => {
                self.toggle_chat_clearing(login);
                self.refresh_warden_window(login);
            }
            "reset" => self.reset_panels(login),
            "shortcuts" => self.shortcuts_window(login),
            "reminders" => {
                let Some(player) = self.players.get_mut(login) else { return };
                player.shortcuts_hidden = !player.shortcuts_hidden;
                let value = if player.shortcuts_hidden { "off" } else { "on" };
                self.save(Write::Preference { login: login.into(), name: "shortcuts".into(), value: value.into() });
                if self.click.is_some() {
                    self.shortcuts_window(login);
                } else {
                    self.tell(login, format!("Shortcut reminders are {HIGHLIGHT}{value}{MESSAGE}."));
                }
            }
            "theme" | "style" => {
                let Some(theme) = Self::theme_named(value) else {
                    return self.theme_window(login);
                };
                self.save(Write::Preference { login: login.into(), name: "theme".into(), value: theme.name().into() });
                if let Some(player) = self.players.get_mut(login) {
                    player.theme = theme.name().to_owned();
                }
                self.fetch_pictures(login);
                self.show_panels(login);
                // It stays there, to try the others.
                if self.click.is_some() {
                    self.theme_window(login);
                }
            }
            _ => match Extra::named(if what == "panels" { value } else { what }) {
                Some(extra) => {
                    self.toggle_extra(login, extra);
                    self.refresh_warden_window(login);
                }
                None => self.warden_window(login),
            },
        }
    }

    /// Typed, a setting only does what it says. Its button shows the new state.
    fn refresh_warden_window(&mut self, login: &str) {
        if self.click.is_some() {
            self.warden_window(login);
        }
    }

    /// Every command with a shorter name.
    fn shortcuts_window(&mut self, login: &str) {
        let state = if self.players[login].shortcuts_hidden { "Off" } else { "$0f0On" };
        let mut rows = vec![vec![button("Shortcut reminders", "warden reminders"), cell(state)], vec![]];
        let groups = PLAYER_COMMANDS.iter().map(|g| (g, "")).chain(ADMIN_COMMANDS.iter().map(|g| (g, "admin ")));
        for (group, admin) in groups {
            for command in group.commands.iter().filter(|c| self.allows(login, c)) {
                let Some(short) = command.shortest() else { continue };
                let name = command.names[0];
                if !admin.is_empty() || short.len() < name.len() {
                    rows.push(vec![cell(format!("/{admin}{name}")), cell(format!("/{short}"))]);
                }
            }
        }
        let window = OpenWindow::new("Shortcuts", ("Icons128x128_1", "Options"), &[0.6, 0.4], rows);
        self.open(login, window.heading(&["Command", "Shortcut"]));
    }

    fn theme_window(&mut self, login: &str) {
        // They are there when the player chooses that look.
        if ui::themes().any(|t| t.has_pictures()) {
            self.show(login, ui::View::Pictures);
        }
        let now = &self.players[login].theme;
        let row = |theme: &'static dyn ui::Theme| {
            let mark = if theme.name() == now { "$ff0" } else { "" };
            let command = format!("warden theme {}", theme.name());
            vec![button(format!("{mark}{}", text::capitalised(theme.name())), command)]
        };
        let rows = ui::themes().map(row).collect();
        self.open(login, OpenWindow::new("Theme", ("Icons128x128_1", "Options"), &[1.0], rows));
    }

    fn warden_window(&mut self, login: &str) {
        let window = self.warden_list(login);
        self.open(login, window);
    }

    /// `/discord`
    fn invite_to_discord(&mut self, login: &str) {
        if self.settings.discord_invite.is_empty() {
            return self.refuse(login, "This server has no Discord!");
        }
        self.tell(login, format!("Join us on $l[{}]$oDiscord$o$l.", self.settings.discord_invite));
    }

    /// Windows only open addresses in http, and Discord sends those to https.
    fn discord_address(&self) -> Option<String> {
        let invite = &self.settings.discord_invite;
        (!invite.is_empty()).then(|| invite.replacen("https:", "http:", 1))
    }

    pub(super) fn discord_link(&self) -> Option<Cell> {
        self.discord_address().map(|url| link("Join us on Discord", url))
    }

    pub(super) fn discord_button(&self) -> Option<DiscordButton> {
        let url = self.discord_address()?;
        Some(DiscordButton { url, picture: self.settings.discord_icon.clone() })
    }

    pub(super) fn warden_list(&self, login: &str) -> OpenWindow {
        let player = &self.players[login];
        let mut rows = vec![
            vec![cell(concat!("Warden Controller ", env!("CARGO_PKG_VERSION")))],
            vec![],
            vec![button("Show/hide panels (F7)", "warden f7"), cell("")],
            vec![button("Move and resize panels", "warden edit"), cell("")],
            vec![button("Hide panels while driving", "warden driving"), cell(player.clearing_state())],
            vec![button("Hide chat while driving", "warden chat"), cell(player.chat_state())],
            vec![button("Theme", "warden theme"), cell(text::capitalised(&player.theme))],
        ];
        let is_there = |extra: &Extra| match extra {
            Extra::Servers => self.has_others(),
            Extra::Week => self.has_week(),
            _ => true,
        };
        for extra in Extra::ALL.into_iter().filter(is_there) {
            let state = if player.extras.contains(&extra) { "$0f0On" } else { "Off" };
            rows.push(vec![button(extra.title(), format!("warden {}", extra.word())), cell(state)]);
        }
        rows.push(vec![button("Shortcuts", "warden shortcuts"), cell("")]);
        rows.push(vec![button("Welcome message", "welcome"), cell("")]);
        rows.extend(self.discord_link().map(|link| vec![link, cell("")]));
        if self.can(login, Right::Restart) {
            rows.push(vec![button("Relaunch Warden", "help run admin relaunch"), cell("")]);
        }
        OpenWindow::new(WARDEN, LOGO, &[0.5, 0.5], rows)
    }
}

pub(super) fn not_a_player(login: &str) -> String {
    format!("{} is not a valid player!", text::plain(login))
}

/// `You are banned for 3 h: reason`
pub(super) fn ban_text(length: &str, reason: &str) -> String {
    let reason = if reason.is_empty() { String::new() } else { format!(": {reason}") };
    format!("You are banned {length}{reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        for table in [PLAYER_COMMANDS, ADMIN_COMMANDS] {
            let mut names: Vec<_> = table.iter().flat_map(|g| g.commands).flat_map(|c| c.names).collect();
            let count = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), count);
        }
        assert!(
            ADMIN_COMMANDS.iter().flat_map(|g| g.commands).all(|c| c.right.is_some()),
            "every admin command needs a right"
        );
    }

    #[test]
    fn the_menu_asks_for_what_each_command_needs() {
        for command in PLAYER_COMMANDS.iter().chain(ADMIN_COMMANDS).flat_map(|g| g.commands) {
            let (name, params) = (command.names[0], command.params);
            assert!(!params.is_empty() || !command.arguments.starts_with('<'), "{name}");
            let written = params.iter().position(|p| p.written.is_some());
            assert!(written.is_none_or(|i| i == params.len() - 1), "{name}: a text comes last");
        }
    }
}
