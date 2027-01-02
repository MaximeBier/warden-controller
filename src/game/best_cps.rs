//! `/best-cps`: how soon each player reached each checkpoint, in runs that finished or not.
//!
//! What `/secrecs` hides does not count here either, and the other way round: from a hidden section
//! on, the times of that run are left out. Nothing is ever said about it in the chat.

use super::{
    Session,
    checkpoints::{ROUTES, gap, on},
    compare::Reference,
    rank::Right,
    route::begins_with,
    sections::{Hidden, Passage, Passages},
    text::{self, color::IN_WINDOW},
    windows::{Cell, OpenWindow, RECORDS_ICON, Row, Tab, button, button_row, cell},
};
use crate::store::Write;

/// Whose times they are: login and nickname.
type People = Vec<(String, String)>;

const NOTHING: &str = "No checkpoint times on this track!";

fn tab(text: String, command: String) -> Tab {
    Tab { text, command, selected: false }
}

impl Session {
    /// `/best-cps`: the best time at each checkpoint, or everybody at one of them.
    /// `/best-cps route 2 5` is about the second route.
    pub(super) fn best_cps(&mut self, login: &str, arguments: &str) {
        let words: Vec<&str> = arguments.split_whitespace().collect();
        let (route, rest) = match words[..] {
            ["route", number, ref rest @ ..] => (number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)), rest),
            _ => (Some(self.drives().home()), &words[..]),
        };
        let Some(route) = route.filter(|r| *r == 0 || *r < self.drives().routes.len()) else {
            return self.refuse(login, "No such route on this track!");
        };
        match *rest {
            [] => self.best_cps_window(login, route),
            ["hidden"] => self.hidden_cps(login, route),
            [word @ ("hide" | "restore"), checkpoint, who, section] => {
                self.decide_cp(login, route, word == "restore", [checkpoint, who, section]);
            }
            [checkpoint] if self.read_section(checkpoint).is_some() => {
                let checkpoint = self.read_section(checkpoint).unwrap_or_default();
                self.cp_window(login, route, checkpoint);
            }
            _ => self.refuse(login, "Use /best-cps, /best-cps 5 or /best-cps hidden"),
        }
    }

    /// With the hidden ones this player may bring back.
    fn passages(&mut self, login: &str, route: usize) -> (Passages, People) {
        let (_, expected, now) = self.for_judging();
        let limits = self.settings.section_limits.clone();
        let count = self.map.checkpoints.map(|n| n as usize);
        let moderates = self.can(login, Right::Moderate);
        let drives = self.drives();
        let mut passages = drives.judge_passages(route, count, expected.as_deref(), &limits, &now);
        let people = drives.people.clone();
        passages.hidden.retain(|(p, why)| moderates || *why == Hidden::ByOwner && people[p.who].0 == login);
        (passages, people)
    }

    fn cp_name(&self, checkpoint: usize) -> String {
        match self.section_name(checkpoint).as_str() {
            "F" => "Finish".to_owned(),
            number => format!("CP {number}"),
        }
    }

    fn hidden_cps_tab(route: usize, hidden: usize) -> Vec<Tab> {
        let there = (hidden > 0).then(|| tab(format!("Hidden ({hidden})"), format!("best-cps {}hidden", on(route))));
        there.into_iter().collect()
    }

    /// The record of `/compare`, up to where it left this route. When nobody knows its way, all of
    /// its times count: the player chose it.
    fn compared_on(&self, login: &str, route: usize) -> Option<Reference> {
        let mut reference = self.compared_now(login)?;
        let way = self.way_of_run(&reference.login, &reference.checkpoints).unwrap_or_default();
        let (_, _, drives) = self.drives.as_ref()?;
        if let Some(route) = drives.routes.get(route)
            && let Some(left) = (0..way.len()).find(|i| !begins_with(&route.gates, &way[..=*i]))
        {
            reference.checkpoints.truncate(left);
        }
        Some(reference).filter(|r| !r.checkpoints.is_empty())
    }

    fn best_cps_window(&mut self, login: &str, route: usize) {
        let (passages, people) = self.passages(login, route);
        let compared = self.compared_on(login, route);
        let (hidden, routes) = (passages.hidden.len(), self.drives().routes.len());
        if passages.shown.is_empty() && hidden == 0 && routes < 2 {
            return self.tell(login, NOTHING);
        }
        let mut rows: Vec<Row> = Vec::new();
        for there in passages.shown.chunk_by(|a, b| a.checkpoint == b.checkpoint) {
            let best = &there[0];
            let (who, nickname) = &people[best.who];
            let own = there.iter().find(|p| self.accounts.same(&people[p.who].0, login)).map(|p| p.time);
            let number = self.section_name(best.checkpoint);
            let mark = if self.accounts.same(who, login) { IN_WINDOW } else { "" };
            let mut row = vec![
                cell(number.clone()),
                cell(text::colored(nickname)),
                cell(format!("{mark}{}", text::time(best.time))),
                cell(own.map_or_else(|| "--".into(), text::time)),
                match own {
                    Some(own) if !self.accounts.same(who, login) => gap(i64::from(own) - i64::from(best.time)),
                    _ => cell(""),
                },
            ];
            if let Some(reference) = &compared {
                let theirs = reference.checkpoints.get(best.checkpoint).copied();
                row.push(cell(theirs.map_or_else(|| "--".into(), text::time)));
                row.push(match (own, theirs) {
                    (Some(own), Some(theirs)) => gap(i64::from(own) - i64::from(theirs)),
                    _ => cell(""),
                });
            }
            rows.push(button_row(row, &format!("best-cps {}{number}", on(route))));
        }
        if rows.is_empty() {
            rows.push(vec![cell("No checkpoint times on this route yet.")]);
        }
        let ways = (0..routes.min(ROUTES)).filter(|_| routes > 1).map(|r| Tab {
            selected: r == route,
            ..tab(format!("Route {}", r + 1), format!("best-cps {}", on(r)).trim_end().to_owned())
        });
        let title = format!("Best CPs on {}", text::plain(&self.map.name));
        let (mut columns, mut heading) =
            (vec![0.1, 0.46, 0.22, 0.22, 0.22], vec!["CP", "Player", "Best", "You", "Gap"]);
        if let Some(reference) = &compared {
            columns = vec![0.08, 0.3, 0.18, 0.18, 0.15, 0.18, 0.15];
            heading.extend([&*reference.label, "Gap"]);
        }
        let window = OpenWindow::new(title, RECORDS_ICON, &columns, rows)
            .wide()
            .heading(&heading)
            .actions(ways.collect())
            .actions(Self::hidden_cps_tab(route, hidden));
        self.open(login, window);
    }

    /// Everybody who reached this checkpoint, the earliest first.
    fn cp_window(&mut self, login: &str, route: usize, checkpoint: usize) {
        let (passages, people) = self.passages(login, route);
        let moderates = self.can(login, Right::Moderate);
        let there: Vec<&Passage> = passages.shown.iter().filter(|p| p.checkpoint == checkpoint).collect();
        if there.is_empty() && passages.hidden.is_empty() {
            return self.tell(login, NOTHING);
        }
        let buttons = moderates || there.iter().any(|p| people[p.who].0 == login);
        let number = self.section_name(checkpoint);
        let row = |(i, p): (usize, &&Passage)| -> Row {
            let (who, nickname) = &people[p.who];
            let m = if self.accounts.same(who, login) { IN_WINDOW } else { "" };
            let mut row: Vec<Cell> = vec![
                cell(format!("{m}{}.", i + 1)),
                cell(text::colored(nickname)),
                cell(format!("{m}{who}")),
                cell(format!("{m}{}", text::time(p.time))),
                if i == 0 { cell("") } else { gap(i64::from(p.time) - i64::from(there[0].time)) },
            ];
            if moderates || who == login {
                let word = if moderates { "Remove" } else { "Hide" };
                row.push(button(word, format!("best-cps {}hide {number} {who} {}", on(route), p.section)));
            } else if buttons {
                row.push(cell(""));
            }
            row
        };
        let rows: Vec<Row> = there.iter().enumerate().map(row).collect();
        let (columns, heading): (&[f32], &[&str]) = if buttons {
            (&[0.1, 0.38, 0.27, 0.16, 0.15, 0.16], &["Rank", "Player", "Login", "Time", "Gap", ""])
        } else {
            (&[0.1, 0.4, 0.32, 0.2, 0.2], &["Rank", "Player", "Login", "Time", "Gap"])
        };
        let beside: Vec<Tab> = [checkpoint.checked_sub(1), Some(checkpoint + 1)]
            .into_iter()
            .flatten()
            .filter(|c| self.map.checkpoints.is_none_or(|n| *c < n as usize))
            .map(|c| tab(self.cp_name(c), format!("best-cps {}{}", on(route), self.section_name(c))))
            .collect();
        let title = format!("Best CPs: {}{}", self.cp_name(checkpoint), self.route_name(route));
        let window = OpenWindow::new(title, RECORDS_ICON, columns, rows)
            .wide()
            .heading(heading)
            .actions(beside)
            .actions(Self::hidden_cps_tab(route, passages.hidden.len()));
        self.open(login, window);
    }

    fn hidden_cps(&mut self, login: &str, route: usize) {
        let (passages, people) = self.passages(login, route);
        if passages.hidden.is_empty() {
            return self.tell(login, "No hidden checkpoint times on this track!");
        }
        let row = |(p, why): &(Passage, Hidden)| -> Row {
            let ((who, nickname), number) = (&people[p.who], self.section_name(p.checkpoint));
            vec![
                button(number.clone(), format!("best-cps {}{number}", on(route))),
                cell(text::colored(nickname)),
                cell(who),
                cell(text::time(p.time)),
                cell(why.name()),
                button("Restore", format!("best-cps {}restore {number} {who} {}", on(route), p.section)),
            ]
        };
        let rows: Vec<Row> = passages.hidden.iter().map(row).collect();
        let title = format!("Hidden CPs on {}", text::plain(&self.map.name));
        let window = OpenWindow::new(title, RECORDS_ICON, &[0.1, 0.38, 0.27, 0.16, 0.15, 0.16], rows)
            .wide()
            .heading(&["CP", "Player", "Login", "Time", "", ""]);
        self.open(login, window);
    }

    /// Hides a time or brings it back, with all that comes after it in its run. Players may do it
    /// with their own times.
    fn decide_cp(&mut self, login: &str, route: usize, restore: bool, [checkpoint, who, section]: [&str; 3]) {
        let (passages, people) = self.passages(login, route);
        let allowed = who == login || self.can(login, Right::Moderate);
        let is_it = |p: &&Passage| {
            self.read_section(checkpoint) == Some(p.checkpoint)
                && people[p.who].0 == who
                && p.section.to_string() == section
        };
        let found = match restore {
            true => passages.hidden.iter().map(|(p, _)| p).find(is_it),
            false => passages.shown.iter().find(is_it),
        };
        let Some(&Passage { checkpoint, section, time, .. }) = found.filter(|_| allowed) else {
            return self.refuse(login, "No such checkpoint time on this track!");
        };
        let does = if restore { "restores" } else { "hides" };
        tracing::info!("{login} {does} {time} of {who} at checkpoint {}", checkpoint + 1);
        self.save(Write::SectionChoice {
            uid: self.map.uid.clone(),
            login: who.to_owned(),
            section: checkpoint,
            time: section,
            kept: restore,
            by: login.to_owned(),
            at: self.now,
        });
        if restore && passages.hidden.len() > 1 {
            self.hidden_cps(login, route);
        } else {
            self.cp_window(login, route, checkpoint);
        }
    }
}
