//! How long a track lasts, and the votes to stay on it.
//!
//! The game server only takes a new limit when a track starts, so Warden counts
//! the time and changes the track itself.

use super::{
    mode::Mode,
    session::{Action, CHANGE_WINDOW, Session},
    text::{self, color::*},
};
use crate::{rpc::Call, store::Write};

/// The track, and when it ends. Kept for the case that Warden is relaunched.
const TRACK_ENDS: &str = "track ends";
/// The game server changes the track by itself after this time.
const LONGEST: i64 = 4 * 3600;
/// Told to everybody this long before the end.
const REMINDERS: [i64; 2] = [600, 60];
/// Before the game server changes the track, to get the same one again.
const STAY_BEFORE: i64 = 120;
/// Left when the time was over while Warden was away.
const GRACE: i64 = 600;

#[derive(Default)]
pub(super) struct Limit {
    ends_at: Option<i64>,
    /// How long it was before the end when it was last looked at.
    told: i64,
    /// The next race on this track goes on with the time of this one.
    pub goes_on: bool,
    /// The game server was told to take the same track again.
    pub again: bool,
}

/// `1 hour`, `30 minutes`
fn long(seconds: i64) -> String {
    let count = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    if seconds % 3600 == 0 { count(seconds / 3600, "hour") } else { count((seconds + 59) / 60, "minute") }
}

impl Session {
    fn time_limit(&self) -> i64 {
        i64::from(self.settings.time_limit) * 60
    }

    /// Seconds until the track ends, when it does.
    pub(super) fn time_left(&self) -> Option<i64> {
        let ends_at = self.limit.ends_at.filter(|_| self.time_limit() > 0 && self.mode() == Mode::TimeAttack)?;
        Some((ends_at - self.now).max(0))
    }

    /// Until the track ends, or until the game server starts it again.
    fn next_change(&self) -> Option<(i64, bool)> {
        let (left, longest) = (self.time_left()?, self.race_since + LONGEST - self.now);
        Some((left.min(longest), left > longest))
    }

    fn end_track_at(&mut self, at: i64) {
        self.limit.ends_at = Some(at);
        self.limit.told = self.next_change().map_or(at - self.now, |(left, _)| left);
        let (server, name) = (self.settings.key.clone(), TRACK_ENDS.to_owned());
        self.save(Write::Setting { server, name, value: format!("{at} {}", self.map.uid) });
    }

    /// Warden begins to look after a track that is being played.
    pub(super) fn resume_limit(&mut self) {
        let limit = self.time_limit();
        self.limit = Limit::default();
        if limit == 0 {
            return;
        }
        let saved = self.store.setting(&self.settings.key, TRACK_ENDS);
        let saved = saved.as_deref().and_then(|s| s.split_once(' ')).filter(|(_, uid)| *uid == self.map.uid);
        let at = saved.and_then(|(at, _)| at.parse().ok()).unwrap_or(self.race_since + limit);
        let at = if at <= self.now { self.now + GRACE } else { at.min(self.now + limit) };
        self.end_track_at(at);
    }

    /// The race of a track begins.
    pub(super) fn begin_limit(&mut self) {
        let goes_on = std::mem::take(&mut self.limit.goes_on);
        self.limit.again = false;
        if self.time_limit() > 0 {
            let at = self.limit.ends_at.filter(|_| goes_on).unwrap_or(self.now + self.time_limit());
            self.end_track_at(at);
        }
    }

    /// Every second.
    pub(super) fn check_limit(&mut self) {
        let changing = self.change_asked.is_some_and(|at| self.now - at <= CHANGE_WINDOW);
        let Some((left, again)) = self.next_change().filter(|_| self.racing && !changing) else { return };
        if left <= 0 && !again {
            // Those who want to stay may still win their vote.
            if self.vote.as_ref().is_none_or(|v| !v.extends) {
                self.change_reason = Some("time limit".into());
                self.next_map();
            }
            return;
        }
        if again && left <= STAY_BEFORE && !std::mem::replace(&mut self.limit.again, true) {
            self.act(Action::Call(Call::new("ChooseNextChallenge", vec![self.map.file.as_str().into()])));
        }
        let before = std::mem::replace(&mut self.limit.told, left);
        let now = REMINDERS.into_iter().rfind(|&at| left <= at && before > at);
        let Some(at) = now.filter(|_| !self.players.is_empty()) else { return };
        let when = format!("{HIGHLIGHT}{}{MESSAGE}", long(at));
        self.say(if again {
            format!("The game restarts this track in {when}.")
        } else {
            format!("This track ends in {when}. {HIGHLIGHT}/extend{MESSAGE} to stay longer.")
        });
    }

    /// `/extend`
    pub(super) fn ask_to_extend(&mut self, login: &str) {
        let Some(left) = self.time_left() else { return self.refuse(login, "This track has no time limit!") };
        // One player alone does not keep a track for days.
        let early = left + self.extension() - self.time_limit();
        if early > 0 && self.vote.is_none() {
            let wait = text::duration(early + 59);
            return self.refuse(login, format!("This track can be extended in {wait}!"));
        }
        self.start_vote(login, true);
    }

    fn extension(&self) -> i64 {
        (i64::from(self.settings.extension) * 60).min(self.time_limit())
    }

    pub(super) fn extend(&mut self) {
        let Some(at) = self.limit.ends_at else { return };
        self.end_track_at(at.max(self.now) + self.extension());
        self.say(format!("This track lasts {HIGHLIGHT}{}{MESSAGE} longer.", long(self.extension())));
    }
}
