//! All the checkpoint times of a record, and the best time of each section.

use super::{
    Session,
    compare::{HALF_PAGE, Reference, SOURCES, Source, Target, compare_command},
    records::Record,
    text::{
        self,
        color::{AHEAD, BEHIND, COMPARED, HIGHLIGHT, IN_WINDOW, MESSAGE, RECORD},
    },
    windows::{Cell, OpenWindow, RECORDS_ICON, Row, Tab, button, cell},
};

const ALL_SOURCES: [Source; 4] = [SOURCES[0], SOURCES[1], SOURCES[2], Source::Tmx];

/// What a click on the time of a record runs.
pub(super) fn times_command(source: Source, who: &str) -> String {
    format!("cptms with {} {who}", source.key())
}

/// What the cells of the table hold.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    Times,
    Sections,
    /// Behind the first record.
    Gaps,
}

const SHOWN: [(Shown, &str, &str); 3] =
    [(Shown::Times, "times", "Times"), (Shown::Sections, "sections", "Sections"), (Shown::Gaps, "gaps", "Gaps")];
const TABLE_ROWS: usize = 14;
/// Buttons for the groups of checkpoints. A map with more groups shows those around.
const GROUPS: usize = 12;

/// All records with all their checkpoints: `/cptms rpg sections 11`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Table {
    source: Source,
    shown: Shown,
    /// The first checkpoint to see, from 0.
    from: usize,
}

impl Table {
    /// None for a single record, such as `rpg 3`.
    fn read(arguments: &str) -> Option<Self> {
        let mut table = Self { source: Source::Local, shown: Shown::Times, from: 0 };
        let mut has_view = false;
        for word in arguments.to_lowercase().split_whitespace() {
            if let Some(source) = ALL_SOURCES.into_iter().find(|s| s.key() == word) {
                table.source = source;
            } else if let Some((shown, ..)) = SHOWN.iter().find(|(_, key, _)| *key == word) {
                table.shown = *shown;
                has_view = true;
            } else {
                table.from = word.parse::<usize>().ok().filter(|&n| has_view && n > 0)? - 1;
            }
        }
        Some(table)
    }

    fn command(self) -> String {
        let shown = SHOWN.iter().find(|(s, ..)| *s == self.shown).map_or("", |(_, key, _)| key);
        format!("cptms {} {shown} {}", self.source.key(), self.from + 1)
    }
}

fn gap(ms: i64) -> Cell {
    cell(format!("{}{}", if ms > 0 { BEHIND } else { AHEAD }, text::gap(ms)))
}

