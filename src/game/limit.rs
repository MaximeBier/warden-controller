//! How long a track lasts, and the votes to stay on it.
//!
//! The game server only takes a new limit when a track starts, so Warden counts
//! the time and changes the track itself.

use super::{
    activity::Kind,
    commands::split,
    mode::Mode,
    rank::Right,
    session::{CHANGE_WINDOW, Session},
    text::{self, color::*},
};
use crate::store::{Reader, Write};

/// The track, and when it ends. Kept for the case that Warden is relaunched.
const TRACK_ENDS: &str = "track ends";
/// Told to everybody this long before the end.
const REMINDERS: [i64; 2] = [600, 60];
/// What a master admin chose in the game, before what the configuration says.
const CHOSEN: &str = "time limit";
/// A day, for the case of a wrong number.
const MOST: u32 = 1440;
pub(super) const NO_LIMIT: &str = "This track has no time limit!";
/// Left when the time was over while Warden was away.
const GRACE: i64 = 600;

#[derive(Default)]
pub(super) struct Limit {
    ends_at: Option<i64>,
    /// How long it was before the end when it was last looked at.
    told: i64,
    /// The next race on this track goes on with the time of this one.
    pub goes_on: bool,
}

/// `1 hour`, `30 minutes`
fn long(seconds: i64) -> String {
    let count = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    if seconds % 3600 == 0 { count(seconds / 3600, "hour") } else { count((seconds + 59) / 60, "minute") }
}

/// `1 hour 30 minutes`, `90 seconds` as `1 minute 30 seconds`
fn exactly(seconds: i64) -> String {
    let parts = [(seconds / 3600, "hour"), (seconds / 60 % 60, "minute"), (seconds % 60, "second")];
    let words = |(n, unit): (i64, &str)| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    parts.into_iter().filter(|(n, _)| *n > 0).map(words).collect::<Vec<_>>().join(" ")
}

/// Seconds in `45`, `1h30`, `1.5 hours`, `2 min 30`, `90s` or `01:30:00`.
/// Without a unit, minutes, or what comes after the unit before.
fn read_time(text: &str) -> Option<i64> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let clock: Vec<&str> = text.split(':').collect();
    if let [h, m, s] = clock[..] {
        let [h, m, s] = [h, m, s].map(|n| n.trim().parse::<u32>().ok());
        return in_a_day(f64::from(h?) * 3600.0 + f64::from(m?) * 60.0 + f64::from(s?));
    }
    let (mut rest, mut total, mut next) = (text.as_str(), 0.0, Some(60.0));
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
        let number: f64 = rest[..end].parse().ok()?;
        rest = rest[end..].trim_start();
        let end = rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len());
        let unit = match &rest[..end] {
            "" => next?,
            "h" | "hr" | "hrs" | "hour" | "hours" | "heure" | "heures" => 3600.0,
            "m" | "mn" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "s" | "sec" | "secs" | "second" | "seconds" | "seconde" | "secondes" => 1.0,
            _ => return None,
        };
        next = [(3600.0, 60.0), (60.0, 1.0)].into_iter().find(|(u, _)| *u == unit).map(|(_, below)| below);
        total += number * unit;
        rest = rest[end..].trim_start();
    }
    in_a_day(total)
}

fn in_a_day(seconds: f64) -> Option<i64> {
    let seconds = seconds.round();
    (1.0..=f64::from(MOST) * 60.0).contains(&seconds).then_some(seconds as i64)
}

/// Minutes of a track, and those that `/extend` adds.
pub(super) fn chosen_limit(store: &Reader, server: &str) -> Option<(u32, u32)> {
    let saved = store.setting(server, CHOSEN)?;
    let (limit, extension) = saved.split_once(' ')?;
    Some((limit.parse().ok()?, extension.parse().ok()?))
}

impl Session {
    fn time_limit(&self) -> i64 {
        i64::from(self.settings.time_limit) * 60
    }

    /// Seconds until the track ends, when it does.
    pub(super) fn time_left(&self) -> Option<i64> {
        let ends_at = self.limit.ends_at.filter(|_| self.mode() == Mode::TimeAttack)?;
        Some((ends_at - self.now).max(0))
    }

    fn end_track_at(&mut self, at: i64) {
        self.limit.ends_at = Some(at);
        self.limit.told = at - self.now;
        let (server, name) = (self.settings.key.clone(), TRACK_ENDS.to_owned());
        self.save(Write::Setting { server, name, value: format!("{at} {}", self.map.uid) });
    }

    /// Warden begins to look after a track that is being played.
    pub(super) fn resume_limit(&mut self) {
        let limit = self.time_limit();
        self.limit = Limit::default();
        let saved = self.store.setting(&self.settings.key, TRACK_ENDS);
        let saved = saved.as_deref().and_then(|s| s.split_once(' ')).filter(|(_, uid)| *uid == self.map.uid);
        let saved = saved.and_then(|(at, _)| at.parse().ok());
        if limit == 0 {
            // `/timeleft` may have given it one.
            if let Some(at) = saved.filter(|at| *at > self.now) {
                self.end_track_at(at);
            }
            return;
        }
        let at = saved.unwrap_or(self.played_since + limit);
        let at = if at <= self.now { self.now + GRACE } else { at };
        self.end_track_at(at);
    }

    /// The race of a track begins.
    pub(super) fn begin_limit(&mut self) {
        let goes_on = std::mem::take(&mut self.limit.goes_on);
        let usual = (self.time_limit() > 0).then(|| self.now + self.time_limit());
        match self.limit.ends_at.filter(|_| goes_on).or(usual) {
            Some(at) => self.end_track_at(at),
            None => self.end_never(),
        }
    }

