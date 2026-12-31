//! Who comes, who leaves, who watches, and what their rank allows.

use super::{
    PlayerInfo,
    activity::Kind,
    checkpoints::SECTOR_MESSAGES,
    clear::{self, Moving, OfTheGame},
    commands::ban_text,
    compare::{SECTOR_GAP, Target},
    driving::is_on_lan,
    events::{Action, Presence},
    hud::Extra,
    news::{News, words},
    player::{Player, groups, places},
    rank::{Rank, Right},
    run::Run,
    session::Session,
    text::{self, color::*},
    welcome,
};
use crate::{store::Write, ui::theme};
use std::collections::{BTreeMap, HashMap};

/// Seconds between two readings of the ranks and mutes.
const RANKS_PERIOD: i64 = 5;
/// How long the game server may take to make somebody a spectator.
const TIME_TO_LEAVE: i64 = 5 * 60;

impl Session {
    pub(super) fn rank_of(&self, login: &str) -> Rank {
        if self.settings.master_admins.iter().any(|m| m == login) {
            Rank::MasterAdmin
        } else {
            self.ranks.get(login).copied().unwrap_or_default()
        }
    }

    pub(super) fn can(&self, login: &str, right: Right) -> bool {
        self.rank_of(login).can(right)
    }

    /// Nickname of a player, present or not.
    pub(super) fn name_of(&self, login: &str) -> String {
        match self.players.get(login) {
            Some(p) => p.name(),
            None => self.store.player(login).map_or_else(|| login.to_owned(), |p| text::colored(&p.nickname)),
        }
    }

    pub(super) fn active(&mut self, login: &str) {
        if let Some(p) = self.players.get_mut(login) {
            p.count_driving(self.now);
            p.last_active = self.now;
        }
    }

    pub(super) fn watchers(&self) -> Vec<(String, Option<i64>)> {
        self.players.values().filter(|p| p.spectator).map(|p| (p.login.clone(), p.watching)).collect()
    }

    pub(super) fn new_player(&mut self, info: PlayerInfo) -> Player {
        let mut preferences = self.store.preferences(&info.login);
        // Until 0.35, the cross of Checkpoints Live left a small button.
        if preferences.get("live").is_some_and(|v| v == "closed") {
            for (name, value) in [(Extra::Live.preference(), "off"), ("live", "open")] {
                self.save(Write::Preference { login: info.login.clone(), name: name.into(), value: value.into() });
                preferences.insert(name.into(), value.into());
            }
        }
        let places = places(&preferences);
        Player {
            rank: self.rank_of(&info.login),
            redraws: Vec::new(),
            theme: preferences.remove("theme").unwrap_or_else(|| theme("").name().to_owned()),
            stack: BTreeMap::new(),
            on_screen: HashMap::new(),
            unsettled: false,
            groups: groups(&preferences, &places),
            places,
            editing: None,
            extras: Extra::ALL
                .into_iter()
                .filter(|e| preferences.get(e.preference()).map_or(e.by_default(), |v| v == "on"))
                .collect(),
            all_stats: false,
            shortcuts_hidden: preferences.get("shortcuts").is_some_and(|v| v == "off"),
            knows_commands: preferences.contains_key(welcome::KNOWS),
            clearing: clear::read(&preferences),
            moving: Moving::No,
            chat_hidden: preferences.get(clear::CHAT).is_some_and(|v| v == "hidden"),
            of_the_game: OfTheGame::default(),
            panels_hidden: preferences.get("panels").is_some_and(|v| v == "hidden"),
            login: info.login,
            nickname: info.nickname,
            zone: info.zone,
            ladder: info.ladder,
            united: info.united,
            spectator: info.spectator,
            joined_at: self.now,
            last_active: self.now,
            counted_from: self.now,
            driven: 0,
            driven_until: self.now,
            on_the_way: false,
            asked_before_leaving: false,
            placed_at: None,
            film: None,
            run: Run::default(),
            arrived: Vec::new(),
            before: None,
            finished: false,
            id: info.id,
            watching: info.watching,
            watching_unknown: false,
            target: preferences.get("compare").and_then(|v| Target::parse(v)).unwrap_or_default(),
            sector_gap: preferences.get(SECTOR_GAP).is_some_and(|v| v == "on"),
            sector_messages: preferences.get(SECTOR_MESSAGES).is_none_or(|v| v == "on"),
            reference: None,
            awaits_times: None,
            answers_to: None,
            window: None,
            windows_before: Vec::new(),
            windows_opened: 0,
        }
    }

