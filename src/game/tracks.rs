//! `/list`: the maps of the server, with filters and an order.
//!
//! Every choice is part of the command, so buttons and typed words do the same:
//! `/list nofin len:15-30 by:karma short`. The number of a
//! map is its place among all those of the server, whatever the filter and the order.

use super::{
    MapInfo, Remote,
    cleared::Clearing,
    rank::Right,
    session::Session,
    text,
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::store::{MapFacts, Write};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
};

/// The numbers of the maps in `/list`: their UIDs, one per line.
const MAP_ORDER: &str = "map order";
const ICON: (&str, &str) = ("Icons128x128_1", "Browse");
/// What is chosen now.
const CHOSEN: &str = "$ff0";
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

/// How far the player got on a map.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Progress {
    Finished,
    /// Without a time, those never played included.
    NotFinished,
    /// Never drove on it.
    NeverPlayed,
    /// Without a time on tmrpg.com close enough to the record.
    NotCleared,
}

const PROGRESS: [(Progress, &str, &str); 4] = [
    (Progress::Finished, "finished", "Finished"),
    (Progress::NotFinished, "nofin", "Not finished"),
    (Progress::NeverPlayed, "new", "Never played"),
    (Progress::NotCleared, "notcleared", "Not cleared"),
];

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
    WorstRpg,
    BestRpg,
    WorstLocal,
    BestLocal,
}

const ORDERS: [(Order, &str, &str); 14] = [
    (Order::Number, "number", "Number"),
    (Order::Name, "name", "Name"),
    (Order::Author, "author", "Author"),
    (Order::Shortest, "shortest", "Shortest first"),
    (Order::Longest, "longest", "Longest first"),
    (Order::Karma, "karma", "Best karma first"),
    (Order::Easiest, "easiest", "Fewest stars first"),
    (Order::Hardest, "hardest", "Most stars first"),
    (Order::Recent, "recent", "Last played first"),
    (Order::Forgotten, "oldest", "Longest unplayed first"),
    (Order::WorstRpg, "worst", "Worst RPG rank first"),
    (Order::BestRpg, "best", "Best RPG rank first"),
    (Order::WorstLocal, "worstlocal", "Worst local rank first"),
    (Order::BestLocal, "bestlocal", "Best local rank first"),
];

/// Its number in the list, the map, and what the database knows of it.
type Track<'a> = (usize, &'a MapInfo, MapFacts);

/// The player's ranks, by map UID.
struct Ranks {
    rpg: HashMap<String, usize>,
    local: HashMap<String, usize>,
}

