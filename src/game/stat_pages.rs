//! The pages of `/stats`, worked out from what the database holds.
//!
//! Each page is a function that makes a table. The menu only shows the pages
//! that have something in them.

use super::{
    Session,
    stats::TOP,
    text::{self, color::IN_WINDOW},
    windows::{Cell, Row, button, cell},
};
use crate::store::{
    Facts,
    facts::{Finish, Visit},
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt::Display,
};
use time::{Date, OffsetDateTime};

const DAY: i64 = 86_400;
/// Fewer runs than this say nothing about how hard something is.
const ENOUGH_RUNS: usize = 5;
/// Fewer votes than this say nothing about a track.
const ENOUGH_VOTES: usize = 2;
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

#[derive(Debug, Default)]
pub(super) struct Table {
    pub columns: Vec<f32>,
    pub heading: Vec<&'static str>,
    pub rows: Vec<Row>,
    /// The player who reads, when they are further down.
    pub own: Option<Row>,
}

pub(super) struct Page {
    pub key: &'static str,
    /// On its button.
    pub name: &'static str,
    pub title: &'static str,
    /// Another command shows it.
    pub command: Option<&'static str>,
    /// About one player.
    pub personal: bool,
    /// Can be limited to the last days.
    pub periods: bool,
    /// Two sides of the same thing.
    pub sides: Option<[&'static str; 2]>,
    pub make: fn(&Look) -> Table,
}

const fn page(key: &'static str, name: &'static str, title: &'static str, make: fn(&Look) -> Table) -> Page {
    Page { key, name, title, command: None, personal: false, periods: false, sides: None, make }
}

impl Page {
    const fn personal(mut self) -> Self {
        self.personal = true;
        self
    }

    const fn periods(mut self) -> Self {
        self.periods = true;
        self
    }

    const fn sides(mut self, first: &'static str, second: &'static str) -> Self {
        self.sides = Some([first, second]);
        self
    }

    const fn by(mut self, command: &'static str) -> Self {
        self.command = Some(command);
        self
    }
}

/// The columns of the menu.
pub(super) static PAGES: [(&str, &[Page]); 5] = [
    (
        "You",
        &[
            page("card", "Overview", "", |l| l.any_time()).by("stats me"),
            page("played", "Tracks played", "", |l| l.any_time()).by("played"),
            page("records", "Records", "Records", |l| l.records()).personal().sides("Local", "RPG"),
            page("close", "Close to 1st", "Closest to 1st place", |l| l.close_to_first()).personal(),
            page("unfinished", "Never finished", "Tracks never finished", |l| l.unfinished()).personal(),
            page("progress", "Progress", "Progress", |l| l.progress()).personal(),
            page("latest", "Last finishes", "Last finishes", |l| l.last_finishes()).personal(),
            page("quits", "Give-ups", "Give-ups", |l| l.own_give_ups()).personal(),
            page("days", "Days played", "Days played", |l| l.days_played()).personal(),
            page("rivals", "Rivals", "Rivals", |l| l.rivals()).personal(),
        ],
    ),
    (
        "Players",
        &[
            page("active", "Most active", "", |l| l.any_time()).by("active"),
            page("leaderboard", "Leaderboard", "", |l| l.any_finish()).by("leaderboard"),
            page("sections", "Sector records", "Sector Record Holders", |l| l.section_records()),
            page("finishes", "Finishes", "Most Finishes", |l| l.most_finishes()).periods(),
            page("finished", "Tracks finished", "Most Tracks Finished", |l| l.most_tracks()).periods(),
            page("taken", "1st places taken", "Most 1st Places Taken", |l| l.most_taken()).periods(),
            page("improved", "PBs beaten", "Most PBs Beaten", |l| l.most_improved()).periods(),
            page("success", "Success rate", "Success Rate", |l| l.success_of_players()),
            page("stubborn", "Longest on a track", "Longest on One Track", |l| l.stubborn()),
            page("regulars", "Days played", "Most Days Played", |l| l.regulars()),
            page("visits", "Longest visits", "Longest Visits", |l| l.longest_visits()).periods(),
            page("voters", "Votes", "Most Votes", |l| l.voters()),
            page("seen", "Last visits", "Last Visits", |l| l.last_visits()),
            page("new", "New players", "New Players", |l| l.new_players()),
        ],
    ),
    (
        "Tracks",
        &[
            page("tracks", "Most played", "", |l| l.any_time()).by("topplayed"),
            page("popular", "Most finished", "Most Finished Tracks", |l| l.popular_tracks()).periods(),
            page("hard", "Hardest", "Hardest Tracks", |l| l.hardest()),
            page("open", "Never finished", "Tracks Nobody Finished", |l| l.nobody_finished()),
            page("rated", "Karma", "Track Karma", |l| l.rated()).sides("Best", "Worst"),
            page("disputed", "Most disputed", "Most Disputed 1st Places", |l| l.disputed()),
            page("age", "Record age", "1st Places by Age", |l| l.record_age()).sides("Oldest", "Latest"),
            page("leads", "1st place lead", "1st Places by Lead", |l| l.leads()).sides("Smallest", "Biggest"),
            page("stars", "By stars", "Tracks by Stars", |l| l.by_stars()),
            page("authors", "Authors", "Track Authors", |l| l.authors()),
        ],
    ),
    (
        "This track",
        &[
            page("map", "Track info", "", |_| Table::one()).by("map"),
            page("history", "1st place history", "1st Places on This Track", |l| l.history()),
            page("drivers", "Finishes", "Finishes on This Track", |l| l.finishes_here()),
            page("time", "Time spent", "Time Spent on This Track", |l| l.time_here()),
            page("runs", "Your finishes", "Your Finishes on This Track", |l| l.own_runs_here()),
            page("stops", "Give-ups by CP", "Give-Ups by Checkpoint", |l| l.give_ups_here()),
            page("secrecs", "Sector records", "", |l| l.any_finish()).by("secrecs"),
        ],
    ),
    (
        "Server",
        &[
            page("totals", "Totals", "Server Totals", |l| l.totals()),
            page("when", "By day", "Server by Day", |l| l.by_day()).sides("Days", "Months"),
            page("hours", "By hour", "Server by Hour", |l| l.by_hour()).sides("Hours", "Weekdays"),
            page("news", "Latest 1st places", "Latest 1st Places", |l| l.latest_firsts()),
        ],
    ),
];

pub(super) fn find(key: &str) -> Option<&'static Page> {
    PAGES.iter().flat_map(|(_, pages)| *pages).find(|p| p.key == key)
}

