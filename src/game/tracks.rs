//! `/list`: the maps of the server, with filters and an order.
//!
//! Every choice is part of the command, so buttons and typed words do the same:
//! `/list nofin len:15-30 by:karma short`. A map keeps its number for ever.

use super::{
    MapInfo,
    rank::Right,
    session::Session,
    text::{self, color::HIGHLIGHT},
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::store::MapFacts;
use std::{cmp::Reverse, collections::BTreeMap};

const ICON: (&str, &str) = ("Icons128x128_1", "Browse");
/// Lengths in minutes, by author time.
const LENGTHS: [(&str, &str); 6] = [
    ("Under 5 min", "0-5"),
    ("5 to 15 min", "5-15"),
    ("15 to 30 min", "15-30"),
    ("30 to 60 min", "30-60"),
    ("1 h to 2 h", "60-120"),
    ("Over 2 h", "120-"),
];
const KARMAS: [&str; 3] = ["80", "60", "40"];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Order {
    #[default]
    Number,
    Name,
    Author,
    Shortest,
    Longest,
    Karma,
    Easiest,
    Hardest,
    Recent,
    Forgotten,
}

const ORDERS: [(Order, &str, &str); 10] = [
    (Order::Number, "number", "Number"),
    (Order::Name, "name", "Name"),
    (Order::Author, "author", "Author"),
    (Order::Shortest, "shortest", "Shortest first"),
    (Order::Longest, "longest", "Longest first"),
    (Order::Karma, "karma", "Best karma first"),
    (Order::Easiest, "easiest", "Easiest first"),
    (Order::Hardest, "hardest", "Hardest first"),
    (Order::Recent, "recent", "Last played first"),
    (Order::Forgotten, "oldest", "Not played for long"),
];

/// What the player asked for. Empty texts let everything through.
#[derive(Debug, Clone, PartialEq, Default)]
struct Query {
    finished: Option<bool>,
    length: String,
    stars: String,
    karma: String,
    author: String,
    order: Order,
    words: String,
}

impl Query {
    fn read(text: &str) -> Self {
        let mut query = Self::default();
        for word in text.split_whitespace() {
            let word = word.to_lowercase();
            match word.split_once(':') {
                Some(("len", v)) => query.length = v.into(),
                Some(("stars", v)) => query.stars = v.into(),
                Some(("karma", v)) => query.karma = v.into(),
                Some(("author", v)) => query.author = v.into(),
                Some(("by", v)) => {
                    query.order = ORDERS.iter().find(|(_, key, _)| *key == v).map_or(Order::Number, |(o, ..)| *o);
                }
                _ if word == "nofin" => query.finished = Some(false),
                _ if word == "finished" => query.finished = Some(true),
                _ if query.words.is_empty() => query.words = word,
                _ => query.words += &format!(" {word}"),
            }
        }
        query
    }

    /// The command that gives this list again.
    fn command(&self) -> String {
        let mut line = "list".to_owned();
        match self.finished {
            Some(true) => line += " finished",
            Some(false) => line += " nofin",
            None => {}
        }
        for (key, value) in
            [("len", &self.length), ("stars", &self.stars), ("karma", &self.karma), ("author", &self.author)]
        {
            if !value.is_empty() {
                line += &format!(" {key}:{value}");
            }
        }
        if self.order != Order::Number {
            line += &format!(" by:{}", self.order.key());
        }
        if !self.words.is_empty() {
            line += &format!(" {}", self.words);
        }
        line
    }

    fn filtered(&self) -> bool {
        [&self.length, &self.stars, &self.karma, &self.author].iter().any(|v| !v.is_empty())
    }

    fn accepts(&self, map: &MapInfo, facts: &MapFacts, finished: bool) -> bool {
        let minutes = facts.author_time.or(map.author_time).map(|t| t / 60_000);
        let (from, to) = self.length.split_once('-').unwrap_or((&self.length, ""));
        let (from, to) = (from.parse().unwrap_or(0), to.parse().unwrap_or(u32::MAX));
        self.finished.is_none_or(|f| f == finished)
            && (self.length.is_empty() || minutes.is_some_and(|m| (from..to).contains(&m)))
            && self.stars.parse().ok().is_none_or(|n: i64| facts.stars == Some(n))
            && self.karma.parse().ok().is_none_or(|n: i64| facts.karma.is_some_and(|k| k >= n))
            && (self.author.is_empty() || map.author.eq_ignore_ascii_case(&self.author))
            && map.matches(&self.words)
    }
}

impl Order {
    fn key(self) -> &'static str {
        ORDERS.iter().find(|(o, ..)| *o == self).map_or("number", |(_, key, _)| key)
    }

    /// Maps without the value come last.
    fn sort(self, maps: &mut [(&MapInfo, MapFacts)]) {
        fn known<T: Ord>(value: Option<T>) -> (bool, Option<T>) {
            (value.is_none(), value)
        }
        let length = |(m, f): &(&MapInfo, MapFacts)| f.author_time.or(m.author_time);
        maps.sort_by_key(|(_, f)| f.number);
        match self {
            Order::Number => {}
            Order::Name => maps.sort_by_cached_key(|(m, _)| text::searchable(&m.name).trim().to_owned()),
            Order::Author => maps.sort_by_cached_key(|(m, _)| m.author.to_lowercase()),
            Order::Shortest => maps.sort_by_key(|m| known(length(m))),
            Order::Longest => maps.sort_by_key(|m| known(length(m).map(Reverse))),
            Order::Karma => maps.sort_by_key(|(_, f)| known(f.karma.map(Reverse))),
            Order::Easiest => maps.sort_by_key(|(_, f)| known(f.stars)),
            Order::Hardest => maps.sort_by_key(|(_, f)| known(f.stars.map(Reverse))),
            Order::Recent => maps.sort_by_key(|(_, f)| known(f.last_at.map(Reverse))),
            // Never played is the longest time of all.
            Order::Forgotten => maps.sort_by_key(|(_, f)| f.last_at),
        }
    }
}

