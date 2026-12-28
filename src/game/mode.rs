//! `/mode`: Rounds and Cup for a special evening, then back to Time Attack.
//!
//! The game server takes a new mode when a track starts. Its settings are kept
//! by Warden, so that the next evening begins with the same ones.

use super::{
    Remote,
    commands::split,
    session::Session,
    text::{self, color::*},
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::{rpc::Value, store::Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Rounds,
    #[default]
    TimeAttack,
    Cup,
    /// Team, Laps or Stunts: not offered, but somebody may have set it.
    Other,
}

impl Mode {
    pub fn from_number(number: i64) -> Self {
        match number {
            0 => Self::Rounds,
            1 => Self::TimeAttack,
            5 => Self::Cup,
            _ => Self::Other,
        }
    }

    fn number(self) -> i32 {
        match self {
            Self::Rounds => 0,
            Self::TimeAttack | Self::Other => 1,
            Self::Cup => 5,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Rounds => "rounds",
            Self::TimeAttack => "ta",
            Self::Cup => "cup",
            Self::Other => "other",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Rounds => "Rounds",
            Self::TimeAttack => "Time Attack",
            Self::Cup => "Cup",
            Self::Other => "Another mode",
        }
    }
}

/// A number with its steps.
struct Choice {
    word: &'static str,
    title: &'static str,
    /// The values and how each one is written, from the smallest.
    values: &'static [(i32, &'static str)],
    usual: i32,
    modes: &'static [Mode],
}

const BOTH: &[Mode] = &[Mode::Rounds, Mode::Cup];
const CUP: &[Mode] = &[Mode::Cup];

const CHOICES: [Choice; 6] = [
    Choice {
        word: "limit",
        title: "Points to win",
        values: &[
            (10, "10"),
            (20, "20"),
            (30, "30"),
            (40, "40"),
            (50, "50"),
            (75, "75"),
            (100, "100"),
            (120, "120"),
            (150, "150"),
            (200, "200"),
            (300, "300"),
        ],
        usual: 50,
        modes: BOTH,
    },
    Choice {
        word: "points",
        title: "Points of a round",
        values: &[(0, "10, 6, 4, 3, 2, 1"), (1, "25, 18, 15, 12, 10..."), (2, "25, 20, 16, 13, 11...")],
        usual: 0,
        modes: BOTH,
    },
    Choice {
        word: "rounds",
        title: "Rounds per track",
        values: &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6"), (7, "7"), (8, "8"), (9, "9"), (10, "10")],
        usual: 5,
        modes: CUP,
    },
    Choice {
        word: "winners",
        title: "Winners",
        values: &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")],
        usual: 3,
        modes: CUP,
    },
    Choice {
        word: "warmup",
        title: "Warm-up rounds",
        values: &[(0, "None"), (1, "1"), (2, "2"), (3, "3")],
        usual: 0,
        modes: BOTH,
    },
    Choice {
        word: "timeout",
        title: "Time to finish after the first",
        // 1 follows the length of the track.
        values: &[
            (1, "Automatic"),
            (30_000, "30 s"),
            (60_000, "1 min"),
            (120_000, "2 min"),
            (300_000, "5 min"),
            (600_000, "10 min"),
            (1_200_000, "20 min"),
        ],
        usual: 1,
        modes: BOTH,
    },
];

/// The first one is that of the game.
const POINTS: [&[i32]; 3] =
    [&[10, 6, 4, 3, 2, 1], &[25, 18, 15, 12, 10, 8, 6, 4, 2, 1], &[25, 20, 16, 13, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]];

impl Choice {
    /// The setting it is kept under.
    fn setting(&self, mode: Mode) -> String {
        format!("mode {} {}", mode.word(), self.word)
    }
}

impl Session {
    pub(super) fn mode(&self) -> Mode {
        self.hud.server.mode
    }

    /// Whether times driven now go there. Both sites rank Time Attack.
    pub(super) fn sends(&self, remote: Remote) -> bool {
        self.mode() == Mode::TimeAttack
            && match remote {
                Remote::Rpg => self.settings.send_rpg,
                Remote::Dedimania => self.settings.send_dedimania,
            }
    }

    fn mode_value(&self, mode: Mode, choice: &Choice) -> usize {
        let name = choice.setting(mode);
        let saved = match self.mode_changes.get(&name) {
            Some(value) => Some(*value),
            None => self.store.setting(&self.settings.key, &name).and_then(|v| v.parse().ok()),
        };
        let place = |value: i32| choice.values.iter().position(|v| v.0 == value);
        saved.and_then(place).or_else(|| place(choice.usual)).unwrap_or(0)
    }