/// What a page is about, and who reads it.
pub(super) struct Look<'a> {
    pub session: &'a Session,
    pub facts: &'a Facts,
    pub reader: &'a str,
    /// The reader, and the player of the page.
    own: Option<usize>,
    pub who: Option<usize>,
    /// The current track.
    pub map: Option<usize>,
    /// Tracks that count: those on the server, or all.
    pub here: Vec<bool>,
    /// Only what happened after this.
    pub since: i64,
    pub second_side: bool,
    /// `/stats`, for the readers' own pages.
    firsts: Vec<First>,
}

/// A run that took the first place of a track.
#[derive(Clone, Copy)]
struct First {
    finish: Finish,
    /// What it was before.
    before: Option<u32>,
}

impl Table {
    fn new(columns: &[f32], heading: &[&'static str], rows: Vec<Row>) -> Self {
        Self { columns: columns.to_vec(), heading: heading.to_vec(), rows, own: None }
    }

    fn one() -> Self {
        Self::new(&[], &[], vec![vec![]])
    }

    /// Names and values.
    fn values(rows: Vec<(&str, String)>) -> Self {
        Self::new(&[0.5, 0.72], &[], rows.into_iter().map(|(name, value)| vec![cell(name), cell(value)]).collect())
    }
}

/// `28/12/2026`, from a time on the clock of this machine.
fn date(local: i64) -> String {
    OffsetDateTime::from_unix_timestamp(local)
        .map_or_else(|_| "--".into(), |t| format!("{:02}/{:02}/{}", t.day(), u8::from(t.month()), t.year()))
}

fn percent(part: usize, all: usize) -> String {
    format!("{}%", part * 100 / all.max(1))
}

/// Days on end: the longest time, and the one that still lasts today.
pub(super) fn streaks(days: &BTreeSet<i64>, today: i64) -> (usize, usize) {
    let (mut longest, mut length, mut before) = (0, 0, None);
    for &day in days {
        length = if before == Some(day - 1) { length + 1 } else { 1 };
        longest = longest.max(length);
        before = Some(day);
    }
    let lasts = before.is_some_and(|day| day >= today - 1);
    (longest, if lasts { length } else { 0 })
}

/// How many were there at once, at most, by day of arrival.
fn peaks(visits: &[Visit]) -> BTreeMap<i64, usize> {
    let mut peaks = BTreeMap::new();
    let mut here: Vec<i64> = Vec::new();
    for v in visits {
        here.retain(|&left| left > v.joined_at);
        here.push(v.left_at);
        let peak = peaks.entry(v.local.div_euclid(DAY)).or_default();
        *peak = here.len().max(*peak);
    }
    peaks
}

impl<'a> Look<'a> {
    pub fn new(session: &'a Session, facts: &'a Facts, reader: &'a str, who: &str) -> Self {
        let place = |login: &str| facts.people.iter().position(|p| p.login == session.accounts.main(login));
        let all = session.wants_all(reader);
        let on_server: HashSet<&str> = session.maps.iter().map(|m| m.uid.as_str()).collect();
        let mut best: HashMap<usize, u32> = HashMap::new();
        let mut firsts = Vec::new();
        for &finish in &facts.finishes {
            let before = best.get(&finish.map).copied();
            if before.is_none_or(|b| finish.time < b) {
                best.insert(finish.map, finish.time);
                firsts.push(First { finish, before });
            }
        }
        Self {
            session,
            facts,
            reader,
            own: place(reader),
            who: place(who),
            map: facts.tracks.iter().position(|t| t.uid == session.map.uid),
            here: facts.tracks.iter().map(|t| all || on_server.contains(t.uid.as_str())).collect(),
            since: 0,
            second_side: false,
            firsts,
        }
    }

    // ---- cells ------------------------------------------------------------

    fn person(&self, player: usize) -> Cell {
        let p = &self.facts.people[player];
        button(text::colored(&p.nickname), format!("stats {}", p.login))
    }

    fn track(&self, map: usize) -> Cell {
        let t = &self.facts.tracks[map];
        self.session.track_cell(&t.uid, &t.name)
    }

    fn mark(&self, player: usize) -> &'static str {
        if self.own == Some(player) { IN_WINDOW } else { "" }
    }