    /// Why this player may not come in, if so.
    fn barred(&self, login: &str) -> Option<String> {
        if let Some(ban) = self.store.bans(self.now).into_iter().find(|b| b.login == login) {
            let left = ban.until.map(|until| format!("for {}", text::duration(until - self.now + 59)));
            return Some(ban_text(&left.unwrap_or_else(|| "forever".into()), &ban.reason));
        }
        if self.can(login, Right::AlwaysJoin) {
            return None;
        }
        if self.store.on_shared_blacklist(login) {
            return Some("You are on the TrackMania blacklist".into());
        }
        None
    }

    pub(super) fn joined(&mut self, info: PlayerInfo) {
        // The start snapshot may already hold a player whose arrival comes just after.
        if self.players.contains_key(&info.login) {
            return;
        }
        let login = info.login.clone();
        if let Some(reason) = self.barred(&login) {
            self.keep(Kind::Player, &login, "Tried to join", &reason);
            self.call("Kick", vec![login.as_str().into(), reason.into()]);
            return;
        }
        if self.has_to_wait(&login) {
            self.wait(info);
            return;
        }
        self.tell_dedimania(vec![Presence::Arrived(info.clone())]);
        let first_visit = self.store.player(&login).is_none();
        self.hud.visitors += usize::from(first_visit);
        let player = self.new_player(info);
        self.people_changed.get_or_insert(self.now);
        let title = match player.rank {
            Rank::Player if first_visit => "New Player",
            rank => rank.title(),
        };
        let title = self.with_weekly_title(&login, title);
        let zone = player.zone.strip_prefix("World|").unwrap_or(&player.zone).to_owned();
        let mut line = format!("{title}: {HIGHLIGHT}{}$z$s{MESSAGE} joined", player.name());
        if !zone.is_empty() {
            line += &format!("  Zone: {HIGHLIGHT}{zone}{MESSAGE}");
        }
        if player.ladder > 0 {
            line += &format!("  Ladder: {HIGHLIGHT}{}{MESSAGE}", player.ladder);
        }
        // This one is not in the database yet.
        let before = self.store.visits(Some(&login), Some(&self.settings.key)).get(&login).map_or(0, |v| v.0);
        if before > 0 {
            line += &format!("  Visits: {HIGHLIGHT}{}", before + 1);
        }
        self.say(line);
        if let Some(average) = self.arrival_average(&login) {
            self.say(format!("{}$z$s{MESSAGE}  {average}", player.name()));
        }
        self.keep(Kind::Player, &login, if first_visit { "Joined for the first time" } else { "Joined" }, "");
        self.tell_outside(|_| News::Joined { name: words(&player.nickname), first_visit });
        self.players.insert(login.clone(), player);
        self.settle(&login);
        self.tell_open_prizes(&login);
        self.show_panels(&login);
        self.fetch_pictures(&login);
        self.load_remote();
        self.shared_karma.wanted |= self.settings.share_karma;
        self.refresh_vote();
        if !self.settings.join_message.is_empty() {
            self.whisper(&login, self.settings.join_message.clone());
        }
        self.welcome(&login);
        self.arrivals.push(login);
    }

    /// Things to do for each player who is there, new or not.
    pub(super) fn settle(&mut self, login: &str) {
        let player = &self.players[login];
        let write = Write::Player {
            login: login.to_owned(),
            nickname: player.nickname.clone(),
            zone: player.zone.clone(),
            at: self.now,
        };
        self.save(write);
        if self.muted.contains_key(login) {
            self.call("Ignore", vec![login.into()]);
            self.refuse(login, "You are muted!");
        }
    }

    /// Strangers at the door are not told, they do not play here.
    pub(super) fn tell_dedimania(&mut self, mut news: Vec<Presence>) {
        news.retain(|p| {
            let (Presence::Arrived(PlayerInfo { login, .. }) | Presence::Left(login)) = p;
            !is_on_lan(login)
        });
        if self.settings.tell_dedimania && !news.is_empty() {
            self.act(Action::TellDedimania(news));
        }
    }