    /// `[ta|rounds|cup]`, then `start` or a setting with `+` or `-`.
    pub(super) fn game_mode(&mut self, login: &str, arguments: &str) {
        let (word, rest) = split(arguments);
        let current = if self.mode() == Mode::Other { Mode::TimeAttack } else { self.mode() };
        let modes = [Mode::TimeAttack, Mode::Rounds, Mode::Cup];
        let mode = modes.into_iter().find(|m| m.word() == word.to_lowercase()).unwrap_or(current);
        match split(rest) {
            ("now", _) => return self.start_mode(login, mode, true),
            ("next", _) => return self.start_mode(login, mode, false),
            (what, step) => {
                if let Some(choice) = CHOICES.iter().find(|c| c.word == what && c.modes.contains(&mode)) {
                    let place = self.mode_value(mode, choice);
                    let place = if step == "-" { place.saturating_sub(1) } else { place + 1 };
                    let value = choice.values[place.min(choice.values.len() - 1)].0;
                    let name = choice.setting(mode);
                    self.mode_changes.insert(name.clone(), value);
                    let server = self.settings.key.clone();
                    self.save(Write::Setting { server, name, value: value.to_string() });
                }
            }
        }
        let tab = |m: Mode| Tab {
            text: m.title().to_owned(),
            command: format!("admin mode {}", m.word()),
            selected: m == mode,
        };
        let mut rows: Vec<Row> = vec![vec![cell("Mode of this track"), cell(self.mode().title()), cell(""), cell("")]];
        rows.push(vec![]);
        for choice in CHOICES.iter().filter(|c| c.modes.contains(&mode)) {
            let place = self.mode_value(mode, choice);
            let change = |sign: &str, possible: bool| match possible {
                true => button(format!("$o{sign}"), format!("admin mode {} {} {sign}", mode.word(), choice.word)),
                false => cell(""),
            };
            rows.push(vec![
                cell(choice.title),
                cell(choice.values[place].1),
                change("-", place > 0),
                change("+", place + 1 < choice.values.len()),
            ]);
        }
        rows.resize(9, vec![]);
        let start = |text: &str, when: &str| button(text, format!("admin mode {} {when}", mode.word()));
        rows.push(vec![start("Restart this track with it", "now"), start("Start with the next track", "next")]);
        if self.mode() != Mode::TimeAttack {
            rows.push(vec![button("End this round", "admin endround"), cell("")]);
        }
        let lines = rows.len();
        let window = OpenWindow::new("Game mode", ("Icons128x128_1", "Race"), &[0.42, 0.34, 0.12, 0.12], rows);
        self.open(login, window.rows_per_page(lines).tabs(modes.map(tab).to_vec()));
    }

    fn start_mode(&mut self, login: &str, mode: Mode, now: bool) {
        for choice in CHOICES.iter().filter(|c| c.modes.contains(&mode)) {
            let value = choice.values[self.mode_value(mode, choice)].0;
            let method = match (choice.word, mode) {
                ("limit", Mode::Cup) => "SetCupPointsLimit",
                ("limit", _) => "SetRoundPointsLimit",
                ("rounds", _) => "SetCupRoundsPerChallenge",
                ("winners", _) => "SetCupNbWinners",
                ("warmup", Mode::Cup) => "SetCupWarmUpDuration",
                ("warmup", _) => "SetAllWarmUpDuration",
                ("timeout", _) => "SetFinishTimeout",
                _ => {
                    let points = POINTS[value as usize].iter().map(|&p| Value::Int(p)).collect();
                    self.call("SetRoundCustomPoints", vec![Value::Array(points), true.into()]);
                    continue;
                }
            };
            self.call(method, vec![value.into()]);
        }
        if mode == Mode::TimeAttack {
            self.call("SetAllWarmUpDuration", vec![0.into()]);
            self.call("SetTimeAttackLimit", vec![0.into()]);
        }
        self.call("SetGameMode", vec![mode.number().into()]);
        self.close_window(login);
        let who = self.signed(login);
        let when = if now { "" } else { " from the next track" };
        self.say(format!("{who} sets game mode to {HIGHLIGHT}{}{ADMIN}{when}!", mode.title()));
        if now {
            self.change_reason = Some(format!("{} started by {login}", mode.title()));
            self.restart_match();
        }
    }

    pub(super) fn end_round(&mut self, login: &str) {
        if self.mode() == Mode::TimeAttack {
            return self.refuse(login, "There are no rounds in Time Attack!");
        }
        self.call("ForceEndRound", vec![]);
        let who = self.signed(login);
        self.say(format!("{who} ends the round!"));
    }

    /// In these modes a track ends by itself: the jukebox comes before the list.
    pub(super) fn choose_after_rounds(&mut self) {
        if self.mode() == Mode::TimeAttack {
            return;
        }
        let next = self.queue.iter().find_map(|q| self.find_map(&q.uid)).cloned();
        if let Some(map) = next {
            tracing::info!("next track from the jukebox: {}", text::plain(&map.name));
            self.call("ChooseNextChallenge", vec![map.file.into()]);
        }
    }
}
