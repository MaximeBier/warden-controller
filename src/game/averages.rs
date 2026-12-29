//! `/avg` and `/top100`: the average rank of the players.
//!
//! Unlike XAseco, a track that was never finished counts for nothing: the
//! number of tracks stands next to the average instead.

use super::{
    Session,
    stats::TOP,
    text::color::*,
    windows::{Row, Tab, cell},
};
use crate::services::ranking::Ranked;
use std::collections::{HashMap, HashSet};

/// Fewer tracks than this say nothing, as in XAseco.
const ENOUGH_TRACKS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Average {
    pub login: String,
    pub nickname: String,
    pub tracks: usize,
    pub average: f64,
}

impl Session {
    /// The best first, then those with too few tracks to be ranked, on the tracks of this server or on all.
    fn averages(&self, rpg: bool, all: bool) -> Vec<Average> {
        let here: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        let mut players: HashMap<String, (String, usize, usize)> = HashMap::new();
        for p in self.store.placings(rpg).iter().filter(|p| all || here.contains(p.uid.as_str())) {
            let sum = players.entry(p.login.clone()).or_insert_with(|| (p.nickname.clone(), 0, 0));
            sum.1 += 1;
            sum.2 += p.rank;
        }
        let mut all: Vec<Average> = players
            .into_iter()
            .map(|(login, (nickname, tracks, ranks))| Average {
                login,
                nickname,
                tracks,
                average: ranks as f64 / tracks as f64,
            })
            .collect();
        let few = |a: &Average| a.tracks < ENOUGH_TRACKS;
        all.sort_by(|a, b| {
            let order = few(a).cmp(&few(b)).then(a.average.total_cmp(&b.average)).then(b.tracks.cmp(&a.tracks));
            order.then_with(|| a.login.cmp(&b.login))
        });
        all
    }

    /// The ranking of tmrpg.com, once it was read.
    fn site_ranking(&self) -> Option<(&'static str, Vec<Ranked>)> {
        let game = self.settings.ranking?;
        Some((game.name(), self.store.ranking(game))).filter(|(_, players)| !players.is_empty())
    }

    /// `RPG rank: 5/60  Average: 4.2  Tracks: 128`, with the score when it comes from tmrpg.com.
    fn average_line(&self, login: &str, rpg: bool) -> Option<String> {
        if let Some((name, players)) = self.site_ranking().filter(|_| rpg) {
            let place = players.iter().position(|p| p.login == login)?;
            let (p, all) = (&players[place], players.len());
            return Some(format!(
                "{name} rank: {HIGHLIGHT}{}/{all}{MESSAGE}  Score: {HIGHLIGHT}{}{MESSAGE}  Average: \
                 {HIGHLIGHT}{:.2}{MESSAGE}  Tracks: {HIGHLIGHT}{}{MESSAGE}",
                place + 1,
                p.points,
                p.average,
                p.finished,
            ));
        }
        let mut all = self.averages(rpg, false);
        let own = all.iter().find(|a| a.login == login)?.clone();
        all.retain(|a| a.tracks >= ENOUGH_TRACKS);
        let rank = match all.iter().position(|a| a.login == login) {
            Some(i) => format!("{}/{}", i + 1, all.len()),
            None => "None".into(),
        };
        Some(format!(
            "{} rank: {HIGHLIGHT}{rank}{MESSAGE}  Average: {HIGHLIGHT}{:.1}{MESSAGE}  Tracks: {HIGHLIGHT}{}{MESSAGE}",
            if rpg { "RPG" } else { "Local" },
            own.average,
            own.tracks,
        ))
    }

    /// `/avg [player]`
    pub(super) fn average(&mut self, login: &str, arguments: &str) {
        let Some(who) = self.somebody(login, arguments) else { return };
        let lines = [true, false].into_iter().filter(|&rpg| !rpg || self.settings.rpg);
        let lines: Vec<String> = lines.filter_map(|rpg| self.average_line(&who, rpg)).collect();
        if lines.is_empty() {
            if let Some((name, _)) = self.site_ranking() {
                return self.refuse(login, format!("Not on the {name} ranking yet!"));
            }
            return self.refuse(login, "No records on this server yet!");
        }
        for line in lines {
            let name = if who == login { String::new() } else { format!("{}$z$s{MESSAGE}  ", self.name_of(&who)) };
            self.tell(login, format!("{name}{line}"));
        }
    }

    /// Told to everybody when a player arrives.
    pub(super) fn arrival_average(&self, login: &str) -> Option<String> {
        self.average_line(login, true).filter(|_| self.settings.rpg)
    }

    /// `/top100 [rpg|local]`
    pub(super) fn top_100(&mut self, login: &str, arguments: &str) {
        let rpg = self.settings.rpg && !arguments.eq_ignore_ascii_case("local");
        let tab = |text: &str, command: &str, selected| Tab { text: text.into(), command: command.into(), selected };
        let tabs = vec![tab("RPG", "top100 rpg", rpg), tab("Local", "top100 local", !rpg)];
        if let Some((name, players)) = self.site_ranking().filter(|_| rpg) {
            let rows = players.iter().enumerate().map(|(i, p)| {
                let m = if p.login == login { IN_WINDOW } else { "" };
                let row: Row = vec![
                    cell(format!("{m}{}.", i + 1)),
                    Self::player_cell(&p.nickname, &p.login),
                    cell(format!("{m}{}", p.points)),
                    cell(format!("{m}{:.2}", p.average)),
                    cell(format!("{m}{}", p.finished)),
                ];
                (p.login.clone(), row)
            });
            let (rows, own) = Self::top(login, rows.collect());
            let (columns, heading) = ([0.1, 0.5, 0.2, 0.22, 0.2], ["Rank", "Player", "Score", "Average", "Tracks"]);
            let window = self.statistics(login, &format!("Top {TOP} {name} Players"), &columns, &heading, rows);
            return self.open(login, window.tabs(tabs).last_row(own));
        }
        let all = self.averages(rpg, self.wants_all(login));
        let rows = all.iter().enumerate().map(|(i, a)| {
            let m = if a.login == login { IN_WINDOW } else { "" };
            let rank = if a.tracks < ENOUGH_TRACKS { "-".into() } else { format!("{}.", i + 1) };
            let row: Row = vec![
                cell(format!("{m}{rank}")),
                Self::player_cell(&a.nickname, &a.login),
                cell(format!("{m}{:.1}", a.average)),
                cell(format!("{m}{}", a.tracks)),
            ];
            (a.login.clone(), row)
        });
        let (mut rows, own) = Self::top(login, rows.collect());
        if rows.is_empty() {
            rows.push(vec![cell(""), cell("No records yet.")]);
        }
        let title = format!("Top {TOP} Average Ranks");
        let window = self
            .statistics(login, &title, &[0.1, 0.62, 0.25, 0.25], &["Rank", "Player", "Average", "Tracks"], rows)
            .tabs(if self.settings.rpg { tabs } else { Vec::new() })
            .last_row(own);
        self.open(login, window);
    }
}
