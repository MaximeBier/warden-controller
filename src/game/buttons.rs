//! `/buttons`: the bar below the chat. The master admin chooses its buttons,
//! their order, the command each one runs and who sees it.

use super::{
    commands::{ADMIN_COMMANDS, PLAYER_COMMANDS, split},
    menu,
    rank::{Rank, Right},
    session::Session,
    text::color::{HIGHLIGHT, IN_WINDOW, MESSAGE},
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::{
    store::Write,
    ui::{AdminButton, Icon, Slot, View, action},
};

const TITLE: &str = "Admin buttons";
const SETTING: &str = "admin buttons";
const WINDOW_ICON: (&str, &str) = ("Icons128x128_1", "Options");
/// Icons of the game to choose from, by style. A button is saved with the place
/// of its icon, so new ones only go at the end.
const ICONS: [(&str, &[&str]); 5] = [
    (
        "Icons64x64_1",
        &[
            "ClipRewind",
            "Refresh",
            "ClipPlay",
            "ArrowGreen",
            "ArrowRed",
            "Buddy",
            "ClipPause",
            "ArrowPrev",
            "ArrowNext",
            "ArrowFastPrev",
            "ArrowFastNext",
            "ArrowUp",
            "ArrowDown",
            "Add",
            "Close",
            "TrackInfo",
            "Camera",
            "ToolUp",
            "ToolLeague1",
            "StateFavourite",
            "StarGold",
            "ArrowFirst",
            "ArrowLast",
            "ArrowBlue",
            "Check",
            "Finish",
            "First",
            "Second",
            "Third",
            "IconPlayers",
            "IconServers",
            "IconPlayersLadder",
            "IconLeaguesLadder",
            "Inbox",
            "Outbox",
            "NewMessage",
            "LvlGreen",
            "LvlYellow",
            "LvlRed",
            "MediaPlay",
            "MediaStop",
            "NotBuddy",
            "OfficialRace",
            "Opponents",
            "QuitRace",
            "RestartRace",
            "StatePrivate",
            "StateSuggested",
            "TV",
            "ToolRoot",
            "ToolTree",
            "Browser",
            "Maximize",
            "CameraLocal",
            "RedHigh",
            "YellowHigh",
            "Green",
        ],
    ),
    (
        "Icons128x128_1",
        &[
            "Advanced",
            "Back",
            "Beginner",
            "Browse",
            "Buddies",
            "Challenge",
            "ChallengeAuthor",
            "Coppers",
            "Create",
            "Credits",
            "Custom",
            "CustomStars",
            "Download",
            "Easy",
            "Editor",
            "Extreme",
            "Forever",
            "GhostEditor",
            "Hard",
            "Hotseat",
            "Inputs",
            "Invite",
            "LadderPoints",
            "Lan",
            "Launch",
            "Load",
            "LoadTrack",
            "Manialink",
            "ManiaZones",
            "MedalCount",
            "MediaTracker",
            "Medium",
            "Multiplayer",
            "Nations",
            "NewTrack",
            "Options",
            "Padlock",
            "Paint",
            "Platform",
            "Profile",
            "ProfileAdvanced",
            "ProfileVehicle",
            "Puzzle",
            "Quit",
            "Race",
            "Rankings",
            "Replay",
            "Save",
            "ServersAll",
            "ServersFavorites",
            "ServersSuggested",
            "Share",
            "SkillPoints",
            "Solo",
            "Statistics",
            "Stunts",
            "United",
            "Upload",
            "Vehicles",
        ],
    ),
    (
        "Icons128x32_1",
        &["RT_Cup", "RT_Laps", "RT_Rounds", "RT_Stunts", "RT_Team", "RT_TimeAttack", "Music", "Settings", "Sound"],
    ),
    ("MedalsBig", &["MedalBronze", "MedalSilver", "MedalGold", "MedalNadeo"]),
    ("BgRaceScore2", &["Fame", "LadderRank", "Podium", "ScoreLink", "ScoreReplay", "Warmup"]),
];
const DEFAULT: [(usize, &str); 6] = [
    (0, "admin previous"),
    (1, "admin replay"),
    (2, "admin next"),
    (3, "admin pass"),
    (4, "admin cancel"),
    (5, "players"),
];
const RANKS: [Rank; 3] = [Rank::Friend, Rank::Moderator, Rank::MasterAdmin];
/// Saved instead of a rank.
const FRIENDS_ALLOWED: usize = RANKS.len();

#[derive(Debug, Clone, PartialEq)]
pub(super) struct BarButton {
    /// Stays the same when the order changes, so a late click runs the right command.
    id: i64,
    icon: usize,
    /// Who sees it, from this rank on.
    rank: Rank,
    /// Friends may use its command, which asks for a higher rank.
    friends: bool,
    command: String,
}

fn icons() -> impl Iterator<Item = Icon> {
    ICONS.iter().flat_map(|(style, names)| names.iter().map(move |name| (*style, *name)))
}

fn icon(place: usize) -> Icon {
    icons().nth(place).unwrap_or((ICONS[0].0, ICONS[0].1[0]))
}

/// One line per button. What cannot be read is left out.
fn read(text: &str) -> Vec<BarButton> {
    let line = |line: &str| {
        let mut words = line.splitn(4, ' ');
        let mut number = || words.next()?.parse::<usize>().ok();
        let (id, icon, rank) = (number()? as i64, number()?, number()?);
        let button = BarButton {
            id,
            icon,
            rank: if rank == FRIENDS_ALLOWED { Rank::Friend } else { *RANKS.get(rank)? },
            friends: rank == FRIENDS_ALLOWED,
            command: words.next()?.to_owned(),
        };
        (icon < icons().count() && id < action::ADMIN_MAX as i64).then_some(button)
    };
    text.lines().filter_map(line).collect()
}

fn write(buttons: &[BarButton]) -> String {
    let rank =
        |b: &BarButton| if b.friends { FRIENDS_ALLOWED } else { RANKS.iter().position(|r| *r == b.rank).unwrap_or(1) };
    let lines: Vec<_> = buttons.iter().map(|b| format!("{} {} {} {}", b.id, b.icon, rank(b), b.command)).collect();
    lines.join("\n")
}

fn default() -> Vec<BarButton> {
    let button = |(id, (icon, command)): (usize, &(usize, &str))| BarButton {
        id: id as i64,
        icon: *icon,
        rank: Rank::Moderator,
        friends: false,
        command: (*command).to_owned(),
    };
    DEFAULT.iter().enumerate().map(button).collect()
}

impl BarButton {
    /// Whether everybody who should see it has the right to use it.
    fn usable(&self) -> bool {
        self.friends || menu::right_of(&self.command).is_none_or(|r| self.rank.can(r))
    }

    /// Kicking and bans stay with the moderators, ranks with the master admin.
    fn can_be_allowed(&self) -> bool {
        use Right::*;
        let right = menu::right_of(&self.command);
        self.rank == Rank::Friend && matches!(right, Some(ReplayMap | ManageQueue | DecideVote | ManageMaps))
    }
}

impl Session {
    /// Commands above the rank of friends that the master admin gave them.
    pub(super) fn given_to_friends(&self, login: &str, name: &str) -> bool {
        self.rank_of(login) >= Rank::Friend
            && self.bar.iter().any(|b| b.friends && b.can_be_allowed() && menu::admin_name(&b.command) == Some(name))
    }

    fn warn_unusable(&mut self, login: &str, index: usize) {
        let button = &self.bar[index];
        if !button.usable() {
            let (rank, name) = (button.rank.title(), menu::typed(&button.command));
            self.refuse(login, format!("{rank}s can't use /{name}."));
        }
    }

    pub(super) fn load_buttons(&mut self) {
        let saved = self.store.setting(&self.settings.key, SETTING);
        self.bar = saved.map_or_else(default, |text| read(&text));
    }

    /// Those this player may use, or nothing at all.
    pub(super) fn show_bar(&mut self, login: &str) {
        let rank = self.rank_of(login);
        let allowed = |b: &&BarButton| rank >= b.rank && self.may_run(login, &b.command);
        let buttons: Vec<_> = self
            .bar
            .iter()
            .filter(allowed)
            .map(|b| AdminButton { icon: icon(b.icon), action: action::ADMIN_BUTTONS + b.id })
            .collect();
        if buttons.is_empty() {
            self.hide(login, Slot::Admin);
        } else {
            self.show(login, View::Admin(buttons));
        }
    }

    pub(super) fn press_bar(&mut self, login: &str, id: i64) {
        let Some(command) = self.bar.iter().find(|b| b.id == id).map(|b| b.command.clone()) else { return };
        if menu::needs_more(&command) {
            self.command(login, &format!("help do {command}"));
        } else {
            self.command(login, &command);
        }
    }

    pub(super) fn buttons(&mut self, login: &str, arguments: &str) {
        let (step, rest) = split(arguments);
        let (id, value) = split(rest);
        let index = id.parse().ok().and_then(|id: i64| self.bar.iter().position(|b| b.id == id));
        match (step, index) {
            ("add", _) => {
                let free = (0..action::ADMIN_MAX as i64).find(|id| self.bar.iter().all(|b| b.id != *id));
                let Some(id) = free else { return self.refuse(login, "There is no room for another button!") };
                if value.is_empty() && rest.is_empty() {
                    return self.pick_command(login, "add");
                }
                let Some(command) = self.command_for_button(login, rest) else { return };
                let icon = (0..icons().count()).find(|i| self.bar.iter().all(|b| b.icon != *i)).unwrap_or(0);
                self.bar.push(BarButton { id, icon, rank: Rank::Moderator, friends: false, command });
            }
            ("reset", _) => self.bar = default(),
            ("command", Some(_)) if value.is_empty() => return self.pick_command(login, &format!("command {id}")),
            ("command", Some(i)) => {
                let Some(command) = self.command_for_button(login, value) else { return };
                self.bar[i].command = command;
                self.bar[i].friends = false;
                self.warn_unusable(login, i);
            }
            ("write", _) => {
                let title = format!("{TITLE}: Command");
                return self.help_write(login, title, "Command", "add 685681", format!("admin buttons {rest}"));
            }
            ("icon", Some(i)) => match icons().position(|(_, name)| name == value) {
                Some(icon) => self.bar[i].icon = icon,
                None => return self.pick_icon(login, id),
            },
            ("rank", Some(i)) => {
                let next = RANKS.iter().position(|r| *r == self.bar[i].rank).map_or(1, |r| (r + 1) % RANKS.len());
                self.bar[i].rank = RANKS[next];
                self.bar[i].friends = false;
                self.warn_unusable(login, i);
            }
            ("allow", Some(i)) if self.bar[i].friends || self.bar[i].can_be_allowed() => {
                let button = &mut self.bar[i];
                button.friends = !button.friends;
                let (can, name) =
                    (if button.friends { "can now" } else { "can't" }, menu::typed(&button.command).to_owned());
                self.tell(login, format!("Friends {can} use {HIGHLIGHT}/{name}{MESSAGE}."));
            }
            ("up", Some(i)) if i > 0 => self.bar.swap(i, i - 1),
            ("down", Some(i)) if i + 1 < self.bar.len() => self.bar.swap(i, i + 1),
            ("remove", Some(i)) => {
                self.bar.remove(i);
            }
            _ => {
                for i in 0..self.bar.len() {
                    self.warn_unusable(login, i);
                }
                return self.buttons_window(login);
            }
        }
        self.save(Write::Setting { server: self.settings.key.clone(), name: SETTING.into(), value: write(&self.bar) });
        for login in self.logins() {
            if !self.players[&login].panels_hidden {
                self.show_bar(&login);
            }
        }
        self.buttons_window(login);
    }

    /// The full name of a command that exists, as players write it.
    fn command_for_button(&mut self, login: &str, line: &str) -> Option<String> {
        let found = menu::full_name(line.trim().trim_start_matches('/'));
        if found.is_none() {
            self.refuse(login, "Unknown command!");
        }
        found
    }

    fn buttons_window(&mut self, login: &str) {
        let row = |b: &BarButton| -> Row {
            let change = |what: &str| format!("admin buttons {what} {}", b.id);
            vec![
                button("", change("icon")).icon(icon(b.icon)),
                button(format!("{IN_WINDOW}/{}", menu::typed(&b.command)), change("command")),
                button(format!("{}{}+", if b.usable() { "" } else { "$f44" }, b.rank.title()), change("rank")),
                match (b.friends, b.can_be_allowed()) {
                    (true, _) => button("Allowed", change("allow")),
                    (_, true) => button("Allow", change("allow")),
                    _ => cell(""),
                },
                button("Up", change("up")),
                button("Down", change("down")),
                button("Remove", change("remove")),
            ]
        };
        let mut rows: Vec<Row> = self.bar.iter().map(row).collect();
        if rows.is_empty() {
            rows.push(vec![cell("No button.")]);
        }
        let tab = |text: &str, step: &str| Tab {
            text: text.into(),
            command: format!("admin buttons {step}"),
            selected: false,
        };
        let window = OpenWindow::new(TITLE, WINDOW_ICON, &[0.08, 0.28, 0.2, 0.14, 0.08, 0.1, 0.13], rows)
            .wide()
            .tabs(vec![tab("Add", "add"), tab("Reset", "reset")]);
        self.open(login, window);
    }

    fn pick_command(&mut self, login: &str, step: &str) {
        let all = ADMIN_COMMANDS.iter().map(|g| ("admin ", g)).chain(PLAYER_COMMANDS.iter().map(|g| ("", g)));
        let mut rows: Vec<Row> = vec![vec![button("Write it...", format!("admin buttons write {step}")), cell("")]];
        for (prefix, group) in all {
            rows.extend(group.commands.iter().map(|c| {
                let command = format!("admin buttons {step} {prefix}{}", c.names[0]);
                vec![button(format!("{IN_WINDOW}/{}", c.title()), command), cell(c.help)]
            }));
        }
        self.open(login, OpenWindow::new("Command of the button", WINDOW_ICON, &[0.35, 0.65], rows).passing());
    }

    fn pick_icon(&mut self, login: &str, id: &str) {
        const COLUMNS: usize = 10;
        let one = |icon: &Icon| button("", format!("admin buttons icon {id} {}", icon.1)).icon(*icon);
        let all: Vec<Icon> = icons().collect();
        let rows = all.chunks(COLUMNS).map(|line| line.iter().map(one).collect()).collect();
        let window = OpenWindow::new("Icon of the button", WINDOW_ICON, &[1.0; COLUMNS], rows);
        self.open(login, window.passing());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_name_of_its_own() {
        let names: std::collections::HashSet<_> = icons().map(|(_, name)| name).collect();
        assert_eq!(names.len(), icons().count());
        assert_eq!(icon(20).1, "StarGold", "those already chosen stay");
    }

    #[test]
    fn buttons_are_read_back() {
        let mut buttons = default();
        buttons[1].rank = Rank::MasterAdmin;
        buttons[3].rank = Rank::Friend;
        buttons[3].friends = true;
        buttons[2].command = "admin ban bob 3 too rude".into();
        assert_eq!(read(&write(&buttons)), buttons);
        assert!(read("").is_empty());
        assert!(read("1 999 0 players\nnonsense\n1 2 9 players").is_empty());
    }
}
