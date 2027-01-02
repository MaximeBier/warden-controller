//! `/weekprizes`: other prizes for one week, the one that runs or the next one.
//!
//! They belong to the Monday of their week: all the others keep the prizes of
//! the settings. Choosing them sends no coppers, they leave when their week ends.

use super::{
    activity::Kind,
    commands::split,
    fees::with_fees,
    session::Session,
    text::{self, color::*},
    windows::{OpenWindow, Row, button, cell},
};
use crate::store::{Reader, Write};
use std::collections::HashMap;

/// The setting with the last week told on Discord, by its Monday.
pub const TOLD: &str = "week told on Discord";
/// Characters on one row of the question.
const WIDTH: usize = 60;
const ICON: crate::ui::Icon = ("Icons128x128_1", "Coppers");

/// The setting with the prizes of a week that has its own.
pub fn prizes_setting(week: i64) -> String {
    format!("prizes of week {week}")
}

/// Nothing when the prizes are as usual.
fn read(saved: &str) -> Option<Vec<u32>> {
    let coppers: Vec<u32> = saved.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    (1..=3).contains(&coppers.len()).then_some(coppers)
}

fn written(coppers: &[u32]) -> String {
    coppers.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}

fn in_words(coppers: &[u32]) -> String {
    coppers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// What the first ones of this week win. Nothing on a server without any prizes.
pub fn prizes_of_week(store: &Reader, server: &str, usual: &[u32], week: i64) -> Vec<u32> {
    let own = || read(&store.setting(server, &prizes_setting(week))?);
    if usual.is_empty() { Vec::new() } else { own().unwrap_or_else(|| usual.to_vec()) }
}

fn total(coppers: &[u32]) -> u64 {
    coppers.iter().copied().map(u64::from).sum()
}

fn needed(coppers: &[u32]) -> i64 {
    coppers.iter().filter(|c| **c > 0).map(|c| with_fees(*c)).sum()
}

struct Choice {
    by: String,
    week: i64,
    coppers: Vec<u32>,
    /// Of its button, which only counts once. None until the coppers of the server were read.
    number: Option<i64>,
}

#[derive(Default)]
pub(super) struct WeekPrizes {
    /// What was just saved cannot be read back at once. Empty when it is as usual.
    saved: HashMap<i64, Vec<u32>>,
    choice: Option<Choice>,
}

impl Session {
    pub(super) fn prizes_of(&self, week: i64) -> Vec<u32> {
        let usual = &self.settings.weekly_prizes.coppers;
        match self.week_prizes.saved.get(&week) {
            _ if usual.is_empty() => Vec::new(),
            Some(coppers) if coppers.is_empty() => usual.clone(),
            Some(coppers) => coppers.clone(),
            None => prizes_of_week(&self.store, &self.settings.key, usual, week),
        }
    }

    /// The setting, or what a master admin accepted for this week alone.
    pub(super) fn prizes_limit(&self, week: i64) -> u32 {
        let limit = self.settings.weekly_prizes.weekly_limit;
        let prizes = self.prizes_of(week);
        if prizes == self.settings.weekly_prizes.coppers {
            return limit;
        }
        limit.max(u32::try_from(total(&prizes)).unwrap_or(limit))
    }

    /// `/weekprizes [this|next] [<coppers>...|usual]`, and its button: `/weekprizes yes <number>`.
    pub(super) fn choose_prizes(&mut self, login: &str, arguments: &str) {
        // Only in the game, whatever command it came through.
        if self.asked.is_some() {
            return self.refuse(login, "This command only works in the game!");
        }
        let Some(now) = self.monday_now() else {
            return self.refuse(login, "There is no track of the week yet!");
        };
        let (which, amounts) = split(arguments);
        let week = match which.to_lowercase().as_str() {
            "" => return self.show_prizes(login, now),
            "yes" => return self.confirm_prizes(login, amounts, now),
            "this" => now,
            "next" => now + 7,
            _ => return self.refuse_prizes(login),
        };
        if !self.has_week_on(week) {
            return self.refuse(login, "There is no track of the week then: choose one first!");
        }
        if amounts.is_empty() {
            let (title, prefix) = (format!("Prizes of {which} week"), format!("admin weekprizes {which}"));
            return self.help_write(login, title, "Coppers of the 1st, 2nd and 3rd", "3000 1000", prefix);
        }
        if amounts.eq_ignore_ascii_case("usual") {
            return self.set_prizes(login, week, Vec::new(), now);
        }
        let fits = |c: &Vec<u32>| c.iter().all(|n| *n > 0) && i32::try_from(total(c)).is_ok();
        let Some(coppers) = read(amounts).filter(fits) else { return self.refuse_prizes(login) };
        if coppers == self.settings.weekly_prizes.coppers {
            return self.set_prizes(login, week, Vec::new(), now);
        }
        self.week_prizes.choice = Some(Choice { by: login.to_owned(), week, coppers, number: None });
        self.act(super::Action::ReadCoppers);
    }

    fn refuse_prizes(&mut self, login: &str) {
        let text = format!("Use {HIGHLIGHT}/weekprizes next 3000 1000{ERROR} or {HIGHLIGHT}/weekprizes next usual");
        self.refuse(login, text);
    }

    /// Both weeks, with what may be done.
    fn show_prizes(&mut self, login: &str, now: i64) {
        let usual = &self.settings.weekly_prizes.coppers;
        let mut rows: Vec<Row> = Vec::new();
        for (name, which, week) in [("This week", "this", now), ("Next week", "next", now + 7)] {
            let prizes = self.prizes_of(week);
            let as_usual = prizes == *usual;
            let back = button("Usual", format!("admin weekprizes {which} usual"));
            rows.push(vec![
                cell(name),
                cell(text::date(week)),
                cell(format!("{} C", in_words(&prizes))),
                button("Change", format!("admin weekprizes {which}")),
                if as_usual { cell("") } else { back },
            ]);
        }
        rows.push(vec![]);
        rows.push(vec![cell(format!("$cccThe usual prizes come back after one week: {}.", in_words(usual)))]);
        let window = OpenWindow::new("Weekly prizes", ICON, &[0.2, 0.19, 0.31, 0.15, 0.15], rows);
        self.open(login, window.wide().heading(&["", "From", "Prizes"]));
    }

    /// The coppers of the server were read.
    pub(super) fn coppers_for_week(&mut self, coppers: &Result<i64, String>) {
        let Some(choice) = self.week_prizes.choice.take_if(|c| c.number.is_none()) else { return };
        match coppers {
            Ok(coppers) => self.ask_prizes(choice, self.without_fees(*coppers)),
            Err(e) => {
                tracing::warn!("GetServerCoppers: {e}");
                self.refuse(&choice.by, "Nothing was changed: the coppers of the server cannot be read!");
            }
        }
    }

    fn ask_prizes(&mut self, choice: Choice, has: i64) {
        let Some(now) = self.monday_now() else { return };
        let Choice { by, week, coppers, .. } = choice;
        let usual = &self.settings.weekly_prizes;
        let row = |what: &str, value: String| vec![cell(what), cell(value)];
        let name = if week == now { "This week" } else { "Next week" };
        let mut rows = vec![row(name, format!("from {}", text::date(week)))];
        for i in 0..coppers.len().max(usual.coppers.len()) {
            let amount = |all: &[u32]| all.get(i).filter(|c| **c > 0).map_or_else(|| "nothing".into(), u32::to_string);
            let (new, old) = (amount(&coppers), amount(&usual.coppers));
            rows.push(row(["1st", "2nd", "3rd"][i], format!("{new}  $ccc(usual: {old})")));
        }
        let needs = needed(&coppers);
        rows.push(row("Fees, at most", (needs - total(&coppers) as i64).to_string()));
        rows.push(row("Needed, with fees", needs.to_string()));
        // The prizes of this week leave before those of the next one.
        let first = if week > now { needed(&self.prizes_of(now)) } else { 0 };
        if first > 0 {
            rows.push(row("This week needs", first.to_string()));
        }
        rows.push(row("The server has", has.to_string()));
        let mut warnings = Vec::new();
        if has < needs + first {
            let missing = needs + first - has;
            warnings
                .push(format!("Not enough: {missing} coppers are missing. Some prizes may be left to pay by hand."));
        }
        if total(&coppers) > u64::from(usual.weekly_limit) {
            warnings.push(format!("Above weekly_limit ({}): accepted for this one week only.", usual.weekly_limit));
        }
        if self.told_on_discord(week) {
            warnings.push("Discord has already announced the old prizes.".to_owned());
        }
        for warning in warnings {
            let lines = super::chatlog::wrap(&warning, WIDTH);
            rows.extend(lines.into_iter().map(|line| vec![cell(format!("$f44{line}"))]));
        }
        let number = self.payments.next_number(self.now);
        rows.push(vec![]);
        rows.push(vec![button("Change", format!("admin weekprizes yes {number}")), button("Cancel", "close")]);
        self.week_prizes.choice = Some(Choice { by: by.clone(), week, coppers, number: Some(number) });
        self.open(&by, OpenWindow::new("Change these prizes?", ICON, &[0.35, 0.65], rows).passing());
    }

    fn confirm_prizes(&mut self, login: &str, number: &str, now: i64) {
        let number = number.parse::<i64>().ok();
        let same = |c: &mut Choice| number.is_some() && c.number == number && c.by == login && c.week >= now;
        let Some(Choice { week, coppers, .. }) = self.week_prizes.choice.take_if(same) else {
            return self.refuse(login, "This question has expired, start again!");
        };
        self.close_window(login);
        self.set_prizes(login, week, coppers, now);
    }

    /// Without any coppers, they are as usual again.
    fn set_prizes(&mut self, login: &str, week: i64, coppers: Vec<u32>, now: i64) {
        let before = self.prizes_of(week);
        let (server, name) = (self.settings.key.clone(), prizes_setting(week));
        self.save(Write::Setting { server, name, value: written(&coppers) });
        self.week_prizes.saved.insert(week, coppers);
        // An older question would undo this.
        self.week_prizes.choice = None;
        self.show_week_again();
        let prizes = self.prizes_of(week);
        let which = if week == now { "this" } else { "next" };
        let list = in_words(&prizes);
        self.keep(Kind::Admin, login, &format!("Weekly prizes of {}: {list} coppers", text::date(week)), "");
        self.tell(login, format!("Prizes of {which} week: {HIGHLIGHT}{list}{MESSAGE} coppers"));
        if prizes != before && self.told_on_discord(week) {
            self.tell(login, "Discord has already announced the old prizes. That message does not change.");
        }
    }

    fn told_on_discord(&self, week: i64) -> bool {
        let told = self.store.setting(&self.settings.key, TOLD).and_then(|told| told.parse::<i64>().ok());
        told.is_some_and(|told| told >= week)
    }
}
