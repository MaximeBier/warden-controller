//! `/compare`: the current run against another one, checkpoint by checkpoint.
//!
//! Every run to compare with becomes a [`Reference`], wherever it comes from.
//! It is chosen at the start of a run and stays the same until its end.

use super::{
    MapInfo, Remote,
    checkpoints::gap,
    player::Player,
    records::{Leaderboard, Record},
    replays::WAIT,
    run::is_complete,
    session::{RemoteState, Session},
    text::{
        self,
        color::{HIGHLIGHT, MESSAGE},
    },
    windows::{OpenWindow, Tab, cell},
};
use crate::{
    store::Write,
    ui::{CompareLine, Comparison, Counter, Gap, Panel, Sector, Sectors, Slot, View, action},
};
use std::borrow::Cow;

pub(super) const WINDOW: &str = "Compare";
/// The preference of those who see the gap of the last sector beside the total one.
pub(super) const SECTOR_GAP: &str = "sector gap";
/// Checkpoints on one page of the window, in two halves.
pub(super) const HALF_PAGE: usize = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Local,
    Remote(Remote),
    /// Replays published on TMX, known by their number.
    Tmx,
}

/// Where a record is chosen by itself. The ranking that matters most comes first.
pub(super) const SOURCES: [Source; 3] = [Source::Remote(Remote::Rpg), Source::Remote(Remote::Dedimania), Source::Local];

impl Source {
    pub fn key(self) -> &'static str {
        match self {
            Source::Local => "local",
            Source::Tmx => "tmx",
            Source::Remote(Remote::Rpg) => "rpg",
            Source::Remote(Remote::Dedimania) => "dedi",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Local => "Local",
            Source::Tmx => "TMX",
            Source::Remote(Remote::Rpg) => "RPG",
            Source::Remote(Remote::Dedimania) => "Dedi",
        }
    }
}

/// What a player wants to compare with, on every map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Target {
    Off,
    /// The record just ahead of the player's own. New players start with this.
    #[default]
    Next,
    /// The best of the player in all lists, among those with checkpoint times.
    Own,
    /// The player's own in this list, and never that of another one.
    OwnIn(Source),
    /// A rank on tmrpg.com, or on Dedimania as long as only that one has checkpoint times.
    Main(usize),
    Rank(Source, usize),
}

