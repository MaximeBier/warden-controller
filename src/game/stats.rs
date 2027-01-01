//! Who plays most, who holds the best records, and which tracks are played.

use super::{
    Session,
    driving::LOCAL_TOP,
    events::Action,
    stat_pages::{self, Look, PAGES, Page},
    text::{self, color::IN_WINDOW},
    windows::{Cell, OpenWindow, Row, Tab, button, cell},
};
use crate::store::{ActivePlayer, Facts, Placing, Played, SiteRank, Spent};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::Arc,
};

const ICON: crate::ui::Icon = ("Icons128x128_1", "Statistics");
/// Lines of a list, as in XAseco.
pub(super) const TOP: usize = 100;
/// The menu is wide enough for all its pages at once.
const MENU_WIDTH: f32 = 1.5;
/// What the statistics are made of is read again after this long, when somebody looks at them.
const FACTS_AGE: i64 = 60;
const PERIODS: [(&str, i64); 3] = [("7 days", 7), ("30 days", 30), ("All", 0)];

/// `/stats page:finishes in:7 for:bob second`
#[derive(Debug, Clone, PartialEq, Default)]
struct Query {
    page: String,
    /// Only the last days, or everything.
    days: i64,
    /// Another player than the one who reads.
    who: String,
    second: bool,
}

impl Query {
    fn read(text: &str) -> Self {
        let mut query = Self::default();
        for word in text.split_whitespace() {
            match word.split_once(':') {
                Some(("page", v)) => query.page = v.into(),
                Some(("in", v)) => query.days = v.parse().unwrap_or(0),
                Some(("for", v)) => query.who = v.into(),
                _ => query.second |= word == "second",
            }
        }
        query
    }

    fn command(&self) -> String {
        let mut line = format!("stats page:{}", self.page);
        if self.days > 0 {
            line += &format!(" in:{}", self.days);
        }
        if !self.who.is_empty() {
            line += &format!(" for:{}", self.who);
        }
        if self.second {
            line += " second";
        }
        line
    }
}

/// Records of one player on the tracks of the server.
#[derive(Default)]
pub(super) struct Placings {
    pub login: String,
    pub nickname: String,
    /// First, second and third places.
    pub medals: [usize; 3],
    pub ranked: usize,
    /// All ranks together.
    pub ranks: usize,
}

impl Placings {
    /// Of the ranks.
    pub fn average(&self) -> f64 {
        self.ranks as f64 / self.ranked as f64
    }
}

/// Of some who came before Warden, no visit is known.
fn visits_text(count: Option<&usize>) -> String {
    count.map_or_else(|| "-".into(), usize::to_string)
}

impl Session {
    /// Asks for what the statistics are made of, unless that was just done.
    pub(super) fn read_facts(&mut self) {
        if self.now - self.facts_asked >= FACTS_AGE {
            self.facts_asked = self.now;
            self.act(Action::ReadFacts(self.settings.section_limits.clone()));
        }
    }

    /// `/stats`: every page, or one of them, or a player.
    pub(super) fn stats(&mut self, login: &str, arguments: &str) {
        match arguments {
            "" => self.stats_menu(login),
            "here" | "all" => {
                if let Some(player) = self.players.get_mut(login) {
                    player.all_stats = arguments == "all";
                }
                self.stats_menu(login);
            }
            page if page.starts_with("page:") => self.stats_page(login, &Query::read(page)),
            who => self.player_stats(login, who),
        }
    }

    pub(super) fn known_facts(&mut self, login: &str) -> Option<Arc<Facts>> {
        self.read_facts();
        if self.facts.is_none() {
            self.tell(login, "The statistics are not ready yet!");
        }
        self.scoped_facts(login)
    }

    /// Only the tracks of this server, unless the player wants all of them.
    fn scoped_facts(&self, login: &str) -> Option<Arc<Facts>> {
        if self.wants_all(login) { self.facts.clone() } else { self.facts_here.clone() }
    }