    fn end_never(&mut self) {
        if self.limit.ends_at.take().is_some() {
            let (server, name) = (self.settings.key.clone(), TRACK_ENDS.to_owned());
            self.save(Write::Setting { server, name, value: String::new() });
        }
    }

    /// Every second.
    pub(super) fn check_limit(&mut self) {
        let changing = self.change_asked.is_some_and(|at| self.now - at <= CHANGE_WINDOW);
        let Some(left) = self.time_left().filter(|_| self.racing && !changing) else { return };
        if left <= 0 {
            // Those who want to stay may still win their vote.
            if self.vote.as_ref().is_none_or(|v| !v.extends) {
                self.change_reason = Some("time limit".into());
                self.next_map();
            }
            return;
        }
        let before = std::mem::replace(&mut self.limit.told, left);
        let now = REMINDERS.into_iter().rfind(|&at| left <= at && before > at);
        let Some(at) = now.filter(|_| !self.players.is_empty()) else { return };
        let when = format!("{HIGHLIGHT}{}{MESSAGE}", long(at));
        self.say(format!("This track ends in {when}. {HIGHLIGHT}/extend{MESSAGE} to stay longer."));
    }

    /// `/extend`
    pub(super) fn ask_to_extend(&mut self, login: &str) {
        if self.time_left().is_none() {
            return self.refuse(login, NO_LIMIT);
        }
        if !self.can(login, Right::SkipMap) {
            return self.start_vote(login, true);
        }
        if self.vote.as_ref().is_some_and(|v| v.extends) {
            self.end_vote();
        }
        self.add_time();
        let (who, time) = (self.signed(login), long(self.extension()));
        self.keep(Kind::Track, login, &format!("Extended the track by {time}"), "");
        self.say(format!("{who} extends this track by {HIGHLIGHT}{time}{ADMIN}."));
    }

    /// `/timelimit <minutes> [extension]`
    pub(super) fn choose_limit(&mut self, login: &str, arguments: &str) {
        let (limit, extension) = split(arguments);
        let old = self.settings.extension.to_string();
        let extension = if extension.is_empty() { &*old } else { extension };
        let minutes = |text: &str| text.parse::<u32>().ok().filter(|n| *n <= MOST);
        let (Some(limit), Some(extension)) = (minutes(limit), minutes(extension).filter(|n| *n > 0)) else {
            return self.refuse(login, format!("You must include minutes from 0 to {MOST}, like 180 or 180 60!"));
        };
        (self.settings.time_limit, self.settings.extension) = (limit, extension);
        let (server, name) = (self.settings.key.clone(), CHOSEN.to_owned());
        self.save(Write::Setting { server, name, value: format!("{limit} {extension}") });
        let who = self.signed(login);
        if limit == 0 {
            self.end_never();
            return self.say(format!("{who} removes the time limit."));
        }
        self.end_track_at((self.played_since + self.time_limit()).max(self.now + GRACE));
        self.say(format!("{who} sets the time limit to {HIGHLIGHT}{}{ADMIN}.", long(self.time_limit())));
    }

    /// `/timeleft <time>`, of this track only.
    pub(super) fn choose_time_left(&mut self, login: &str, arguments: &str) {
        if arguments.is_empty() {
            return match self.time_left() {
                Some(left) => self.tell(login, format!("Time left: {HIGHLIGHT}{}{MESSAGE}.", text::countdown(left))),
                None => self.refuse(login, NO_LIMIT),
            };
        }
        if self.mode() != Mode::TimeAttack {
            return self.refuse(login, "Only in Time Attack!");
        }
        let Some(left) = read_time(arguments) else {
            return self.refuse(login, "You must include a time, like 45, 1h30 or 90s!");
        };
        self.end_track_at(self.now + left);
        let (who, time) = (self.signed(login), exactly(left));
        self.keep(Kind::Track, login, &format!("Set the time left to {time}"), "");
        self.say(format!("{who} sets the time left to {HIGHLIGHT}{time}{ADMIN}."));
    }

    fn extension(&self) -> i64 {
        i64::from(self.settings.extension) * 60
    }

    fn add_time(&mut self) {
        let at = self.limit.ends_at.unwrap_or(self.now);
        self.end_track_at(at.max(self.now) + self.extension());
    }

    pub(super) fn extend(&mut self) {
        self.add_time();
        self.say(format!("This track lasts {HIGHLIGHT}{}{MESSAGE} longer.", long(self.extension())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_however_they_are_written() {
        for (text, seconds) in [
            ("45", 2700),
            ("1h", 3600),
            ("90s", 90),
            ("1h30", 5400),
            ("1h 30m", 5400),
            ("90 min", 5400),
            ("2 Hours", 7200),
            ("1.5h", 5400),
            ("1,5 h", 5400),
            ("2min30", 150),
            ("1h 2m 3s", 3723),
            ("30 seconds", 30),
            ("01:11:55", 4315),
        ] {
            assert_eq!(read_time(text), Some(seconds), "{text}");
        }
        for text in
            ["", "0", "x", "h", "10x", "-5", "90s 3", "1..2", "5000", "1:2:x", "1:30", "4000000000:4000000000:1"]
        {
            assert_eq!(read_time(text), None, "{text}");
        }
        assert_eq!([5400, 90, 60].map(exactly), ["1 hour 30 minutes", "1 minute 30 seconds", "1 minute"]);
    }
}