impl Target {
    /// Reads `1`, `rpg 3`, `dedi`, `me`, `me rpg`, `next`, `off`, like `/ztrack` did.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_lowercase();
        if let Some(list) = text.strip_prefix("me ") {
            // Nobody has a login on TMX.
            return SOURCES.into_iter().find(|s| s.key() == list.trim()).map(Target::OwnIn);
        }
        // `dedi1` is the same as `dedi 1`.
        let digits = text.find(|c: char| c.is_ascii_digit()).unwrap_or(text.len());
        let (word, rank) = text.split_at(digits);
        let rank = match rank.split_whitespace().next() {
            Some(n) => n.parse().ok().filter(|&n| n > 0)?,
            None => 1,
        };
        let source = match word.trim() {
            "" if digits < text.len() => return Some(Target::Main(rank)),
            "off" => return Some(Target::Off),
            "next" | "auto" => return Some(Target::Next),
            "me" | "pb" | "own" => return Some(Target::Own),
            "local" => Source::Local,
            "tmx" => Source::Tmx,
            "rpg" => Source::Remote(Remote::Rpg),
            "dedi" | "dd" | "dedimania" => Source::Remote(Remote::Dedimania),
            _ => return None,
        };
        Some(Target::Rank(source, rank))
    }

    /// The rank it stands for among these records, where the player has this one.
    fn rank(self, board: &Leaderboard, own: Option<usize>) -> Option<usize> {
        match self {
            Target::Off => None,
            Target::Main(rank) | Target::Rank(_, rank) => Some(rank),
            Target::Own | Target::OwnIn(_) => own,
            // The last one for a newcomer, their own record for the first.
            Target::Next => Some(own.map_or(board.all().len(), |rank| rank - 1).max(1)),
        }
    }

    /// The only list it may be taken from.
    pub fn source(self) -> Option<Source> {
        match self {
            Target::OwnIn(source) | Target::Rank(source, _) => Some(source),
            Target::Off | Target::Next | Target::Own | Target::Main(_) => None,
        }
    }

    /// The rank of a replay on TMX.
    pub fn tmx_rank(self) -> Option<usize> {
        match self {
            Target::Rank(Source::Tmx, rank) => Some(rank),
            _ => None,
        }
    }

    /// Whether a record of tmrpg.com was asked for, before any other.
    pub fn asks_rpg(self) -> bool {
        matches!(self, Target::Main(_)) || self.source() == Some(Source::Remote(Remote::Rpg))
    }

    /// The same among the records of tmrpg.com, when they are part of the choice.
    fn rpg_rank(self, board: &Leaderboard, own: Option<usize>) -> Option<usize> {
        let elsewhere = self.source().is_some_and(|source| source != Source::Remote(Remote::Rpg));
        if elsewhere { None } else { self.rank(board, own) }
    }

    /// The words [`Target::parse`] understands.
    fn words(self) -> String {
        match self {
            Target::Off => "off".into(),
            Target::Next => "next".into(),
            Target::Own => "me".into(),
            Target::OwnIn(source) => format!("me {}", source.key()),
            Target::Main(rank) => rank.to_string(),
            Target::Rank(source, rank) => format!("{} {rank}", source.key()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Reference {
    pub source: Source,
    pub login: String,
    /// `RPG 51`
    pub label: String,
    pub nickname: String,
    pub time: u32,
    /// Finish included, empty when unknown.
    pub checkpoints: Vec<u32>,
}

impl Reference {
    pub fn new(source: Source, rank: usize, record: &Record, map: &MapInfo) -> Self {
        let known = is_complete(&record.checkpoints, record.time, map.checkpoints);
        Self {
            source,
            login: record.login.clone(),
            label: format!("{} {rank}", source.label()),
            nickname: record.nickname.clone(),
            time: record.time,
            checkpoints: if known { record.checkpoints.clone() } else { Vec::new() },
        }
    }

    /// At each checkpoint both have a time for, whatever the routes: the player chose this one.
    pub(super) fn gaps(&self, run: &[u32]) -> Vec<Gap> {
        let mut before = 0;
        let gap = |(own, other): (&u32, &u32)| {
            let total = i64::from(*own) - i64::from(*other);
            Gap { total, section: total - std::mem::replace(&mut before, total) }
        };
        run.iter().zip(&self.checkpoints).map(gap).collect()
    }
}

impl Session {
    pub(super) fn source(&self, source: Source) -> Option<&Leaderboard> {
        match source {
            Source::Local => Some(&self.local),
            Source::Remote(remote) => self.board(remote),
            Source::Tmx => self.replays.board(),
        }
    }

    fn own_rank(&self, board: &Leaderboard, login: &str) -> Option<usize> {
        self.own(board, login).map(|(rank, _)| rank)
    }

    /// Its rank on tmrpg.com, if that is where the record is.
    pub(super) fn rpg_rank(&self, target: Target, board: &Leaderboard, login: &str) -> Option<usize> {
        target.rpg_rank(board, self.own_rank(board, login))
    }

    /// The records this may stand for, the one asked for first.
    fn candidates(&self, login: &str, target: Target) -> Vec<Reference> {
        let make = |&source: &Source| {
            let board = self.source(source)?;
            let rank = target.rank(board, self.own_rank(board, login))?;
            Some(Reference::new(source, rank, board.all().get(rank - 1)?, &self.map))
        };
        match target {
            Target::Off => Vec::new(),
            Target::OwnIn(source) | Target::Rank(source, _) => make(&source).into_iter().collect(),
            // Not Dedimania before it is sure that the RPG times will not come.
            Target::Main(_) if self.may_come(login, target) => make(&SOURCES[0]).into_iter().collect(),
            Target::Main(_) => SOURCES[..2].iter().filter_map(make).collect(),
            Target::Own => {
                let mut own: Vec<_> = SOURCES.iter().filter_map(make).collect();
                own.sort_by_key(|r| r.time);
                own
            }
            Target::Next => SOURCES.iter().filter_map(make).collect(),
        }
    }

    pub(super) fn reference(&self, login: &str, target: Target) -> Option<Reference> {
        let candidates = self.candidates(login, target);
        // A record without checkpoint times is of little use when another has them.
        let best = candidates.iter().position(|r| !r.checkpoints.is_empty());
        if best.is_none()
            && target == Target::Next
            && let Some(near) = SOURCES.iter().find_map(|&source| self.nearest_with_times(login, source))
        {
            return Some(near);
        }
        candidates.into_iter().nth(best.unwrap_or(0))
    }

    /// The closest record with checkpoint times: ahead of the player first, then behind.
    fn nearest_with_times(&self, login: &str, source: Source) -> Option<Reference> {
        let board = self.source(source)?;
        let next = Target::Next.rank(board, self.own_rank(board, login))?;
        (1..next)
            .rev()
            .chain(next + 1..=board.all().len())
            .map(|rank| Reference::new(source, rank, &board.all()[rank - 1], &self.map))
            .find(|r| !r.checkpoints.is_empty())
    }

    /// Whose run this player sees: their own, or the one they are watching.
    fn driver<'a>(&'a self, viewer: &'a Player) -> Option<&'a Player> {
        if !viewer.spectator {
            return Some(viewer);
        }
        if let Some(watched) = viewer.watching {
            return self.players.values().find(|p| p.id == watched && !p.spectator);
        }
        // The game server may not say whom, right after a relaunch: with a
        // single driver there is no doubt.
        if !viewer.watching_unknown {
            return None;
        }
        let mut drivers = self.players.values().filter(|p| !p.spectator);
        drivers.next().filter(|_| drivers.next().is_none())
    }

    /// Whose record this player asks for, and which one. The next record is the
    /// one of the driver they watch.
    pub(super) fn asks<'a>(&'a self, viewer: &'a Player) -> (&'a str, Target) {
        let driver = self.driver(viewer).filter(|_| viewer.target == Target::Next);
        (&driver.unwrap_or(viewer).login, viewer.target)
    }

    /// What the run a player sees is compared with. It never depends on the
    /// record that the driver chose.
    fn shown_reference<'a>(&'a self, viewer: &'a Player, driver: &'a Player) -> Option<Cow<'a, Reference>> {
        if viewer.target != Target::Next {
            return viewer.reference.as_ref().map(Cow::Borrowed);
        }
        if driver.target == Target::Next {
            return driver.reference.as_ref().map(Cow::Borrowed);
        }
        self.reference(&driver.login, Target::Next).map(Cow::Owned)
    }

    /// What `/compare` compares with for this player now, when its checkpoint times are known.
    pub(super) fn compared_now(&self, login: &str) -> Option<Reference> {
        let viewer = self.players.get(login)?;
        let reference = self.shown_reference(viewer, self.driver(viewer).unwrap_or(viewer))?;
        (!reference.checkpoints.is_empty()).then(|| reference.into_owned())
    }

    /// Chooses the reference again, except in the middle of a run.
    pub(super) fn refresh_compare(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let settled = player.reference.as_ref().is_some_and(|r| !r.checkpoints.is_empty());
        if player.progress().is_empty() || !settled {
            let reference = self.reference(login, player.target);
            let player = self.players.get_mut(login).unwrap();
            let same = |a: &Reference, b: &Reference| (a.source, &a.login) == (b.source, &b.login);
            let changed = match (&player.reference, &reference) {
                (Some(a), Some(b)) => !same(a, b),
                (a, b) => a.is_some() || b.is_some(),
            };
            player.reference = reference;
            // Its line is marked. The scoreboard hides the panels between two maps.
            if changed && self.racing {
                self.show_records_panel(login);
            }
        }
        self.show_compare(login);
    }

    pub(super) fn refresh_all_compare(&mut self) {
        for login in self.logins() {
            self.refresh_compare(&login);
        }
    }

    /// For the player and everybody watching them.
    pub(super) fn show_compare(&mut self, login: &str) {
        self.show_line(login);
        let watch =
            |p: &&Player| p.spectator && p.login != login && self.driver(p).is_some_and(|driver| driver.login == login);
        let watchers: Vec<String> = self.players.values().filter(watch).map(|p| p.login.clone()).collect();
        for watcher in watchers {
            self.show_line(&watcher);
        }
    }

    fn show_line(&mut self, login: &str) {
        self.refresh_window(login, |w| w.title.starts_with(WINDOW), Self::comparison);
        self.show_sectors(login);
        let Some(viewer) = self.players.get(login) else { return };
        let Some(driver) = self.driver(viewer) else {
            self.hide(login, Slot::Counter);
            return self.hide(login, Slot::Compare);
        };
        let run = driver.progress();
        // The game shows its cameras there to spectators.
        let raised = viewer.spectator;
        // Players do not count the finish line.
        let total = self.map.checkpoints.map(|n| n as usize - 1);
        let passed = run.len().min(total.unwrap_or(usize::MAX));
        let line = self.shown_reference(viewer, driver).map(|r| {
            let r = &*r;
            let (asked, target) = self.asks(viewer);
            let of_driver =
                viewer.login == driver.login || (viewer.target, driver.target) == (Target::Next, Target::Next);
            // At the start, the end of the run before stays there.
            let kept = driver.before.as_ref().filter(|_| run.is_empty()).and_then(|(with, run)| {
                let with = if of_driver { with.as_ref()? } else { r };
                Some((with, *with.gaps(run).get(run.len().checked_sub(1)?)?))
            });
            let comparison = match run.len().checked_sub(1) {
                _ if let Some((_, gap)) = kept => Comparison::Gap(gap),
                _ if r.checkpoints.is_empty() && self.may_come(asked, target) => Comparison::Loading,
                _ if r.checkpoints.is_empty() => Comparison::Unavailable,
                None => Comparison::ToBeat(r.time),
                Some(last) => r.gaps(run).get(last).map_or(Comparison::Unavailable, |gap| Comparison::Gap(*gap)),
            };
            let reference = kept.map_or(r, |(with, _)| with).label.clone();
            CompareLine { reference, comparison, with_section: viewer.sector_gap, raised }
        });
        self.show(login, View::Counter(Counter { passed, total, raised }));
        match line {
            Some(line) => self.show(login, View::Compare(line)),
            None => self.hide(login, Slot::Compare),
        }
    }

    /// The last checkpoints of the run a player is watching.
    pub(super) fn sectors(&self, viewer: &Player) -> Option<Sectors> {
        let driver = self.driver(viewer).filter(|_| viewer.spectator)?;
        let reference = self.shown_reference(viewer, driver);
        let run = driver.progress();
        let place = viewer.place(Panel::Sectors);
        let finish = self.map.checkpoints.map(|n| n as usize);
        let gaps = reference.as_ref().map_or_else(Vec::new, |r| r.gaps(run));
        let rows = (0..run.len()).rev().take(place.lines as usize).map(|i| Sector {
            end: if Some(i + 1) == finish { "F".into() } else { (i + 1).to_string() },
            time: run[i],
            gap: gaps.get(i).copied(),
        });
        Some(Sectors {
            width: place.width,
            driver: driver.name(),
            reference: reference.as_ref().map(|r| r.label.clone()),
            rows: rows.collect(),
        })
    }

    // ---- command ----------------------------------------------------------

    pub(super) fn compare(&mut self, login: &str, arguments: &str) {
        // `/ztrack cps` listed the times.
        if matches!(arguments, "" | "cps" | "sectors" | "show") {
            return self.compare_window(login);
        }
        if let Some((source, who)) = arguments.strip_prefix("with ").and_then(|a| a.split_once(' ')) {
            return self.compare_with(login, source, who);
        }
        if let "sector on" | "sector off" = arguments {
            return self.show_sector_gap(login, arguments == "sector on");
        }
        let Some(target) = Target::parse(arguments) else {
            return self.refuse(login, "Use /c 1, rpg 1, dedi 1, local 1, tmx 1, me, me rpg, next or off");
        };
        if let Some(source) = target.source() {
            let name = source.label();
            if source == Source::Tmx && !self.settings.tmx_replays {
                return self.refuse(login, "TMX records are disabled on this server!");
            }
            if let Source::Remote(remote) = source {
                match self.remote.get(&remote) {
                    None => return self.refuse(login, format!("{name} records are disabled on this server!")),
                    Some(RemoteState::UnknownMap) => {
                        return self.refuse(login, format!("No {name} records on this track!"));
                    }
                    Some(RemoteState::Failed) => {
                        return self.refuse(login, format!("{name} records are unavailable!"));
                    }
                    _ => {}
                }
            }
            let board = self.source(source);
            if let Target::Rank(_, rank) = target
                && board.is_some_and(|b| b.all().len() < rank)
            {
                return self.refuse(login, format!("No record {name} {rank} on this track!"));
            }
            if matches!(target, Target::OwnIn(_)) && board.is_some_and(|b| self.own(b, login).is_none()) {
                return self.refuse(login, format!("You have no {name} record on this track!"));
            }
        }
        let loaded = !self.is_loading(Remote::Rpg) && !self.is_loading(Remote::Dedimania);
        if let Target::Main(rank) = target
            && loaded
            && self.reference(login, target).is_none()
        {
            return self.refuse(login, format!("No record RPG {rank} or Dedi {rank} on this track!"));
        }
        self.save(Write::Preference { login: login.into(), name: "compare".into(), value: target.words() });
        let reference = self.reference(login, target);
        let player = self.players.get_mut(login).unwrap();
        player.target = target;
        // The run that just ended stays, to be compared with this one.
        if let Some((with, _)) = &mut player.before {
            *with = None;
        }
        player.reference = reference.clone();
        player.awaits_times = None;
        let in_window = player.window.as_ref().is_some_and(|w| w.title.starts_with(WINDOW));
        let from_window = Self::came_from_compare(player);
        self.show_compare(login);
        self.show_records_panel(login);
        if in_window {
            return self.compare_window(login);
        }
        // Chosen in the lists that its button opens.
        if let Some(at) = from_window {
            self.players.get_mut(login).unwrap().windows_before.truncate(at + 1);
            return self.go_back(login);
        }
        self.close_window(login);
        if target == Target::Off {
            return self.tell(login, "Comparison off.");
        }
        let searching = self.may_come(login, target);
        self.players.get_mut(login).unwrap().awaits_times = searching.then_some(self.now + WAIT);
        match reference {
            None if searching && target.tmx_rank().is_some() => self.tell(login, "Getting TMX records..."),
            None if searching && target.asks_rpg() && self.is_loading(Remote::Rpg) => {
                self.tell(login, "Getting RPG records...");
            }
            None if searching => self.tell(login, "Getting Dedimania records..."),
            Some(r) if r.checkpoints.is_empty() && searching => {
                self.tell(login, format!("Getting {HIGHLIGHT}{}$z$s{MESSAGE} checkpoint times...", r.label));
            }
            _ => self.tell_reference(login),
        }
    }

    /// The gap of the last sector, beside the total one while driving.
    fn show_sector_gap(&mut self, login: &str, on: bool) {
        let value = if on { "on" } else { "off" };
        self.save(Write::Preference { login: login.into(), name: SECTOR_GAP.into(), value: value.into() });
        self.players.get_mut(login).unwrap().sector_gap = on;
        // The window shows the new state of its button.
        self.show_line(login);
        if self.click.is_none() {
            self.tell(login, format!("Sector gap is {HIGHLIGHT}{value}{MESSAGE}."));
        }
    }

    /// A click on a record: it is found again by its player, because ranks may
    /// have changed since it was drawn. A second click ends the comparison.
    /// The player's own stays theirs when its rank changes.
    fn compare_with(&mut self, login: &str, source: &str, who: &str) {
        let source = SOURCES.into_iter().chain([Source::Tmx]).find(|s| s.key() == source);
        let found = source.and_then(|s| Some((s, self.source(s)?.of(who)?.0)));
        let Some((source, rank)) = found else { return self.refuse(login, "This record is gone!") };
        let own = self.source(source).and_then(|b| self.own(b, login)).is_some_and(|(mine, _)| mine == rank);
        let on = self.compares_with(login, source, who);
        // Whoever clicks again while the times are on their way still wants them.
        let on = on && self.players[login].awaits_times.is_none();
        // Nor does whoever looks for a record from the window want none.
        let on = on && Self::came_from_compare(&self.players[login]).is_none();
        let target = match (on, own) {
            (true, _) => Target::Off,
            (_, true) => Target::OwnIn(source),
            _ => Target::Rank(source, rank),
        };
        self.compare(login, &target.words());
    }

    /// Where the window of `/compare` is among those before the one that is open.
    fn came_from_compare(player: &Player) -> Option<usize> {
        player.window.as_ref()?;
        player.windows_before.iter().rposition(|w| w.title.starts_with(WINDOW))
    }

    pub(super) fn compares_with(&self, login: &str, source: Source, who: &str) -> bool {
        let reference = self.players.get(login).and_then(|p| p.reference.as_ref());
        reference.is_some_and(|r| r.source == source && r.login == who)
    }

    pub(super) fn tell_reference(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        if player.target.asks_rpg()
            && !player.reference.as_ref().is_some_and(|r| r.label.starts_with("RPG") && !r.checkpoints.is_empty())
        {
            let (words, why) = (player.target.words(), self.why_not_rpg(login, player.target));
            tracing::info!("{login} asked for {words}, without checkpoints: {why}");
        }
        // Another record took the place of the one asked for: never in silence.
        let asked = match player.target {
            Target::Main(_) | Target::Own => self.candidates(login, player.target).into_iter().next(),
            _ => None,
        };
        let replaced = asked.filter(|a| {
            a.checkpoints.is_empty() && player.reference.as_ref().is_some_and(|r| !r.checkpoints.is_empty())
        });
        let replaced = replaced.map(|a| match self.may_come(login, player.target) {
            true => format!("Getting {HIGHLIGHT}{}{MESSAGE} checkpoint times...", a.label),
            false => format!("No checkpoint times for {HIGHLIGHT}{}{MESSAGE}.", a.label),
        });
        let shown = self.shown_reference(player, self.driver(player).unwrap_or(player));
        let message = match &shown {
            None => "No record to compare with.".into(),
            Some(r) if r.checkpoints.is_empty() => {
                format!("No checkpoint times for {HIGHLIGHT}{}{MESSAGE}.", r.label)
            }
            Some(r) => {
                let (label, name, time) = (&r.label, text::colored(&r.nickname), text::time(r.time));
                format!("Comparing with {HIGHLIGHT}{label}{MESSAGE}: {HIGHLIGHT}{name}$z$s {HIGHLIGHT}{time}")
            }
        };
        if let Some(replaced) = replaced {
            self.tell(login, replaced);
        }
        self.tell(login, message);
    }

    pub(super) fn compare_window(&mut self, login: &str) {
        let window = self.comparison(login);
        self.open(login, window);
    }

    /// Every checkpoint of the run this player sees. Until the first one, that is the run they
    /// just ended, finished or not.
    pub(super) fn comparison(&self, login: &str) -> OpenWindow {
        let viewer = &self.players[login];
        let driver = self.driver(viewer).unwrap_or(viewer);
        let target = viewer.target;
        let own = driver.login == login;
        let mut reference = self.shown_reference(viewer, driver);
        let (mut run, mut whose) = (driver.progress().to_vec(), "Current");
        // Not that of a driver they watch: its times would pass for the run to come.
        if own && run.is_empty() {
            if let Some((with, ended)) = &driver.before {
                (run, whose) = (ended.clone(), "Last run");
                // The next record may be another one since.
                if let Some(with) = with.as_ref().filter(|r| !r.checkpoints.is_empty()) {
                    reference = Some(Cow::Borrowed(with));
                }
            } else if let Some(best) = self.reference(login, Target::Own).filter(|r| !r.checkpoints.is_empty()) {
                (run, whose) = (best.checkpoints, "PB");
            }
        }

        // The first record on tmrpg.com, or on Dedimania as long as only that one has times. The
        // others are one click away, in the lists.
        let first = self.reference(login, Target::Main(1)).map(|r| r.label);
        let shown = reference.as_ref().map(|r| r.label.clone());
        let mut choices = vec![("Next".to_owned(), Target::Next), ("PB".to_owned(), Target::Own)];
        choices.extend(first.map(|label| (label, Target::Main(1))));
        choices.push(("Off".to_owned(), Target::Off));
        let ranked = matches!(target, Target::Main(_)) || target.source().is_some();
        let tab = |(text, t): (String, Target)| Tab {
            command: format!("compare {}", t.words()),
            selected: t == target || ranked && t == Target::Main(1) && shown.as_ref() == Some(&text),
            text,
        };
        let tabs = choices.into_iter().map(tab).collect();

        let title = match &reference {
            Some(r) => format!("{WINDOW}: {} {}$z {}", r.label, text::plain(&r.nickname), text::time(r.time)),
            None => WINDOW.to_owned(),
        };
        let gaps = reference.as_ref().map_or_else(Vec::new, |r| r.gaps(&run));
        let theirs = reference.as_ref().map_or(0, |r| r.checkpoints.len());
        let count = self.map.checkpoints.map_or(0, |n| n as usize).max(run.len()).max(theirs);
        let half = |i: usize| {
            if i >= count {
                return vec![cell(""); 4];
            }
            let [total, section] = gaps.get(i).map_or_else(|| [cell(""), cell("")], |g| [g.total, g.section].map(gap));
            vec![
                cell(if i + 1 == count { "F".to_owned() } else { (i + 1).to_string() }),
                cell(run.get(i).map_or_else(|| "--".into(), |&t| text::time(t))),
                total,
                section,
            ]
        };
        let mut rows = Vec::new();
        for page in (0..count).step_by(2 * HALF_PAGE) {
            for i in page..(page + HALF_PAGE).min(count) {
                let mut row = half(i);
                row.extend(half(i + HALF_PAGE));
                rows.push(row);
            }
        }
        if rows.is_empty() {
            rows.push(vec![cell("No checkpoint times")]);
        }
        let page = driver.progress().len().saturating_sub(1) / (2 * HALF_PAGE);
        let heading = ["CP", whose, "Gap", "Sect."].repeat(2);
        let columns = [0.07, 0.17, 0.15, 0.16].repeat(2);
        let on = viewer.sector_gap;
        OpenWindow::new(title, ("BgRaceScore2", "ScoreReplay"), &columns, rows)
            .wide()
            .rows_per_page(HALF_PAGE)
            .heading(&heading)
            .tabs(tabs)
            .actions(vec![Tab { text: "Others".into(), command: "cptms".into(), selected: false }])
            .actions(vec![Tab {
                text: format!("Sector gap: {}", if on { "On" } else { "Off" }),
                command: format!("compare sector {}", if on { "off" } else { "on" }),
                selected: on,
            }])
            .at_row(page * HALF_PAGE)
    }
}

