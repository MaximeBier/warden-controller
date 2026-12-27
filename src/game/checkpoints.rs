//! All the checkpoint times of a record, and the best time of each section.

use super::{
    Session,
    compare::{HALF_PAGE, Reference, SOURCES, Source, Target, compare_command},
    records::Record,
    text::{
        self,
        color::{AHEAD, BEHIND, HIGHLIGHT, IN_WINDOW, MESSAGE},
    },
    windows::{Cell, OpenWindow, RECORDS_ICON, Row, Tab, button, cell},
};

/// What a click on the time of a record runs.
pub(super) fn times_command(source: Source, who: &str) -> String {
    format!("cptms with {} {who}", source.key())
}

fn gap(ms: i64) -> Cell {
    cell(format!("{}{}", if ms > 0 { BEHIND } else { AHEAD }, text::gap(ms)))
}

impl Session {
    pub(super) fn has_times(&self, record: &Record) -> bool {
        super::run::is_complete(&record.checkpoints, record.time, self.map.checkpoints)
    }

    /// `/cptms`, for a rank, or for a player when it comes from a list.
    pub(super) fn times(&mut self, login: &str, arguments: &str) {
        let found = if let Some((key, who)) = arguments.strip_prefix("with ").and_then(|a| a.split_once(' ')) {
            let source = SOURCES.into_iter().chain([Source::Tmx]).find(|s| s.key() == key);
            source.and_then(|s| {
                let (rank, record) = self.source(s)?.of(who)?;
                Some(Reference::new(s, rank, record, &self.map))
            })
        } else {
            let target = if arguments.is_empty() { Some(Target::Own) } else { Target::parse(arguments) };
            match target {
                None | Some(Target::Off) => {
                    return self.refuse(login, "Use /cptms 1, rpg 1, dedi 1, local 1, tmx 1 or me");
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