impl Session {
    /// Saves the maps of the server that are new, and asks for the lengths the
    /// list of the game server leaves out.
    pub(super) fn maps_listed(&mut self, maps: Vec<MapInfo>) {
        let known = self.store.map_facts();
        let mut files = Vec::new();
        for map in &maps {
            let facts = known.get(&map.uid);
            if facts.is_none() {
                self.save(crate::store::Write::Map(map.clone()));
            }
            if map.author_time.or(facts.and_then(|f| f.author_time)).is_none() {
                files.push(map.file.clone());
            }
        }
        self.maps = maps;
        if !files.is_empty() {
            self.act(super::session::Action::ReadMaps { files });
        }
    }

    pub(super) fn track_with_number(&self, number: i64) -> Option<&MapInfo> {
        let uid = self.store.map_uid(number)?;
        self.find_map(&uid)
    }

    pub(super) fn tracks(&mut self, login: &str, arguments: &str) {
        let (step, rest) = super::commands::split(arguments);
        match step {
            "pick:filter" => self.pick_filter(login, &Query::read(rest)),
            "pick:order" => self.pick_order(login, &Query::read(rest)),
            "pick:words" => {
                let query = Query { words: String::new(), ..Query::read(rest) };
                self.help_write(login, "/list: Search".into(), "Words", "short rpg", query.command());
            }
            _ => self.tracks_window(login, &Query::read(arguments)),
        }
    }

    fn tracks_window(&mut self, login: &str, query: &Query) {
        let own = self.store.player_records(login);
        let facts = self.store.map_facts();
        let mut found: Vec<_> = self
            .maps
            .iter()
            .map(|m| (m, facts.get(&m.uid).cloned().unwrap_or_default()))
            .filter(|(m, f)| query.accepts(m, f, own.contains_key(&m.uid)))
            .collect();
        query.order.sort(&mut found);

        // The last column follows the order.
        let column = match query.order {
            Order::Karma => "Karma",
            Order::Easiest | Order::Hardest => "Stars",
            _ if !query.karma.is_empty() => "Karma",
            _ if !query.stars.is_empty() => "Stars",
            _ => "Last played",
        };
        let none = || "--".to_owned();
        let remover = self.can(login, Right::ManageMaps);
        let row = |(m, f): &(&MapInfo, MapFacts)| {
            let last = match column {
                "Karma" => f.karma.map(|k| k.to_string()),
                "Stars" => f.stars.map(|s| s.to_string()),
                _ => f.last_at.map(|at| text::ago(self.now - at)),
            };
            let mut row = vec![
                cell(if f.number > 0 { f.number.to_string() } else { String::new() }),
                button(text::colored(&m.name), format!("juke uid:{}", m.uid)),
                cell(&*m.author),
                cell(f.author_time.or(m.author_time).map_or_else(none, text::time)),
                cell(own.get(&m.uid).map_or_else(none, |(time, _)| text::time(*time))),
                cell(last.unwrap_or_else(none)),
            ];
            if remover {
                row.push(button("Remove", format!("admin remove uid:{}", m.uid)));
            }
            row
        };
        let mut rows: Vec<Row> = found.iter().map(row).collect();
        if rows.is_empty() {
            rows.push(vec![cell("No tracks found!")]);
        }
        let all = Query { order: query.order, ..Query::default() };
        let part = |finished| Query { finished: Some(finished), ..query.clone() }.command();
        let pick = |what: &str| query.command().replacen("list", &format!("list pick:{what}"), 1);
        let tab = |text: &str, command, selected| Tab { text: text.into(), command, selected };
        let tabs = vec![
            tab("All tracks", all.command(), *query == all),
            tab("Not finished", part(false), query.finished == Some(false)),
            tab("Finished", part(true), query.finished == Some(true)),
            tab("Filter", pick("filter"), query.filtered()),
            tab("Sort", pick("order"), query.order != Order::Number),
            tab("Search", pick("words"), !query.words.is_empty()),
        ];
        let columns: &[f32] =
            if remover { &[0.06, 0.3, 0.17, 0.13, 0.13, 0.15, 0.17] } else { &[0.06, 0.4, 0.2, 0.14, 0.14, 0.15] };
        let title = format!("Tracks: {}", found.len());
        let window = OpenWindow::new(title, ICON, columns, rows)
            .wide()
            .heading(&["", "Track", "Author", "Author time", "My best", column])
            .tabs(tabs);
        self.open(login, window);
    }

