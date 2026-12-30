//! All the checkpoint times of a record, and the best time of each section.

use super::{
    Remote, Session,
    commands::NO_RIGHT,
    compare::{HALF_PAGE, Reference, SOURCES, Source, Target, compare_command, gap_cell},
    rank::{Rank, Right},
    records::Record,
    sections::{Driven, Hidden, Judged, Time, expected},
    text::{
        self,
        color::{AHEAD, BEHIND, COMPARED, HIGHLIGHT, IN_WINDOW, MESSAGE, RECORD},
    },
    windows::{Cell, OpenWindow, Pager, RECORDS_ICON, Row, Tab, button, button_row, cell},
};
use crate::store::Write;
use std::collections::{BTreeMap, HashMap};

pub(super) const ALL_SOURCES: [Source; 4] = [SOURCES[0], SOURCES[1], SOURCES[2], Source::Tmx];

pub(super) const SECTOR_MESSAGES: &str = "sector messages";

/// Those with a button.
const ROUTES: usize = 5;

/// What stands in the commands for a route. Without it, they are about the one `home` tells.
fn on(route: usize) -> String {
    format!("route {} ", route + 1)
}

/// What a click on the time of a record runs.
pub(super) fn times_command(source: Source, who: &str) -> String {
    format!("cptms with {} {who}", source.key())
}

/// What the cells of the table hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Shown {
    Times,
    Sections,
    /// Behind the first record on the same route.
    Gaps,
}

const SHOWN: [(Shown, &str, &str); 3] =
    [(Shown::Times, "times", "Times"), (Shown::Sections, "sections", "Sectors"), (Shown::Gaps, "gaps", "Gaps")];
const TABLE_ROWS: usize = 14;

/// All records with all their checkpoints: `/cptms rpg sections 11 route 2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Table {
    source: Source,
    shown: Shown,
    /// The first checkpoint to see, from 0.
    from: usize,
    /// Only the records on this route, from 0.
    route: Option<usize>,
}

impl Table {
    /// None for a single record, such as `rpg 3`.
    fn read(arguments: &str, first: Source) -> Option<Self> {
        let mut table = Self { source: first, shown: Shown::Times, from: 0, route: None };
        let mut has_view = false;
        let arguments = arguments.to_lowercase();
        let mut words = arguments.split_whitespace();
        while let Some(word) = words.next() {
            if let Some(source) = ALL_SOURCES.into_iter().find(|s| s.key() == word) {
                table.source = source;
            } else if let Some((shown, ..)) = SHOWN.iter().find(|(_, key, _)| *key == word) {
                table.shown = *shown;
                has_view = true;
            } else if word == "route" {
                table.route = Some(words.next()?.parse::<usize>().ok()?.checked_sub(1)?);
            } else {
                table.from = word.parse::<usize>().ok().filter(|&n| has_view && n > 0)? - 1;
            }
        }
        Some(table)
    }

    fn command(self) -> String {
        let shown = SHOWN.iter().find(|(s, ..)| *s == self.shown).map_or("", |(_, key, _)| key);
        let route = self.route.map_or_else(String::new, |r| format!(" route {}", r + 1));
        format!("cptms {} {shown} {}{route}", self.source.key(), self.from + 1)
    }
}

pub(super) fn gap(ms: i64) -> Cell {
    cell(format!("{}{}", if ms > 0 { BEHIND } else { AHEAD }, text::gap(ms)))
}

impl Session {
    fn times_table(&mut self, login: &str, table: Table) {
        if self.board_or_reason(login, table.source).is_none() {
            return;
        }
        let routes = self.routes_of(table.source).map_or(1, |routes| routes.count);
        if table.route.is_some_and(|route| route >= routes) {
            return self.refuse(login, "No such route on this track!");
        }
        if table.source == Source::Tmx {
            self.replays.tables.insert(login.to_owned(), table);
        }
        match self.table_window(login, table) {
            Some(window) => self.open(login, window),
            None => self.tell(login, format!("No checkpoint times for the {} records.", table.source.label())),
        }
    }

    /// The replays of TMX are read one after the other: the open tables fill up.
    pub(super) fn refresh_tables(&mut self) {
        let tables: Vec<(String, Table)> = self.replays.tables.iter().map(|(l, t)| (l.clone(), *t)).collect();
        for (login, table) in tables {
            let title = self.table_title(table);
            let open = self.players.get(&login).and_then(|p| p.window.as_ref()).is_some_and(|w| w.title == title);
            if let Some(window) = self.table_window(&login, table).filter(|_| open) {
                self.put(&login, window);
            }
        }
    }

