//! `/week`: a track of the week, and who is the fastest on it.
//!
//! Only the times driven that week count, so everybody starts again on Monday.
//! The track is played like any other one: nothing puts it before the others.

use super::{
    MapInfo,
    activity::Kind,
    commands::split,
    rank::Right,
    session::Session,
    text::{self, color::*},
    windows::{OpenWindow, Row, Tab, cell},
};
use crate::store::{WeeklyTrack, Write};
use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

const DAY: i64 = 86_400;
/// The setting with the track a master admin chose.
const NEXT: &str = "next track of the week";
/// A track comes back by itself after this many weeks at least.
const NOT_AGAIN: usize = 20;
const ICON: crate::ui::Icon = ("Icons128x128_1", "Rankings");

#[derive(Default)]
pub(super) struct Week {
    /// Of now, once it was read.
    current: Option<WeeklyTrack>,
    /// Who won the week before.
    winner: Option<String>,
    /// The last minute it was looked at.
    checked: i64,
}

/// The Monday of this moment, in days since 1970, which was a Thursday.
fn monday(local: i64) -> i64 {
    let day = local.div_euclid(DAY);
    day - (day + 3).rem_euclid(7)
}

fn left(seconds: i64) -> String {
    let count = |n: i64, unit: &str| format!("{n} {unit}{} left", if n == 1 { "" } else { "s" });
    match seconds {
        s if s >= DAY => count(s / DAY, "day"),
        s if s >= 3600 => count(s / 3600, "hour"),
        s => count(s.max(60) / 60, "minute"),
    }
}

impl Session {
    fn local_now(&self) -> Option<i64> {
        self.store.local_time(self.now).map(|(_, offset)| self.now + offset)
    }

    /// Once a minute: whether a new week began.
    pub(super) fn check_week(&mut self) {
        let minute = self.now / 60;
        if !self.settings.weekly_track || self.week.checked == minute || self.maps.is_empty() {
            return;
        }
        self.week.checked = minute;
        let Some(week) = self.local_now().map(monday) else { return };
        if self.week.current.is_none() {
            let last = self.store.weekly_tracks(&self.settings.key, 2);
            self.week.winner =
                last.iter().find(|w| w.week == week - 7).and_then(|w| Some(w.winner.as_ref()?.0.clone()));
            self.week.current = last.into_iter().next();
        }
        match self.week.current.clone() {
            // The clock may go back.
            Some(current) if current.week >= week => {
                if self.find_map(&current.uid).is_none()
                    && let Some(map) = self.track_for(week)
                {
                    self.begin_week(week, &map);
                }
            }
            current => {
                let Some(map) = self.track_for(week) else { return };
                if let Some(over) = current {
                    self.end_week(&over, week);
                }
                self.begin_week(week, &map);
            }
        }
    }

    /// The one that was chosen, else any that was not there lately.
    fn track_for(&self, week: i64) -> Option<MapInfo> {
        let known = self.store.map_facts();
        let mut maps: Vec<&MapInfo> = self.maps.iter().filter(|m| known.contains_key(&m.uid)).collect();
        let chosen = self.next_of_week();
        if let Some(map) = maps.iter().find(|m| chosen.as_ref() == Some(&m.uid)) {
            return Some((*map).clone());
        }
        let lately = self.store.weekly_tracks(&self.settings.key, NOT_AGAIN);
        let lately: HashSet<&str> = lately.iter().map(|w| w.uid.as_str()).collect();
        if maps.iter().any(|m| !lately.contains(m.uid.as_str())) {
            maps.retain(|m| !lately.contains(m.uid.as_str()));
        }
        let mut dice = DefaultHasher::new();
        (week, &self.settings.key).hash(&mut dice);
        let place = dice.finish().checked_rem(maps.len() as u64)?;
        Some(maps[place as usize].clone())
    }

    fn next_of_week(&self) -> Option<String> {
        self.week_choice.clone().or_else(|| self.store.setting(&self.settings.key, NEXT)).filter(|uid| !uid.is_empty())
    }

    fn choose_next(&mut self, uid: &str) {
        let (server, name) = (self.settings.key.clone(), NEXT.to_owned());
        self.save(Write::Setting { server, name, value: uid.to_owned() });
        self.week_choice = Some(uid.to_owned());
    }

    fn begin_week(&mut self, week: i64, map: &MapInfo) {
        if self.next_of_week().as_ref() == Some(&map.uid) {
            self.choose_next("");
        }
        self.keep(Kind::Track, "", &format!("Track of the week: {}", text::plain(&map.name)), "");
        self.say(format!("Track of the Week: {HIGHLIGHT}{}$z$s{MESSAGE}", text::colored(&map.name)));
        let track = WeeklyTrack { week, uid: map.uid.clone(), name: map.name.clone(), winner: None };
        self.save(Write::WeeklyTrack { server: self.settings.key.clone(), track: track.clone() });
        self.week.current = Some(track);
    }

    fn end_week(&mut self, over: &WeeklyTrack, now: i64) {
        let best = self.store.weekly_times(&over.uid, over.week).into_iter().next();
        let winner = best.map(|r| (r.login, r.time));
        // Warden may have been stopped for some weeks.
        self.week.winner = winner.as_ref().map(|w| w.0.clone()).filter(|_| over.week == now - 7);
        if let Some((login, time)) = &winner {
            let (name, track) = (self.name_of(login), text::colored(&over.name));
            self.say(format!(
                "{HIGHLIGHT}{name}$z$s{MESSAGE} wins the Track of the Week: {HIGHLIGHT}{track}$z$s{MESSAGE}  {HIGHLIGHT}{}",
                text::time(*time)
            ));
            self.keep(Kind::Player, login, &format!("Won the track of the week {}", text::plain(&over.name)), "");
        }
        self.save(Write::WeeklyTrack {
            server: self.settings.key.clone(),
            track: WeeklyTrack { winner, ..over.clone() },
        });
    }