    pub(super) fn facts_read(&mut self, facts: Arc<Facts>) {
        let here: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        self.facts_here = Some(Arc::new(facts.only(&here, &self.settings.key)));
        self.facts = Some(facts);
    }

    pub(super) fn wants_all(&self, login: &str) -> bool {
        self.players.get(login).is_some_and(|p| p.all_stats)
    }

    /// Whose tracks the statistics count, for the database.
    fn stats_server(&self, login: &str) -> Option<&str> {
        (!self.wants_all(login)).then_some(self.settings.key.as_str())
    }

    fn page_command(page: &Page, reader: &str, who: &str) -> String {
        match page.command {
            Some("stats me") => format!("stats {who}"),
            Some("played") if who != reader => format!("played {who}"),
            Some(command) => command.into(),
            None => {
                let who = if who == reader { "" } else { who };
                Query { page: page.key.into(), who: who.into(), ..Query::default() }.command()
            }
        }
    }

    fn stats_menu(&mut self, login: &str) {
        let Some(facts) = self.known_facts(login) else { return };
        let look = Look::new(self, &facts, login, login);
        let mut columns: Vec<(&str, Vec<Cell>)> = Vec::new();
        for (group, pages) in &PAGES {
            let there = pages.iter().filter(|p| !(p.make)(&look).rows.is_empty());
            let buttons: Vec<Cell> = there.map(|p| button(p.name, Self::page_command(p, login, login))).collect();
            match columns.last_mut().filter(|_| *group == "Server") {
                _ if buttons.is_empty() => {}
                // Two short groups share a column.
                Some((_, cells)) => {
                    cells.extend([cell(""), cell(format!("$ff0{group}"))]);
                    cells.extend(buttons);
                }
                None => columns.push((group, buttons)),
            }
        }
        let height = columns.iter().map(|(_, cells)| cells.len()).max().unwrap_or_default();
        let row = |i: usize| -> Row {
            columns.iter().map(|(_, cells)| cells.get(i).cloned().unwrap_or_else(|| cell(""))).collect()
        };
        let rows: Vec<Row> = (0..height).map(row).collect();
        let heading: Vec<String> = columns.iter().map(|(group, _)| format!("$ff0{group}")).collect();
        let heading: Vec<&str> = heading.iter().map(String::as_str).collect();
        let window = OpenWindow::new("Statistics", ICON, &vec![1.0; columns.len()], rows)
            .width(MENU_WIDTH)
            .rows_per_page(height.max(1))
            .heading(&heading)
            .tabs(vec![
                Tab { text: "This server".into(), command: "stats here".into(), selected: !self.wants_all(login) },
                Tab { text: "All servers".into(), command: "stats all".into(), selected: self.wants_all(login) },
            ]);
        self.open(login, window);
    }

    fn stats_page(&mut self, login: &str, query: &Query) {
        let Some(page) = stat_pages::find(&query.page).filter(|p| p.command.is_none()) else {
            return self.stats_menu(login);
        };
        let Some(facts) = self.known_facts(login) else { return };
        let who = if query.who.is_empty() { login } else { &query.who };
        let mut look = Look::new(self, &facts, login, who);
        look.since = if query.days > 0 { self.now - query.days * 86_400 } else { 0 };
        look.second_side = query.second;
        let table = (page.make)(&look);
        tracing::debug!("{login} reads the statistics: {query:?}, {} rows", table.rows.len());
        if table.rows.is_empty() && query.days == 0 && !query.second {
            return self.tell(login, "No statistics here yet!");
        }
        let tab = |text: &str, query: Query, selected| Tab { text: text.into(), command: query.command(), selected };
        let sides = page.sides.filter(|_| self.settings.rpg || page.key != "records");
        let sides = sides.into_iter().flat_map(|names| names.into_iter().zip([false, true]));
        let sides = sides.map(|(name, second)| tab(name, Query { second, ..query.clone() }, second == query.second));
        let periods = PERIODS.iter().filter(|_| page.periods);
        let periods = periods.map(|&(name, days)| tab(name, Query { days, ..query.clone() }, days == query.days));
        let title =
            if page.personal { format!("{} of {}", page.title, self.plain_name(who)) } else { page.title.into() };
        let mut rows = table.rows;
        if rows.is_empty() {
            rows.push(vec![cell("Nothing in this period.")]);
        }
        let window = OpenWindow::new(title, ICON, &table.columns, rows)
            .wide()
            .heading(&table.heading)
            .tabs(sides.collect())
            .tabs(periods.collect())
            .last_row(table.own);
        self.open(login, window);
    }