/// Numbers for the buttons of the records in the panels.
#[derive(Default)]
pub(super) struct RecordButtons {
    records: Vec<(Source, String)>,
    /// Numbers of the maps before: a late click must not hit another record.
    used: i64,
}

impl RecordButtons {
    pub fn new_map(&mut self) {
        self.used += self.records.len() as i64;
        self.records.clear();
    }

    pub fn action(&mut self, source: Source, login: &str) -> i64 {
        let known = self.records.iter().position(|(s, l)| *s == source && l == login);
        let index = known.unwrap_or_else(|| {
            self.records.push((source, login.to_owned()));
            self.records.len() - 1
        });
        action::RECORDS + self.used + index as i64
    }

    pub fn command(&self, answer: i64) -> Option<String> {
        let index = usize::try_from(answer - action::RECORDS - self.used).ok()?;
        self.records.get(index).map(|(source, login)| compare_command(*source, login))
    }
}

/// What a click on a record runs.
pub(super) fn compare_command(source: Source, who: &str) -> String {
    format!("compare with {} {who}", source.key())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_read_back() {
        for (text, target) in [
            ("1", Target::Main(1)),
            ("12", Target::Main(12)),
            ("dedi 1", Target::Rank(Source::Remote(Remote::Dedimania), 1)),
            ("DD3", Target::Rank(Source::Remote(Remote::Dedimania), 3)),
            ("RPG", Target::Rank(Source::Remote(Remote::Rpg), 1)),
            ("local 12", Target::Rank(Source::Local, 12)),
            ("tmx 2", Target::Rank(Source::Tmx, 2)),
            ("auto", Target::Next),
            ("pb", Target::Own),
            ("me rpg", Target::OwnIn(Source::Remote(Remote::Rpg))),
            ("me local", Target::OwnIn(Source::Local)),
            ("off", Target::Off),
        ] {
            assert_eq!(Target::parse(text), Some(target));
            assert_eq!(Target::parse(&target.words()), Some(target));
        }
        for wrong in ["", "0", "rpg 0", "rpg x", "rpg -1", "me tmx", "somebody"] {
            assert_eq!(Target::parse(wrong), None);
        }
    }
}