    /// A list of players, best first.
    fn players(
        &self,
        columns: &[f32],
        heading: &[&'static str],
        list: impl IntoIterator<Item = (usize, Vec<Cell>)>,
    ) -> Table {
        let mut rows: Vec<(bool, Row)> = Vec::new();
        for (i, (player, cells)) in list.into_iter().enumerate() {
            let own = self.own == Some(player);
            if i < TOP || own {
                let first = [cell(format!("{}{}.", self.mark(player), i + 1)), self.person(player)];
                rows.push((own && i >= TOP, first.into_iter().chain(cells).collect()));
            }
        }
        let own = rows.pop_if(|(further, _)| *further).map(|(_, row)| row);
        let columns: Vec<f32> = [0.1].into_iter().chain(columns.iter().copied()).collect();
        let heading: Vec<_> = ["Rank", "Player"].into_iter().chain(heading.iter().copied()).collect();
        Table { own, ..Table::new(&columns, &heading, rows.into_iter().map(|(_, row)| row).collect()) }
    }

    /// Players by a number, the highest first.
    fn counted(&self, name: &'static str, counts: impl IntoIterator<Item = (usize, usize)>) -> Table {
        let mut counts: Vec<_> = counts.into_iter().filter(|(_, n)| *n > 0).collect();
        counts.sort_by_key(|&(player, n)| (Reverse(n), player));
        let rows = counts.into_iter().map(|(p, n)| (p, vec![self.value(p, n)]));
        self.players(&[0.8, 0.32], &[name], rows)
    }

    fn value(&self, player: usize, value: impl Display) -> Cell {
        cell(format!("{}{value}", self.mark(player)))
    }

    /// A list of tracks of the server.
    fn tracks(
        &self,
        columns: &[f32],
        heading: &[&'static str],
        list: impl IntoIterator<Item = (usize, Vec<Cell>)>,
    ) -> Table {
        let rows =
            list.into_iter().take(TOP).enumerate().map(|(i, (map, cells))| {
                [cell(format!("{}.", i + 1)), self.track(map)].into_iter().chain(cells).collect()
            });
        let columns: Vec<f32> = [0.1].into_iter().chain(columns.iter().copied()).collect();
        let heading: Vec<_> = ["", "Track"].into_iter().chain(heading.iter().copied()).collect();
        Table::new(&columns, &heading, rows.collect())
    }

    // ---- figures ----------------------------------------------------------

    fn any_time(&self) -> Table {
        if self.facts.time.is_empty() { Table::default() } else { Table::one() }
    }

    fn any_finish(&self) -> Table {
        if self.facts.finishes.is_empty() { Table::default() } else { Table::one() }
    }

    fn lately(&self) -> impl Iterator<Item = &Finish> {
        self.facts.finishes.iter().filter(|f| f.at >= self.since)
    }

    fn of_player(&self) -> impl Iterator<Item = &Finish> {
        self.facts.finishes.iter().filter(|f| Some(f.player) == self.who)
    }

    /// The best finish of each player on each track of the server, best first.
    fn boards(&self) -> BTreeMap<usize, Vec<Finish>> {
        let mut best: HashMap<(usize, usize), Finish> = HashMap::new();
        for f in self.facts.finishes.iter().filter(|f| self.here[f.map]) {
            let known = best.entry((f.map, f.player)).or_insert(*f);
            if f.time < known.time {
                *known = *f;
            }
        }
        let mut boards: BTreeMap<usize, Vec<Finish>> = BTreeMap::new();
        for ((map, _), finish) in best {
            boards.entry(map).or_default().push(finish);
        }
        boards.values_mut().for_each(|b| b.sort_by_key(|f| (f.time, f.at, f.player)));
        boards
    }

    /// Give-ups are only known since then.
    fn since_give_ups(&self) -> Option<i64> {
        self.facts.gave_up.iter().map(|g| g.at).min()
    }

    /// Finishes and give ups since both are known, by player or by track.
    fn outcomes(&self, by: fn(usize, usize) -> usize) -> BTreeMap<usize, (usize, usize)> {
        let mut all: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        let Some(since) = self.since_give_ups() else { return all };
        for f in self.facts.finishes.iter().filter(|f| f.at >= since) {
            all.entry(by(f.map, f.player)).or_default().0 += 1;
        }
        for g in &self.facts.gave_up {
            all.entry(by(g.map, g.player)).or_default().1 += 1;
        }
        all
    }

    /// Days on which each player drove or came.
    fn days(&self) -> BTreeMap<usize, BTreeSet<i64>> {
        let mut days: BTreeMap<usize, BTreeSet<i64>> = BTreeMap::new();
        for f in &self.facts.finishes {
            days.entry(f.player).or_default().insert(f.local.div_euclid(DAY));
        }
        for v in &self.facts.visits {
            let last = (v.local + v.left_at - v.joined_at).div_euclid(DAY);
            days.entry(v.player).or_default().extend(v.local.div_euclid(DAY)..=last);
        }
        days
    }

    fn today(&self) -> i64 {
        (self.session.now + self.facts.offset).div_euclid(DAY)
    }

    fn ago(&self, at: i64) -> Cell {
        cell(text::ago(self.session.now - at))
    }

    // ---- one player -------------------------------------------------------

    fn records(&self) -> Table {
        let Some(who) = self.who else { return Table::default() };
        if self.second_side {
            let mut ranks: Vec<_> = self.facts.rpg.iter().filter(|r| r.1 == who && self.here[r.0]).collect();
            ranks.sort_by_key(|r| (r.2, r.0));
            let rows = ranks.into_iter().map(|&(map, _, rank)| (map, vec![cell(rank.to_string())]));
            return self.tracks(&[0.8, 0.32], &["RPG rank"], rows);
        }
        let mut own: Vec<(usize, Finish, u32)> = Vec::new();
        for board in self.boards().values() {
            if let Some(i) = board.iter().position(|f| f.player == who) {
                own.push((i + 1, board[i], board[0].time));
            }
        }
        own.sort_by_key(|(rank, f, _)| (*rank, f.map));
        let rows = own.into_iter().map(|(rank, f, first)| {
            let gap = if rank == 1 { String::new() } else { text::gap(i64::from(f.time) - i64::from(first)) };
            (f.map, vec![cell(rank.to_string()), cell(text::time(f.time)), cell(gap), self.ago(f.at)])
        });
        self.tracks(&[0.42, 0.1, 0.19, 0.19, 0.22], &["Rank", "Time", "To 1st", "Set"], rows)
    }

    fn close_to_first(&self) -> Table {
        let Some(who) = self.who else { return Table::default() };
        let mut own: Vec<(u32, usize, Finish, Finish)> = Vec::new();
        for board in self.boards().values() {
            if let Some(i) = board.iter().position(|f| f.player == who).filter(|&i| i > 0) {
                own.push((board[i].time - board[0].time, i + 1, board[i], board[0]));
            }
        }
        own.sort_by_key(|(gap, _, f, _)| (*gap, f.map));
        let rows = own.into_iter().map(|(gap, rank, f, first)| {
            (f.map, vec![cell(rank.to_string()), cell(text::gap(gap.into())), self.person(first.player)])
        });
        self.tracks(&[0.42, 0.1, 0.2, 0.4], &["Rank", "To 1st", "1st place"], rows)
    }

    fn unfinished(&self) -> Table {
        let mut done: HashSet<usize> = self.of_player().map(|f| f.map).collect();
        done.extend(self.facts.rpg.iter().filter(|r| Some(r.1) == self.who).map(|r| r.0));
        let mine = |t: &&crate::store::facts::TimeOn| {
            Some(t.player) == self.who && t.driving >= 60 && self.here[t.map] && !done.contains(&t.map)
        };
        let mut open: Vec<_> = self.facts.time.iter().filter(mine).collect();
        open.sort_by_key(|t| (Reverse(t.driving), t.map));
        let finished: HashMap<usize, usize> = self.boards().iter().map(|(map, b)| (*map, b.len())).collect();
        let rows = open.into_iter().map(|t| {
            let others = finished.get(&t.map).copied().unwrap_or_default();
            (t.map, vec![cell(text::duration(t.driving)), cell(others.to_string())])
        });
        self.tracks(&[0.6, 0.25, 0.27], &["Driving", "Finished by"], rows)
    }

    fn progress(&self) -> Table {
        let mut maps: BTreeMap<usize, (usize, u32, u32)> = BTreeMap::new();
        for f in self.of_player() {
            let known = maps.entry(f.map).or_insert((0, f.time, f.time));
            *known = (known.0 + 1, known.1, known.2.min(f.time));
        }
        let mut maps: Vec<_> = maps.into_iter().filter(|(_, (_, first, best))| best < first).collect();
        maps.sort_by_key(|&(map, (_, first, best))| (Reverse(first - best), map));
        let rows = maps.into_iter().map(|(map, (count, first, best))| {
            let gained = text::gap(i64::from(best) - i64::from(first));
            (map, vec![cell(count.to_string()), cell(text::time(first)), cell(text::time(best)), cell(gained)])
        });
        self.tracks(&[0.42, 0.13, 0.19, 0.19, 0.19], &["Finishes", "First", "Best", "Gained"], rows)
    }

    fn last_finishes(&self) -> Table {
        let mut finishes: Vec<&Finish> = self.of_player().collect();
        finishes.reverse();
        let rows = finishes.into_iter().map(|f| (f.map, vec![cell(text::time(f.time)), self.ago(f.at)]));
        self.tracks(&[0.62, 0.25, 0.25], &["Time", "When"], rows)
    }

    fn own_give_ups(&self) -> Table {
        let mut maps: BTreeMap<usize, (usize, BTreeMap<usize, usize>)> = BTreeMap::new();
        for g in self.facts.gave_up.iter().filter(|g| Some(g.player) == self.who) {
            let known = maps.entry(g.map).or_default();
            known.0 += 1;
            *known.1.entry(g.after).or_default() += 1;
        }
        let since = self.since_give_ups().unwrap_or_default();
        let mut maps: Vec<_> = maps.into_iter().collect();
        maps.sort_by_key(|(map, (count, _))| (Reverse(*count), *map));
        let rows = maps.into_iter().map(|(map, (count, by_cp))| {
            let most = by_cp.into_iter().max_by_key(|&(cp, n)| (n, Reverse(cp))).map_or(0, |(cp, _)| cp);
            let finishes = self.of_player().filter(|f| f.map == map && f.at >= since).count();
            (map, vec![cell(count.to_string()), cell(finishes.to_string()), cell(format!("CP {most}"))])
        });
        self.tracks(&[0.52, 0.18, 0.18, 0.24], &["Give-ups", "Finishes", "Mostly after"], rows)
    }

    fn days_played(&self) -> Table {
        let Some(who) = self.who else { return Table::default() };
        let Some(days) = self.days().remove(&who) else { return Table::default() };
        let (longest, now) = streaks(&days, self.today());
        let plural = |n: usize| format!("{n} day{}", if n == 1 { "" } else { "s" });
        let mut hours = [0; 24];
        let mut weekdays = [0; 7];
        for f in self.of_player() {
            hours[f.local.rem_euclid(DAY) as usize / 3600] += 1;
        }
        // The first day of all times was a Thursday.
        days.iter().for_each(|day| weekdays[(day + 3).rem_euclid(7) as usize] += 1);
        let most = |counts: &[usize]| {
            counts.iter().enumerate().max_by_key(|&(i, n)| (*n, Reverse(i))).filter(|(_, n)| **n > 0).map(|(i, _)| i)
        };
        let mut rows = vec![
            ("Days played", days.len().to_string()),
            ("First day", days.first().map_or_else(String::new, |d| date(d * DAY))),
            ("Last day", days.last().map_or_else(String::new, |d| date(d * DAY))),
            ("Longest streak", plural(longest)),
            ("Current streak", plural(now)),
        ];
        if let Some(day) = most(&weekdays) {
            rows.push(("Favourite day", WEEKDAYS[day].into()));
        }
        if let Some(hour) = most(&hours) {
            rows.push(("Most finishes at", format!("{hour}:00 to {}:00", hour + 1)));
        }
        let visits = self.facts.visits.iter().filter(|v| v.player == who);
        if let Some(longest) = visits.clone().map(|v| v.left_at - v.joined_at).max() {
            rows.push(("Longest visit", text::duration(longest)));
        }
        Table::values(rows)
    }

    fn rivals(&self) -> Table {
        let Some(who) = self.who else { return Table::default() };
        let mut rivals: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for board in self.boards().values() {
            let Some(own) = board.iter().position(|f| f.player == who) else { continue };
            for (i, f) in board.iter().enumerate().filter(|(i, _)| *i != own) {
                let known = rivals.entry(f.player).or_default();
                if i < own { known.1 += 1 } else { known.0 += 1 }
            }
        }
        let mut rivals: Vec<_> = rivals.into_iter().collect();
        rivals.sort_by_key(|&(player, (won, lost))| (Reverse(won + lost), player));
        let rows = rivals
            .into_iter()
            .map(|(player, (won, lost))| (player, [won + lost, won, lost].map(|n| cell(n.to_string())).to_vec()));
        self.players(&[0.52, 0.2, 0.2, 0.2], &["Tracks", "Ahead", "Behind"], rows)
    }

    // ---- players ----------------------------------------------------------

    fn section_records(&self) -> Table {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        self.facts.sections.iter().for_each(|&(_, player)| *counts.entry(player).or_default() += 1);
        self.counted("Sectors", counts)
    }

    fn most_finishes(&self) -> Table {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        self.lately().for_each(|f| *counts.entry(f.player).or_default() += 1);
        self.counted("Finishes", counts)
    }

    fn most_tracks(&self) -> Table {
        let mut maps: BTreeMap<usize, HashSet<usize>> = BTreeMap::new();
        self.lately().for_each(|f| {
            maps.entry(f.player).or_default().insert(f.map);
        });
        self.counted("Tracks", maps.into_iter().map(|(player, maps)| (player, maps.len())))
    }

    fn most_taken(&self) -> Table {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for f in self.firsts.iter().map(|f| f.finish).filter(|f| f.at >= self.since) {
            *counts.entry(f.player).or_default() += 1;
        }
        self.counted("Times", counts)
    }

    fn most_improved(&self) -> Table {
        let mut best: HashMap<(usize, usize), u32> = HashMap::new();
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for f in &self.facts.finishes {
            let known = best.entry((f.map, f.player)).or_insert(f.time);
            if f.time < *known {
                *known = f.time;
                if f.at >= self.since {
                    *counts.entry(f.player).or_default() += 1;
                }
            }
        }
        self.counted("Times", counts)
    }

    fn success_of_players(&self) -> Table {
        let all = self.outcomes(|_, player| player);
        let mut all: Vec<_> = all.into_iter().filter(|(_, (done, not))| done + not >= ENOUGH_RUNS).collect();
        all.sort_by_key(|&(player, (done, not))| (Reverse(done * 1000 / (done + not)), Reverse(done), player));
        let rows = all.into_iter().map(|(p, (done, not))| {
            (p, vec![self.value(p, percent(done, done + not)), self.value(p, done), self.value(p, not)])
        });
        self.players(&[0.52, 0.2, 0.2, 0.2], &["Success", "Finishes", "Give-ups"], rows)
    }

    fn stubborn(&self) -> Table {
        let mut all: Vec<_> = self.facts.time.iter().filter(|t| t.driving >= 3600).collect();
        all.sort_by_key(|t| (Reverse(t.driving), t.map, t.player));
        let rows = all
            .into_iter()
            .map(|t| (t.player, vec![self.track(t.map), self.value(t.player, text::duration(t.driving))]));
        // The same player may be there many times.
        Table { own: None, ..self.players(&[0.4, 0.5, 0.22], &["Track", "Driving"], rows.take(TOP)) }
    }

    fn regulars(&self) -> Table {
        let today = self.today();
        let mut all: Vec<_> = self
            .days()
            .into_iter()
            .map(|(player, days)| (player, days.len(), streaks(&days, today), days.last().copied().unwrap_or(0)))
            .collect();
        all.sort_by_key(|&(player, days, (longest, _), _)| (Reverse(days), Reverse(longest), player));
        let rows = all.into_iter().map(|(p, days, (longest, now), _)| {
            (p, vec![self.value(p, days), self.value(p, longest), self.value(p, now)])
        });
        self.players(&[0.44, 0.17, 0.27, 0.24], &["Days", "Longest streak", "Current"], rows)
    }

    fn longest_visits(&self) -> Table {
        let length = |v: &Visit| v.left_at - v.joined_at;
        let mut visits: Vec<_> =
            self.facts.visits.iter().filter(|v| v.joined_at >= self.since && length(v) >= 60).collect();
        visits.sort_by_key(|v| (Reverse(length(v)), v.joined_at));
        let rows = visits.into_iter().take(TOP).map(|v| {
            let p = v.player;
            let cells = [text::duration(length(v)), text::duration(v.driving), date(v.local)];
            (p, cells.map(|c| self.value(p, c)).to_vec())
        });
        self.players(&[0.46, 0.22, 0.22, 0.22], &["Stayed", "Driving", "Day"], rows)
    }

    fn voters(&self) -> Table {
        let mut votes: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for &(_, player, score) in &self.facts.ratings {
            let known = votes.entry(player).or_default();
            if score > 0 { known.0 += 1 } else { known.1 += 1 }
        }
        let mut votes: Vec<_> = votes.into_iter().collect();
        votes.sort_by_key(|&(player, (good, bad))| (Reverse(good + bad), player));
        let rows = votes
            .into_iter()
            .map(|(p, (good, bad))| (p, vec![self.value(p, good + bad), self.value(p, good), self.value(p, bad)]));
        self.players(&[0.52, 0.2, 0.2, 0.2], &["Votes", "Good", "Bad"], rows)
    }

    fn last_visits(&self) -> Table {
        let mut all: Vec<_> = self.facts.people.iter().enumerate().filter(|(_, p)| p.last_seen > 0).collect();
        all.sort_by_key(|(_, p)| Reverse(p.last_seen));
        let rows = all.into_iter().map(|(i, p)| {
            let here = self.session.is_present(&p.login);
            (i, vec![if here { cell("Now") } else { self.ago(p.last_seen) }])
        });
        self.players(&[0.72, 0.4], &["Last visit"], rows)
    }

    fn new_players(&self) -> Table {
        let mut all: Vec<_> = self.facts.people.iter().enumerate().filter(|(_, p)| p.first_seen > 0).collect();
        all.sort_by_key(|(_, p)| Reverse(p.first_seen));
        let rows = all.into_iter().map(|(i, p)| (i, vec![self.ago(p.first_seen)]));
        self.players(&[0.72, 0.4], &["First visit"], rows)
    }

    // ---- tracks -----------------------------------------------------------

    fn popular_tracks(&self) -> Table {
        let mut maps: BTreeMap<usize, (usize, HashSet<usize>)> = BTreeMap::new();
        for f in self.lately().filter(|f| self.here[f.map]) {
            let known = maps.entry(f.map).or_default();
            known.0 += 1;
            known.1.insert(f.player);
        }
        let mut maps: Vec<_> = maps.into_iter().map(|(map, (n, players))| (map, n, players.len())).collect();
        maps.sort_by_key(|&(map, n, players)| (Reverse(n), Reverse(players), map));
        let rows =
            maps.into_iter().map(|(map, n, players)| (map, vec![cell(n.to_string()), cell(players.to_string())]));
        self.tracks(&[0.66, 0.23, 0.23], &["Finishes", "Players"], rows)
    }

    fn hardest(&self) -> Table {
        let all = self.outcomes(|map, _| map);
        let enough = |&(map, (done, not)): &(usize, (usize, usize))| self.here[map] && done + not >= ENOUGH_RUNS;
        let mut all: Vec<_> = all.into_iter().filter(enough).collect();
        all.sort_by_key(|&(map, (done, not))| (done * 1000 / (done + not), Reverse(not), map));
        let rows = all.into_iter().map(|(map, (done, not))| {
            (map, vec![cell(percent(done, done + not)), cell(done.to_string()), cell(not.to_string())])
        });
        self.tracks(&[0.52, 0.2, 0.2, 0.2], &["Success", "Finishes", "Give-ups"], rows)
    }

    fn nobody_finished(&self) -> Table {
        let done: HashSet<usize> = self.facts.finishes.iter().map(|f| f.map).collect();
        let mut maps: BTreeMap<usize, (i64, usize)> = BTreeMap::new();
        for t in self.facts.time.iter().filter(|t| t.driving > 0 && self.here[t.map] && !done.contains(&t.map)) {
            let known = maps.entry(t.map).or_default();
            *known = (known.0 + t.driving, known.1 + 1);
        }
        let mut maps: Vec<_> = maps.into_iter().collect();
        maps.sort_by_key(|&(map, (driving, _))| (Reverse(driving), map));
        let rows = maps
            .into_iter()
            .map(|(map, (driving, players))| (map, vec![cell(text::duration(driving)), cell(players.to_string())]));
        self.tracks(&[0.66, 0.23, 0.23], &["Driving", "Players"], rows)
    }

    fn rated(&self) -> Table {
        let mut maps: BTreeMap<usize, (i64, usize)> = BTreeMap::new();
        for &(map, _, score) in self.facts.ratings.iter().filter(|r| self.here[r.0]) {
            let known = maps.entry(map).or_default();
            *known = (known.0 + 50 + 20 * score - 10 * score.signum(), known.1 + 1);
        }
        let mut maps: Vec<_> = maps
            .into_iter()
            .filter(|(_, (_, votes))| *votes >= ENOUGH_VOTES)
            .map(|(map, (sum, votes))| (map, (sum as f64 / votes as f64).round() as i64, votes))
            .collect();
        maps.sort_by_key(|&(map, karma, votes)| (if self.second_side { karma } else { -karma }, Reverse(votes), map));
        let rows =
            maps.into_iter().map(|(map, karma, votes)| (map, vec![cell(format!("{karma}%")), cell(votes.to_string())]));
        self.tracks(&[0.66, 0.23, 0.23], &["Karma", "Votes"], rows)
    }

    fn disputed(&self) -> Table {
        let mut maps: BTreeMap<usize, (usize, HashSet<usize>, usize)> = BTreeMap::new();
        for f in self.firsts.iter().map(|f| f.finish).filter(|f| self.here[f.map]) {
            let known = maps.entry(f.map).or_insert((0, HashSet::new(), f.player));
            if known.2 != f.player {
                known.0 += 1;
            }
            known.1.insert(f.player);
            known.2 = f.player;
        }
        let mut maps: Vec<_> = maps.into_iter().filter(|(_, (changes, ..))| *changes > 0).collect();
        maps.sort_by_key(|(map, (changes, players, _))| (Reverse(*changes), Reverse(players.len()), *map));
        let rows = maps.into_iter().map(|(map, (changes, players, holder))| {
            (map, vec![cell(changes.to_string()), cell(players.len().to_string()), self.person(holder)])
        });
        self.tracks(&[0.42, 0.17, 0.15, 0.38], &["Changes", "Players", "1st place"], rows)
    }

    /// The first place of each track of the server.
    fn holders(&self) -> Vec<Finish> {
        let mut last: BTreeMap<usize, Finish> = BTreeMap::new();
        for f in self.firsts.iter().filter(|f| self.here[f.finish.map]) {
            last.insert(f.finish.map, f.finish);
        }
        last.into_values().collect()
    }

    fn record_age(&self) -> Table {
        let mut holders = self.holders();
        holders.sort_by_key(|f| if self.second_side { -f.at } else { f.at });
        let rows =
            holders.into_iter().map(|f| (f.map, vec![self.person(f.player), cell(text::time(f.time)), self.ago(f.at)]));
        self.tracks(&[0.42, 0.3, 0.19, 0.21], &["Player", "Time", "Set"], rows)
    }

    fn leads(&self) -> Table {
        let mut leads: Vec<_> =
            self.boards().into_values().filter(|b| b.len() > 1).map(|b| (b[1].time - b[0].time, b[0], b[1])).collect();
        leads.sort_by_key(|(lead, first, _)| (i64::from(*lead) * if self.second_side { -1 } else { 1 }, first.map));
        let rows = leads.into_iter().map(|(lead, first, second)| {
            (first.map, vec![self.person(first.player), self.person(second.player), cell(text::time(lead))])
        });
        self.tracks(&[0.36, 0.29, 0.29, 0.18], &["1st", "2nd", "Lead"], rows)
    }

    fn by_stars(&self) -> Table {
        // Times driven here, and those of tmrpg.com.
        let mut done: HashSet<usize> = self.of_player().map(|f| f.map).collect();
        done.extend(self.facts.rpg.iter().filter(|r| Some(r.1) == self.who).map(|r| r.0));
        let mut stars: BTreeMap<i64, (usize, usize, usize)> = BTreeMap::new();
        let rpg = self.facts.rpg.iter().map(|r| r.0);
        let by_anybody: HashSet<usize> = self.facts.finishes.iter().map(|f| f.map).chain(rpg).collect();
        for (map, track) in self.facts.tracks.iter().enumerate().filter(|(map, _)| self.here[*map]) {
            let Some(n) = track.stars else { continue };
            let known = stars.entry(n).or_default();
            known.0 += 1;
            known.1 += usize::from(by_anybody.contains(&map));
            known.2 += usize::from(done.contains(&map));
        }
        let rows = stars.into_iter().map(|(n, (all, some, own))| {
            let share = |n| cell(format!("{n}  ({})", percent(n, all)));
            vec![button(n.to_string(), format!("list stars:{n}")), cell(all.to_string()), share(some), share(own)]
        });
        Table::new(&[0.2, 0.3, 0.36, 0.36], &["Stars", "Tracks", "Finished", "Finished by you"], rows.collect())
    }

    fn authors(&self) -> Table {
        let mut authors: BTreeMap<&str, (usize, i64)> = BTreeMap::new();
        let mut driving: HashMap<usize, i64> = HashMap::new();
        self.facts.time.iter().for_each(|t| *driving.entry(t.map).or_default() += t.driving);
        for (map, track) in self.facts.tracks.iter().enumerate().filter(|(map, _)| self.here[*map]) {
            let known = authors.entry(&track.author).or_default();
            *known = (known.0 + 1, known.1 + driving.get(&map).copied().unwrap_or_default());
        }
        let mut authors: Vec<_> = authors.into_iter().filter(|(name, _)| !name.is_empty()).collect();
        authors.sort_by_key(|&(name, (tracks, driving))| (Reverse(tracks), Reverse(driving), name));
        let rows = authors.into_iter().take(TOP).enumerate().map(|(i, (name, (tracks, driving)))| {
            let list = button(text::colored(name), format!("list author:{name}"));
            vec![cell(format!("{}.", i + 1)), list, cell(tracks.to_string()), cell(text::duration(driving))]
        });
        Table::new(&[0.1, 0.66, 0.2, 0.26], &["", "Author", "Tracks", "Driving"], rows.collect())
    }

    // ---- this track -------------------------------------------------------

    fn history(&self) -> Table {
        let mut firsts: Vec<_> = self.firsts.iter().filter(|f| Some(f.finish.map) == self.map).collect();
        firsts.reverse();
        let rows = firsts.into_iter().map(|First { finish: f, before }| {
            let gained = before.map_or_else(String::new, |b| text::gap(i64::from(f.time) - i64::from(b)));
            vec![cell(date(f.local)), self.person(f.player), cell(text::time(f.time)), cell(gained)]
        });
        Table::new(&[0.25, 0.52, 0.23, 0.22], &["Day", "Player", "Time", "Gained"], rows.collect())
    }

    fn finishes_here(&self) -> Table {
        let mut players: BTreeMap<usize, (usize, u32, i64)> = BTreeMap::new();
        for f in self.facts.finishes.iter().filter(|f| Some(f.map) == self.map) {
            let known = players.entry(f.player).or_insert((0, f.time, f.at));
            *known = (known.0 + 1, known.1.min(f.time), f.at);
        }
        let mut players: Vec<_> = players.into_iter().collect();
        players.sort_by_key(|&(_, (count, best, _))| (Reverse(count), best));
        let rows = players.into_iter().map(|(p, (count, best, last))| {
            (p, vec![self.value(p, count), self.value(p, text::time(best)), self.ago(last)])
        });
        self.players(&[0.46, 0.18, 0.22, 0.26], &["Finishes", "Best", "Last"], rows)
    }

    fn time_here(&self) -> Table {
        let mut all: Vec<_> = self.facts.time.iter().filter(|t| Some(t.map) == self.map).collect();
        all.sort_by_key(|t| (Reverse(t.driving), Reverse(t.watching)));
        let rows = all.into_iter().map(|t| {
            let time = |seconds| self.value(t.player, text::duration(seconds));
            (t.player, vec![time(t.driving), time(t.watching)])
        });
        self.players(&[0.6, 0.26, 0.26], &["Driving", "Spectating"], rows)
    }

    fn own_runs_here(&self) -> Table {
        let mut runs: Vec<&Finish> = self.of_player().filter(|f| Some(f.map) == self.map).collect();
        let Some(best) = runs.iter().map(|f| f.time).min() else { return Table::default() };
        runs.reverse();
        let rows = runs.into_iter().take(TOP).map(|f| {
            let own_best = f.time == best;
            let gap = if own_best { "Best".into() } else { text::gap(i64::from(f.time) - i64::from(best)) };
            let mark = if own_best { IN_WINDOW } else { "" };
            vec![cell(date(f.local)), cell(format!("{mark}{}", text::time(f.time))), cell(format!("{mark}{gap}"))]
        });
        Table::new(&[0.42, 0.4, 0.4], &["Day", "Time", "To your best"], rows.collect())
    }

    fn give_ups_here(&self) -> Table {
        let mut by_cp: BTreeMap<usize, (usize, HashSet<usize>)> = BTreeMap::new();
        for g in self.facts.gave_up.iter().filter(|g| Some(g.map) == self.map) {
            let known = by_cp.entry(g.after).or_default();
            known.0 += 1;
            known.1.insert(g.player);
        }
        let all: usize = by_cp.values().map(|(n, _)| n).sum();
        let mut by_cp: Vec<_> = by_cp.into_iter().collect();
        by_cp.sort_by_key(|(cp, (n, _))| (Reverse(*n), *cp));
        let rows = by_cp.into_iter().map(|(cp, (n, players))| {
            [cp.to_string(), n.to_string(), percent(n, all), players.len().to_string()].map(cell).to_vec()
        });
        Table::new(&[0.3, 0.3, 0.3, 0.32], &["After CP", "Give-ups", "Share", "Players"], rows.collect())
    }

    // ---- server -----------------------------------------------------------

    fn totals(&self) -> Table {
        let f = self.facts;
        let sum = |of: fn(&crate::store::facts::TimeOn) -> i64| text::duration(f.time.iter().map(of).sum());
        let records: HashSet<_> = f.finishes.iter().map(|f| (f.map, f.player)).collect();
        let finished: HashSet<_> = records.iter().map(|r| r.0).filter(|&map| self.here[map]).collect();
        let tracks = self.here.iter().filter(|h| **h).count();
        let all = self.session.wants_all(self.reader);
        let players = f.people.iter().filter(|p| all || p.last_seen > 0).count();
        let mut rows = vec![
            ("Players", players.to_string()),
            ("Tracks", tracks.to_string()),
            ("Tracks finished", format!("{}  ({})", finished.len(), percent(finished.len(), tracks))),
            ("Finishes", f.finishes.len().to_string()),
            ("Local records", records.len().to_string()),
            ("Time driving", sum(|t| t.driving)),
            ("Time spectating", sum(|t| t.watching)),
            ("Votes", f.ratings.len().to_string()),
        ];
        let (visits, before) = (f.visits.len(), f.visits_before.iter().map(|v| v.2).sum::<usize>());
        let since = match (f.visits.first(), before) {
            (Some(first), 0) => format!("  (since {})", date(first.local)),
            // Nobody knows when the others were.
            (Some(first), _) => format!("  ({visits} since {})", date(first.local)),
            (None, _) => String::new(),
        };
        if visits + before > 0 {
            rows.insert(1, ("Visits", format!("{}{since}", visits + before)));
        }
        if let Some(first) = f.finishes.first() {
            rows.push(("First finish", date(first.local)));
        }
        let peaks = peaks(&f.visits);
        if let Some((day, peak)) = peaks.into_iter().max_by_key(|&(day, peak)| (peak, Reverse(day))) {
            rows.push(("Most players at once", format!("{peak}  ({})", date(day * DAY))));
        }
        if let Some(since) = self.since_give_ups() {
            let done = f.finishes.iter().filter(|f| f.at >= since).count();
            let share = percent(done, done + f.gave_up.len());
            rows.push(("Runs finished", format!("{share}  (since {})", date(since + f.offset))));
        }
        Table::values(rows)
    }

    fn by_day(&self) -> Table {
        // A month is known by the number of its first day.
        let first_of = |day: i64| -> i64 {
            let Ok(t) = OffsetDateTime::from_unix_timestamp(day * DAY) else { return day };
            let first = Date::from_calendar_date(t.year(), t.month(), 1);
            first.map_or(day, |d| d.midnight().assume_utc().unix_timestamp() / DAY)
        };
        let months = self.second_side;
        let slot = |local: i64| {
            let day = local.div_euclid(DAY);
            if months { first_of(day) } else { day }
        };
        let mut days: BTreeMap<i64, (HashSet<usize>, usize, usize)> = BTreeMap::new();
        for f in &self.facts.finishes {
            let known = days.entry(slot(f.local)).or_default();
            known.0.insert(f.player);
            known.1 += 1;
        }
        for f in &self.firsts {
            days.entry(slot(f.finish.local)).or_default().2 += 1;
        }
        for v in &self.facts.visits {
            days.entry(slot(v.local)).or_default().0.insert(v.player);
        }
        let rows = days.into_iter().rev().take(TOP).map(|(day, (players, finishes, firsts))| {
            let name = if months { date(day * DAY)[3..].to_owned() } else { date(day * DAY) };
            [name, players.len().to_string(), finishes.to_string(), firsts.to_string()].map(cell).to_vec()
        });
        let heading = [if months { "Month" } else { "Day" }, "Players", "Finishes", "1st places taken"];
        Table::new(&[0.34, 0.26, 0.28, 0.34], &heading, rows.collect())
    }

    fn by_hour(&self) -> Table {
        if self.facts.finishes.is_empty() {
            return Table::default();
        }
        let count = if self.second_side { 7 } else { 24 };
        let mut slots = vec![(0, HashSet::new()); count];
        for f in &self.facts.finishes {
            let (day, second) = (f.local.div_euclid(DAY), f.local.rem_euclid(DAY));
            let slot = if self.second_side { (day + 3).rem_euclid(7) } else { second / 3600 };
            let known: &mut (usize, HashSet<usize>) = &mut slots[slot as usize];
            known.0 += 1;
            known.1.insert(f.player);
        }
        let all = self.facts.finishes.len();
        let rows = slots.into_iter().enumerate().map(|(i, (finishes, players))| {
            let name = if self.second_side { WEEKDAYS[i].to_owned() } else { format!("{i}:00") };
            [name, finishes.to_string(), percent(finishes, all), players.len().to_string()].map(cell).to_vec()
        });
        let heading = [if self.second_side { "Weekday" } else { "Hour" }, "Finishes", "Share", "Players"];
        Table::new(&[0.34, 0.3, 0.28, 0.3], &heading, rows.collect())
    }

    fn latest_firsts(&self) -> Table {
        let rows = self.firsts.iter().rev().filter(|f| self.here[f.finish.map]).map(|First { finish: f, before }| {
            let gained = before.map_or_else(String::new, |b| text::gap(i64::from(f.time) - i64::from(b)));
            (f.map, vec![self.person(f.player), cell(text::time(f.time)), cell(gained), self.ago(f.at)])
        });
        self.tracks(&[0.33, 0.23, 0.16, 0.16, 0.24], &["Player", "Time", "Gained", "When"], rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_on_end() {
        let days = |list: &[i64]| list.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(streaks(&days(&[1, 2, 3, 7, 9, 10]), 10), (3, 2));
        assert_eq!(streaks(&days(&[1, 2, 3]), 4), (3, 3), "today may still come");
        assert_eq!(streaks(&days(&[1, 2, 3]), 5), (3, 0));
        assert_eq!(streaks(&days(&[]), 5), (0, 0));
    }

    #[test]
    fn how_many_at_once() {
        let visit = |joined_at, left_at| Visit {
            server: 0,
            player: 0,
            joined_at,
            left_at,
            local: joined_at,
            driving: 0,
            watching: 0,
        };
        let peaks = peaks(&[visit(0, 100), visit(50, 200), visit(100, 300), visit(DAY, DAY + 5)]);
        assert_eq!(peaks.into_iter().collect::<Vec<_>>(), [(0, 2), (1, 1)]);
    }

    #[test]
    fn dates() {
        assert_eq!(date(1_800_000_000), "15/01/2027");
        assert_eq!(WEEKDAYS[(1_800_000_000_i64 / DAY + 3).rem_euclid(7) as usize], "Friday");
    }
}