    fn plain_name(&self, login: &str) -> String {
        text::plain(&self.name_of(login))
    }

    pub(super) fn statistics(
        &mut self,
        login: &str,
        name: &str,
        columns: &[f32],
        heading: &[&str],
        rows: Vec<Row>,
    ) -> OpenWindow {
        tracing::debug!("{login} reads the statistics: {name}, {} rows", rows.len());
        self.read_facts();
        OpenWindow::new(name, ICON, columns, rows).wide().heading(heading)
    }

    /// The first ones, with the player below when they are further down.
    pub(super) fn top(&self, login: &str, mut rows: Vec<(String, Row)>) -> (Vec<Row>, Option<Row>) {
        let own = rows.iter().position(|(who, _)| self.accounts.same(who, login)).filter(|&i| i >= TOP);
        let own = own.map(|i| rows.swap_remove(i).1);
        rows.truncate(TOP);
        (rows.into_iter().map(|(_, row)| row).collect(), own)
    }

    pub(super) fn player_cell(nickname: &str, login: &str) -> Cell {
        button(text::colored(nickname), format!("stats {login}"))
    }

    /// How many times one player or everybody came. The visit that goes on
    /// counts at once, the database only learns of it after a while.
    fn visits(&self, who: Option<&str>, server: Option<&str>) -> HashMap<String, usize> {
        let mut visits = self.store.visits(who, server);
        if server.is_none_or(|s| s == self.settings.key) {
            for (login, player) in
                self.players.iter().filter(|(login, _)| who.is_none_or(|w| self.accounts.same(w, login)))
            {
                let (count, last) = visits.entry(login.clone()).or_default();
                *count += usize::from(*last != player.joined_at);
            }
        }
        let visits = visits.into_iter().map(|(login, (count, _))| (login, count)).collect();
        self.by_player(visits, |sum, more| *sum += more).into_iter().collect()
    }

    /// `/active`
    pub(super) fn most_active(&mut self, login: &str) {
        let visits = self.visits(None, self.stats_server(login));
        let mut all = self.store.active_players(self.stats_server(login));
        for p in &mut all {
            p.spent += self.players.get(&p.login).map_or(Spent::default(), |here| self.time_lately(here));
        }
        let all = all.into_iter().map(|p| (p.login.clone(), p)).collect();
        let all = self.by_player(all, |sum: &mut ActivePlayer, more| sum.spent += more.spent);
        let mut all: Vec<ActivePlayer> = all
            .into_iter()
            .map(|(login, p)| match login == p.login {
                true => p,
                false => ActivePlayer { nickname: self.nickname_of(&login), login, ..p },
            })
            .collect();
        all.sort_by_key(|p| Reverse(p.spent.driving + p.spent.watching));
        let rows = all.iter().enumerate().map(|(i, p)| {
            let m = if self.accounts.same(&p.login, login) { IN_WINDOW } else { "" };
            let time = |seconds| cell(format!("{m}{}", text::duration(seconds)));
            let row = vec![
                cell(format!("{m}{}.", i + 1)),
                Self::player_cell(&p.nickname, &p.login),
                time(p.spent.driving + p.spent.watching),
                time(p.spent.driving),
                time(p.spent.watching),
                cell(format!("{m}{}", visits_text(visits.get(&p.login)))),
            ];
            (p.login.clone(), row)
        });
        let (rows, own) = self.top(login, rows.collect());
        let heading = ["Rank", "Player", "Total", "Driving", "Spectating", "Visits"];
        let columns = [0.1, 0.4, 0.2, 0.2, 0.2, 0.12];
        let window = self.statistics(login, "Most Active Players", &columns, &heading, rows).last_row(own);
        self.open(login, window);
    }

