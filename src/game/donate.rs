//! `/donate`: the game asks the player to confirm, then the coppers go to the
//! account of the game server. A bill is on disk until the game says how it
//! ended, so that each one counts once, even when Warden restarts meanwhile.

use super::{
    session::Session,
    text::color::*,
    windows::{OpenWindow, Row, cell},
};
use crate::{
    game::{Action, BillResult, REFUSED},
    store::Write,
};
use std::cmp::Reverse;

/// Less is lost in the fees of Nadeo.
const LEAST: u32 = 10;
/// From this on, everybody reads the thanks.
const LARGE: u32 = 100;
/// Seconds without an answer until the game may ask the same player again. The
/// first question still counts if they say yes later.
const FORGOTTEN: i64 = 5 * 60;
/// Seconds after which nobody answers any more.
pub const BILL_LIFE: i64 = 24 * 3600;

impl Session {
    /// `/donate <coppers>`
    pub(super) fn donate(&mut self, login: &str, arguments: &str) {
        if !self.players.get(login).is_some_and(|p| p.united) {
            return self.refuse(login, "This requires a TM United Forever account!");
        }
        let Ok(coppers) = arguments.trim().parse::<u32>() else {
            return self
                .refuse(login, format!("Use {HIGHLIGHT}/donate <number>{ERROR} to donate coppers to the server"));
        };
        if coppers < LEAST {
            return self.refuse(login, format!("Minimum donation amount is {HIGHLIGHT}{LEAST}{ERROR} coppers!"));
        }
        // More would not fit in what the game server reads.
        if i32::try_from(coppers).is_err() {
            return self.refuse(login, "That is too much!");
        }
        if self.donating.get(login).is_some_and(|asked| self.now - asked < FORGOTTEN) {
            return self.refuse(login, "Answer the last donation request first!");
        }
        self.donating.insert(login.to_owned(), self.now);
        let label = format!("Donate {coppers} coppers");
        self.act(Action::AskCoppers { login: login.into(), coppers, label });
    }

    /// The questions that Warden asked before it stopped, or before it lost the
    /// game server: the player may have said yes since.
    pub(super) fn watch_bills(&mut self) {
        self.donating.clear();
        for bill in self.store.open_bills(&self.settings.key, self.now - BILL_LIFE) {
            self.donating.insert(bill.login.clone(), bill.at);
            self.act(Action::WatchBill(bill));
        }
    }

    pub(super) fn donated(&mut self, bill: Option<i64>, login: &str, coppers: u32, result: BillResult) {
        self.donating.remove(login);
        // An unclear one stays open, and is looked at again at the next start.
        if let Some(id) = bill.filter(|_| !matches!(result, BillResult::Unknown(_))) {
            let (server, at) = (self.settings.key.clone(), self.now);
            self.save(Write::BillEnded { server, id, paid: result == BillResult::Paid, at });
        }
        let here = self.players.contains_key(login);
        match result {
            BillResult::Paid => {
                self.mix_fees();
                let name = self.name_of(login);
                if coppers >= LARGE {
                    self.say(format!(
                        "Received a donation of {HIGHLIGHT}{coppers}{MESSAGE} coppers from {HIGHLIGHT}{name}$z$s{MESSAGE}. Thank You!"
                    ));
                } else if here {
                    self.tell(
                        login,
                        format!("You made a donation of {HIGHLIGHT}{coppers}{MESSAGE} coppers. Thank You!"),
                    );
                }
            }
            BillResult::Failed(_) if !here => {}
            BillResult::Failed(why) if why == REFUSED => self.refuse(login, "Transaction refused!"),
            BillResult::Failed(_) => self.refuse(login, "Transaction failed!"),
            BillResult::Unknown(why) => tracing::warn!("donation of {coppers} coppers by {login}: {why}"),
        }
    }

    /// `/topdons`
    pub(super) fn top_donators(&mut self, login: &str) {
        let mut rows: Vec<Row> = Vec::new();
        let mut all = self.by_player(self.store.donators(100), |sum, more| *sum += more);
        all.sort_by_key(|(_, coppers)| Reverse(*coppers));
        for (i, (who, coppers)) in all.into_iter().enumerate() {
            let mark = if self.accounts.same(&who, login) { IN_WINDOW } else { "" };
            rows.push(vec![
                cell(format!("{mark}{}.", i + 1)),
                Self::player_cell(&self.name_of(&who), &who),
                cell(format!("{mark}{coppers}")),
            ]);
        }
        if rows.is_empty() {
            return self.refuse(login, "No donations yet!");
        }
        let window = OpenWindow::new("Top Donators", ("Icons128x128_1", "Coppers"), &[0.1, 0.6, 0.3], rows);
        self.open(login, window.heading(&["Rank", "Player", "Coppers"]));
    }
}