    /// Where there is something to see, the local records first.
    fn first_with_times(&self) -> Option<Source> {
        let order = [Source::Local, Source::Remote(Remote::Rpg), Source::Remote(Remote::Dedimania), Source::Tmx];
        let mut there = order.into_iter().filter(|&s| s != Source::Tmx || self.settings.tmx_replays);
        there.clone().find(|&s| self.source(s).is_some_and(|b| b.all().iter().any(|r| self.has_times(r)))).or_else(
            || there.find(|&s| s == Source::Tmx && self.map.checkpoints.is_some() && self.next_of_table().is_some()),
        )
    }

    fn table_title(&self, table: Table) -> String {
        format!("{} Checkpoint Times on {}", table.source.label(), text::plain(&self.map.name))
    }

    fn table_window(&mut self, login: &str, table: Table) -> Option<OpenWindow> {
        let routes = self.routes_of(table.source);
        let board = self.source(table.source)?;
        let records = board.all();
        let tmx = table.source == Source::Tmx;
        let first = records.iter().find(|r| self.has_times(r));
        let count = match first {
            Some(first) => first.checkpoints.len(),
            // They are on their way.
            None if tmx && self.next_of_table().is_some() => self.map.checkpoints.filter(|&n| n > 0)? as usize,
            None => return None,
        };
        // The number of checkpoints of the map may not be known yet.
        let whole = |r: &&Record| self.has_times(r) && r.checkpoints.len() == count;
        // Times over ten minutes need more room.
        let long = records.iter().filter(whole).any(|r| r.time >= 600_000);
        let step = if long { 8 } else { 10 };
        let from = table.from.min(count - 1) / step * step;
        let to = (from + step).min(count);
        let value = |r: &Record, i: usize| match table.shown {
            Shown::Times | Shown::Gaps => r.checkpoints[i],
            Shown::Sections => r.checkpoints[i] - i.checked_sub(1).map_or(0, |b| r.checkpoints[b]),
        };
        // Checkpoints of different routes have nothing to do with each other.
        let mut firsts: HashMap<usize, &Record> = HashMap::new();
        for (i, r) in records.iter().enumerate().filter(|(_, r)| whole(r)) {
            if let Some(route) = routes.as_ref().and_then(|routes| routes.of(i)) {
                firsts.entry(route).or_insert(r);
            }
        }
        let ahead = |i: usize| match &routes {
            None => first,
            Some(routes) => firsts.get(&routes.of(i)?).copied(),
        };
        // With one route chosen, only what is on it. The places stay those of the whole list.
        let chosen = |i: usize| match (&routes, table.route) {
            (Some(routes), Some(route)) => routes.of(i) == Some(route),
            _ => true,
        };
        let listed: Vec<(usize, &Record)> = records.iter().enumerate().filter(|(i, _)| chosen(*i)).collect();
        let best: Vec<Option<u32>> =
            (from..to).map(|i| listed.iter().map(|(_, r)| *r).filter(whole).map(|r| value(r, i)).min()).collect();
        let names_routes = routes.is_some() && table.route.is_none();

        let row = |(i, r): (usize, &Record)| -> Row {
            let mark = if self.compares_with(login, table.source, &r.login) {
                COMPARED
            } else if r.login == login {
                IN_WINDOW
            } else {
                ""
            };
            let known = whole(&r);
            let time = format!("{mark}{}", text::time(r.time));
            let mut row = vec![
                cell(format!("{mark}{}.", i + 1)),
                button(text::colored(&r.nickname), compare_command(table.source, &r.login)),
                if known { button(time, times_command(table.source, &r.login)) } else { cell(time) },
            ];
            if names_routes {
                let route = routes.as_ref().and_then(|routes| routes.of(i));
                row.push(cell(format!("{mark}{}", route.map_or_else(|| "?".into(), |r| (r + 1).to_string()))));
            }
            if !known {
                row.push(cell(if tmx && self.is_coming(i, r) { "..." } else { "--" }));
                return row;
            }
            let first = ahead(i);
            if table.shown == Shown::Gaps && first.is_none() {
                row.push(cell("--"));
                return row;
            }
            row.extend((from..to).map(|i| {
                let v = value(r, i);
                match table.shown {
                    Shown::Gaps => match first {
                        Some(first) if r.login != first.login => gap(i64::from(v) - i64::from(first.checkpoints[i])),
                        _ => cell(text::time(v)),
                    },
                    _ if best[i - from] == Some(v) => cell(format!("{RECORD}{}", text::time(v))),
                    _ => cell(format!("{mark}{}", text::time(v))),
                }
            }));
            row
        };
        let mut rows: Vec<Row> = listed.iter().copied().map(row).collect();
        if rows.is_empty() {
            rows.push(vec![cell("No records on this route.")]);
        }
        let own = listed.iter().position(|(_, r)| r.login == login);
        let own_row = own.map(|place| row(listed[place]));

        let tab = |text: String, table: Table, selected| Tab { text, command: table.command(), selected };
        // tmrpg.com has the runs of Dedimania and TMX as well: their own commands still open them.
        let on_site = self.board(Remote::Rpg).is_some_and(|b| !b.all().is_empty());
        let sources: Vec<Tab> = ALL_SOURCES
            .into_iter()
            .filter(|s| match s {
                Source::Local => true,
                Source::Tmx => self.settings.tmx_replays,
                Source::Remote(remote) => self.remote.contains_key(remote),
            })
            .filter(|&s| s == table.source || !on_site || matches!(s, Source::Local | Source::Remote(Remote::Rpg)))
            .map(|source| tab(source.label().into(), Table { source, ..table }, source == table.source))
            .collect();
        let views =
            SHOWN.map(|(shown, _, text)| tab(text.into(), Table { shown, from, ..table }, shown == table.shown));
        // What fits on the line of the other buttons: so many routes, and so many with their whole name.
        let (most, named) = if sources.len() > 2 { (5, 2) } else { (8, 3) };
        let ways = routes.as_ref().map_or_else(Vec::new, |routes| {
            // The chosen one always has its button.
            let mut used: Vec<usize> = routes.used().into_iter().collect();
            if let Some(route) = table.route {
                used.retain(|r| *r != route);
                used.truncate(most - 1);
                used.push(route);
                used.sort_unstable();
            }
            used.truncate(most);
            // Nobody knows the route of any of these.
            if used.is_empty() {
                return vec![];
            }
            let all = tab("All Routes".into(), Table { route: None, from, ..table }, table.route.is_none());
            let word = if used.len() > named { "" } else { "Route " };
            let one = |r: usize| {
                tab(format!("{word}{}", r + 1), Table { route: Some(r), from, ..table }, table.route == Some(r))
            };
            std::iter::once(all).chain(used.into_iter().map(one)).collect()
        });
        let last = (count - 1) / step * step;
        let to_page = |to: usize, there: bool| there.then(|| Table { from: to, ..table }.command());
        let range = if from + 1 == to { to.to_string() } else { format!("{}-{to}", from + 1) };
        let pager = (last > 0).then(|| Pager {
            text: format!("CP {range} / {count}"),
            column: if names_routes { 4 } else { 3 },
            commands: [
                to_page(0, from > 0),
                to_page(from.saturating_sub(step), from > 0),
                to_page(from + step, from < last),
                to_page(last, from < last),
            ],
        });

        let numbers: Vec<String> =
            (from..to).map(|i| if i + 1 == count { "F".to_owned() } else { (i + 1).to_string() }).collect();
        let mut heading = vec!["", "Player", "Time"];
        let mut columns = vec![0.07, 0.25, 0.16];
        if names_routes {
            heading.push("Route");
            columns = vec![0.07, 0.21, 0.14, 0.11];
        }
        heading.extend(numbers.iter().map(String::as_str));
        columns.extend(vec![1.1 / step as f32; step]);
        // The text of the last one stays inside the window.
        columns.push(0.03);
        let title = self.table_title(table);
        // Another view of the same records stays on the same page.
        let open = self.players.get(login).and_then(|p| p.window.as_ref()).filter(|w| w.title == title);
        let place = open.map_or_else(|| own.unwrap_or(0), |w| w.page() * TABLE_ROWS);
        let window = OpenWindow::new(title, RECORDS_ICON, &columns, rows)
            .width(1.6)
            .rows_per_page(TABLE_ROWS)
            .heading(&heading)
            .tabs(sources)
            .tabs(views.to_vec())
            .tabs(ways)
            .pager(pager)
            .last_row(own_row)
            .at_row(place);
        Some(window)
    }