/// What the player asked for. Empty texts let everything through.
#[derive(Debug, Clone, PartialEq, Default)]
struct Query {
    progress: Option<Progress>,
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
        // As in XAseco: `/list worst`.
        if let Some((order, ..)) =
            ORDERS.iter().find(|(_, key, _)| ["best", "worst"].contains(key) && text.trim().eq_ignore_ascii_case(key))
        {
            return Self { order: *order, ..query };
        }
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
                None if PROGRESS.iter().any(|(_, key, _)| *key == word) => {
                    query.progress = PROGRESS.iter().find(|(_, key, _)| *key == word).map(|(p, ..)| *p);
                }
                _ if query.words.is_empty() => query.words = word,
                _ => query.words += &format!(" {word}"),
            }
        }
        query
    }

    /// The command that gives this list again.
    fn command(&self) -> String {
        let mut line = "list".to_owned();
        if let Some((_, key, _)) = self.progress.and_then(|p| PROGRESS.iter().find(|(o, ..)| *o == p)) {
            line += &format!(" {key}");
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

    /// Every choice made, with the list without it.
    fn choices(&self) -> Vec<(String, Self)> {
        let mut choices = Vec::new();
        // The others have their own buttons.
        if self.progress == Some(Progress::NeverPlayed) {
            let text = PROGRESS.iter().find(|(p, ..)| *p == Progress::NeverPlayed).map_or("", |(.., text)| text);
            choices.push((text.to_owned(), Self { progress: None, ..self.clone() }));
        }
        if !self.length.is_empty() {
            let known = LENGTHS.iter().find(|(_, v)| *v == self.length).map(|(text, _)| (*text).to_owned());
            let text = known.unwrap_or_else(|| format!("{} min", self.length));
            choices.push((text, Self { length: String::new(), ..self.clone() }));
        }
        if !self.stars.is_empty() {
            choices.push((format!("Stars: {}", self.stars), Self { stars: String::new(), ..self.clone() }));
        }
        if !self.karma.is_empty() {
            choices.push((format!("Karma {}+", self.karma), Self { karma: String::new(), ..self.clone() }));
        }
        if !self.author.is_empty() {
            choices.push((format!("By {}", self.author), Self { author: String::new(), ..self.clone() }));
        }
        if !self.words.is_empty() {
            choices.push((format!("\"{}\"", self.words), Self { words: String::new(), ..self.clone() }));
        }
        if self.order != Order::Number {
            let text = ORDERS.iter().find(|(o, ..)| *o == self.order).map_or("", |(.., text)| text);
            choices.push((format!("Sort: {text}"), Self { order: Order::Number, ..self.clone() }));
        }
        choices
    }

    fn accepts(&self, map: &MapInfo, facts: &MapFacts, finished: bool, driven: bool) -> bool {
        let minutes = facts.author_time.or(map.author_time).map(|t| t / 60_000);
        let (from, to) = self.length.split_once('-').unwrap_or((&self.length, ""));
        let (from, to) = (from.parse().unwrap_or(0), to.parse().unwrap_or(u32::MAX));
        let progress = match self.progress {
            None => true,
            Some(Progress::Finished) => finished,
            Some(Progress::NotFinished) => !finished,
            Some(Progress::NeverPlayed) => !finished && !driven,
            // `tracks_window` knows which ones.
            Some(Progress::NotCleared) => true,
        };
        progress
            && (self.length.is_empty() || minutes.is_some_and(|m| (from..to).contains(&m)))
            && self.stars.parse().ok().is_none_or(|n: i64| facts.stars == Some(n))
            && self.karma.parse().ok().is_none_or(|n: i64| facts.karma.is_some_and(|k| k >= n))
            && (self.author.is_empty() || map.author.eq_ignore_ascii_case(&self.author))
            && map.matches(&self.words)
    }
}

/// A name that fits in a command.
fn one_word(name: &str) -> bool {
    !name.is_empty() && !name.contains(char::is_whitespace)
}

impl Order {
    fn key(self) -> &'static str {
        ORDERS.iter().find(|(o, ..)| *o == self).map_or("number", |(_, key, _)| key)
    }

    /// Maps without the value come last, and equal ones stay by number.
    fn sort(self, maps: &mut [Track], ranks: &Ranks) {
        fn known<T: Ord>(value: Option<T>) -> (bool, Option<T>) {
            (value.is_none(), value)
        }
        let length = |(_, m, f): &Track| f.author_time.or(m.author_time);
        match self {
            Order::Number => {}
            Order::Name => maps.sort_by_cached_key(|(_, m, _)| text::searchable(&m.name).trim().to_owned()),
            Order::Author => maps.sort_by_cached_key(|(_, m, _)| m.author.to_lowercase()),
            Order::Shortest => maps.sort_by_key(|m| known(length(m))),
            Order::Longest => maps.sort_by_key(|m| known(length(m).map(Reverse))),
            Order::Karma => maps.sort_by_key(|(_, _, f)| known(f.karma.map(Reverse))),
            Order::Easiest => maps.sort_by_key(|(_, _, f)| known(f.stars)),
            Order::Hardest => maps.sort_by_key(|(_, _, f)| known(f.stars.map(Reverse))),
            Order::Recent => maps.sort_by_key(|(_, _, f)| known(f.last_at.map(Reverse))),
            // Never played is the longest time of all.
            Order::Forgotten => maps.sort_by_key(|(_, _, f)| f.last_at),
            // Those tmrpg.com was not asked about come after those without a record.
            Order::WorstRpg => maps.sort_by_key(|(_, m, f)| (known(ranks.rpg.get(&m.uid).map(Reverse)), !f.rpg_read)),
            Order::BestRpg => maps.sort_by_key(|(_, m, f)| (known(ranks.rpg.get(&m.uid)), !f.rpg_read)),
            Order::WorstLocal => maps.sort_by_key(|(_, m, _)| known(ranks.local.get(&m.uid).map(Reverse))),
            Order::BestLocal => maps.sort_by_key(|(_, m, _)| known(ranks.local.get(&m.uid))),
        }
    }
}

