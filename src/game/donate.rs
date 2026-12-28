//! `/donate`: the game asks the player to confirm, then the coppers go to the
//! account of the game server.

use super::{
    session::Session,
    text::{self, color::*},
    windows::{OpenWindow, Row, cell},
};
use crate::{
    game::{Action, BillResult},
    store::Write,
};

/// Less is lost in the fees of Nadeo.
const LEAST: u32 = 10;
/// From this on, everybody reads the thanks.
const LARGE: u32 = 100;

impl Session {
    /// `/donate <coppers>`
    pub(super) fn donate(&mut self, login: &str, arguments: &str) {
        if !self.settings.donations {
            return self.refuse(login, "Donations are disabled on this server!");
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
        if !self.donating.insert(login.to_owned()) {
            return self.refuse(login, "Answer the first question of the game!");
        }
        let label = format!("Donate {coppers} coppers");
        self.act(Action::AskCoppers { login: login.into(), coppers, label });
    }

    pub(super) fn donated(&mut self, login: &str, coppers: u32, result: BillResult) {
        self.donating.remove(login);
        match result {
            BillResult::Paid => {
                let (server, at) = (self.settings.key.clone(), self.now);
                self.save(Write::Donation { server, login: login.into(), coppers, at });
                let name = self.name_of(login);
                if coppers >= LARGE {
                    self.say(format!(
                        "Received a donation of {HIGHLIGHT}{coppers}{MESSAGE} coppers from {HIGHLIGHT}{name}$z$s{MESSAGE}. Thank You!"
                    ));
                } else {
                    self.tell(
                        login,
                        format!("You made a donation of {HIGHLIGHT}{coppers}{MESSAGE} coppers. Thank You!"),
                    );
                }
            }
            BillResult::Failed(why) => self.refuse(login, format!("Transaction failed: {}", text::plain(&why))),
            // Too late to know: the game says it to the player.
            BillResult::Unknown(why) => tracing::warn!("donation of {coppers} coppers by {login}: {why}"),
        }
    }

    /// `/topdons`
    pub(super) fn top_donators(&mut self, login: &str) {
        let mut rows: Vec<Row> = Vec::new();
        for (i, (who, coppers)) in self.store.donators(100).into_iter().enumerate() {
            let mark = if who == login { IN_WINDOW } else { "" };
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