    pub(super) fn won_last_week(&self, login: &str) -> bool {
        self.week.winner.as_deref() == Some(login)
    }

    /// When it starts.
    pub(super) fn tell_week(&mut self) {
        let Some(current) = self.week.current.clone().filter(|w| w.uid == self.map.uid) else { return };
        let best = self.store.weekly_times(&current.uid, current.week).into_iter().next();
        let best = best.map_or_else(
            || "No time yet.".to_owned(),
            |r| {
                format!(
                    "Best time: {HIGHLIGHT}{}{MESSAGE} by {HIGHLIGHT}{}",
                    text::time(r.time),
                    self.name_of(&r.login)
                )
            },
        );
        self.say(format!("Track of the Week! {best}"));
    }

    /// `/week [winners]`
    pub(super) fn week_window(&mut self, login: &str, arguments: &str) {
        let Some(current) = self.week.current.clone() else {
            return self.refuse(login, "There is no track of the week yet!");
        };
        let winners = split(arguments).0.eq_ignore_ascii_case("winners");
        let tab = |text: &str, command: &str, selected| Tab { text: text.into(), command: command.into(), selected };
        let tabs = vec![tab("This week", "week", !winners), tab("Winners", "week winners", winners)];
        if winners {
            let past = self.store.weekly_tracks(&self.settings.key, 100).into_iter().filter(|w| w.week < current.week);
            let row = |w: WeeklyTrack| -> Row {
                let date = time::Date::from_julian_day(2_440_588 + w.week as i32);
                let date = date.map_or_else(
                    |_| String::new(),
                    |d| format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year()),
                );
                let (winner, time) = match &w.winner {
                    Some((login, time)) => (Self::player_cell(&self.name_of(login), login), text::time(*time)),
                    None => (cell("--"), "--".to_owned()),
                };
                vec![cell(date), self.track_cell(&w.uid, &w.name), winner, cell(time)]
            };
            let mut rows: Vec<Row> = past.map(row).collect();
            if rows.is_empty() {
                rows.push(vec![cell(""), cell("No winners yet.")]);
            }
            let window = OpenWindow::new("Track of the Week", ICON, &[0.18, 0.4, 0.27, 0.17], rows);
            let window = window.wide().heading(&["Week of", "Track", "Winner", "Time"]).tabs(tabs);
            return self.open(login, window);
        }
        let times = self.store.weekly_times(&current.uid, current.week);
        let first = times.first().map_or(0, |r| r.time);
        let row = |(i, r): (usize, &super::records::Record)| -> Row {
            let m = if r.login == login { IN_WINDOW } else { "" };
            let gap = if i == 0 { "--".to_owned() } else { text::gap(i64::from(r.time) - i64::from(first)) };
            vec![
                cell(format!("{m}{}.", i + 1)),
                Self::player_cell(&r.nickname, &r.login),
                cell(format!("{m}{}", text::time(r.time))),
                cell(format!("{m}{gap}")),
            ]
        };
        let mut rows: Vec<Row> = times.iter().enumerate().map(row).collect();
        if rows.is_empty() {
            rows.push(vec![cell(""), cell("No time yet.")]);
        }
        let mut actions = vec![tab("Play it", &format!("juke uid:{}", current.uid), false)];
        if self.can(login, Right::ServerSettings) {
            let next = self.next_of_week().and_then(|uid| self.find_map(&uid).map(|m| text::plain(&m.name)));
            let next = next.map_or("Choose next week".into(), |name| {
                format!("Next week: {}", name.chars().take(18).collect::<String>())
            });
            actions.push(tab(&next, "help do admin nextweek", false));
        }
        let end = (current.week + 7) * DAY;
        let left = self.local_now().map_or_else(String::new, |now| left(end - now));
        let title = format!("Track of the Week: {}$z  {left}", text::colored(&current.name));
        let window = OpenWindow::new(title, ICON, &[0.1, 0.5, 0.22, 0.2], rows);
        let window = window.wide().heading(&["Rank", "Player", "Time", "Gap"]).tabs(tabs).actions(actions);
        self.open(login, window);
    }

    /// `/nextweek <track>` and `/thisweek <track>`
    pub(super) fn choose_week(&mut self, login: &str, track: &str, now: bool) {
        let Some(map) = self.pick_map(login, track) else { return };
        let name = text::colored(&map.name);
        self.close_window(login);
        if !now {
            self.choose_next(&map.uid);
            return self.tell(login, format!("Next Track of the Week: {HIGHLIGHT}{name}"));
        }
        let week = self.week.current.as_ref().map(|w| w.week);
        let Some(week) = week.filter(|_| self.store.map_facts().contains_key(&map.uid)) else {
            return self.refuse(login, "The tracks are still being read, try again in a minute!");
        };
        self.begin_week(week, &map);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_begin_on_monday() {
        // 2026-12-28 is a Monday.
        let day = 20_815;
        assert_eq!(monday(day * DAY), day);
        assert_eq!(monday(day * DAY - 1), day - 7);
        assert_eq!(monday((day + 7) * DAY - 1), day);
        assert_eq!(
            [3 * DAY + 5, DAY, 7_000, 61, 3].map(left),
            ["3 days left", "1 day left", "1 hour left", "1 minute left", "1 minute left"]
        );
    }
}
