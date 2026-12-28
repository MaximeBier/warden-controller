//! Who plays most, who holds the best records, and which tracks are played.

use super::{
    Session,
    session::LOCAL_TOP,
    text::{self, color::IN_WINDOW},
    windows::{Cell, OpenWindow, Row, Tab, button, cell},
};
use crate::store::{Placing, Played, Spent};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

/// The name of all these windows, which take each other's place.
const TITLE: &str = "Statistics: ";
const ICON: crate::ui::Icon = ("Icons128x128_1", "Statistics");
/// Lines of a list, as in XAseco.
const TOP: usize = 100;

const TABS: [(&str, &str); 5] = [
    ("Most Active", "active"),
    ("Top 3", "topsums"),
    ("Records", "toprecs"),
    ("Tracks", "topplayed"),
    ("My stats", "stats"),
];

/// Records of one player on the tracks of the server.
#[derive(Default)]
struct Placings {
    login: String,
    nickname: String,
    /// First, second and third places.
    medals: [usize; 3],
    ranked: usize,
}

impl Session {
    fn statistics(
        &mut self,
        login: &str,
        name: &str,
        command: &str,
        columns: &[f32],
        heading: &[&str],
        rows: Vec<Row>,
    ) -> OpenWindow {
        tracing::debug!("{login} reads the statistics: {command}, {} rows", rows.len());
        let tabs = TABS.map(|(text, c)| Tab { text: text.into(), command: c.into(), selected: c == command });
        OpenWindow::new(format!("{TITLE}{name}"), ICON, columns, rows).wide().heading(heading).tabs(tabs.to_vec())
    }

    /// The first ones, with the player below when they are further down.
    fn top(login: &str, mut rows: Vec<(String, Row)>) -> (Vec<Row>, Option<Row>) {
        let own = rows.iter().position(|(who, _)| who == login).filter(|&i| i >= TOP);
        let own = own.map(|i| rows.swap_remove(i).1);
        rows.truncate(TOP);
        (rows.into_iter().map(|(_, row)| row).collect(), own)
    }

    fn player_cell(nickname: &str, login: &str) -> Cell {
        button(text::colored(nickname), format!("stats {login}"))
    }

    /// `/active`
    pub(super) fn most_active(&mut self, login: &str) {
        let mut all = self.store.active_players();
        for p in &mut all {
            p.spent += self.players.get(&p.login).map_or(Spent::default(), |here| self.time_lately(here));
        }
        all.sort_by_key(|p| Reverse(p.spent.driving + p.spent.watching));
        let rows = all.iter().enumerate().map(|(i, p)| {
            let m = if p.login == login { IN_WINDOW } else { "" };
            let time = |seconds| cell(format!("{m}{}", text::duration(seconds)));
            let row = vec![
                cell(format!("{m}{}.", i + 1)),
                Self::player_cell(&p.nickname, &p.login),
                time(p.spent.driving + p.spent.watching),
                time(p.spent.driving),
                time(p.spent.watching),
            ];
            (p.login.clone(), row)
        });
        let (rows, own) = Self::top(login, rows.collect());
        let heading = ["Rank", "Player", "Total", "Driving", "Spectating"];
        let window = self
            .statistics(login, "Most Active Players", "active", &[0.1, 0.45, 0.23, 0.22, 0.22], &heading, rows)
            .last_row(own);
        self.open(login, window);
    }

    /// On the tracks of the server now.
    fn placings(&self, rpg: bool) -> Vec<Placings> {
        let here: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        let mut players: HashMap<String, Placings> = HashMap::new();
        for Placing { uid, login, nickname, rank } in self.store.placings(rpg) {
            if !here.contains(uid.as_str()) || !rpg && rank > LOCAL_TOP {
                continue;
            }
            let p = players.entry(login).or_insert_with_key(|login| Placings {
                login: login.clone(),
                nickname,
                ..Placings::default()
            });
            p.ranked += 1;
            if let Some(medal) = p.medals.get_mut(rank - 1) {
                *medal += 1;
            }
        }
        players.into_values().collect()
    }

    /// Local or RPG records, above a list of record holders.
    fn sources(&self, command: &str, rpg: bool) -> Vec<Tab> {
        if !self.settings.rpg {
            return Vec::new();
        }
        let tab = |text: &str, command: String, selected| Tab { text: text.into(), command, selected };
        vec![tab("Local", command.to_owned(), !rpg), tab("RPG", format!("{command} rpg"), rpg)]
    }

