//! `/compare`: the current run against another one, checkpoint by checkpoint.
//!
//! Every run to compare with becomes a [`Reference`], wherever it comes from.
//! It is chosen at the start of a run and stays the same until its end.

use super::{
    MapInfo, Remote,
    player::Player,
    records::{Leaderboard, Record},
    replays::WAIT,
    run::is_complete,
    session::{RemoteState, Session},
    text::{
        self,
        color::{AHEAD, BEHIND, HIGHLIGHT, MESSAGE},
    },
    windows::{OpenWindow, Tab, cell},
};
use crate::{
    store::Write,
    ui::{CompareLine, Comparison, Counter, Gap, GapLook, Panel, Place, Sector, Sectors, Slot, Step, View, action},
};
use std::borrow::Cow;

pub(super) const WINDOW: &str = "Compare";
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
/// The clock counts seconds: large letters stay between 3 and 4.
pub(super) const FLASH: i64 = 4;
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
    Own,
    /// A rank on tmrpg.com, or on Dedimania as long as only that one has checkpoint times.
    Main(usize),
    Rank(Source, usize),
}

impl Target {
    /// Reads `1`, `rpg 3`, `dedi`, `me`, `next`, `off`, like `/ztrack` did.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_lowercase();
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

    /// The rank it stands for among these records.
    fn rank(self, board: &Leaderboard, login: &str) -> Option<usize> {
        match self {
            Target::Off => None,
            Target::Main(rank) | Target::Rank(_, rank) => Some(rank),
            Target::Own => board.of(login).map(|(rank, _)| rank),
            // The last one for a newcomer, their own record for the first.
            Target::Next => Some(board.of(login).map_or(board.all().len(), |(rank, _)| rank - 1).max(1)),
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
        matches!(self, Target::Main(_) | Target::Rank(Source::Remote(Remote::Rpg), _))
    }

    /// The same among the records of tmrpg.com, when they are part of the choice.
    pub fn rpg_rank(self, board: &Leaderboard, login: &str) -> Option<usize> {
        match self {
            Target::Rank(source, _) if source != Source::Remote(Remote::Rpg) => None,
            _ => self.rank(board, login),
        }
    }

    /// The words [`Target::parse`] understands.
    fn words(self) -> String {
        match self {
            Target::Off => "off".into(),
            Target::Next => "next".into(),
            Target::Own => "me".into(),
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

    /// Gap at the checkpoint `i` of a run. Negative when the run is ahead.
    pub fn gap(&self, run: &[u32], i: usize) -> Option<Gap> {
        let section = |times: &[u32]| {
            Some(i64::from(*times.get(i)?) - i.checked_sub(1).map_or(0, |before| i64::from(times[before])))
        };
        let total = i64::from(*run.get(i)?) - i64::from(*self.checkpoints.get(i)?);
        Some(Gap { total, section: section(run)? - section(&self.checkpoints)? })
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

    /// The records this may stand for, the one asked for first.
    fn candidates(&self, login: &str, target: Target) -> Vec<Reference> {
        let make = |&source: &Source| {
            let board = self.source(source)?;
            let rank = target.rank(board, login)?;
            Some(Reference::new(source, rank, board.all().get(rank - 1)?, &self.map))
        };
        match target {
            Target::Off => Vec::new(),
            Target::Rank(source, _) => make(&source).into_iter().collect(),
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
        let next = Target::Next.rank(board, login)?;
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
        let look = viewer.gap_look;
        let flashes = driver.flash.is_some_and(|until| until > self.now);
        let passed = run.len().min(total.unwrap_or(usize::MAX));
        let line = self.shown_reference(viewer, driver).map(|r| {
            let r = &*r;
            let (asked, target) = self.asks(viewer);
            let of_driver =
                viewer.login == driver.login || (viewer.target, driver.target) == (Target::Next, Target::Next);
            // At the start, the end of the run before stays there.
            let kept = driver.before.as_ref().filter(|_| run.is_empty()).and_then(|(with, run)| {
                let with = if of_driver { with } else { r };
                Some((with, with.gap(run, run.len().checked_sub(1)?)?))
            });
            let comparison = match run.len().checked_sub(1) {
                _ if let Some((_, gap)) = kept => Comparison::Gap(gap),
                _ if r.checkpoints.is_empty() && self.may_come(asked, target) => Comparison::Loading,
                _ if r.checkpoints.is_empty() => Comparison::Unavailable,
                None => Comparison::ToBeat(r.time),
                Some(last) => r.gap(run, last).map_or(Comparison::Unavailable, Comparison::Gap),
            };
            let steps =
                run.iter().enumerate().map_while(|(i, &time)| Some(Step { time, gap: r.gap(run, i)? })).collect();
            let r = kept.map_or(r, |(with, _)| with);
            let (reference, name) = (r.label.clone(), text::colored(&r.nickname));
            CompareLine { reference, name, comparison, passed, total, steps, look, raised }
        });
        // Only right after a checkpoint, and only when there is a gap.
        let gone = |l: &CompareLine| !flashes || !matches!(l.comparison, Comparison::Gap(_));
        let line = line.filter(|l| look != GapLook::Flash || !gone(l));
        if line.is_some() && look.counts() {
            self.hide(login, Slot::Counter);
        } else {
            self.show(login, View::Counter(Counter { passed, total, raised }));
        }
        match line {
            Some(line) => self.show(login, View::Compare(line)),
            None => self.hide(login, Slot::Compare),
        }
    }

    /// The last sections of the run a player sees.
    pub(super) fn sectors(&self, viewer: &Player) -> Option<Sectors> {
        // This look shows nearly the same, at the same place.
        let driver = self.driver(viewer).filter(|_| viewer.gap_look != GapLook::Table)?;
        let reference = self.shown_reference(viewer, driver);
        let run = driver.progress();
        let place = viewer.place(Panel::Sectors);
        let finish = self.map.checkpoints.map(|n| n as usize);
        let rows = (0..run.len()).rev().take(place.lines as usize).map(|i| Sector {
            end: if Some(i + 1) == finish { "F".into() } else { (i + 1).to_string() },
            time: run[i] - i.checked_sub(1).map_or(0, |before| run[before]),
            gap: reference.as_ref().and_then(|r| r.gap(run, i)),
        });
        Some(Sectors {
            width: place.width,
            driver: (driver.login != viewer.login).then(|| driver.name()),
            reference: reference.as_ref().map(|r| r.label.clone()),
            rows: rows.collect(),
        })
    }

    pub(super) fn end_flashes(&mut self) {
        let over = |p: &&mut Player| p.flash.is_some_and(|until| until <= self.now);
        let logins: Vec<String> = self
            .players
            .values_mut()
            .filter(over)
            .map(|p| {
                p.flash = None;
                p.login.clone()
            })
            .collect();
        for login in logins {
            self.show_compare(&login);
        }
    }

    pub(super) fn choose_gap_look(&mut self, login: &str, look: GapLook) {
        let Some(player) = self.players.get_mut(login) else { return };
        if player.gap_look == look {
            return;
        }
        player.gap_look = look;
        self.save(Write::Preference { login: login.into(), name: "gap".into(), value: look.title().to_lowercase() });
        // Each look has its own place.
        self.change_place(login, Panel::Compare, |p| Place { right: 0, up: 0, moved: false, ..p });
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
        let Some(target) = Target::parse(arguments) else {
            return self.refuse(login, "Use /c 1, rpg 1, dedi 1, local 1, tmx 1, me, next or off");
        };
        if let Target::Rank(source, rank) = target {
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
            if self.source(source).is_some_and(|b| b.all().len() < rank) {
                return self.refuse(login, format!("No record {name} {rank} on this track!"));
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
        player.before = None;
        player.reference = reference.clone();
        player.awaits_times = None;
        let in_window = player.window.as_ref().is_some_and(|w| w.title.starts_with(WINDOW));
        self.show_compare(login);
        self.show_records_panel(login);
        if in_window {
            return self.compare_window(login);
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

    /// A click on a record: it is found again by its player, because ranks may
    /// have changed since it was drawn. A second click ends the comparison.
    fn compare_with(&mut self, login: &str, source: &str, who: &str) {
        let source = SOURCES.into_iter().chain([Source::Tmx]).find(|s| s.key() == source);
        let found = source.and_then(|s| Some((s, self.source(s)?.of(who)?.0)));
        let Some((source, rank)) = found else { return self.refuse(login, "This record is gone!") };
        let own = who == login;
        let on = self.compares_with(login, source, who) || own && self.players[login].target == Target::Own;
        // Whoever clicks again while the times are on their way still wants them.
        let on = on && self.players[login].awaits_times.is_none();
        let target = match (on, own) {
            (true, _) => Target::Off,
            (_, true) => Target::Own,
            _ => Target::Rank(source, rank),
        };
        self.compare(login, &target.words());
    }

    pub(super) fn compares_with(&self, login: &str, source: Source, who: &str) -> bool {
        let reference = self.players.get(login).and_then(|p| p.reference.as_ref());
        reference.is_some_and(|r| r.source == source && r.login == who)
    }

    pub(super) fn tell_reference(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        if let Target::Main(rank) | Target::Rank(Source::Remote(Remote::Rpg), rank) = player.target
            && !player.reference.as_ref().is_some_and(|r| r.label.starts_with("RPG") && !r.checkpoints.is_empty())
        {
            tracing::info!("{login} asked for RPG {rank}, without checkpoints: {}", self.why_not_rpg(rank));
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

    /// Every checkpoint of the run this player sees.
    pub(super) fn comparison(&self, login: &str) -> OpenWindow {
        let viewer = &self.players[login];
        let driver = self.driver(viewer).unwrap_or(viewer);
        let target = viewer.target;
        let reference = self.shown_reference(viewer, driver);

        let mut choices = vec![("Next", Target::Next), ("PB", Target::Own)];
        for (source, name) in SOURCES.into_iter().zip(["RPG 1", "Dedi 1", "Local 1"]) {
            let on = match source {
                Source::Local | Source::Tmx => true,
                Source::Remote(remote) => self.remote.contains_key(&remote),
            };
            if on {
                choices.push((name, Target::Rank(source, 1)));
            }
        }
        if self.settings.tmx_replays {
            choices.push(("TMX 1", Target::Rank(Source::Tmx, 1)));
        }
        choices.push(("Off", Target::Off));
        let label = reference.as_ref().map(|r| r.label.as_str());
        let tabs = choices
            .into_iter()
            .map(|(name, t)| Tab {
                text: name.into(),
                command: format!("compare {}", t.words()),
                selected: t == target || (matches!(target, Target::Main(_)) && label == Some(name)),
            })
            .collect();

        // Before the start, their best run takes the place of the current one. Not that
        // of a driver they watch: its times would pass for the run to come.
        let mut run = driver.progress().to_vec();
        let own_run = driver.login == login;
        let mine = if own_run { "Me" } else { "Current" };
        if own_run
            && run.is_empty()
            && let Some(own) = self.reference(login, Target::Own).filter(|r| !r.checkpoints.is_empty())
        {
            run = own.checkpoints;
        }
        let (title, theirs) = match &reference {
            Some(r) => (
                format!("{WINDOW}: {} {}$z {}", r.label, text::plain(&r.nickname), text::time(r.time)),
                &r.checkpoints[..],
            ),
            None => (WINDOW.to_owned(), &[][..]),
        };
        let count = self.map.checkpoints.map_or(0, |n| n as usize).max(run.len()).max(theirs.len());
        let gap = |ms: i64| cell(format!("{}{}", if ms > 0 { BEHIND } else { AHEAD }, text::gap(ms)));
        let time = |t: Option<&u32>| cell(t.map_or_else(|| "--".into(), |&t| text::time(t)));
        let half = |i: usize| {
            if i >= count {
                return vec![cell(""); 5];
            }
            let gaps = reference.as_ref().and_then(|r| r.gap(&run, i));
            vec![
                cell(if i + 1 == count { "F".to_owned() } else { (i + 1).to_string() }),
                time(run.get(i)),
                time(theirs.get(i)),
                gaps.map_or_else(|| cell(""), |g| gap(g.total)),
                gaps.map_or_else(|| cell(""), |g| gap(g.section)),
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
        let heading: Vec<&str> = ["CP", mine, "Record", "Gap", "Sect."].repeat(2);
        // Room between the halves, and at the end: the last column went over the edge.
        let columns = [0.05, 0.125, 0.125, 0.1, 0.16, 0.05, 0.125, 0.125, 0.1, 0.1, 0.02];
        OpenWindow::new(title, ("BgRaceScore2", "ScoreReplay"), &columns, rows)
            .wide()
            .rows_per_page(HALF_PAGE)
            .heading(&heading)
            .tabs(tabs)
            .actions(vec![Tab { text: "Look".into(), command: "gap".into(), selected: false }])
            .on_the_right()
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
            ("off", Target::Off),
        ] {
            assert_eq!(Target::parse(text), Some(target));
            assert_eq!(Target::parse(&target.words()), Some(target));
        }
        for wrong in ["", "0", "rpg 0", "rpg x", "rpg -1", "somebody"] {
            assert_eq!(Target::parse(wrong), None);
        }
    }
}
