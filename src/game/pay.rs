//! `/pay`: a master admin sends coppers from the account of the game server.
//!
//! Coppers that left cannot come back. A window first says what leaves, a
//! payment is saved before the game server hears of it, and it is sent once:
//! without a clear answer, somebody has to look at it.

use super::{
    activity::Kind,
    commands::split,
    events::{Action, BillResult},
    rank::Rank,
    session::Session,
    text::color::*,
    week::with_fees,
    windows::{OpenWindow, Row, button, cell},
};
use crate::store::{Prize, Reader, Write};
use serde::{Deserialize, Serialize};

/// The setting with the payment that left, until its end is known.
pub const PAYMENT: &str = "payment sent";
/// Characters on one row of the question.
const WIDTH: usize = 60;
const ICON: crate::ui::Icon = ("Icons128x128_1", "Coppers");
const BUSY: &str = "Another payment is being made, try again in a minute!";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    /// Who pays.
    pub by: String,
    pub login: String,
    pub coppers: u32,
    /// Week and place of the weekly prize that it is for.
    pub prize: Option<(i64, usize)>,
}

/// An order that leaves, or that may have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Payment {
    /// No other one has it.
    pub number: i64,
    pub order: Order,
    /// Coppers of the server before it.
    pub before: i64,
}

impl Payment {
    /// What is saved before it leaves.
    pub fn saved(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// One at a time.
#[derive(Default)]
enum Step {
    #[default]
    Free,
    /// The coppers of the server were asked for, for the question.
    Asked(Order),
    /// The question is on the screen. Its button only counts once.
    Shown(Order, i64),
    /// They said yes: the coppers of the server are read again.
    Confirmed(Order),
    Sent(Payment),
}

#[derive(Default)]
pub(super) struct Payments {
    step: Step,
    /// Sent before Warden started, without an answer.
    lost: Option<Payment>,
    /// The last one given.
    number: i64,
}

impl Payments {
    pub fn read(store: &Reader, server: &str) -> Self {
        let lost = store.setting(server, PAYMENT).filter(|saved| !saved.is_empty());
        let lost = lost.and_then(|saved| {
            serde_json::from_str(&saved).inspect_err(|e| tracing::error!("payment {saved} cannot be read: {e}")).ok()
        });
        Self { lost, ..Self::default() }
    }

    /// Whether coppers may leave without anybody pressing a button.
    pub fn is_busy(&self) -> bool {
        matches!(self.step, Step::Asked(_) | Step::Confirmed(_) | Step::Sent(_))
    }

    /// From the clock, so that a button from before a relaunch is no other one.
    fn next_number(&mut self, now: i64) -> i64 {
        self.number = now.max(self.number + 1);
        self.number
    }
}

impl Session {
    /// `/pay <login> <coppers>`, and its button: `/pay yes <number>`.
    pub(super) fn pay(&mut self, login: &str, arguments: &str) {
        let (to, amount) = split(arguments);
        if to == "yes"
            && let Ok(number) = amount.parse::<i64>()
            && matches!(self.payments.step, Step::Shown(_, shown) if shown == number)
        {
            return self.confirm_payment(login);
        }
        let Some(coppers) = amount.parse::<u32>().ok().filter(|c| *c > 0 && i32::try_from(*c).is_ok()) else {
            return self
                .refuse(login, format!("Use {HIGHLIGHT}/pay <login> <coppers>{ERROR} to send coppers of the server"));
        };
        if to == "yes" {
            return self.refuse(login, "This question is over, start again!");
        }
        if self.players.get(to).is_some_and(|p| !p.united) {
            return self.refuse(login, "This player has a Nations account, which cannot receive coppers!");
        }
        self.order(Order { by: login.to_owned(), login: to.to_owned(), coppers, prize: None });
    }

    /// The button of `/prizes`.
    pub(super) fn pay_prize(&mut self, login: &str, prize: Prize) {
        let Prize { week, place, login: winner, coppers } = prize;
        self.order(Order { by: login.to_owned(), login: winner, coppers, prize: Some((week, place)) });
    }

    /// Nothing leaves before the button of the question.
    fn order(&mut self, order: Order) {
        // Only in the game, whatever command it came through.
        if self.asked.is_some() {
            return self.refuse(&order.by, "This command only works in the game!");
        }
        if self.rank_of(&order.by) != Rank::MasterAdmin {
            return self.refuse(&order.by, super::commands::NO_RIGHT);
        }
        if self.payments.is_busy() || self.pays_a_prize() {
            return self.refuse(&order.by, BUSY);
        }
        self.payments.step = Step::Asked(order);
        self.act(Action::ReadCoppers);
    }

    fn confirm_payment(&mut self, login: &str) {
        let Step::Shown(order, _) = &self.payments.step else { return };
        let order = order.clone();
        if order.by != login || self.asked.is_some() {
            return self.refuse(login, "This question is for somebody else!");
        }
        if self.pays_a_prize() {
            return self.refuse(login, BUSY);
        }
        if order.prize.is_some_and(|(week, place)| self.open_prize(week, place).is_none()) {
            self.payments.step = Step::Free;
            return self.refuse(login, "This prize is not to pay!");
        }
        self.tell(login, format!("Paying {}...", self.what_leaves(&order)));
        self.payments.step = Step::Confirmed(order);
        self.act(Action::ReadCoppers);
    }

    fn what_leaves(&self, order: &Order) -> String {
        let name = self.name_of(&order.login);
        format!("{HIGHLIGHT}{}{MESSAGE} coppers to {HIGHLIGHT}{name}$z$s{MESSAGE}", order.coppers)
    }

    /// The coppers of the server were read.
    pub(super) fn coppers_to_pay(&mut self, coppers: &Result<i64, String>) {
        let (order, sure) = match std::mem::take(&mut self.payments.step) {
            Step::Asked(order) => (order, false),
            Step::Confirmed(order) => (order, true),
            other => {
                self.payments.step = other;
                return;
            }
        };
        let before = match coppers {
            Ok(coppers) => *coppers,
            Err(e) => {
                tracing::warn!("GetServerCoppers: {e}");
                return self.refuse(&order.by, "Nothing was paid: the coppers of the server cannot be read!");
            }
        };
        let needed = with_fees(order.coppers);
        if before < needed {
            let why = format!("Nothing was paid: the server has {before} coppers and needs {needed} with the fees!");
            return self.refuse(&order.by, why);
        }
        if sure { self.send_payment(order, before) } else { self.show_payment(order, before) }
    }

    fn show_payment(&mut self, order: Order, before: i64) {
        let Order { by, login, coppers, prize } = &order;
        let left = before - with_fees(*coppers);
        let row = |what: &str, value: String| vec![cell(what), cell(value)];
        let name = match self.name_of(login) {
            name if name == *login => name,
            name => format!("{name}$z  $ccc{login}"),
        };
        let mut rows: Vec<Row> = vec![
            row("To", name),
            row("Coppers", coppers.to_string()),
            row("Fees, about", (with_fees(*coppers) - i64::from(*coppers)).to_string()),
            row("The server has", before.to_string()),
            row("It keeps, about", left.to_string()),
        ];
        let mut warnings = Vec::new();
        if !self.players.contains_key(login) && self.store.player(login).is_none() {
            warnings.push("Nobody came here with this login: check it.".to_owned());
        }
        if prize.and_then(|(week, place)| self.open_prize(week, place)).is_some_and(|open| open.unclear) {
            warnings.push("This prize may have been paid already: ask the player first.".to_owned());
        }
        let prizes: i64 = self.settings.weekly_prizes.coppers.iter().filter(|c| **c > 0).map(|c| with_fees(*c)).sum();
        if left < prizes {
            warnings.push(format!("Not enough is left for the weekly prizes: they need {prizes}."));
        }
        for warning in warnings {
            let lines = super::chatlog::wrap(&warning, WIDTH);
            rows.extend(lines.into_iter().map(|line| vec![cell(format!("$f44{line}"))]));
        }
        let by = by.clone();
        let number = self.payments.next_number(self.now);
        rows.push(vec![]);
        rows.push(vec![button("Pay", format!("admin pay yes {number}")), button("Cancel", "close")]);
        self.payments.step = Step::Shown(order, number);
        self.open(&by, OpenWindow::new("Send these coppers?", ICON, &[0.35, 0.65], rows).passing());
    }

    fn send_payment(&mut self, order: Order, before: i64) {
        let payment = Payment { number: self.payments.next_number(self.now), order, before };
        self.save_payment(payment.saved());
        let Order { by, login, coppers, prize } = &payment.order;
        self.keep(Kind::Admin, by, &format!("Sends {coppers} coppers to {login}"), "");
        let label = match prize {
            Some((_, place)) => format!("Track of the Week: {place}. place"),
            None => format!("{coppers} coppers from the server"),
        };
        self.payments.step = Step::Sent(payment.clone());
        self.act(Action::PayPlayer { payment, label });
    }

    /// Empty once its end is known.
    fn save_payment(&mut self, value: String) {
        let server = self.settings.key.clone();
        self.save(Write::Setting { server, name: PAYMENT.to_owned(), value });
    }

    /// Connected again, or started: no answer comes any more for what was sent.
    pub(super) fn look_at_lost_payment(&mut self) {
        if let Step::Sent(payment) = std::mem::take(&mut self.payments.step) {
            self.leave_payment(&payment, "the game server was lost before its answer");
        }
        if let Some(payment) = self.payments.lost.take() {
            self.leave_payment(&payment, "Warden stopped before the answer of the game");
        }
    }

    /// The end of a payment, with the coppers of the server after it.
    pub(super) fn payment_ended(&mut self, payment: &Payment, result: BillResult, after: Option<i64>) {
        let here = matches!(&self.payments.step, Step::Sent(sent) if sent == payment);
        if here {
            self.payments.step = Step::Free;
        }
        let Order { by, login, coppers, prize } = &payment.order;
        let what = format!("{coppers} coppers to {login}");
        match result {
            // Also when somebody was told to look at it.
            BillResult::Paid => {
                if here {
                    self.save_payment(String::new());
                }
                let expected = with_fees(*coppers) - i64::from(*coppers);
                // Less than nothing: some were given to the server meanwhile.
                let fee = after.map(|after| payment.before - after - i64::from(*coppers)).filter(|fee| *fee >= 0);
                let (short, long) = match (fee, after) {
                    (Some(fee), Some(after)) => (
                        format!("fees {fee}, {expected} expected, {after} left"),
                        format!(
                            "Fees: {HIGHLIGHT}{fee}{MESSAGE}, {expected} were expected. The server has {HIGHLIGHT}{after}{MESSAGE} left"
                        ),
                    ),
                    _ => (format!("fees not known, {expected} expected"), "The fees are not known".to_owned()),
                };
                tracing::info!("{}: paid {what}, {short}", self.settings.key);
                self.keep(Kind::Admin, by, &format!("Paid {what}: {short}"), "");
                let text = format!("Paid {}. {long}.", self.what_leaves(&payment.order));
                self.tell_payer(by, &text);
                if let Some((week, place)) = *prize {
                    self.close_prize(week, place);
                }
            }
            _ if !here => {}
            BillResult::Failed(why) => {
                self.save_payment(String::new());
                self.keep(Kind::Admin, by, &format!("Not paid: {what}"), &why);
                let why = if why == super::NOT_SAVED { "it could not be saved" } else { "the game refused it" };
                self.tell_payer(by, &format!("{ERROR}Nothing was paid: {why}!"));
            }
            BillResult::Unknown(why) => self.leave_payment(payment, &format!("no clear answer of the game: {why}")),
        }
    }

    fn tell_payer(&mut self, login: &str, message: &str) {
        if self.players.contains_key(login) {
            self.tell(login, message);
        }
    }

    /// It may have left: Warden does not send it again.
    fn leave_payment(&mut self, payment: &Payment, why: &str) {
        self.save_payment(String::new());
        let Order { login, coppers, prize, .. } = &payment.order;
        self.alert(login, &format!("Perhaps not paid, look before paying again: {coppers} coppers"), why);
        let text = format!("{} may not have been paid: look before paying again", self.what_leaves(&payment.order));
        self.tell_masters(text);
        if let Some((week, place)) = *prize {
            self.doubt_prize(week, place, why);
        }
    }
}