    /// `/topsums`
    pub(super) fn top_sums(&mut self, login: &str, arguments: &str) {
        let rpg = arguments.eq_ignore_ascii_case("rpg") && self.settings.rpg;
        let mut all = self.placings(rpg);
        all.retain(|p| p.medals != [0; 3]);
        all.sort_by(|a, b| b.medals.cmp(&a.medals).then_with(|| a.login.cmp(&b.login)));
        let rows = all.iter().enumerate().map(|(i, p)| {
            let m = if p.login == login { IN_WINDOW } else { "" };
            let mut row = vec![cell(format!("{m}{}.", i + 1)), Self::player_cell(&p.nickname, &p.login)];
            row.extend(p.medals.map(|n| cell(format!("{m}{n}"))));
            (p.login.clone(), row)
        });
        let (rows, own) = Self::top(login, rows.collect());
        let heading = ["Rank", "Player", "1st", "2nd", "3rd"];
        let window = self
            .statistics(login, "Top 3 Record Holders", "topsums", &[0.1, 0.55, 0.19, 0.19, 0.19], &heading, rows)
            .chosen(self.sources("topsums", rpg))
            .last_row(own);
        self.open(login, window);
    }

    /// `/toprecs`
    pub(super) fn top_records(&mut self, login: &str, arguments: &str) {
        let rpg = arguments.eq_ignore_ascii_case("rpg") && self.settings.rpg;
        let mut all = self.placings(rpg);
        all.sort_by(|a, b| b.ranked.cmp(&a.ranked).then_with(|| b.medals.cmp(&a.medals)).then(a.login.cmp(&b.login)));
        let rows = all.iter().enumerate().map(|(i, p)| {
            let m = if p.login == login { IN_WINDOW } else { "" };
            let row = vec![
                cell(format!("{m}{}.", i + 1)),
                Self::player_cell(&p.nickname, &p.login),
                cell(format!("{m}{}", p.ranked)),
            ];
            (p.login.clone(), row)
        });
        let (rows, own) = Self::top(login, rows.collect());
        let window = self
            .statistics(
                login,
                "Ranked Record Holders",
                "toprecs",
                &[0.1, 0.8, 0.32],
                &["Rank", "Player", "Records"],
                rows,
            )
            .chosen(self.sources("toprecs", rpg))
            .last_row(own);
        self.open(login, window);
    }

    /// The name of a track. A click queues it when it is on the server.
    fn track_cell(&self, uid: &str, name: &str) -> Cell {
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
        let rows = self.store.maps_played(None, TOP).into_iter().enumerate().map(row).collect();
        let heading = ["Rank", "Track", "Driving", "Spectating", "Players"];
        let window =
            self.statistics(login, "Most Played Tracks", "topplayed", &[0.1, 0.5, 0.23, 0.22, 0.17], &heading, rows);
        self.open(login, window);
    }

    /// The player these words name: a login, or those here by a part of their name.
    fn somebody(&mut self, login: &str, who: &str) -> Option<String> {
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
        let rows = self.store.maps_played(Some(&who), TOP).into_iter().enumerate().map(row).collect();
        let name = format!("Tracks of {}", text::plain(&self.name_of(&who)));
        let heading = ["Rank", "Track", "Driving", "Spectating", "Last played"];
        let command = if who == login { "stats" } else { "" };
        let window = self.statistics(login, &name, command, &[0.1, 0.47, 0.2, 0.2, 0.25], &heading, rows);
        self.open(login, window);
    }

    /// `/stats`
    pub(super) fn player_stats(&mut self, login: &str, who: &str) {
        let Some(who) = self.somebody(login, who) else { return };
        let here = self.players.get(&who);
        let known = self.store.player(&who);
        let mut spent = Spent::default();
        let tracks = self.store.maps_played(Some(&who), usize::MAX);
        tracks.iter().for_each(|m| spent += m.spent);
        spent += here.map_or(Spent::default(), |p| self.time_lately(p));
        let (records, runs) = self.store.finishes(&who);
        let own = |rpg| self.placings(rpg).into_iter().find(|p| p.login == who).unwrap_or_default();
        let medals = |p: &Placings| p.medals.map(|n| n.to_string()).join(" / ");
        let local = own(false);
        let mut rows = vec![
            ("Player", self.name_of(&who)),
            ("Login", who.clone()),
            (
                "Last online",
                match (here, known) {
                    (Some(_), _) => "Now".into(),
                    (_, Some(p)) => text::ago(self.now - p.last_seen),
                    _ => "-".into(),
                },
            ),
            ("Time driving", text::duration(spent.driving)),
            ("Time spectating", text::duration(spent.watching)),
            ("Tracks played", tracks.len().to_string()),
            ("Tracks finished", records.to_string()),
            ("Finishes", runs.to_string()),
            ("Local records", local.ranked.to_string()),
            ("Local 1st / 2nd / 3rd", medals(&local)),
        ];
        if self.settings.rpg {
            let rpg = own(true);
            rows.push(("RPG records", rpg.ranked.to_string()));
            rows.push(("RPG 1st / 2nd / 3rd", medals(&rpg)));
        }
        let mut rows: Vec<Row> = rows.into_iter().map(|(name, value)| vec![cell(name), cell(value)]).collect();
        rows.push(vec![button("Tracks", format!("played {who}")), cell("")]);
        let name = text::plain(&self.name_of(&who));
        let command = if who == login { "stats" } else { "" };
        let window = self.statistics(login, &name, command, &[0.5, 0.72], &[], rows);
        self.open(login, window);
    }
}