    /// Without those further down than `top` on a track.
    pub(super) fn local_placings(&self, all: bool, top: usize) -> Vec<Placings> {
        let here: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        self.placings_on(false, top, |uid| all || here.contains(uid))
    }

    /// ` (540 of 817 tracks)`: the ranks of the others were not read yet.
    pub(super) fn tracks_counted(&self, login: &str) -> String {
        let Some(facts) = &self.facts else { return String::new() };
        let all = self.wants_all(login);
        let ranked: HashSet<u32> = facts.site.ranks.iter().map(|r| r.map).collect();
        let ranked: HashSet<&str> = ranked.into_iter().map(|map| facts.tracks[map as usize].uid.as_str()).collect();
        let (some, count) = if all {
            (ranked.len(), facts.tracks.len())
        } else {
            (self.maps.iter().filter(|m| ranked.contains(m.uid.as_str())).count(), self.maps.len())
        };
        format!(" ({some} of {count} tracks)")
    }

    /// Of everybody on tmrpg.com.
    pub(super) fn site_placings(&self, all: bool) -> Vec<Placings> {
        let Some(facts) = &self.facts else { return Vec::new() };
        let here: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        let there: Vec<bool> = facts.tracks.iter().map(|t| all || here.contains(t.uid.as_str())).collect();
        let mut sums = vec![([0; 3], 0, 0); facts.site.people.len()];
        for &SiteRank { who, rank, .. } in facts.site.ranks.iter().filter(|r| there[r.map as usize]) {
            let (medals, ranked, ranks): &mut ([usize; 3], usize, usize) = &mut sums[who as usize];
            *ranked += 1;
            *ranks += rank as usize;
            if let Some(medal) = medals.get_mut(rank as usize - 1) {
                *medal += 1;
            }
        }
        let people = facts.site.people.iter().zip(sums).filter(|(_, sum)| sum.1 > 0);
        people
            .map(|((login, nickname), (medals, ranked, ranks))| Placings {
                login: login.clone(),
                nickname: nickname.clone(),
                medals,
                ranked,
                ranks,
            })
            .collect()
    }

    fn placings_on(&self, rpg: bool, top: usize, there: impl Fn(&str) -> bool) -> Vec<Placings> {
        let mut players: HashMap<String, Placings> = HashMap::new();
        for Placing { uid, login, nickname, rank } in self.store.placings(rpg).iter() {
            let rank = *rank;
            if !there(uid) || rank > top {
                continue;
            }
            let p = players.entry(login.clone()).or_insert_with_key(|login| Placings {
                login: login.clone(),
                nickname: nickname.clone(),
                ..Placings::default()
            });
            p.ranked += 1;
            p.ranks += rank;
            if let Some(medal) = p.medals.get_mut(rank - 1) {
                *medal += 1;
            }
        }
        players.into_values().collect()
    }

    /// The name of a track. A click queues it when it is on the server.
    pub(super) fn track_cell(&self, uid: &str, name: &str) -> Cell {
        match self.find_map(uid) {
            Some(map) => button(text::colored(&map.name), format!("juke uid:{uid}")),
            None => cell(text::colored(name)),
        }
    }