    pub(super) fn left(&mut self, login: &str) {
        self.keep_attempt(login);
        self.count_play_time(login);
        self.stop_film(login);
        let Some(player) = self.players.remove(login) else { return };
        self.tell_dedimania(vec![Presence::Left(login.to_owned())]);
        self.people_changed.get_or_insert(self.now);
        self.leaving.remove(login);
        let stay = text::duration(self.now - player.joined_at);
        self.say(format!("{HIGHLIGHT}{}$z$s{MESSAGE} left after {HIGHLIGHT}{stay}{MESSAGE}.", player.name()));
        self.keep(Kind::Player, login, &format!("Left after {stay}"), "");
        self.act(Action::ForgetScreen { login: login.to_owned() });
        self.save(Write::ClearLiveRun { server: self.settings.key.clone(), login: login.to_owned() });
        self.refresh_vote();
    }

    pub(super) fn changed(&mut self, login: &str, nickname: String, spectator: bool, watching: Option<i64>) {
        let Some(player) = self.players.get(login) else { return };
        let ended = player.progress().to_vec();
        if player.spectator != spectator {
            self.keep_attempt(login);
            self.count_play_time(login);
            self.players.get_mut(login).unwrap().wait_for_start();
        }
        let player = self.players.get_mut(login).unwrap();
        let stopped = player.spectator != spectator;
        let view_changed = (player.spectator, player.watching) != (spectator, watching);
        player.watching = watching;
        player.watching_unknown = false;
        if player.spectator != spectator {
            player.spectator = spectator;
            player.end_run(ended);
            // Going back to the track is an activity, being sent away is not.
            if !spectator {
                player.last_active = self.now;
            }
            self.refresh_vote();
        }
        if !nickname.is_empty() {
            self.players.get_mut(login).unwrap().nickname = nickname;
        }
        if spectator && self.leaving.remove(login).is_some() {
            self.release.push(login.to_owned());
        }
        if view_changed {
            self.refresh_compare(login);
        }
        if stopped {
            self.moves(login, Moving::No);
        }
    }

    /// Ranks and mutes hold on every server of the program: takes the changes
    /// made from another one. Not right after a change made here, which may
    /// still be on its way to the database.
    pub(super) fn share_ranks(&mut self) {
        if (0..RANKS_PERIOD).contains(&(self.now - self.ranks_at)) {
            return;
        }
        self.ranks_at = self.now;
        self.ranks = self.store.ranks();
        self.read_names();
        let before = std::mem::replace(&mut self.muted, self.store.mutes().into_iter().collect());
        for login in self.logins() {
            match (before.contains_key(&login), self.muted.contains_key(&login)) {
                (false, true) => self.call("Ignore", vec![login.as_str().into()]),
                (true, false) => self.call("UnIgnore", vec![login.as_str().into()]),
                _ => {}
            }
        }
        for login in self.logins() {
            let rank = self.rank_of(&login);
            let player = self.players.get_mut(&login).unwrap();
            if player.rank != rank {
                player.rank = rank;
                self.show_panels(&login);
            }
        }
    }

    pub(super) fn set_rank(&mut self, login: &str, rank: Rank, by: &str) {
        self.ranks_at = self.now;
        if rank == Rank::Player {
            self.ranks.remove(login);
        } else {
            self.ranks.insert(login.to_owned(), rank);
        }
        self.save(Write::Rank { login: login.to_owned(), rank, by: by.to_owned(), at: self.now });
        let rank = self.rank_of(login);
        if let Some(player) = self.players.get_mut(login) {
            player.rank = rank;
            self.show_panels(login);
        }
    }

    pub(super) fn logins(&self) -> Vec<String> {
        self.players.keys().cloned().collect()
    }

    /// Freed once they are one, so that they come back whenever they want.
    /// Freed before, they would stay on the track.
    pub(super) fn make_spectator(&mut self, login: &str) {
        self.call("ForceSpectator", vec![login.into(), 1.into()]);
        self.leaving.insert(login.to_owned(), self.now);
    }

    /// Nobody stays locked when the game server never tells.
    pub(super) fn end_leaving(&mut self) {
        let late = |since: i64| self.now - since >= TIME_TO_LEAVE;
        let late: Vec<String> =
            self.leaving.iter().filter(|(_, l)| late(**l)).map(|(login, _)| login.clone()).collect();
        for login in late {
            tracing::warn!("{login} was sent to the spectators, but the game server left them on the track");
            self.leaving.remove(&login);
            self.release.push(login);
        }
    }
}