impl Session {
    /// Saves the maps of the server that are new, and asks for the lengths the
    /// list of the game server leaves out.
    /// Most stars first. The game server moves a map in its list each time one is
    /// chosen, but the numbers of `/list` only change when a map comes or goes, or
    /// when its stars do.
    fn in_order(&mut self, mut maps: Vec<MapInfo>, known: &HashMap<String, MapFacts>) -> Vec<MapInfo> {
        let before = self.store.setting(&self.settings.key, MAP_ORDER).unwrap_or_default();
        let places: HashMap<&str, usize> = before.lines().zip(0..).collect();
        // Among those with as many stars, new ones come last, as the game server gives them.
        maps.sort_by_key(|m| {
            let stars = known.get(&m.uid).and_then(|f| f.stars).unwrap_or(-1);
            (Reverse(stars), places.get(m.uid.as_str()).copied().unwrap_or(usize::MAX))
        });
        let order = maps.iter().map(|m| m.uid.as_str()).collect::<Vec<_>>().join("\n");
        if order != before && !maps.is_empty() {
            self.save(Write::Setting { server: self.settings.key.clone(), name: MAP_ORDER.into(), value: order });
        }
        maps
    }

    pub(super) fn maps_listed(&mut self, maps: Vec<MapInfo>) {
        let known = self.store.map_facts();
        let mut files = Vec::new();
        for map in &maps {
            let facts = known.get(&map.uid);
            if facts.is_none() {
                self.save(Write::Map(map.clone()));
            }
            if map.author_time.or(facts.and_then(|f| f.author_time)).is_none() {
                files.push(map.file.clone());
            }
        }
        let unnumbered = |m: &&MapInfo| known.get(&m.uid).is_none_or(|f| !f.numbered);
        let numbers = maps.iter().filter(unnumbered).filter_map(|m| Some((m.uid.clone(), number_of(&m.file)?)));
        let numbers: Vec<(String, i64)> = numbers.collect();
        if !numbers.is_empty() {
            self.save(Write::TmxNumbers(numbers));
        }
        self.maps = self.in_order(maps, &known);
        self.tell_maps();
        if !files.is_empty() {
            self.act(super::events::Action::ReadMaps { files });
        }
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

    /// Tracks with this name, or with these words in it.
    pub(super) fn named(&self, words: &str) -> Vec<MapInfo> {
        let words = text::searchable(words);
        let name = |m: &MapInfo| text::searchable(&m.name).trim().to_owned();
        let exact: Vec<MapInfo> = self.maps.iter().filter(|m| name(m) == words).cloned().collect();
        if !exact.is_empty() {
            return exact;
        }
        let holds = |m: &&MapInfo| words.split_whitespace().all(|w| name(m).contains(w));
        self.maps.iter().filter(holds).cloned().collect()
    }

    /// The list of tracks with these words, if any.
    pub(super) fn search(&mut self, login: &str, words: &str) -> bool {
        let found = self.maps.iter().any(|m| m.matches(words));
        if found {
            self.tracks_window(login, &Query { words: words.to_lowercase(), ..Query::default() });
        }
        found
    }

    fn tracks_window(&mut self, login: &str, query: &Query) {
        let finished = self.store.player_records(login);
        let mut driven = self.store.maps_driven(login);
        if self.players.get(login).is_some_and(|p| !p.spectator) {
            driven.insert(self.map.uid.clone());
        }
        let mut rpg = self.store.rpg_ranks(login);
        let mut facts = self.store.map_facts();
        // The map being played may have changed since it was saved.
        if let Some(board) = self.board(Remote::Rpg) {
            match self.own(board, login) {
                Some((rank, _)) => rpg.insert(self.map.uid.clone(), rank),
                None => rpg.remove(&self.map.uid),
            };
            facts.entry(self.map.uid.clone()).or_default().rpg_read = true;
        }
        // Whoever has a place on tmrpg.com finished the track, wherever that was.
        let done = |uid: &String| finished.contains_key(uid) || rpg.contains_key(uid);
        let done: HashSet<String> = self.maps.iter().map(|m| m.uid.clone()).filter(done).collect();
        let local = finished.iter().map(|(uid, &(_, rank))| (uid.clone(), rank as usize)).collect();
        let ranks = Ranks { rpg, local };
        let mut found: Vec<Track> = self
            .maps
            .iter()
            .zip(1..)
            .map(|(m, number)| (number, m, facts.get(&m.uid).cloned().unwrap_or_default()))
            .filter(|(_, m, f)| query.accepts(m, f, done.contains(&m.uid), driven.contains(&m.uid)))
            .collect();
        query.order.sort(&mut found, &ranks);
        if query.progress == Some(Progress::NotCleared) {
            let window = self.not_cleared(login, query, &found);
            return self.open(login, window);
        }
        let of_local = matches!(query.order, Order::WorstLocal | Order::BestLocal);
        let place = |map: &MapInfo, facts: &MapFacts| {
            let ranks = if of_local { &ranks.local } else { &ranks.rpg };
            match ranks.get(&map.uid) {
                Some(rank) => rank.to_string(),
                None if of_local || facts.rpg_read => "--".into(),
                None => "Not loaded".into(),
            }
        };

        let remover = self.can(login, Right::ManageMaps);
        let row = |(number, m, facts): &Track| {
            let mut row = vec![
                cell(number.to_string()),
                button(text::colored(&m.name), format!("juke uid:{}", m.uid)),
                if one_word(&m.author) {
                    button(&*m.author, Query { author: m.author.to_lowercase(), ..query.clone() }.command())
                } else {
                    cell(&*m.author)
                },
                cell(facts.stars.map_or_else(|| "--".to_owned(), |n| n.to_string())),
                cell(place(m, facts)),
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
        let columns: &[f32] =
            if remover { &[0.07, 0.45, 0.28, 0.1, 0.17, 0.2] } else { &[0.07, 0.56, 0.34, 0.1, 0.19] };
        let title = format!("Tracks: {}", found.len());
        let rank = if of_local { "Local rank" } else { "RPG rank" };
        let window =
            OpenWindow::new(title, ICON, columns, rows).wide().heading(&["", "Track", "Author", "Stars", rank]);
        self.open(login, self.with_choices(window, query));
    }

    /// The buttons above the list.
    fn with_choices(&self, window: OpenWindow, query: &Query) -> OpenWindow {
        let pick = |what: &str| query.command().replacen("list", &format!("list pick:{what}"), 1);
        let tab = |text: &str, command, selected| Tab { text: text.into(), command, selected };
        let progress =
            |text, wanted| tab(text, Query { progress: wanted, ..query.clone() }.command(), query.progress == wanted);
        let mut shown = vec![
            progress("All", None),
            progress("Not finished", Some(Progress::NotFinished)),
            progress("Finished", Some(Progress::Finished)),
        ];
        if self.settings.rpg {
            shown.push(progress("Not cleared", Some(Progress::NotCleared)));
        }
        let narrow = [("Filter", "filter"), ("Sort", "order"), ("Search", "words")];
        let narrow = narrow.map(|(text, what)| tab(text, pick(what), false)).to_vec();
        let chosen: Vec<Tab> = query
            .choices()
            .into_iter()
            .map(|(text, without)| tab(&format!("{CHOSEN}{text}  $f44x"), without.command(), false))
            .collect();
        let clear = if chosen.is_empty() { vec![] } else { vec![tab("Clear all", "list".into(), false)] };
        window.tabs(shown).actions(narrow).below(chosen).below(clear)
    }

    /// `/list notcleared`: the time to beat on each track, those almost there first.
    fn not_cleared(&self, login: &str, query: &Query, found: &[Track]) -> OpenWindow {
        let clearings = self.clearings(login);
        let count = |wanted| clearings.values().filter(|c| c.cleared == wanted).count();
        let (cleared, unknown) = (count(Some(true)), count(None));
        let mut left: Vec<(&Track, Clearing)> = found
            .iter()
            .filter_map(|track| Some((track, *clearings.get(&track.1.uid)?)))
            .filter(|(_, c)| c.cleared == Some(false))
            .collect();
        if query.order == Order::Number {
            left.sort_by(|(_, a), (_, b)| b.percent.unwrap_or(0.0).total_cmp(&a.percent.unwrap_or(0.0)));
        }
        let time = |time: Option<u32>| time.map_or_else(|| "--".to_owned(), text::time);
        let row = |((number, m, facts), c): &(&Track, Clearing)| {
            vec![
                cell(number.to_string()),
                button(text::colored(&m.name), format!("juke uid:{}", m.uid)),
                cell(facts.stars.map_or_else(|| "--".to_owned(), |n| n.to_string())),
                // Not rounded up to what clears the track.
                cell(c.percent.map_or_else(|| "--".to_owned(), |p| format!("{:.1}%", (p * 10.0).floor() / 10.0))),
                cell(time(c.own)),
                cell(time(c.target)),
            ]
        };
        let mut rows: Vec<Row> = left.iter().map(row).collect();
        if rows.is_empty() {
            rows.push(vec![cell("No tracks found!")]);
        }
        let unknown = if unknown > 0 { format!(", {unknown} not loaded") } else { String::new() };
        let title = format!("Not cleared: {} ({cleared}/{} cleared{unknown})", left.len(), clearings.len());
        let window = OpenWindow::new(title, ICON, &[0.07, 0.5, 0.1, 0.16, 0.16, 0.17], rows)
            .wide()
            .heading(&["", "Track", "Stars", "% of WR", "PB", "To beat"]);
        let about = Tab { text: "What is a cleared track?".into(), command: "cleared".into(), selected: false };
        self.with_choices(window.below(vec![about]), query)
    }

    fn pick_filter(&mut self, login: &str, query: &Query) {
        let choice = |text: &str, on: bool, query: Query| {
            button(if on { format!("{CHOSEN}{text}") } else { text.to_owned() }, query.command())
        };
        let mut authors: BTreeMap<&str, usize> = BTreeMap::new();
        let mut known_stars: BTreeSet<i64> = BTreeSet::new();
        let facts = self.store.map_facts();
        for map in &self.maps {
            *authors.entry(&map.author).or_default() += 1;
            known_stars.extend(facts.get(&map.uid).and_then(|f| f.stars));
        }
        let mut authors: Vec<_> = authors.into_iter().filter(|(name, _)| one_word(name)).collect();
        authors.sort_by_key(|&(_, count)| Reverse(count));

        let progress = |progress| Query { progress, ..query.clone() };
        let length = |v: &str| Query { length: v.into(), ..query.clone() };
        let star = |v: &str| Query { stars: v.into(), ..query.clone() };
        let karma = |v: &str| Query { karma: v.into(), ..query.clone() };
        let author = |v: &str| Query { author: v.to_lowercase(), ..query.clone() };
        let mut columns = [
            vec![choice("Any", query.progress.is_none(), progress(None))],
            vec![choice("Any", query.length.is_empty(), length(""))],
            vec![choice("Any", query.stars.is_empty(), star(""))],
            vec![choice("Any", query.karma.is_empty(), karma(""))],
            vec![choice("Any", query.author.is_empty(), author(""))],
        ];
        let played = PROGRESS.iter().filter(|(p, ..)| self.settings.rpg || *p != Progress::NotCleared);
        columns[0].extend(played.map(|&(p, _, text)| choice(text, query.progress == Some(p), progress(Some(p)))));
        columns[1].extend(LENGTHS.map(|(text, v)| choice(text, query.length == v, length(v))));
        columns[2].extend(known_stars.iter().map(|n| {
            let v = n.to_string();
            choice(&v, query.stars == v, star(&v))
        }));
        columns[3].extend(KARMAS.map(|v| choice(&format!("{v} or more"), query.karma == v, karma(v))));
        columns[4].extend(authors.iter().map(|(name, count)| {
            choice(&format!("{name} ({count})"), query.author == name.to_lowercase(), author(name))
        }));
        let height = columns.iter().map(Vec::len).max().unwrap_or(0);
        let line = |i: usize| columns.iter().map(|c| c.get(i).cloned().unwrap_or_else(|| cell(""))).collect();
        let rows = (0..height).map(line).collect();
        let window = OpenWindow::new("Filter tracks", ICON, &[0.2, 0.2, 0.15, 0.18, 0.27], rows)
            .wide()
            .heading(&["Played", "Length", "Stars", "Karma", "Author"])
            .passing();
        self.open(login, window);
    }

    fn pick_order(&mut self, login: &str, query: &Query) {
        let row = |&(order, _, text): &(Order, &str, &str)| {
            let mark = if order == query.order { CHOSEN } else { "" };
            vec![button(format!("{mark}{text}"), Query { order, ..query.clone() }.command())]
        };
        let rows = ORDERS.iter().map(row).collect();
        self.open(login, OpenWindow::new("Sort tracks", ICON, &[1.0], rows).passing());
    }
}

/// The number on TMX at the start of a file, as in `7017614 - Name.Challenge.Gbx`.
/// Shorter ones only put the files in order.
fn number_of(file: &str) -> Option<i64> {
    let (number, _) = file.rsplit(['/', '\\']).next()?.split_once(" - ")?;
    (number.len() >= 5 && number.bytes().all(|b| b.is_ascii_digit())).then(|| number.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_may_start_with_their_number() {
        assert_eq!(number_of("Challenges\\RPG\\7017614 - A - b.Challenge.Gbx"), Some(7017614));
        for file in ["Challenges/017 - A.Challenge.Gbx", "12345.Gbx", "a12345 - b.Gbx"] {
            assert_eq!(number_of(file), None);
        }
    }

    #[test]
    fn a_list_can_be_asked_for_again() {
        for line in [
            "list",
            "list nofin len:5-15 stars:2 karma:60 author:bob by:karma short rpg",
            "list finished",
            "list new by:shortest",
        ] {
            assert_eq!(Query::read(line.trim_start_matches("list")).command(), line);
        }
        assert_eq!(Query::read("worst").order, Order::WorstRpg);
        assert_eq!(Query::read("worst day").words, "worst day");
        assert_eq!(Query::read("BY:what").order, Order::Number);
    }

    #[test]
    fn unknown_values_come_last() {
        let map = MapInfo::default();
        let with = |number, author_time| (number, &map, MapFacts { author_time, ..MapFacts::default() });
        let mut maps = [with(1, None), with(2, Some(5)), with(3, Some(9))];
        let numbers = |maps: &[Track]| maps.iter().map(|(number, ..)| *number).collect::<Vec<_>>();
        let ranks = Ranks { rpg: HashMap::new(), local: HashMap::new() };
        Order::Longest.sort(&mut maps, &ranks);
        assert_eq!(numbers(&maps), [3, 2, 1]);
        Order::Shortest.sort(&mut maps, &ranks);
        assert_eq!(numbers(&maps), [2, 3, 1]);
    }
}
