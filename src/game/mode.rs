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
use crate::rpc::Value;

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
    /// Any other number up to this one may be written. 0 only has the values.
    most: i32,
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
        most: 10_000,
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
        most: 1_000,
        values: &[(0, "10, 6, 4, 3, 2, 1"), (1, "25, 18, 15, 12, 10..."), (2, "25, 20, 16, 13, 11...")],
        usual: 0,
        modes: BOTH,
    },
    Choice {
        word: "rounds",
        title: "Rounds per track",
        most: 0,
        values: &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6"), (7, "7"), (8, "8"), (9, "9"), (10, "10")],
        usual: 5,
        modes: CUP,
    },
    Choice {
        word: "winners",
        title: "Winners",
        most: 0,
        values: &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")],
        usual: 3,
        modes: CUP,
    },
    Choice {
        word: "warmup",
        title: "Warm-up rounds",
        most: 0,
        values: &[(0, "None"), (1, "1"), (2, "2"), (3, "3")],
        usual: 0,
        modes: BOTH,
    },
    Choice {
        word: "timeout",
        title: "Time to finish after the first",
        most: 0,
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

/// Places of a round that get points.
const MOST_PLACES: usize = 50;

/// `10 8 6` or `10,8,6`
fn read_points(text: &str, most: i32) -> Option<Vec<i32>> {
    let words = text.split([' ', ',']).filter(|w| !w.is_empty());
    let points: Option<Vec<i32>> = words.map(|w| w.parse().ok().filter(|p| (0..=most).contains(p))).collect();
    points.filter(|p| (2..=MOST_PLACES).contains(&p.len()))
}

/// What was chosen for a setting.
#[derive(Debug, Clone, PartialEq)]
enum Chosen {
    Number(i32),
    Points(Vec<i32>),
}

impl Choice {
    fn read(&self, text: &str) -> Option<Chosen> {
        let known = |n: &i32| self.values.iter().any(|v| v.0 == *n) || (1..=self.most).contains(n);
        match text.trim().parse::<i32>().ok() {
            // Of the points, a number alone is one of the lists.
            Some(n) if self.word == "points" => self.values.iter().any(|v| v.0 == n).then_some(Chosen::Number(n)),
            Some(n) => Some(n).filter(known).map(Chosen::Number),
            None if self.word == "points" => read_points(text, self.most).map(Chosen::Points),
            None => None,
        }
    }

    fn shown(&self, chosen: &Chosen) -> String {
        match chosen {
            Chosen::Number(n) => {
                self.values.iter().find(|v| v.0 == *n).map_or_else(|| n.to_string(), |v| v.1.to_owned())
            }
            Chosen::Points(points) => {
                let first: Vec<_> = points.iter().take(6).map(i32::to_string).collect();
                first.join(", ") + if points.len() > 6 { "..." } else { "" }
            }
        }
    }

    /// One step up or down. Points somebody wrote come after the lists.
    fn step(&self, chosen: &Chosen, up: bool, own: Option<Chosen>) -> Option<Chosen> {
        let number = Chosen::Number;
        match chosen {
            Chosen::Number(n) if up => self.values.iter().find(|v| v.0 > *n).map(|v| number(v.0)).or(own),
            Chosen::Number(n) => self.values.iter().rfind(|v| v.0 < *n).map(|v| number(v.0)),
            Chosen::Points(_) if up => None,
            Chosen::Points(_) => self.values.last().map(|v| number(v.0)),
        }
    }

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

    fn saved_mode(&self, name: &str, choice: &Choice) -> Option<Chosen> {
        choice.read(&self.mode_changes.get(name).cloned().or_else(|| self.choice(name))?)
    }

    fn save_mode(&mut self, name: &str, chosen: &Chosen) {
        let value = match chosen {
            Chosen::Number(n) => n.to_string(),
            Chosen::Points(points) => points.iter().map(i32::to_string).collect::<Vec<_>>().join(","),
        };
        self.mode_changes.insert(name.to_owned(), value.clone());
        self.choose(name, value);
    }

    fn mode_value(&self, mode: Mode, choice: &Choice) -> Chosen {
        self.saved_mode(&choice.setting(mode), choice).unwrap_or(Chosen::Number(choice.usual))
    }

    /// The points somebody wrote last.
    fn own_points(&self, mode: Mode, choice: &Choice) -> Option<Chosen> {
        self.saved_mode(&format!("{} own", choice.setting(mode)), choice)
    }

    /// `+`, `-`, `write` or a value. False when it means nothing.
    fn change_mode(&mut self, mode: Mode, choice: &Choice, change: &str) -> bool {
        let now = self.mode_value(mode, choice);
        let name = choice.setting(mode);
        let next = match change {
            "+" | "-" => choice.step(&now, change == "+", self.own_points(mode, choice)).unwrap_or(now),
            _ => match choice.read(change) {
                Some(chosen) => chosen,
                None => return false,
            },
        };
        if matches!(next, Chosen::Points(_)) {
            self.save_mode(&format!("{name} own"), &next);
        }
        self.save_mode(&name, &next);
        true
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
            ("", _) if mode.word() == word.to_lowercase() || word.is_empty() => {}
            (what, change) => {
                let Some(choice) = CHOICES.iter().find(|c| c.word == what && c.modes.contains(&mode)) else {
                    return self.refuse(login, "Use /mode ta, rounds or cup");
                };
                let example = if what == "points" { "10 8 6 5 4 3 2 1" } else { "250" };
                if change == "write" && choice.most > 0 {
                    let prefix = format!("admin mode {} {what}", mode.word());
                    return self.help_write(login, choice.title.to_owned(), choice.title, example, prefix);
                }
                if !self.change_mode(mode, choice, change) {
                    return self.refuse(login, format!("{} must be like {example}!", choice.title));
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
            let value = self.mode_value(mode, choice);
            let own = self.own_points(mode, choice);
            let change = |sign: &str, possible: bool| match possible {
                true => button(format!("$o{sign}"), format!("admin mode {} {} {sign}", mode.word(), choice.word)),
                false => cell(""),
            };
            rows.push(vec![
                cell(choice.title),
                cell(choice.shown(&value)),
                change("-", choice.step(&value, false, None).is_some()),
                change("+", choice.step(&value, true, own).is_some()),
                match choice.most {
                    0 => cell(""),
                    _ => button("Write", format!("admin mode {} {} write", mode.word(), choice.word)),
                },
            ]);
        }
        rows.resize(9, vec![]);
        let start = |text: &str, when: &str| button(text, format!("admin mode {} {when}", mode.word()));
        rows.push(vec![start("Restart this track with it", "now"), start("Start with the next track", "next")]);
        if self.mode() != Mode::TimeAttack {
            rows.push(vec![button("End this round", "admin endround"), cell("")]);
        }
        let lines = rows.len();
        let window = OpenWindow::new("Game mode", ("Icons128x128_1", "Race"), &[0.38, 0.32, 0.09, 0.09, 0.12], rows);
        self.open(login, window.rows_per_page(lines).tabs(modes.map(tab).to_vec()));
    }

    fn start_mode(&mut self, login: &str, mode: Mode, now: bool) {
        for choice in CHOICES.iter().filter(|c| c.modes.contains(&mode)) {
            let value = match self.mode_value(mode, choice) {
                Chosen::Number(n) if choice.word != "points" => n,
                points => {
                    let points = match points {
                        Chosen::Number(n) => POINTS[n as usize].to_vec(),
                        Chosen::Points(points) => points,
                    };
                    let points = points.into_iter().map(Value::Int).collect();
                    self.call("SetRoundCustomPoints", vec![Value::Array(points), true.into()]);
                    continue;
                }
            };
            let method = match (choice.word, mode) {
                ("limit", Mode::Cup) => "SetCupPointsLimit",
                ("limit", _) => "SetRoundPointsLimit",
                ("rounds", _) => "SetCupRoundsPerChallenge",
                ("winners", _) => "SetCupNbWinners",
                ("warmup", Mode::Cup) => "SetCupWarmUpDuration",
                ("warmup", _) => "SetAllWarmUpDuration",
                _ => "SetFinishTimeout",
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