    pub(super) fn has_times(&self, record: &Record) -> bool {
        super::run::is_complete(&record.checkpoints, record.time, self.map.checkpoints)
    }

    /// `/cptms`, for a rank, or for a player when it comes from a list.
    pub(super) fn times(&mut self, login: &str, arguments: &str) {
        // Without a name, a place that has some.
        let named = arguments.split_whitespace().any(|w| ALL_SOURCES.iter().any(|s| w.eq_ignore_ascii_case(s.key())));
        let first = self.first_with_times();
        if let Some(table) = Table::read(arguments, first.unwrap_or(Source::Local)) {
            if first.is_none() && !named {
                let loading = [Remote::Rpg, Remote::Dedimania].iter().any(|&r| self.is_loading(r));
                let line =
                    if loading { "Checkpoint times are loading..." } else { "No checkpoint times on this track." };
                return self.tell(login, line);
            }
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
                    return self.refuse(login, "Use /cptms rpg, dedi, local, tmx, route 2 or rpg 3");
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
        let gaps = own.as_ref().map_or_else(Vec::new, |own| self.gaps(record, login, &own.checkpoints));
        let count = record.checkpoints.len();
        let half = |i: usize| -> Row {
            let Some(&time) = record.checkpoints.get(i) else { return vec![cell(""); 5] };
            let before = i.checked_sub(1).map_or(0, |b| record.checkpoints[b]);
            let [total, section] =
                gaps.get(i).map_or_else(|| [cell(""), cell("")], |g| [g.total, g.section].map(gap_cell));
            vec![
                cell(if i + 1 == count { "F".to_owned() } else { (i + 1).to_string() }),
                cell(text::time(time)),
                cell(text::time(time - before)),
                total,
                section,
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
        let beside: Vec<Tab> = around
            .into_iter()
            .flatten()
            .map(|i| {
                let label = Reference::new(record.source, i + 1, &board[i], &self.map).label;
                tab(label, times_command(record.source, &board[i].login))
            })
            .collect();
        let mut compare = Vec::new();
        if !self.compares_with(login, record.source, &record.login) {
            compare.push(tab("Compare".into(), compare_command(record.source, &record.login)));
        }

        let title =
            format!("Checkpoints: {} {}$z {}", record.label, text::plain(&record.nickname), text::time(record.time));
        let mine = own.map_or(String::new(), |r| format!("You {}", text::time(r.time)));
        let mine_section = if mine.is_empty() { "" } else { "Sect." };
        let heading: Vec<&str> = ["CP", "Time", "Sector", &mine, mine_section].repeat(2);
        let columns = [0.05, 0.12, 0.11, 0.13, 0.11].repeat(2);
        let window = OpenWindow::new(title, ("BgRaceScore2", "ScoreReplay"), &columns, rows)
            .wide()
            .rows_per_page(HALF_PAGE)
            .heading(&heading)
            .actions(beside)
            .actions(compare);
        self.open(login, window);
    }

    /// Section times that count, those that do not, and the players.
    pub(super) fn judged(&mut self, route: usize) -> (Judged, Vec<(String, String)>) {
        let (runs, expected, now) = self.for_judging();
        let limits = self.settings.section_limits.clone();
        let count = self.map.checkpoints.map(|n| n as usize);
        let drives = self.drives();
        let judged = drives.judge(route, count, expected.as_deref(), &limits, &now);
        tracing::debug!(
            "sections: {} runs, {runs} records with times, sorted: {}, {} shown, {} hidden",
            drives.runs.len(),
            expected.is_some(),
            judged.shown.len(),
            judged.hidden.len()
        );
        (judged, drives.people.clone())
    }

    /// How many records have times, what they tell to expect in each section, and
    /// the runs going on.
    pub(super) fn for_judging(&mut self) -> (usize, Option<Vec<Option<u32>>>, Vec<Driven>) {
        let whole = |s: Source| self.source(s).into_iter().flat_map(|b| b.all()).filter(|r| self.has_times(r));
        // Several runs of the same player would only agree with themselves.
        let mut best: BTreeMap<&str, &Record> = BTreeMap::new();
        for record in ALL_SOURCES.into_iter().flat_map(whole) {
            let known = best.entry(&record.login).or_insert(record);
            if record.time < known.time {
                *known = record;
            }
        }
        let good: Vec<Vec<u32>> = best.into_values().map(|r| r.checkpoints.clone()).collect();
        let good: Vec<&[u32]> = good.iter().map(Vec::as_slice).collect();
        let expected = expected(&good, &self.settings.section_limits);
        let runs = good.len();
        // The runs going on count too.
        let on_track = |p: &&super::player::Player| p.run.is_trusted();
        let driving: Vec<_> = self
            .players
            .values()
            .filter(on_track)
            .map(|p| (p.login.clone(), p.nickname.clone(), p.run.checkpoints().to_vec()))
            .collect();
        let at = self.now;
        let drives = self.drives_mut();
        let now = driving
            .into_iter()
            .map(|(login, nickname, checkpoints)| Driven { who: drives.person(&login, &nickname), at, checkpoints })
            .collect();
        (runs, expected, now)
    }

    pub(super) fn section_name(&self, section: usize) -> String {
        if self.map.checkpoints == Some(section as u32 + 1) { "F".to_owned() } else { (section + 1).to_string() }
    }

    /// For the title, when there are several.
    fn route_name(&mut self, route: usize) -> String {
        if self.drives().routes.len() < 2 { String::new() } else { format!(" (Route {})", route + 1) }
    }

    fn read_section(&self, text: &str) -> Option<usize> {
        let count = self.map.checkpoints.map(|n| n as usize);
        let section = match text {
            "f" | "F" => count? - 1,
            n => n.parse::<usize>().ok()?.checked_sub(1)?,
        };
        count.is_none_or(|n| section < n).then_some(section)
    }

    /// `/secrecs`: the best time of each section, or everybody in one section.
    /// `/secrecs route 2 5` is about the second route.
    pub(super) fn sections(&mut self, login: &str, arguments: &str) {
        let moderates = self.can(login, Right::Moderate);
        let words: Vec<&str> = arguments.split_whitespace().collect();
        let (route, rest) = match words[..] {
            ["route", number, ref rest @ ..] => {
                (number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)), rest.join(" "))
            }
            _ => (Some(self.drives().home()), arguments.to_owned()),
        };
        let Some(route) = route.filter(|r| *r == 0 || *r < self.drives().routes.len()) else {
            return self.refuse(login, "No such route on this track!");
        };
        match rest.as_str() {
            "" => self.sections_window(login, route, moderates),
            "ideal" => self.ideal_times(login, route),
            "hidden" => self.hidden_sections(login, route, moderates),
            "messages on" | "messages off" => {
                self.show_sector_messages(login, rest == "messages on", (route, moderates));
            }
            "reset" | "reset yes" | "reset undo" => self.reset_sections(login, &rest),
            // Everybody may hide their own times.
            own if own.starts_with("hide ") || own.starts_with("restore ") => {
                let mut words = own.split_whitespace();
                let (action, section, time) = (words.next(), words.next(), words.next());
                let word = if action == Some("restore") { "restore" } else { "remove" };
                let (section, time) = (section.unwrap_or_default(), time.unwrap_or("0"));
                self.decide_section(login, &format!("{section} {login} {time} {word} {}", route + 1), moderates);
            }
            section => match self.read_section(section) {
                Some(section) => self.section_window(login, route, section, moderates),
                None => self.refuse(login, "Use /secrecs, /secrecs 5, /secrecs ideal or /secrecs hidden"),
            },
        }
    }

    /// "New secrec" and "You left the route", for this player alone.
    fn show_sector_messages(&mut self, login: &str, on: bool, (route, moderates): (usize, bool)) {
        let value = if on { "on" } else { "off" };
        self.save(Write::Preference { login: login.into(), name: SECTOR_MESSAGES.into(), value: value.into() });
        self.players.get_mut(login).unwrap().sector_messages = on;
        if self.click.is_none() {
            return self.tell(login, format!("Sector messages are {HIGHLIGHT}{value}{MESSAGE}."));
        }
        // The window shows the new state of its button.
        self.sections_window(login, route, moderates);
    }

    /// The best times of this track start again, for the master admin. Nothing is
    /// deleted.
    fn reset_sections(&mut self, login: &str, step: &str) {
        if self.rank_of(login) != Rank::MasterAdmin {
            return self.refuse(login, NO_RIGHT);
        }
        let at = match step {
            "reset yes" => self.now,
            "reset undo" => 0,
            _ => {
                let question = "Reset all sector records of this track?";
                return self.ask(login, question, "Reset", "secrecs reset yes".into());
            }
        };
        tracing::info!("{login} makes the sections of {} count since {at}", self.map.uid);
        self.save(Write::SectionsSince { uid: self.map.uid.clone(), at });
        self.tell(login, if at == 0 { "Sector records are back." } else { "Sector records were reset." });
        let route = self.drives().home();
        self.sections_window(login, route, true);
    }

    /// The sections before and after, then the hidden ones.
    fn section_tabs(&self, window: OpenWindow, route: usize, hidden: usize, around: Option<usize>) -> OpenWindow {
        let tab = |text: String, command: String| Tab { text, command, selected: false };
        let mut tabs = Vec::new();
        for section in around.into_iter().flat_map(|s| [s.checked_sub(1), Some(s + 1)]).flatten() {
            if self.map.checkpoints.is_none_or(|n| section < n as usize) {
                let name = self.section_name(section);
                tabs.push(tab(format!("Sector {name}"), format!("secrecs {}{name}", on(route))));
            }
        }
        let hidden = (hidden > 0).then(|| tab(format!("Hidden ({hidden})"), format!("secrecs {}hidden", on(route))));
        window.actions(tabs).actions(hidden.into_iter().collect())
    }

    fn section_window(&mut self, login: &str, route: usize, section: usize, moderates: bool) {
        let (mut judged, people) = self.judged(route);
        Self::hidden_for(login, moderates, &mut judged, &people);
        let buttons = moderates || judged.shown.iter().any(|t| t.section == section && people[t.who].0 == login);
        let times: Vec<&Time> = judged.shown.iter().filter(|t| t.section == section).collect();
        let name = self.section_name(section);
        let rows: Vec<Row> = times
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let (who, nickname) = &people[t.who];
                let m = if who == login { IN_WINDOW } else { "" };
                let mut row = vec![
                    cell(format!("{m}{}.", i + 1)),
                    cell(text::colored(nickname)),
                    cell(format!("{m}{who}")),
                    cell(format!("{m}{}", text::time(t.time))),
                    if i == 0 { cell("") } else { gap(i64::from(t.time) - i64::from(times[0].time)) },
                ];
                if moderates {
                    row.push(button("Remove", format!("admin delsec {name} {who} {} remove {}", t.time, route + 1)));
                } else if who == login {
                    row.push(button("Hide", format!("secrecs {}hide {name} {}", on(route), t.time)));
                } else if buttons {
                    row.push(cell(""));
                }
                row
            })
            .collect();
        let hidden = judged.hidden.len();
        if rows.is_empty() && hidden == 0 {
            return self.tell(login, "No sector records on this track!");
        }
        let (columns, heading): (&[f32], &[&str]) = if buttons {
            (&[0.1, 0.38, 0.27, 0.16, 0.15, 0.16], &["Rank", "Player", "Login", "Time", "Gap", ""])
        } else {
            (&[0.1, 0.4, 0.32, 0.2, 0.2], &["Rank", "Player", "Login", "Time", "Gap"])
        };
        let window = OpenWindow::new(format!("Sector {name}{}", self.route_name(route)), RECORDS_ICON, columns, rows)
            .wide()
            .heading(heading);
        self.open(login, self.section_tabs(window, route, hidden, Some(section)));
    }

    /// `/secrecs ideal`: the best sections of each player together.
    fn ideal_times(&mut self, login: &str, route: usize) {
        let (judged, people) = self.judged(route);
        let sections = judged.shown.iter().map(|t| t.section + 1).max().unwrap_or_default();
        let count = self.map.checkpoints.map_or(sections, |n| n as usize);
        let mut sums: BTreeMap<usize, (usize, u32)> = BTreeMap::new();
        for time in &judged.shown {
            let (sections, sum) = sums.entry(time.who).or_default();
            *sections += 1;
            *sum += time.time;
        }
        // Without a time in each section, there is nothing to compare.
        let mut sums: Vec<(u32, usize)> =
            sums.into_iter().filter(|(_, (n, _))| *n == count).map(|(who, (_, sum))| (sum, who)).collect();
        sums.sort_unstable();
        let Some(&(first, _)) = sums.first() else {
            return self.tell(login, "No player has a time in every sector!");
        };
        let row = |(i, &(time, who)): (usize, &(u32, usize))| -> Row {
            let (who, nickname) = &people[who];
            let m = if who == login { IN_WINDOW } else { "" };
            vec![
                cell(format!("{m}{}.", i + 1)),
                cell(text::colored(nickname)),
                cell(format!("{m}{who}")),
                cell(format!("{m}{}", text::time(time))),
                if i == 0 { cell("") } else { gap(i64::from(time) - i64::from(first)) },
                // The sections come from the runs here, and so does the record.
                self.local.of(who).map_or_else(|| cell(""), |(_, pb)| gap(i64::from(pb.time) - i64::from(time))),
            ]
        };
        let rows = sums.iter().enumerate().map(row).collect();
        let title = format!("Ideal Times on {}{}", text::plain(&self.map.name), self.route_name(route));
        let window = OpenWindow::new(title, RECORDS_ICON, &[0.1, 0.36, 0.28, 0.17, 0.16, 0.16], rows)
            .wide()
            .heading(&["Rank", "Player", "Login", "Time", "Gap", "PB gap"]);
        self.open(login, window);
    }

    /// What this player may bring back.
    fn hidden_for(login: &str, moderates: bool, judged: &mut Judged, people: &[(String, String)]) {
        judged.hidden.retain(|(t, why)| moderates || *why == Hidden::ByOwner && people[t.who].0 == login);
    }

    fn hidden_sections(&mut self, login: &str, route: usize, moderates: bool) {
        let (mut judged, people) = self.judged(route);
        Self::hidden_for(login, moderates, &mut judged, &people);
        if judged.hidden.is_empty() {
            return self.tell(login, "No hidden sector times on this track!");
        }
        let row = |(t, why): &(Time, Hidden)| -> Row {
            let ((who, nickname), name) = (&people[t.who], self.section_name(t.section));
            vec![
                button(name.clone(), format!("secrecs {}{name}", on(route))),
                cell(text::colored(nickname)),
                cell(who),
                cell(text::time(t.time)),
                cell(match why {
                    Hidden::ByHand => "Removed",
                    Hidden::ByOwner => "Hidden",
                    Hidden::TooFast => "Too fast",
                }),
                button(
                    "Restore",
                    match moderates {
                        true => format!("admin delsec {name} {who} {} restore {}", t.time, route + 1),
                        false => format!("secrecs {}restore {name} {}", on(route), t.time),
                    },
                ),
            ]
        };
        let rows: Vec<Row> = judged.hidden.iter().map(row).collect();
        let title = format!("Hidden Sector Times on {}", text::plain(&self.map.name));
        let window = OpenWindow::new(title, RECORDS_ICON, &[0.1, 0.38, 0.27, 0.16, 0.15, 0.16], rows)
            .wide()
            .heading(&["CP", "Player", "Login", "Time", "", ""]);
        self.open(login, window);
    }

    /// `/admin delsec 5`, or with a login and a time from a window.
    pub(super) fn delete_section(&mut self, login: &str, arguments: &str) {
        self.decide_section(login, arguments, true);
    }

    fn decide_section(&mut self, login: &str, arguments: &str, moderates: bool) {
        let words: Vec<&str> = arguments.split_whitespace().collect();
        let Some(section) = words.first().and_then(|s| self.read_section(s)) else {
            return self.refuse(login, "You must include a sector number!");
        };
        let restore = words.get(3) == Some(&"restore");
        let route = words.get(4).and_then(|r| r.parse::<usize>().ok()).map(|r| r.saturating_sub(1));
        let route = route.unwrap_or_else(|| self.drives().home());
        let (mut judged, people) = self.judged(route);
        Self::hidden_for(login, moderates, &mut judged, &people);
        let mut times: Box<dyn Iterator<Item = &Time>> =
            if restore { Box::new(judged.hidden.iter().map(|(t, _)| t)) } else { Box::new(judged.shown.iter()) };
        let found = times.find(|t| {
            t.section == section
                && (moderates || people[t.who].0 == login)
                && words.get(1).is_none_or(|w| people[t.who].0 == *w)
                && words.get(2).is_none_or(|w| t.time.to_string() == *w)
        });
        let Some(&Time { time, who, .. }) = found else {
            return self.refuse(login, "No such sector record on this track!");
        };
        drop(times);
        let of = people[who].0.clone();
        tracing::info!(
            "{login} {} {time} of {of} in section {}",
            if restore { "restores" } else { "removes" },
            section + 1
        );
        self.save(Write::SectionChoice {
            uid: self.map.uid.clone(),
            login: of,
            section,
            time,
            kept: restore,
            by: login.to_owned(),
            at: self.now,
        });
        if restore && judged.hidden.len() > 1 {
            self.hidden_sections(login, route, moderates)
        } else {
            self.section_window(login, route, section, moderates)
        }
    }

    fn sections_window(&mut self, login: &str, route: usize, moderates: bool) {
        let count = self.map.checkpoints.map(|n| n as usize);
        let (mut judged, people) = self.judged(route);
        Self::hidden_for(login, moderates, &mut judged, &people);
        let hidden = judged.hidden.len();
        let since = self.drives().since;
        let resets = self.rank_of(login) == Rank::MasterAdmin;
        let routes = self.drives().routes.len();
        if judged.shown.is_empty() && hidden == 0 && routes < 2 && !(resets && since > 0) {
            return self.tell(login, "No sector records on this track!");
        }
        let mut rows: Vec<Row> = Vec::new();
        let (mut ideal, mut mine) = (0, Some(0));
        for of_section in judged.shown.chunk_by(|a, b| a.section == b.section) {
            let best = &of_section[0];
            let (who, nickname) = &people[best.who];
            let own = of_section.iter().find(|t| people[t.who].0 == login).map(|t| t.time);
            ideal += best.time;
            mine = mine.zip(own).map(|(sum, own)| sum + own);
            let number = self.section_name(best.section);
            let mark = if who == login { IN_WINDOW } else { "" };
            let row = vec![
                cell(number.clone()),
                cell(text::colored(nickname)),
                cell(format!("{mark}{}", text::time(best.time))),
                cell(own.map_or_else(|| "--".into(), text::time)),
                match own {
                    Some(own) if who != login => gap(i64::from(own) - i64::from(best.time)),
                    _ => cell(""),
                },
            ];
            rows.push(button_row(row, &format!("secrecs {}{number}", on(route))));
        }
        if rows.is_empty() {
            let words =
                if routes < 2 { "No sector records since the reset." } else { "No sector records on this route yet." };
            rows.push(vec![cell(words)]);
        } else if count.is_none_or(|n| n == rows.len()) {
            let row = vec![
                cell(""),
                cell("Ideal time"),
                cell(text::time(ideal)),
                cell(mine.map_or_else(|| "--".into(), text::time)),
                mine.map_or_else(|| cell(""), |mine| gap(i64::from(mine) - i64::from(ideal))),
            ];
            rows.push(button_row(row, &format!("secrecs {}ideal", on(route))));
        }
        let title = format!("Sector Records on {}", text::plain(&self.map.name));
        let window = OpenWindow::new(title, RECORDS_ICON, &[0.1, 0.46, 0.22, 0.22, 0.22], rows)
            .wide()
            .heading(&["CP", "Player", "Best", "You", "Gap"]);
        let tab = |r: usize| Tab {
            text: format!("Route {}", r + 1),
            command: format!("secrecs {}", on(r)).trim_end().to_owned(),
            selected: r == route,
        };
        let routes = if routes > 1 { (0..routes.min(ROUTES)).map(tab).collect() } else { vec![] };
        let window = self.section_tabs(window.actions(routes), route, hidden, None);
        let action = |text: &str, step: &str| Tab {
            text: text.into(),
            command: format!("secrecs reset{step}"),
            selected: false,
        };
        let on_now = self.players[login].sector_messages;
        let messages = Tab {
            text: format!("Sector messages: {}", if on_now { "On" } else { "Off" }),
            command: format!("secrecs {}messages {}", on(route), if on_now { "off" } else { "on" }),
            selected: on_now,
        };
        let mut actions = Vec::new();
        if resets && !judged.shown.is_empty() {
            actions.push(action("Reset", ""));
        }
        if resets && since > 0 {
            actions.push(action("Undo reset", " undo"));
        }
        actions.push(messages);
        self.open(login, window.actions(actions));
    }
}
