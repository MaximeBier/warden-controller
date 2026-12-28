//! Votes to skip the map, or to stay on it longer. One at a time.

use std::collections::BTreeMap;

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
