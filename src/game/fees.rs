//! What a payment costs. The game takes its fees from the account of the server
//! some minutes after the coppers left: they are kept aside until then, and
//! only told once they were seen.

use super::{activity::Kind, events::Action, session::Session, text::color::*};

/// Seconds between two looks at the coppers of the server.
const READ_AGAIN: i64 = 10 * 60;
/// How often they are looked at, at most.
const READS: u8 = 6;

/// What may leave, as XAseco counts it.
pub(super) fn with_fees(coppers: u32) -> i64 {
    i64::from(coppers) + 2 + (i64::from(coppers) * 5 + 99) / 100
}

/// Of the payments that left lately, counted together: nothing says which one
/// a fee is for.
pub(super) struct Fees {
    /// Coppers of the server before the first one.
    before: i64,
    paid: i64,
    /// The most that is expected.
    expected: i64,
    /// Something else changed the coppers of the server meanwhile.
    mixed: bool,
    /// Who used `/pay`.
    payer: Option<String>,
    read_at: i64,
    reads: u8,
    asked: bool,
    last: Option<i64>,
}

impl Session {
    /// Coppers left the server, or may have when it is not `sure`.
    pub(super) fn wait_for_fees(&mut self, before: i64, coppers: u32, payer: Option<&str>, sure: bool) {
        let read_at = self.now + READ_AGAIN;
        let earlier = self.fees.take();
        let earlier = earlier.unwrap_or(Fees {
            before,
            paid: 0,
            expected: 0,
            mixed: false,
            payer: None,
            read_at,
            reads: 0,
            asked: false,
            last: None,
        });
        self.fees = Some(Fees {
            paid: earlier.paid + i64::from(coppers),
            expected: earlier.expected + with_fees(coppers) - i64::from(coppers),
            mixed: earlier.mixed || !sure,
            payer: payer.map(str::to_owned).or(earlier.payer),
            read_at,
            reads: 0,
            asked: false,
            last: None,
            ..earlier
        });
    }

    /// What the server can still pay: without the fees that the game has not taken yet.
    pub(super) fn without_fees(&self, coppers: i64) -> i64 {
        let Some(fees) = &self.fees else { return coppers };
        let taken = (fees.before - fees.paid - coppers).clamp(0, fees.expected);
        coppers - (fees.expected - taken)
    }

    /// A donation came: the fees cannot be told from it.
    pub(super) fn mix_fees(&mut self) {
        if let Some(fees) = &mut self.fees {
            fees.mixed = true;
        }
    }

    pub(super) fn look_at_fees(&mut self) {
        if self.payments.is_busy() || self.pays_a_prize() {
            return;
        }
        if let Some(fees) = self.fees.as_mut().filter(|f| !f.asked && f.read_at <= self.now) {
            fees.asked = true;
            self.act(Action::ReadCoppers);
        }
    }

    /// Connected again: the answer is lost.
    pub(super) fn ask_for_fees_again(&mut self) {
        if let Some(fees) = &mut self.fees {
            fees.asked = false;
        }
    }

    pub(super) fn fees_read(&mut self, coppers: &Result<i64, String>) {
        let Some(fees) = self.fees.as_mut().filter(|f| f.asked) else { return };
        fees.asked = false;
        fees.reads += 1;
        fees.read_at = self.now + READ_AGAIN;
        let taken = coppers.as_ref().ok().map(|left| fees.before - fees.paid - left);
        tracing::info!("{}: {} coppers paid, fees until now: {taken:?}", self.settings.key, fees.paid);
        // Twice the same, or they may still grow.
        let done = taken.is_some_and(|n| n > 0) && taken == fees.last;
        fees.last = taken;
        if !done && fees.reads < READS {
            return;
        }
        let Some(Fees { before, paid, mixed, payer, .. }) = self.fees.take() else { return };
        let Some(taken) = taken.filter(|n| *n >= 0 && !mixed) else {
            return self.keep(Kind::Warden, "", &format!("Fees of {paid} coppers paid: not known"), "");
        };
        let left = before - paid - taken;
        self.keep(Kind::Warden, "", &format!("Fees of {paid} coppers paid: {taken}, {left} left"), "");
        if let Some(payer) = payer.filter(|p| self.players.contains_key(p)) {
            let text = format!(
                "Fees of the {HIGHLIGHT}{paid}{MESSAGE} coppers paid: {HIGHLIGHT}{taken}{MESSAGE}. The server has {HIGHLIGHT}{left}{MESSAGE} left"
            );
            self.tell(&payer, text);
        }
    }
}