impl Session {
    fn times_table(&mut self, login: &str, table: Table) {
        let Some(board) = self.board_or_reason(login, table.source) else { return };
        let label = table.source.label();
        let records = board.all();
        let whole = |r: &&Record| self.has_times(r);
        let Some(first) = records.iter().find(whole) else {
            return self.tell(login, format!("No checkpoint times for the {label} records."));
        };
        let count = first.checkpoints.len();
        // Times over ten minutes need more room.
        let long = records.iter().filter(whole).any(|r| r.time >= 600_000);
        let step = if long { 8 } else { 10 };
        let from = table.from.min(count - 1) / step * step;
        let to = (from + step).min(count);
        let value = |r: &Record, i: usize| match table.shown {
            Shown::Times | Shown::Gaps => r.checkpoints[i],
            Shown::Sections => r.checkpoints[i] - i.checked_sub(1).map_or(0, |b| r.checkpoints[b]),
        };
        let best: Vec<Option<u32>> =
            (from..to).map(|i| records.iter().filter(whole).map(|r| value(r, i)).min()).collect();

        let row = |(i, r): (usize, &Record)| -> Row {
            let mark = if self.compares_with(login, table.source, &r.login) {
                COMPARED
            } else if r.login == login {
                IN_WINDOW
            } else {
                ""
            };
            let known = self.has_times(r);
            let time = format!("{mark}{}", text::time(r.time));
            let mut row = vec![
                cell(format!("{mark}{}.", i + 1)),
                button(text::colored(&r.nickname), compare_command(table.source, &r.login)),
                if known { button(time, times_command(table.source, &r.login)) } else { cell(time) },
            ];
            if !known {
                row.push(cell("--"));
                return row;
            }
            row.extend((from..to).map(|i| {
                let v = value(r, i);
                match table.shown {
                    Shown::Gaps if r.login == first.login => cell(text::time(v)),
                    Shown::Gaps => gap(i64::from(v) - i64::from(first.checkpoints[i])),
                    _ if best[i - from] == Some(v) => cell(format!("{RECORD}{}", text::time(v))),
                    _ => cell(format!("{mark}{}", text::time(v))),
                }
            }));
            row
        };
        let rows: Vec<Row> = records.iter().enumerate().map(row).collect();
        let own = board.of(login).map(|(rank, r)| row((rank - 1, r)));

        let tab = |text: String, table: Table, selected| Tab { text, command: table.command(), selected };
        let mut tabs: Vec<Tab> = ALL_SOURCES
            .into_iter()
            .filter(|s| match s {
                Source::Local => true,
                Source::Tmx => self.settings.tmx_replays,
                Source::Remote(remote) => self.remote.contains_key(remote),
            })
            .map(|source| tab(source.label().into(), Table { source, ..table }, source == table.source))
            .collect();
        tabs.extend(
            SHOWN.map(|(shown, _, text)| tab(text.into(), Table { shown, from, ..table }, shown == table.shown)),
        );
        let groups = count.div_ceil(step);
        let start = (from / step).saturating_sub(GROUPS / 2).min(groups.saturating_sub(GROUPS));
        let group = |g: usize| {
            let (a, b) = (g * step, ((g + 1) * step).min(count));
            let name = if a + 1 == b { b.to_string() } else { format!("{}-{b}", a + 1) };
            tab(format!("CP {name}"), Table { from: a, ..table }, a == from)
        };
        let chosen = if groups > 1 { (start..groups.min(start + GROUPS)).map(group).collect() } else { Vec::new() };

        let numbers: Vec<String> =
            (from..to).map(|i| if i + 1 == count { "F".to_owned() } else { (i + 1).to_string() }).collect();
        let heading: Vec<&str> = ["", "Player", "Time"].into_iter().chain(numbers.iter().map(String::as_str)).collect();
        let mut columns = vec![0.07, 0.25, 0.16];
        columns.extend(vec![1.1 / step as f32; step]);
        // The text of the last one stays inside the window.
        columns.push(0.03);
        let title = format!("{label} Checkpoint Times on {}", text::plain(&self.map.name));
        // Another view of the same records stays on the same page.
        let open = self.players.get(login).and_then(|p| p.window.as_ref()).filter(|w| w.title == title);
        let place = open.map_or_else(|| board.of(login).map_or(0, |(rank, _)| rank - 1), |w| w.page() * TABLE_ROWS);
        let window = OpenWindow::new(title, RECORDS_ICON, &columns, rows)
            .width(1.6)
            .rows_per_page(TABLE_ROWS)
            .heading(&heading)
            .tabs(tabs)
            .chosen(chosen)
            .last_row(own)
            .at_row(place);
        self.open(login, window);
    }

    pub(super) fn has_times(&self, record: &Record) -> bool {
        super::run::is_complete(&record.checkpoints, record.time, self.map.checkpoints)
    }

    /// `/cptms`, for a rank, or for a player when it comes from a list.
    pub(super) fn times(&mut self, login: &str, arguments: &str) {
        if let Some(table) = Table::read(arguments) {
            return self.times_table(login, table);
        }
        let found = if let Some((key, who)) = arguments.strip_prefix("with ").and_then(|a| a.split_once(' ')) {
            let source = ALL_SOURCES.into_iter().find(|s| s.key() == key);
            source.and_then(|s| {
                let (rank, record) = self.source(s)?.of(who)?;
                Some(Reference::new(s, rank, record, &self.map))
            })
        } else {
            match Target::parse(arguments) {
                None | Some(Target::Off) => {
                    return self.refuse(login, "Use /cptms rpg, dedi, local, tmx or rpg 3");
                }
                Some(target) => self.reference(login, target),
            }
        };
        let Some(record) = found else { return self.refuse(login, "No such record on this track!") };
        if record.checkpoints.is_empty() {
            return self.tell(login, format!("No checkpoint times for {HIGHLIGHT}{}{MESSAGE}.", record.label));
        }
        self.times_window(login, &record);
    }

