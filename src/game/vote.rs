//! Votes to skip the map, or to stay on it longer. One at a time.

use super::{activity::Kind, player::Player, session::Session, text::color::*};
use crate::ui::{Slot, View, VotePanel};
use std::collections::BTreeMap;

/// Without activity for this long, a player at the start no longer counts in votes.
const IDLE_IN_VOTES: i64 = 10 * 60;
const VOTE_PAUSE: i64 = 60;

pub const DURATION: i64 = 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Vote {
    pub started_by: String,
    pub ends_at: i64,
    /// To stay on the map, not to skip it.
    pub extends: bool,
    ballots: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
}

impl Vote {
    pub fn new(login: &str, now: i64, extends: bool) -> Self {
        Self {
            started_by: login.into(),
            ends_at: now + DURATION,
            extends,
            ballots: BTreeMap::from([(login.into(), true)]),
        }
    }

    /// Returns false when nothing changed.
    pub fn cast(&mut self, login: &str, yes: bool) -> bool {
        self.ballots.insert(login.into(), yes) != Some(yes)
    }

    pub fn of(&self, login: &str) -> Option<bool> {
        self.ballots.get(login).copied()
    }

    /// Seconds left, in steps: a page that changes under the mouse loses clicks.
    pub fn left(&self, now: i64) -> i64 {
        const STEP: i64 = 5;
        ((self.ends_at - now).max(0) + STEP - 1) / STEP * STEP
    }

    /// Yes votes and votes needed, among the players who are driving.
    pub fn count(&self, voters: &[&str]) -> (usize, usize) {
        let yes = voters.iter().filter(|v| self.ballots.get(**v) == Some(&true)).count();
        (yes, voters.len() / 2 + 1)
    }

    /// The result, once it cannot change or the time is over.
    pub fn outcome(&self, voters: &[&str], now: i64) -> Option<Outcome> {
        let (yes, needed) = self.count(voters);
        let undecided = voters.iter().filter(|v| !self.ballots.contains_key(**v)).count();
        if !voters.is_empty() && yes >= needed {
            Some(Outcome::Passed)
        } else if yes + undecided < needed || now >= self.ends_at {
            Some(Outcome::Failed)
        } else {
            None
        }
    }
}

impl Session {
    /// Players who are really driving. When nobody is, everybody votes.
    fn voters(&self) -> Vec<&str> {
        let driving =
            |p: &&Player| !p.spectator && (!p.run.checkpoints().is_empty() || self.now - p.last_active < IDLE_IN_VOTES);
        let voters: Vec<&str> = self.players.values().filter(driving).map(|p| p.login.as_str()).collect();
        if voters.is_empty() { self.players.keys().map(String::as_str).collect() } else { voters }
    }

    pub(super) fn start_vote(&mut self, login: &str, extends: bool) {
        match &self.vote {
            Some(vote) if vote.extends == extends => return self.cast(login, true),
            Some(_) => return self.refuse(login, "There is already another vote!"),
            None => {}
        }
        let wait = self.no_vote_before[usize::from(extends)] - self.now;
        if wait > 0 {
            return self.refuse(login, format!("Next vote available in {wait} seconds!"));
        }
        // One who watches may want to stay as well.
        if !extends && !self.voters().contains(&login) {
            return self.refuse(login, "Spectators not allowed to start votes!");
        }
        self.vote = Some(Vote::new(login, self.now, extends));
        let what = if extends { "extend" } else { "skip" };
        self.note(Kind::Vote, login, format!("Asked to {what} the track"));
        if self.voters().iter().any(|v| *v != login) {
            let name = self.name_of(login);
            let keys = format!("{HIGHLIGHT}F5{VOTE}: yes, {HIGHLIGHT}F6{VOTE}: no.");
            self.say(format!("{HIGHLIGHT}{name}$z$s{VOTE} is requesting to {what} this track. {keys}"));
        }
        self.refresh_vote();
    }

    pub(super) fn cast(&mut self, login: &str, yes: bool) {
        if self.vote.is_none() {
            return self.refuse(login, "There is no vote right now!");
        }
        if !self.voters().contains(&login) {
            return self.refuse(login, "Spectators not allowed to vote!");
        }
        if self.vote.as_mut().unwrap().cast(login, yes) {
            self.note(Kind::Vote, login, if yes { "Voted Yes" } else { "Voted No" });
            self.refresh_vote();
        }
    }

    pub(super) fn show_vote(&mut self, login: &str) {
        let Some(vote) = &self.vote else { return };
        let voters = self.voters();
        let (yes, needed) = vote.count(&voters);
        let may_vote = voters.contains(&login);
        let panel =
            VotePanel { extends: vote.extends, yes, needed, left: vote.left(self.now), own: vote.of(login), may_vote };
        self.show(login, View::Vote(panel));
    }

    pub(super) fn refresh_vote(&mut self) {
        let Some(vote) = &self.vote else { return };
        let (yes, needed) = vote.count(&self.voters());
        let (asked_by, extends) = (vote.started_by.clone(), vote.extends);
        let what = if extends { "extend" } else { "skip" };
        match vote.outcome(&self.voters(), self.now) {
            Some(Outcome::Passed) => {
                self.say(format!("{VOTE}Vote Passed!"));
                self.keep(Kind::Vote, "", &format!("Vote to {what} passed, {yes}/{needed}"), "");
                if extends {
                    self.end_vote();
                    return self.extend();
                }
                self.change_reason = Some(format!("vote of {asked_by}"));
                self.next_map();
            }
            Some(Outcome::Failed) => {
                self.say(format!("{VOTE}Vote Failed!"));
                self.keep(Kind::Vote, "", &format!("Vote to {what} failed, {yes}/{needed}"), "");
                self.no_vote_before[usize::from(extends)] = self.now + VOTE_PAUSE;
                self.end_vote();
            }
            None => {
                for login in self.logins() {
                    self.show_vote(&login);
                }
            }
        }
    }

    /// Closes the vote without a result.
    pub(super) fn end_vote(&mut self) {
        if self.vote.take().is_some() {
            for login in self.logins() {
                self.hide(&login, Slot::Vote);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_than_half_of_the_voters_is_needed() {
        let mut vote = Vote::new("a", 0, false);
        assert_eq!(vote.outcome(&["a"], 0), Some(Outcome::Passed));
        assert_eq!(vote.outcome(&["a", "b"], 0), None);
        vote.cast("b", false);
        assert_eq!(vote.outcome(&["a", "b"], 0), Some(Outcome::Failed));
        assert_eq!(vote.outcome(&["a", "b", "c"], 0), None);
        assert_eq!(vote.outcome(&["a", "b", "c"], DURATION), Some(Outcome::Failed));
        vote.cast("c", true);
        assert_eq!(vote.outcome(&["a", "b", "c"], 0), Some(Outcome::Passed));
        assert_eq!(vote.outcome(&["a"], 0), Some(Outcome::Passed), "players who left no longer count");
    }
}
