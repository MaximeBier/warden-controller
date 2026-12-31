//! `/avg`: the average rank of a player.
//!
//! Unlike XAseco, a track that was never finished counts for nothing: the
//! number of tracks stands next to the average instead.

use super::{Session, stats::Placings, text::color::*};
use crate::services::ranking::Ranked;

/// Fewer tracks than this say nothing, as in XAseco.
pub(super) const ENOUGH_TRACKS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Average {
    pub login: String,
    pub tracks: usize,
    pub average: f64,
}

impl Session {
    /// The best first, then those with too few tracks to be ranked, on the tracks of this server.
    fn averages(&self, rpg: bool) -> Vec<Average> {
        let placings = if rpg { self.site_placings(false) } else { self.local_placings(false, usize::MAX) };
        let average = |p: Placings| Average { average: p.average(), login: p.login, tracks: p.ranked };
        let mut all: Vec<Average> = placings.into_iter().map(average).collect();
        let few = |a: &Average| a.tracks < ENOUGH_TRACKS;
        all.sort_by(|a, b| {
            let order = few(a).cmp(&few(b)).then(a.average.total_cmp(&b.average)).then(b.tracks.cmp(&a.tracks));
            order.then_with(|| a.login.cmp(&b.login))
        });
        all
    }

    /// The ranking of tmrpg.com, once it was read.
    pub(super) fn site_ranking(&self) -> Option<(&'static str, Vec<Ranked>)> {
        let game = self.settings.ranking?;
        Some((game.name(), self.store.ranking(game))).filter(|(_, players)| !players.is_empty())
    }

    /// `RPG rank: 5/60  Average: 4.2  Tracks: 128`, with the score when it comes from tmrpg.com.
    fn average_line(&self, login: &str, rpg: bool) -> Option<String> {
        if let Some((name, players)) = self.site_ranking().filter(|_| rpg) {
            let place = players.iter().position(|p| self.accounts.same(&p.login, login))?;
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
        let mut all = self.averages(rpg);
        let own = all.iter().find(|a| self.accounts.same(&a.login, login))?.clone();
        all.retain(|a| a.tracks >= ENOUGH_TRACKS);
        let rank = match all.iter().position(|a| a.login == own.login) {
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
}
