//! `/week`: a track of the week, and who is the fastest on it.
//!
//! Only the times driven that week count, so everybody starts again on Monday.
//! The track is played like any other one: nothing puts it before the others.

use super::{
    MapInfo,
    activity::Kind,
    commands::split,
    events::{Action, BillResult},
    fees::with_fees,
    hud::Extra,
    rank::{Rank, Right},
    records::Record,
    session::Session,
    text::{self, color::*},
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::{
    store::{OpenPrize, Prize, Reader, WeeklyPlace, WeeklyTrack, Write},
    ui::{Slot, View, WeekPanel},
};
use std::{
    cmp::Reverse,
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

const DAY: i64 = 86_400;
/// The setting with the track a master admin chose.
const NEXT: &str = "next track of the week";
/// Until which Monday there is none, in days like the weeks.
const OFF: &str = "no track of the week";
/// A track comes back by itself after this many weeks at least.
const NOT_AGAIN: usize = 20;
/// How far back the last winner is looked for.
const PAST: usize = 100;
/// Seconds before the coppers of the server are read again, when they could not be.
const PAY_AGAIN: i64 = 3600;
/// Why a prize did not leave, when it could not be saved as sent.
pub const NOT_SAVED: &str = "it could not be saved";
/// Characters on one row of `/prizes`.
const WIDTH: usize = 80;
const ICON: crate::ui::Icon = ("Icons128x128_1", "Rankings");

#[derive(Default)]
pub(super) struct Week {
    /// Of now, once it was read.
    current: Option<WeeklyTrack>,
    /// Who won last. They stay it until somebody else wins.
    winner: Option<String>,
    /// None before this Monday, which may never come.
    off_until: Option<i64>,
    /// The last minute it was looked at.
    checked: i64,
    /// As the players see it, and the minute and the track it was worked out for.
    shown: Option<WeekPanel>,
    shown_for: (i64, String),
    /// One prize at a time.
    paying: Option<Paying>,
    /// Not before this, when the coppers of the server could not be read.
    pay_at: i64,
    /// That was told.
    unread: bool,
    /// Week and place of each prize that Warden dealt with, whatever came of it.
    tried: HashSet<(i64, usize)>,
    /// For a master admin to pay by hand, or to look at.
    open: Vec<OpenPrize>,
}

impl Week {
    pub fn read(store: &Reader, server: &str) -> Self {
        let off_until = store.setting(server, OFF).and_then(|week| week.parse().ok());
        Self { off_until, open: store.open_prizes(server), ..Self::default() }
    }
}

/// The coppers were asked for, or the prize left, with how many there were before.
enum Paying {
    Asked(Prize),
    Sent(Prize, i64),
}

/// What the player reads in the game when the coppers come.
pub(super) fn prize_label(place: usize) -> String {
    let place = match place {
        1 => "1st".to_owned(),
        2 => "2nd".to_owned(),
        3 => "3rd".to_owned(),
        n => format!("{n}th"),
    };
    format!("Track of the Week: {place} place")
}

/// The Monday of this moment, in days since 1970, which was a Thursday.
pub fn monday(local: i64) -> i64 {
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
        let checked = self.week.checked;
        self.check_track();
        if self.week.checked != checked {
            self.check_prizes();
        }
    }

    fn check_track(&mut self) {
        let minute = self.now / 60;
        if !self.settings.weekly_track || self.week.checked == minute || self.maps.is_empty() {
            return;
        }
        self.week.checked = minute;
        let Some(week) = self.local_now().map(monday) else { return };
        match self.week.off_until {
            Some(until) if week < until => return,
            Some(_) => self.week_off_until(None),
            None => {}
        }
        if self.week.current.is_none() {
            self.week.winner = self.winner_before(week);
            self.week.current = self.store.weekly_tracks(&self.settings.key, 1).into_iter().next();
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
                // One that has its winner was over before some weeks without any.
                if let Some(over) = current.filter(|w| w.winner.is_none()) {
                    self.end_week(&over);
                }
                self.begin_week(week, &map);
            }
        }
    }

    /// Whether there is a track of the week now.
    pub(super) fn has_week(&self) -> bool {
        self.week.current.is_some()
    }

    /// Called after each input: another track, or less time left.
    pub(super) fn refresh_week(&mut self) {
        let uid = self.week.current.as_ref().map_or_else(String::new, |w| w.uid.clone());
        let now = (self.now / 60, uid);
        if self.week.shown_for == now {
            return;
        }
        self.week.shown_for = now;
        let panel = self.week.current.as_ref().map(|current| WeekPanel {
            track: text::colored(&current.name),
            left: self.time_of_week(current),
            prize: self.prizes_of(current.week).first().copied().filter(|c| *c > 0),
        });
        if panel != self.week.shown {
            self.week.shown = panel;
            for login in self.logins() {
                self.show_week(&login);
            }
        }
    }

    /// Its prizes changed.
    pub(super) fn show_week_again(&mut self) {
        self.week.shown_for = (-1, String::new());
    }

    pub(super) fn show_week(&mut self, login: &str) {
        match self.week.shown.clone().filter(|_| self.sees(login, Extra::Week)) {
            Some(panel) => self.show(login, View::Week(panel)),
            None => self.hide(login, Slot::Week),
        }
    }

    /// `3 days left`
    fn time_of_week(&self, current: &WeeklyTrack) -> String {
        let end = (current.week + 7) * DAY;
        self.local_now().map_or_else(String::new, |now| left(end - now))
    }

    /// For the welcome of a new player.
    pub(super) fn week_in_words(&self) -> Option<String> {
        let week = self.week.current.as_ref()?.week;
        Some(match self.prizes_of(week).first() {
            Some(coppers) if *coppers > 0 => format!("Track of the Week: {coppers} coppers for the winner"),
            _ => "Track of the Week: a new one every Monday".to_owned(),
        })
    }

    fn winner_before(&self, week: i64) -> Option<String> {
        let past = self.store.weekly_tracks(&self.settings.key, PAST);
        past.into_iter().filter(|w| w.week < week).find_map(|w| w.winner).map(|(login, _)| login)
    }

    pub(super) fn week_is_off(&self) -> bool {
        self.week.off_until.is_some()
    }

    fn week_off_until(&mut self, week: Option<i64>) {
        self.week.off_until = week;
        let (server, name) = (self.settings.key.clone(), OFF.to_owned());
        self.save(Write::Setting { server, name, value: week.map_or_else(String::new, |w| w.to_string()) });
    }

    /// `/thisweek off`: until somebody chooses a track, or lets Warden choose.
    fn no_week(&mut self, login: &str) {
        self.close_window(login);
        if let Some(current) = self.week.current.take() {
            self.save(Write::NoWeeklyTrack { server: self.settings.key.clone(), week: current.week });
        }
        self.week.winner = None;
        self.choose_next("");
        self.week_off_until(Some(i64::MAX));
        self.keep(Kind::Track, login, "No track of the week any more", "");
        self.tell(login, format!("Track of the Week: {HIGHLIGHT}off{MESSAGE}."));
    }

    /// The track of the week that `/thisweek` begins, also when there was none.
    fn change_week(&mut self, week: i64, map: &MapInfo) {
        if self.week_is_off() {
            self.week_off_until(None);
            self.week.winner = self.winner_before(week);
        }
        self.begin_week(week, map);
    }

    /// After weeks without any.
    fn week_is_back_on_monday(&mut self) {
        if self.week_is_off()
            && let Some(week) = self.local_now().map(monday)
        {
            self.week_off_until(Some(week + 7));
        }
    }

    /// The one that was chosen, else any that was not there lately.
    fn track_for(&self, week: i64) -> Option<MapInfo> {
        let chosen = self.next_of_week().and_then(|uid| self.find_map(&uid).cloned());
        chosen.filter(|m| self.store.map_facts().contains_key(&m.uid)).or_else(|| self.any_track(week))
    }

    fn any_track(&self, week: i64) -> Option<MapInfo> {
        let known = self.store.map_facts();
        let mut maps: Vec<&MapInfo> = self.maps.iter().filter(|m| known.contains_key(&m.uid)).collect();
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

    /// One time for each player: another account takes no other place, nor its prize.
    fn weekly_times(&self, uid: &str, monday: i64) -> Vec<Record> {
        let mut times = self.store.weekly_times(uid, monday);
        let mut seen = HashSet::new();
        times.retain(|r| seen.insert(self.accounts.main(&r.login).to_owned()));
        times
    }

    fn end_week(&mut self, over: &WeeklyTrack) {
        let best = self.weekly_times(&over.uid, over.week);
        // Without any time, the one before stays the winner.
        if let Some(first) = best.first() {
            self.week.winner = Some(first.login.clone());
            let (name, track) = (self.name_of(&first.login), text::colored(&over.name));
            self.say(format!(
                "{HIGHLIGHT}{name}$z$s{MESSAGE} wins the Track of the Week: {HIGHLIGHT}{track}$z$s{MESSAGE}  {HIGHLIGHT}{}",
                text::time(first.time)
            ));
            let what = format!("Won the track of the week {}", text::plain(&over.name));
            self.keep(Kind::Player, &first.login, &what, "");
        }
        let prizes = self.prizes_of(over.week);
        let place = |(i, r): (usize, Record)| {
            // The coppers are theirs already.
            let own = self.settings.master_admins.contains(&r.login);
            let coppers = prizes.get(i).copied().filter(|c| *c > 0 && !own);
            WeeklyPlace { login: r.login, time: r.time, coppers }
        };
        let places = best.into_iter().take(3).enumerate().map(place).collect();
        self.save(Write::WeeklyPlaces { server: self.settings.key.clone(), week: over.week, places });
    }

    pub(super) fn is_weekly_winner(&self, login: &str) -> bool {
        self.week.winner.as_ref().is_some_and(|winner| self.accounts.same(winner, login))
    }

    pub(super) fn with_weekly_title(&self, login: &str, title: &str) -> String {
        match self.is_weekly_winner(login) {
            false => title.to_owned(),
            true if self.rank_of(login) == Rank::Player => "Weekly Winner".to_owned(),
            true => format!("{title}, Weekly Winner"),
        }
    }

    // ---- prizes -----------------------------------------------------------
    //
    // A prize leaves once: it is saved as sent before the game server hears of
    // it, and only a due one is sent. One that did not leave, or perhaps not, is
    // for a master admin, who pays it by hand: Warden does not try it again.

    /// Once a minute, with the week.
    fn check_prizes(&mut self) {
        if self.settings.weekly_prizes.coppers.is_empty() || self.week.paying.is_some() || self.now < self.week.pay_at {
            return;
        }
        // The coppers of the server are for one payment at a time.
        if self.payments.is_busy() {
            return;
        }
        // What was just saved may not be there yet.
        let due = self.store.due_prize(&self.settings.key);
        if let Some(prize) = due.filter(|p| !self.week.tried.contains(&(p.week, p.place))) {
            self.week.paying = Some(Paying::Asked(prize));
            self.act(Action::ReadCoppers);
        }
    }

    /// Connected again, or started: no answer comes any more for what was sent.
    pub(super) fn look_at_lost_prizes(&mut self) {
        if let Some(Paying::Sent(prize, before)) = self.week.paying.take() {
            self.wait_for_fees(before, prize.coppers, None, false);
            self.leave_prize(prize, true, "the game server was lost before its answer");
        }
        let (lost, open) = std::mem::take(&mut self.week.open).into_iter().partition(|o| o.why.is_empty());
        self.week.open = open;
        let lost: Vec<OpenPrize> = lost;
        for OpenPrize { prize, unclear, .. } in lost {
            self.leave_prize(prize, unclear, "Warden stopped before the answer of the game");
        }
    }

    pub(super) fn has_prizes(&self) -> bool {
        !self.settings.weekly_prizes.coppers.is_empty() || !self.week.open.is_empty()
    }

    /// Whether a prize is leaving by itself.
    pub(super) fn pays_a_prize(&self) -> bool {
        self.week.paying.is_some()
    }

    pub(super) fn open_prize(&self, week: i64, place: usize) -> Option<&OpenPrize> {
        self.week.open.iter().find(|o| (o.prize.week, o.prize.place) == (week, place))
    }

    /// It was paid by hand, or with `/pay`.
    pub(super) fn close_prize(&mut self, week: i64, place: usize) -> Option<Prize> {
        let found = self.week.open.iter().position(|o| (o.prize.week, o.prize.place) == (week, place))?;
        let server = self.settings.key.clone();
        self.save(Write::PrizeState { server, week, place, state: "paid", why: String::new() });
        Some(self.week.open.remove(found).prize)
    }

    /// `/pay` sent it, without a clear answer.
    pub(super) fn doubt_prize(&mut self, week: i64, place: usize, why: &str) {
        let same = |o: &&mut OpenPrize| (o.prize.week, o.prize.place) == (week, place);
        let Some(open) = self.week.open.iter_mut().find(same) else { return };
        (open.unclear, open.why) = (true, why.to_owned());
        let server = self.settings.key.clone();
        self.save(Write::PrizeState { server, week, place, state: "sent", why: why.to_owned() });
    }

    /// For a master admin who comes.
    pub(super) fn tell_open_prizes(&mut self, login: &str) {
        let open = self.week.open.len();
        if open > 0 && self.rank_of(login) == Rank::MasterAdmin {
            let s = if open == 1 { "" } else { "s" };
            self.tell(login, format!("{HIGHLIGHT}{open}{MESSAGE} weekly prize{s} to pay by hand: {HIGHLIGHT}/prizes"));
        }
    }

    pub(super) fn coppers(&mut self, coppers: Result<i64, String>) {
        let prize = match self.week.paying.take() {
            Some(Paying::Asked(prize)) => prize,
            other => {
                self.week.paying = other;
                return;
            }
        };
        let before = match coppers {
            Ok(coppers) => coppers,
            Err(e) => {
                self.week.pay_at = self.now + PAY_AGAIN;
                if !std::mem::replace(&mut self.week.unread, true) {
                    self.keep(Kind::Warden, "", "Could not read the coppers of the server for the weekly prize", &e);
                }
                return tracing::warn!("GetServerCoppers: {e}");
            }
        };
        self.week.unread = false;
        self.week.tried.insert((prize.week, prize.place));
        let server = self.settings.key.clone();
        let sent = self.store.prizes_sent(&server, prize.week);
        if sent.saturating_add(prize.coppers) > self.prizes_limit(prize.week) {
            return self.leave_prize(prize, false, "it is above weekly_limit");
        }
        let (coppers, needed) = (self.without_fees(before), with_fees(prize.coppers));
        if coppers < needed {
            let missing = needed - coppers;
            let why = format!("the server has {coppers} coppers and needs {needed} with the fees: {missing} missing");
            return self.leave_prize(prize, false, &why);
        }
        let (week, place) = (prize.week, prize.place);
        self.save(Write::PrizeState { server, week, place, state: "sent", why: String::new() });
        self.keep(Kind::Warden, &prize.login, &format!("Prize of {} coppers sent, place {place}", prize.coppers), "");
        self.week.paying = Some(Paying::Sent(prize.clone(), before));
        self.act(Action::Pay { prize, label: prize_label(place) });
    }

    pub(super) fn prize_paid(&mut self, prize: &Prize, result: BillResult) {
        let here = matches!(&self.week.paying, Some(Paying::Sent(sent, _)) if sent == prize);
        if here
            && let Some(Paying::Sent(_, before)) = self.week.paying.take()
            && !matches!(result, BillResult::Failed(_))
        {
            self.wait_for_fees(before, prize.coppers, None, result == BillResult::Paid);
        }
        // An answer that came after somebody was told to look at it.
        let late = self.week.open.iter().position(|o| o.prize == *prize);
        let what = format!("Prize of {} coppers", prize.coppers);
        match result {
            BillResult::Paid => {
                late.map(|i| self.week.open.remove(i));
                let (server, week, place) = (self.settings.key.clone(), prize.week, prize.place);
                self.save(Write::PrizeState { server, week, place, state: "paid", why: String::new() });
                self.keep(Kind::Warden, &prize.login, &format!("{what} paid"), "");
                self.say(format!(
                    "{HIGHLIGHT}{}$z$s{MESSAGE} receives {HIGHLIGHT}{}{MESSAGE} coppers for the Track of the Week",
                    self.name_of(&prize.login),
                    prize.coppers
                ));
            }
            _ if !here => {}
            // Nothing left, and the database may work again later.
            BillResult::Failed(why) if why == NOT_SAVED => {
                self.week.tried.remove(&(prize.week, prize.place));
                self.week.pay_at = self.now + PAY_AGAIN;
                self.keep(Kind::Warden, &prize.login, &what, &why);
            }
            BillResult::Failed(why) => self.leave_prize(prize.clone(), false, &format!("the game says: {why}")),
            // It stays sent.
            BillResult::Unknown(why) => {
                self.leave_prize(prize.clone(), true, &format!("no clear answer of the game: {why}"));
            }
        }
    }

    /// From now on it is for a master admin.
    fn leave_prize(&mut self, prize: Prize, unclear: bool, why: &str) {
        let (server, week, place) = (self.settings.key.clone(), prize.week, prize.place);
        let state = if unclear { "sent" } else { "failed" };
        self.save(Write::PrizeState { server, week, place, state, why: why.to_owned() });
        let what = if unclear { "Perhaps not paid, check before paying by hand" } else { "To pay by hand" };
        let what = format!("{what}: {} coppers, place {place} of the week of {}", prize.coppers, text::date(week));
        self.alert(&prize.login, &what, why);
        let name = self.name_of(&prize.login);
        let text = if unclear { "The weekly prize may not have been paid" } else { "Weekly prize to pay by hand" };
        self.tell_masters(format!(
            "{text}: {HIGHLIGHT}{}{MESSAGE} coppers to {HIGHLIGHT}{name}$z$s{MESSAGE}",
            prize.coppers
        ));
        self.week.open.push(OpenPrize { prize, unclear, why: why.to_owned() });
    }

    /// `/prizes`, and its buttons: `/prizes paid <week> <place>`, or `pay`.
    pub(super) fn prizes(&mut self, login: &str, arguments: &str) {
        let (step, which) = split(arguments);
        if ["paid", "pay"].contains(&step) {
            let (week, place) = split(which);
            let which = week.parse().ok().zip(place.parse().ok());
            let Some(Prize { week, place, login: winner, coppers }) =
                which.and_then(|(week, place)| self.open_prize(week, place)).map(|o| o.prize.clone())
            else {
                return self.refuse(login, "There is no such prize to pay!");
            };
            if step == "pay" {
                return self.pay_prize(login, Prize { week, place, login: winner, coppers });
            }
            self.close_prize(week, place);
            self.keep(Kind::Warden, &winner, &format!("Prize of {coppers} coppers paid by hand"), "");
            let name = self.name_of(&winner);
            self.tell(login, format!("Weekly prize paid: {HIGHLIGHT}{coppers}{MESSAGE} coppers to {HIGHLIGHT}{name}"));
            if self.week.open.is_empty() {
                return self.close_window(login);
            }
        }
        if self.week.open.is_empty() {
            return self.tell(login, "No weekly prize to pay by hand.");
        }
        let mut rows: Vec<Row> = Vec::new();
        for OpenPrize { prize, unclear, why } in &self.week.open {
            let choice = |step: &str| format!("admin prizes {step} {} {}", prize.week, prize.place);
            rows.push(vec![
                cell(text::date(prize.week)),
                cell(format!("{}.", prize.place)),
                Self::player_cell(&self.name_of(&prize.login), &prize.login),
                cell(format!("{} C", prize.coppers)),
                button("Pay", choice("pay")),
                button("Paid", choice("paid")),
            ]);
            let why = if *unclear { format!("Perhaps paid, {why}") } else { format!("Not paid, {why}") };
            rows.extend(super::chatlog::wrap(&why, WIDTH).into_iter().map(|line| vec![cell(format!("$ccc{line}"))]));
        }
        let window = OpenWindow::new("Weekly prizes to pay", ICON, &[0.18, 0.07, 0.36, 0.15, 0.12, 0.12], rows);
        self.open(login, window.wide().heading(&["Week of", "", "Player", "Prize"]));
    }

    pub(super) fn tell_masters(&mut self, message: String) {
        let masters: Vec<_> =
            self.players.values().filter(|p| p.rank == Rank::MasterAdmin).map(|p| p.login.clone()).collect();
        masters.iter().for_each(|m| self.tell(m, &message));
    }

    /// When it starts.
    pub(super) fn tell_week(&mut self) {
        let Some(current) = self.week.current.clone().filter(|w| w.uid == self.map.uid) else { return };
        let best = self.weekly_times(&current.uid, current.week).into_iter().next();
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

    /// `/week [winners|leaderboard]`
    pub(super) fn week_window(&mut self, login: &str, arguments: &str) {
        let Some(current) = self.week.current.clone() else {
            return self.refuse(login, "There is no track of the week yet!");
        };
        let winners = split(arguments).0.eq_ignore_ascii_case("winners");
        let tab = |text: &str, command: &str, selected| Tab { text: text.into(), command: command.into(), selected };
        let board = split(arguments).0.eq_ignore_ascii_case("leaderboard");
        let tabs = vec![
            tab("This week", "week", !winners && !board),
            tab("Winners", "week winners", winners),
            tab("Leaderboard", "week leaderboard", board),
        ];
        if board {
            let podiums = self.store.weekly_podiums(&self.settings.key);
            let mut podiums = self.by_player(podiums, |sum, more| (0..3).for_each(|i| sum[i] += more[i]));
            podiums.sort_by_key(|(_, places)| Reverse(*places));
            let podiums = podiums.into_iter().enumerate();
            let mut rows: Vec<Row> = podiums
                .map(|(i, (who, places))| {
                    let m = if self.accounts.same(&who, login) { IN_WINDOW } else { "" };
                    let first = [cell(format!("{m}{}.", i + 1)), Self::player_cell(&self.name_of(&who), &who)];
                    first.into_iter().chain(places.map(|n| cell(format!("{m}{n}")))).collect()
                })
                .collect();
            if rows.is_empty() {
                rows.push(vec![cell(""), cell("No winners yet.")]);
            }
            let window = OpenWindow::new("Track of the Week", ICON, &[0.1, 0.5, 0.14, 0.14, 0.14], rows);
            return self.open(login, window.wide().heading(&["Rank", "Player", "Wins", "2nd", "3rd"]).tabs(tabs));
        }
        if winners {
            let past = self.store.weekly_tracks(&self.settings.key, 100).into_iter().filter(|w| w.week < current.week);
            let row = |w: WeeklyTrack| -> Row {
                let (winner, time) = match &w.winner {
                    Some((login, time)) => (Self::player_cell(&self.name_of(login), login), text::time(*time)),
                    None => (cell("--"), "--".to_owned()),
                };
                vec![cell(text::date(w.week)), self.track_cell(&w.uid, &w.name), winner, cell(time)]
            };
            let mut rows: Vec<Row> = past.map(row).collect();
            if rows.is_empty() {
                rows.push(vec![cell(""), cell("No winners yet.")]);
            }
            let window = OpenWindow::new("Track of the Week", ICON, &[0.18, 0.4, 0.27, 0.17], rows);
            let window = window.wide().heading(&["Week of", "Track", "Winner", "Time"]).tabs(tabs);
            return self.open(login, window);
        }
        let times = self.weekly_times(&current.uid, current.week);
        let prizes = self.prizes_of(current.week);
        let first = times.first().map_or(0, |r| r.time);
        let row = |(i, r): (usize, &Record)| -> Row {
            let m = if self.accounts.same(&r.login, login) { IN_WINDOW } else { "" };
            let gap = if i == 0 { "--".to_owned() } else { text::gap(i64::from(r.time) - i64::from(first)) };
            vec![
                cell(format!("{m}{}.", i + 1)),
                Self::player_cell(&r.nickname, &r.login),
                cell(format!("{m}{}", text::time(r.time))),
                cell(format!("{m}{gap}")),
                cell(prizes.get(i).map_or_else(String::new, |c| format!("{m}{c} C"))),
            ]
        };
        let mut rows: Vec<Row> = times.iter().enumerate().map(row).collect();
        // The prizes that nobody has yet are worth telling too.
        for (i, coppers) in prizes.iter().enumerate().skip(rows.len()).filter(|(_, c)| **c > 0) {
            let name = if times.is_empty() && i == 0 { "No time yet." } else { "--" };
            let text = [format!("{}.", i + 1), name.into(), "--".into(), "--".into(), format!("{coppers} C")];
            rows.push(text.map(cell).into());
        }
        if rows.is_empty() {
            rows.push(vec![cell(""), cell("No time yet.")]);
        }
        let mut actions = vec![tab("Juke", &format!("juke uid:{}", current.uid), false)];
        if self.can(login, Right::ServerSettings) {
            let next = self.next_of_week().and_then(|uid| self.find_map(&uid).map(|m| text::plain(&m.name)));
            let next = next.map_or("Choose next week".into(), |name| {
                format!("Next week: {}", name.chars().take(18).collect::<String>())
            });
            actions.push(tab(&next, "help do admin nextweek", false));
        }
        let left = self.time_of_week(&current);
        let title = format!("Track of the Week: {}$z  {left}", text::colored(&current.name));
        let window = OpenWindow::new(title, ICON, &[0.1, 0.42, 0.2, 0.16, 0.14], rows);
        let prize = if prizes.is_empty() { "" } else { "Prize" };
        let window = window.wide().heading(&["Rank", "Player", "Time", "Gap", prize]).tabs(tabs).actions(actions);
        self.open(login, window);
    }

    /// Of the week that runs, even when it was not looked at yet.
    pub(super) fn monday_now(&self) -> Option<i64> {
        let now = self.local_now().map(monday)?;
        // The clock may go back.
        Some(self.week.current.as_ref().map_or(now, |w| w.week.max(now)))
    }

    /// Whether this one or the next has a track, as far as is known.
    pub(super) fn has_week_on(&self, week: i64) -> bool {
        self.week.off_until.is_none_or(|until| until <= week)
    }

    fn this_week(&self) -> Option<i64> {
        self.week.current.as_ref().map(|w| w.week).or_else(|| self.local_now().map(monday))
    }

    /// Warden chooses.
    fn choose_no_week(&mut self, login: &str, now: bool) {
        self.close_window(login);
        if !now {
            self.choose_next("");
            self.week_is_back_on_monday();
            return self.tell(login, "Next Track of the Week: chosen by Warden.");
        }
        let week = self.this_week();
        // One chosen for the next week stays there.
        match week.and_then(|week| Some((week, self.any_track(week)?))) {
            Some((week, map)) => self.change_week(week, &map),
            None => self.refuse(login, "There is no track of the week yet!"),
        }
    }

    /// `/nextweek <track>` and `/thisweek <track>`
    pub(super) fn choose_week(&mut self, login: &str, track: &str, now: bool) {
        if track.is_empty() {
            let next = self.next_of_week().and_then(|uid| self.find_map(&uid).map(|m| text::colored(&m.name)));
            if let Some(name) = next.filter(|_| !now) {
                self.tell(login, format!("Next Track of the Week: {HIGHLIGHT}{name}"));
            }
            return self.command(login, if now { "help do admin thisweek" } else { "help do admin nextweek" });
        }
        if ["auto", "on"].iter().any(|word| track.eq_ignore_ascii_case(word)) {
            return self.choose_no_week(login, now);
        }
        if now && track.eq_ignore_ascii_case("off") {
            return self.no_week(login);
        }
        let Some(map) = self.pick_map(login, track) else { return };
        let name = text::colored(&map.name);
        self.close_window(login);
        if !now {
            self.choose_next(&map.uid);
            self.week_is_back_on_monday();
            return self.tell(login, format!("Next Track of the Week: {HIGHLIGHT}{name}"));
        }
        let Some(week) = self.this_week().filter(|_| self.store.map_facts().contains_key(&map.uid)) else {
            return self.refuse(login, "The tracks are still being read, try again in a minute!");
        };
        self.change_week(week, &map);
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