    /// `/topplayed`
    pub(super) fn top_played(&mut self, login: &str) {
        let row = |(i, m): (usize, Played)| {
            vec![
                cell(format!("{}.", i + 1)),
                self.track_cell(&m.uid, &m.name),
                cell(text::duration(m.spent.driving)),
                cell(text::duration(m.spent.watching)),
                cell(m.players.to_string()),
            ]
        };
        let rows =
            self.store.maps_played(None, self.stats_server(login), TOP).into_iter().enumerate().map(row).collect();
        let heading = ["Rank", "Track", "Driving", "Spectating", "Players"];
        let window = self.statistics(login, "Most Played Tracks", &[0.1, 0.5, 0.23, 0.22, 0.17], &heading, rows);
        self.open(login, window);
    }

    /// The player these words name: a login, or those here by a part of their name.
    pub(super) fn somebody(&mut self, login: &str, who: &str) -> Option<String> {
        if who.is_empty() {
            return Some(login.to_owned());
        }
        if self.players.contains_key(who) || self.store.player(who).is_some() {
            return Some(who.to_owned());
        }
        let words = text::searchable(who);
        let mut here = self.players.values().filter(|p| text::searchable(&p.nickname).contains(&words));
        match (here.next(), here.next()) {
            (Some(one), None) if !words.is_empty() => Some(one.login.clone()),
            _ => {
                self.refuse(login, super::commands::not_a_player(who));
                None
            }
        }
    }

    /// `/played`
    pub(super) fn played(&mut self, login: &str, who: &str) {
        let Some(who) = self.somebody(login, who) else { return };
        let row = |(i, m): (usize, Played)| {
            vec![
                cell(format!("{}.", i + 1)),
                self.track_cell(&m.uid, &m.name),
                cell(text::duration(m.spent.driving)),
                cell(text::duration(m.spent.watching)),
                cell(text::ago(self.now - m.last_at)),
            ]
        };
        let rows = self
            .store
            .maps_played(Some(&who), self.stats_server(login), TOP)
            .into_iter()
            .enumerate()
            .map(row)
            .collect();
        let name = format!("Tracks of {}", text::plain(&self.name_of(&who)));
        let heading = ["Rank", "Track", "Driving", "Spectating", "Last played"];
        let window = self.statistics(login, &name, &[0.1, 0.47, 0.2, 0.2, 0.25], &heading, rows);
        self.open(login, window);
    }

    /// Numbers of a player on the tracks of one server, or on all.
    fn numbers(&self, who: &str, server: Option<&str>) -> Vec<(&'static str, String)> {
        let mut spent = Spent::default();
        let tracks = self.store.maps_played(Some(who), server, usize::MAX);
        tracks.iter().for_each(|m| spent += m.spent);
        if server.is_none_or(|s| s == self.settings.key) {
            let here = self.accounts.of(who).into_iter().filter_map(|login| self.players.get(login));
            here.for_each(|p| spent += self.time_lately(p));
        }
        let (records, runs) = self.store.finishes(who, server);
        let uids = server.filter(|s| *s != self.settings.key).map(|s| self.store.uids_of(s));
        let there = |uid: &str| match (&uids, server) {
            (Some(uids), _) => uids.contains(uid),
            (None, Some(_)) => self.find_map(uid).is_some(),
            (None, None) => true,
        };
        let own = |rpg, top| self.placings_on(rpg, top, there).into_iter().find(|p| p.login == who).unwrap_or_default();
        let medals = |p: &Placings| p.medals.map(|n| n.to_string()).join(" / ");
        let local = own(false, LOCAL_TOP);
        let mut rows = vec![
            ("Visits", visits_text(self.visits(Some(who), server).get(who))),
            ("Time driving", text::duration(spent.driving)),
            ("Time spectating", text::duration(spent.watching)),
            ("Tracks played", tracks.len().to_string()),
            ("Tracks finished", records.to_string()),
            ("Finishes", runs.to_string()),
            ("Local records", local.ranked.to_string()),
            ("Local 1st / 2nd / 3rd", medals(&local)),
        ];
        if self.settings.rpg {
            let rpg = own(true, usize::MAX);
            rows.push(("RPG records", rpg.ranked.to_string()));
            rows.push(("RPG 1st / 2nd / 3rd", medals(&rpg)));
        }
        rows
    }