    fn pick_filter(&mut self, login: &str, query: &Query) {
        let mark = |text: String, on: bool| if on { format!("{HIGHLIGHT}{text}") } else { text };
        let choice = |text: String, on: bool, query: Query| button(mark(text, on), query.command());
        let mut authors: BTreeMap<&str, usize> = BTreeMap::new();
        let mut stars: BTreeMap<i64, usize> = BTreeMap::new();
        let facts = self.store.map_facts();
        for map in &self.maps {
            *authors.entry(&map.author).or_default() += 1;
            if let Some(n) = facts.get(&map.uid).and_then(|f| f.stars) {
                *stars.entry(n).or_default() += 1;
            }
        }
        let mut authors: Vec<_> = authors.into_iter().collect();
        authors.sort_by_key(|&(_, count)| Reverse(count));

        let length = |v: &str| Query { length: v.into(), ..query.clone() };
        let star = |v: &str| Query { stars: v.into(), ..query.clone() };
        let karma = |v: &str| Query { karma: v.into(), ..query.clone() };
        let author = |v: &str| Query { author: v.to_lowercase(), ..query.clone() };
        let mut columns = [
            vec![choice("Any".into(), query.length.is_empty(), length(""))],
            vec![choice("Any".into(), query.stars.is_empty(), star(""))],
            vec![choice("Any".into(), query.karma.is_empty(), karma(""))],
            vec![choice("Any".into(), query.author.is_empty(), author(""))],
        ];
        columns[0].extend(LENGTHS.iter().map(|(text, v)| choice((*text).into(), query.length == *v, length(v))));
        columns[1].extend(stars.keys().map(|n| {
            let v = n.to_string();
            choice(format!("{n} star{}", if *n == 1 { "" } else { "s" }), query.stars == v, star(&v))
        }));
        columns[2].extend(KARMAS.map(|v| choice(format!("{v} or more"), query.karma == v, karma(v))));
        columns[3].extend(
            authors.iter().filter(|(name, _)| !name.is_empty() && !name.contains(char::is_whitespace)).map(
                |(name, count)| choice(format!("{name} ({count})"), query.author == name.to_lowercase(), author(name)),
            ),
        );
        let height = columns.iter().map(Vec::len).max().unwrap_or(0);
        let line = |i: usize| columns.iter().map(|c| c.get(i).cloned().unwrap_or_else(|| cell(""))).collect();
        let rows = (0..height).map(line).collect();
        let window = OpenWindow::new("Filter tracks", ICON, &[0.24, 0.2, 0.22, 0.34], rows)
            .wide()
            .heading(&["Length", "Difficulty", "Karma", "Author"])
            .passing();
        self.open(login, window);
    }

    fn pick_order(&mut self, login: &str, query: &Query) {
        let row = |&(order, _, text): &(Order, &str, &str)| {
            let mark = if order == query.order { HIGHLIGHT } else { "" };
            vec![button(format!("{mark}{text}"), Query { order, ..query.clone() }.command())]
        };
        let rows = ORDERS.iter().map(row).collect();
        self.open(login, OpenWindow::new("Sort tracks", ICON, &[1.0], rows).passing());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_can_be_asked_for_again() {
        for line in ["list", "list nofin len:5-15 stars:2 karma:60 author:bob by:karma short rpg", "list finished"] {
            assert_eq!(Query::read(line.trim_start_matches("list")).command(), line);
        }
        assert_eq!(Query::read("BY:what").order, Order::Number);
    }

    #[test]
    fn unknown_values_come_last() {
        let map = MapInfo::default();
        let with = |number, author_time| (&map, MapFacts { number, author_time, ..MapFacts::default() });
        let mut maps = [with(1, None), with(2, Some(5)), with(3, Some(9))];
        let numbers = |maps: &[(&MapInfo, MapFacts)]| maps.iter().map(|(_, f)| f.number).collect::<Vec<_>>();
        Order::Longest.sort(&mut maps);
        assert_eq!(numbers(&maps), [3, 2, 1]);
        Order::Shortest.sort(&mut maps);
        assert_eq!(numbers(&maps), [2, 3, 1]);
    }
}