    fn times_window(&mut self, login: &str, record: &Reference) {
        let own = self.reference(login, Target::Own);
        let own = own.filter(|r| !r.checkpoints.is_empty() && r.checkpoints != record.checkpoints);
        let count = record.checkpoints.len();
        let half = |i: usize| -> Row {
            let Some(&time) = record.checkpoints.get(i) else { return vec![cell(""); 5] };
            let before = i.checked_sub(1).map_or(0, |b| record.checkpoints[b]);
            let gaps = own.as_ref().and_then(|own| record.gap(&own.checkpoints, i));
            vec![
                cell(if i + 1 == count { "F".to_owned() } else { (i + 1).to_string() }),
                cell(text::time(time)),
                cell(text::time(time - before)),
                gaps.map_or_else(|| cell(""), |g| gap(g.total)),
                gaps.map_or_else(|| cell(""), |g| gap(g.section)),
            ]
        };
        let mut rows = Vec::new();
        for page in (0..count).step_by(2 * HALF_PAGE) {
            for i in page..(page + HALF_PAGE).min(count) {
                let mut row = half(i);
                row.extend(half(i + HALF_PAGE));
                rows.push(row);
            }
        }

        // The closest records with checkpoint times, on both sides.
        let board = self.source(record.source).map_or(&[][..], |b| b.all());
        let place = board.iter().position(|r| r.login == record.login).unwrap_or(0);
        let known = |i: &usize| self.has_times(&board[*i]);
        let around = [(0..place).rev().find(known), (place + 1..board.len()).find(known)];
        let tab = |text: String, command| Tab { text, command, selected: false };
        let mut tabs: Vec<Tab> = around
            .into_iter()
            .flatten()
            .map(|i| {
                let label = Reference::new(record.source, i + 1, &board[i], &self.map).label;
                tab(label, times_command(record.source, &board[i].login))
            })
            .collect();
        if !self.compares_with(login, record.source, &record.login) {
            tabs.push(tab("Compare".into(), compare_command(record.source, &record.login)));
        }

        let title =
            format!("Checkpoints: {} {}$z {}", record.label, text::plain(&record.nickname), text::time(record.time));
        let mine = own.map_or(String::new(), |r| format!("You {}", text::time(r.time)));
        let mine_section = if mine.is_empty() { "" } else { "Sect." };
        let heading: Vec<&str> = ["CP", "Time", "Section", &mine, mine_section].repeat(2);
        let columns = [0.05, 0.12, 0.11, 0.13, 0.11].repeat(2);
        let window = OpenWindow::new(title, ("BgRaceScore2", "ScoreReplay"), &columns, rows)
            .wide()
            .rows_per_page(HALF_PAGE)
            .heading(&heading)
            .tabs(tabs);
        self.open(login, window);
    }

    /// `/secrecs`: the best time of each section, or everybody in one section.
    pub(super) fn sections(&mut self, login: &str, arguments: &str) {
        let count = self.map.checkpoints.map(|n| n as usize);
        let name = |i: usize| if Some(i + 1) == count { "F".to_owned() } else { (i + 1).to_string() };
        let one = match arguments {
            "" => None,
            "f" | "F" => count.map(|n| n - 1),
            n => match n.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) {
                Some(n) => Some(n),
                None => return self.refuse(login, "Use /secrecs or /secrecs 5"),
            },
        };
        // Times of another number of checkpoints would mean nothing here.
        let mut times = self.store.sections(&self.map.uid, one);
        times.retain(|t| count.is_none_or(|n| t.section < n));
        if times.is_empty() {
            return self.tell(login, "No section records on this track!");
        }
        let mark = |who: &str| if who == login { IN_WINDOW } else { "" };
        if let Some(section) = one {
            let best = times[0].time;
            let rows = times
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let m = mark(&t.login);
                    vec![
                        cell(format!("{m}{}.", i + 1)),
                        cell(text::colored(&t.nickname)),
                        cell(format!("{m}{}", t.login)),
                        cell(format!("{m}{}", text::time(t.time))),
                        if i == 0 { cell("") } else { gap(i64::from(t.time) - i64::from(best)) },
                    ]
                })
                .collect();
            let title = format!("Section {}", name(section));
            let window = OpenWindow::new(title, RECORDS_ICON, &[0.1, 0.4, 0.32, 0.2, 0.2], rows)
                .wide()
                .heading(&["Rank", "Player", "Login", "Time", "Gap"]);
            return self.open(login, window);
        }

        let mut rows: Vec<Row> = Vec::new();
        let (mut ideal, mut mine) = (0, Some(0));
        for of_section in times.chunk_by(|a, b| a.section == b.section) {
            let best = &of_section[0];
            let own = of_section.iter().find(|t| t.login == login).map(|t| t.time);
            ideal += best.time;
            mine = mine.zip(own).map(|(sum, own)| sum + own);
            let number = name(best.section);
            rows.push(vec![
                cell(number.clone()),
                button(text::colored(&best.nickname), format!("secrecs {number}")),
                cell(format!("{}{}", mark(&best.login), text::time(best.time))),
                cell(own.map_or_else(|| "--".into(), text::time)),
                match own {
                    Some(own) if best.login != login => gap(i64::from(own) - i64::from(best.time)),
                    _ => cell(""),
                },
            ]);
        }
        if count.is_none_or(|n| n == rows.len()) {
            rows.push(vec![
                cell(""),
                cell("Ideal time"),
                cell(text::time(ideal)),
                cell(mine.map_or_else(|| "--".into(), text::time)),
                mine.map_or_else(|| cell(""), |mine| gap(i64::from(mine) - i64::from(ideal))),
            ]);
        }
        let title = format!("Section Records on {}", text::plain(&self.map.name));
        let window = OpenWindow::new(title, RECORDS_ICON, &[0.1, 0.46, 0.22, 0.22, 0.22], rows)
            .wide()
            .heading(&["CP", "Player", "Best", "You", "Gap"]);
        self.open(login, window);
    }
}