    /// `/stats bob`
    fn player_stats(&mut self, login: &str, who: &str) {
        let Some(who) = self.somebody(login, who) else { return };
        let who = self.accounts.main(&who).to_owned();
        let accounts = self.accounts.of(&who);
        let seen = accounts.iter().filter_map(|login| self.store.player(login)).map(|p| p.last_seen).max();
        let online = match seen {
            _ if self.is_present(&who) => "Now".into(),
            Some(at) => text::ago(self.now - at),
            None => "-".into(),
        };
        let logins = accounts.join(", ");
        // Several open servers have a column each, and one for everything.
        let open = &self.settings.open_servers;
        let names = self.store.server_names();
        let mut columns: Vec<(String, Option<&str>)> = Vec::new();
        if open.len() > 1 {
            let name = |key: &String| names.get(key).map_or_else(|| key.clone(), |n| text::plain(n).trim().to_owned());
            columns.extend(open.iter().map(|(key, _)| (name(key), Some(key.as_str()))));
            columns.push(("All".into(), None));
        } else {
            columns.push((String::new(), self.stats_server(login)));
        }
        let mut numbers: Vec<_> = columns.iter().map(|(_, server)| self.numbers(&who, *server)).collect();
        // Each ranking of tmrpg.com has its own points: they have no total.
        let rankings: Vec<_> = match columns.len() {
            1 => vec![self.settings.ranking],
            _ => open.iter().map(|&(_, ranking)| ranking).chain([None]).collect(),
        };
        if rankings.iter().any(Option::is_some) {
            for (column, ranking) in numbers.iter_mut().zip(rankings) {
                let there = ranking.and_then(|game| self.store.ranked(game, &who));
                let there = there.map_or("-".into(), |(place, points)| format!("{points} (rank {place})"));
                column.push(("RPG points", there));
            }
        }
        let several = columns.len() > 1;
        let mut rows: Vec<Row> = [("Player", self.name_of(&who)), ("Login", logins), ("Last online", online)]
            .map(|(name, value)| vec![cell(name), cell(value)])
            .into();
        // The same number on all servers.
        if let Some(t) = self.tally(&who) {
            rows.push(vec![cell("Tracks cleared"), button(format!("{} of {}", t.cleared, t.tracks), "cleared")]);
        }
        if several {
            rows.iter_mut().for_each(|row| row.resize(columns.len() + 1, cell("")));
            let names = columns.iter().map(|(name, _)| cell(format!("$ff0{name}")));
            rows.push([cell("")].into_iter().chain(names).collect());
        }
        for (i, (name, _)) in numbers[0].iter().enumerate() {
            rows.push([cell(*name)].into_iter().chain(numbers.iter().map(|n| cell(&n[i].1))).collect());
        }
        // The other pages about this player, beside.
        if let Some(facts) = self.scoped_facts(login) {
            let look = Look::new(self, &facts, login, &who);
            let pages = PAGES.iter().flat_map(|(_, pages)| *pages).filter(|p| p.personal || p.key == "played");
            let there: Vec<&Page> = pages.filter(|p| !(p.make)(&look).rows.is_empty()).collect();
            for (row, page) in rows.iter_mut().zip(there) {
                row.push(button(page.name, Self::page_command(page, login, &who)));
            }
        }
        let name = format!("Statistics of {}", self.plain_name(&who));
        let widths = match several {
            true => [&[0.36][..], &vec![0.27; columns.len()], &[0.32]].concat(),
            false => vec![0.42, 0.46, 0.34],
        };
        let window = self.statistics(login, &name, &widths, &[], rows);
        let window = if several { window.width(MENU_WIDTH) } else { window };
        self.open(login, window);
    }
}
