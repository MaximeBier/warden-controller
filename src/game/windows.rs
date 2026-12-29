//! Pop-up windows: contents, pages and clickable cells.
//!
//! A clickable cell holds a chat command. Clicking it runs that command, so
//! buttons and typed commands always follow the same rules.

use super::{
    Remote, Session,
    checkpoints::times_command,
    commands::WARDEN,
    compare::{Source, WINDOW as COMPARE, compare_command},
    rank::{Rank, Right},
    records::{Leaderboard, Record},
    session::RemoteState,
    text::{
        self,
        color::{COMPARED, IN_WINDOW},
    },
};
use crate::{
    config::Ranking,
    ui::{self, Slot, View, action},
};

const ROWS: usize = 15;
pub(super) const RECORDS_ICON: ui::Icon = ("BgRaceScore2", "Podium");
/// For windows with many columns, as wide as those of XAseco.
pub(super) const WIDE: f32 = 1.22;
/// Buttons per opened page. Old windows keep other numbers, so a late click
/// cannot hit the wrong button.
const BLOCK: i64 = 200;
const BLOCKS: i64 = 1000;
/// Seconds to write an answer.
pub(super) const ANSWER_TIME: i64 = 60;
const PLAYERS: &str = "Players: ";
pub(super) const RANKS: &str = "Friends and moderators";
/// Windows a player can go back through.
const DEPTH: usize = 10;

pub(super) type Row = Vec<Cell>;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cell {
    text: String,
    command: Option<String>,
    url: Option<String>,
    icon: Option<ui::Icon>,
}

impl Cell {
    pub fn icon(mut self, icon: ui::Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

pub(super) fn cell(text: impl Into<String>) -> Cell {
    Cell { text: text.into(), command: None, url: None, icon: None }
}

pub(super) fn button(text: impl Into<String>, command: impl Into<String>) -> Cell {
    Cell { text: text.into(), command: Some(command.into()), url: None, icon: None }
}

/// A row that is one button.
pub(super) fn button_row(row: Row, command: &str) -> Row {
    row.into_iter().map(|c| Cell { command: Some(command.to_owned()), ..c }).collect()
}

/// Opens a page in the browser of the player.
pub(super) fn link(text: impl Into<String>, url: String) -> Cell {
    Cell { text: text.into(), command: None, url: Some(url), icon: None }
}

/// A choice above the rows.
#[derive(Clone)]
pub(super) struct Tab {
    pub text: String,
    pub command: String,
    pub selected: bool,
}

#[derive(Clone)]
struct Group {
    tabs: Vec<Tab>,
    choice: bool,
    right: bool,
}

/// Arrows above some columns, with their commands.
#[derive(Clone)]
pub(super) struct Pager {
    pub text: String,
    pub column: usize,
    pub commands: [Option<String>; 4],
}

/// A button being handled.
pub(super) struct Click {
    login: String,
    /// The window it was on, until another one opens.
    origin: Option<OpenWindow>,
    opened: bool,
}

/// The next words of this player after `/` finish this command.
#[derive(Clone)]
pub(super) struct Question {
    pub prefix: String,
    pub until: i64,
}

#[derive(Clone)]
pub(super) struct OpenWindow {
    pub title: String,
    icon: ui::Icon,
    width: f32,
    columns: Vec<f32>,
    heading: Vec<String>,
    /// Two lines of buttons.
    bars: [Vec<Group>; 2],
    pager: Option<Pager>,
    rows: Vec<Row>,
    rows_per_page: usize,
    /// Below the rows of every page, when there are several.
    last_row: Option<Row>,
    /// Rows of the players who are there now.
    marked: Vec<usize>,
    page: usize,
    /// Where it opened, or would open now.
    natural_page: usize,
    block: i64,
    commands: Vec<String>,
    pub question: Option<Question>,
    /// Only there until the player chose something.
    pub passing: bool,
    /// Whether there is a window to go back to.
    back: bool,
}

impl OpenWindow {
    pub fn new(title: impl Into<String>, icon: ui::Icon, columns: &[f32], rows: Vec<Row>) -> Self {
        Self {
            title: title.into(),
            icon,
            width: 1.0,
            columns: columns.to_vec(),
            heading: Vec::new(),
            bars: [Vec::new(), Vec::new()],
            pager: None,
            rows,
            rows_per_page: ROWS,
            last_row: None,
            marked: Vec::new(),
            page: 0,
            natural_page: 0,
            block: 0,
            commands: Vec::new(),
            question: None,
            passing: false,
            back: false,
        }
    }

    /// Its rows as text, without the buttons that would do something.
    pub fn lines(&self) -> Vec<String> {
        let acts = |c: &&Cell| c.command.as_ref().is_some_and(|c| !c.starts_with("juke ") && !c.starts_with("list "));
        let words = |row: &Row| {
            let words = row.iter().filter(|c| !c.text.is_empty() && !acts(c)).map(|c| &*c.text);
            words.collect::<Vec<_>>().join("$z  ")
        };
        self.rows.iter().map(words).filter(|line| !line.is_empty()).collect()
    }

    pub fn wide(mut self) -> Self {
        self.width = WIDE;
        self
    }

    pub fn heading(mut self, names: &[&str]) -> Self {
        self.heading = names.iter().map(|&n| n.to_owned()).collect();
        self
    }

    fn group(mut self, line: usize, tabs: Vec<Tab>, choice: bool) -> Self {
        if !tabs.is_empty() {
            self.bars[line].push(Group { tabs, choice, right: false });
        }
        self
    }

    /// Adds choices that exclude each other, or that go together.
    pub fn tabs(self, tabs: Vec<Tab>) -> Self {
        self.group(0, tabs, true)
    }

    /// Adds buttons that do something else than choosing.
    pub fn actions(self, tabs: Vec<Tab>) -> Self {
        self.group(0, tabs, false)
    }

    /// Moves the last ones of the first line to its end.
    pub fn on_the_right(mut self) -> Self {
        if let Some(group) = self.bars[0].last_mut() {
            group.right = true;
        }
        self
    }

    /// Adds buttons on a line of their own, below the others.
    pub fn below(self, tabs: Vec<Tab>) -> Self {
        self.group(1, tabs, false)
    }

    pub fn pager(mut self, pager: Option<Pager>) -> Self {
        self.pager = pager;
        self
    }

    pub fn passing(mut self) -> Self {
        self.passing = true;
        self
    }

    /// Whether this is the same window with other contents.
    fn replaces(&self, other: &Self) -> bool {
        let name = |w: &Self| {
            let name = w.title.split(':').next().unwrap_or_default().to_owned();
            // One section takes the place of another.
            if name.starts_with("Section ") && !name.contains(" on ") { "Section".to_owned() } else { name }
        };
        self.icon == other.icon && name(self) == name(other)
    }

    pub fn question(mut self, question: Question) -> Self {
        self.question = Some(question);
        self
    }

    pub fn rows_per_page(mut self, rows: usize) -> Self {
        self.rows_per_page = rows;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn last_row(mut self, row: Option<Row>) -> Self {
        self.last_row = row;
        self
    }

    pub fn page(&self) -> usize {
        self.page
    }

    /// Opens on the page that holds this row.
    pub fn at_row(mut self, row: usize) -> Self {
        self.page = row / self.rows_per_page;
        self.natural_page = self.page;
        self
    }

    fn pages(&self) -> usize {
        self.rows.len().div_ceil(self.rows_per_page).max(1)
    }

    fn view(&mut self) -> View {
        self.commands.clear();
        self.page = self.page.min(self.pages() - 1);
        let first = action::DYNAMIC + self.block * BLOCK;
        let mut number = |command: &String| {
            self.commands.push(command.clone());
            first + self.commands.len() as i64 - 1
        };
        let mut bars: Vec<Vec<ui::Group>> = Vec::new();
        for line in self.bars.iter().filter(|line| !line.is_empty()) {
            let mut tab = |t: &Tab| ui::Tab { text: t.text.clone(), action: number(&t.command), selected: t.selected };
            let group =
                |g: &Group| ui::Group { tabs: g.tabs.iter().map(&mut tab).collect(), choice: g.choice, right: g.right };
            bars.push(line.iter().map(group).collect());
        }
        let pager = self.pager.as_ref().map(|p| ui::Pager {
            text: p.text.clone(),
            column: p.column,
            actions: p.commands.each_ref().map(|c| c.as_ref().map(&mut number)),
        });
        let lines = self.rows.len().min(self.rows_per_page);
        // The last row does not move from a page to the next.
        let here = self.rows.len() - self.page * self.rows_per_page;
        let last_row = self.last_row.as_ref().filter(|_| self.pages() > 1);
        let padding = vec![Row::new(); if last_row.is_some() { lines.saturating_sub(here) } else { 0 }];
        let rows = self
            .rows
            .iter()
            .skip(self.page * self.rows_per_page)
            .take(self.rows_per_page)
            .chain(padding.iter())
            .chain(last_row)
            .map(|row| {
                let mut before = None;
                row.iter()
                    .map(|c| {
                        // Cells side by side with the same command are one button.
                        let action = c.command.as_ref().map(|command| {
                            if before.as_ref() != Some(&command) {
                                self.commands.push(command.clone());
                            }
                            first + self.commands.len() as i64 - 1
                        });
                        before = c.command.as_ref();
                        ui::Cell { text: c.text.clone(), action, url: c.url.clone(), icon: c.icon }
                    })
                    .collect()
            })
            .collect();
        let shown = self.page * self.rows_per_page..(self.page + 1) * self.rows_per_page;
        View::Window(ui::Window {
            marked: self.marked.iter().filter(|r| shown.contains(r)).map(|r| r - shown.start).collect(),
            title: self.title.clone(),
            icon: self.icon,
            back: self.back,
            width: self.width,
            lines: lines + usize::from(last_row.is_some()),
            columns: self.columns.clone(),
            heading: self.heading.clone(),
            bars,
            pager,
            rows,
            page: self.page,
            pages: self.pages(),
        })
    }
}

impl Session {
    /// Opens a window, with a way back when it comes from a click in another one.
    pub(super) fn open(&mut self, login: &str, window: OpenWindow) {
        if self.opened_for_dashboard(login, &window) {
            return;
        }
        let Some(player) = self.players.get_mut(login) else { return };
        match self.click.as_mut().filter(|c| c.login == login) {
            None => player.windows_before.clear(),
            Some(click) => {
                click.opened = true;
                let origin = click.origin.take().filter(|o| !window.replaces(o));
                if let Some(origin) = origin.filter(|o| window.passing || !o.passing) {
                    if player.windows_before.len() == DEPTH {
                        player.windows_before.remove(0);
                    }
                    player.windows_before.push(origin);
                }
                // The choices made on the way are over.
                while !window.passing && player.windows_before.last().is_some_and(|w| w.passing) {
                    player.windows_before.pop();
                }
                if player.windows_before.last().is_some_and(|w| window.replaces(w)) {
                    player.windows_before.pop();
                }
            }
        }
        self.put(login, window);
    }

    pub(super) fn put(&mut self, login: &str, mut window: OpenWindow) {
        let Some(player) = self.players.get_mut(login) else { return };
        window.block = player.next_block(BLOCKS);
        window.back = !player.windows_before.is_empty();
        if let Some(question) = &mut window.question {
            question.until = self.now + ANSWER_TIME;
        }
        let view = window.view();
        player.window = Some(window);
        self.show(login, view);
    }

    /// Shows what changed in an open window. It follows the page where things
    /// happen, unless the player turned to another one. Never opens it again.
    pub(super) fn refresh_window(
        &mut self,
        login: &str,
        is_it: impl Fn(&OpenWindow) -> bool,
        again: impl Fn(&Self, &str) -> OpenWindow,
    ) {
        if !self.players.get(login).and_then(|p| p.window.as_ref()).is_some_and(is_it) {
            return;
        }
        let mut window = again(self, login);
        let Some(player) = self.players.get_mut(login) else { return };
        let Some(before) = player.window.take() else { return };
        (window.back, window.block) = (before.back, before.block);
        if before.page != before.natural_page {
            window.page = before.page;
        }
        let mut view = window.view();
        // The buttons keep their numbers: a click may be on its way.
        if window.commands != before.commands {
            window.block = player.next_block(BLOCKS);
            view = window.view();
        }
        player.window = Some(window);
        self.show(login, view);
    }

    /// Runs the command of a button, or one that was finished in the chat.
    pub(super) fn click(&mut self, login: &str, command: &str) {
        let Some(origin) = self.players.get(login).and_then(|p| p.window.clone()) else { return };
        let passing = origin.passing;
        self.click = Some(Click { login: login.to_owned(), origin: Some(origin), opened: false });
        self.command(login, command);
        let opened = self.click.take().is_some_and(|c| c.opened);
        // Once something is chosen, back to where the choice started.
        if !opened && passing {
            self.leave_choice(login);
        } else if let Some(player) = self.players.get_mut(login).filter(|p| p.window.is_none()) {
            player.windows_before.clear();
        }
    }

    pub(super) fn leave_choice(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        while player.windows_before.last().is_some_and(|w| w.passing) {
            player.windows_before.pop();
        }
        self.go_back(login);
    }

    /// The lists of tracks this player has open lose the row with this button,
    /// and the tracks after it move up by one number.
    pub(super) fn drop_track(&mut self, login: &str, command: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        for window in player.windows_before.iter_mut().chain(&mut player.window) {
            let place = |row: &Row| row.iter().any(|c| c.command.as_deref() == Some(command));
            let Some(removed) = window.rows.iter().position(place) else { continue };
            let number = |row: &Row| row[0].text.parse::<usize>().ok();
            let gone = number(&window.rows.remove(removed));
            for row in &mut window.rows {
                if let Some(n) = number(row).filter(|n| Some(*n) > gone) {
                    row[0].text = (n - 1).to_string();
                }
            }
            window.page = window.page.min(window.pages() - 1);
            if let Some((name, _)) = window.title.split_once(": ") {
                window.title = format!("{name}: {}", window.rows.len());
            }
        }
    }

    /// To the window before, or to none.
    pub(super) fn go_back(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        let Some(window) = player.windows_before.pop() else { return self.close_window(login) };
        // A rank may have changed since.
        let again = if window.title.starts_with(PLAYERS) {
            Some(self.players_list(login))
        } else if window.title.starts_with(COMPARE) {
            Some(self.comparison(login))
        } else if window.title == RANKS {
            self.ranks_list(login)
        } else if window.title == WARDEN {
            Some(self.warden_list(login))
        } else {
            return self.put(login, window);
        };
        match again {
            Some(again) => self.put(login, OpenWindow { page: window.page, ..again }),
            None => self.go_back(login),
        }
    }

    /// After a line was taken away from a list: the list has nothing more to show.
    pub(super) fn close_list(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        match &player.window {
            Some(w) if !w.passing => {
                if let Some(click) = &mut self.click {
                    click.opened = true;
                }
                self.go_back(login);
            }
            _ => self.close_window(login),
        }
    }

    pub(super) fn close_window(&mut self, login: &str) {
        if let Some(player) = self.players.get_mut(login)
            && player.window.take().is_some()
        {
            self.hide(login, Slot::Window);
        }
    }

    pub(super) fn turn_page(&mut self, login: &str, answer: i64) {
        let Some(player) = self.players.get_mut(login) else { return };
        let Some(mut window) = player.window.take() else { return };
        window.page = match answer {
            action::FIRST_PAGE => 0,
            action::PREVIOUS_PAGE => window.page.saturating_sub(1),
            action::BACK_FIVE => window.page.saturating_sub(5),
            action::ON_FIVE => window.page + 5,
            action::NEXT_PAGE => window.page + 1,
            action::LAST_PAGE => usize::MAX,
            _ => window.page,
        };
        self.put(login, window);
    }

    pub(super) fn window_command(&self, login: &str, answer: i64) -> Option<String> {
        let window = self.players.get(login)?.window.as_ref()?;
        let index = answer - action::DYNAMIC - window.block * BLOCK;
        usize::try_from(index).ok().and_then(|i| window.commands.get(i)).cloned()
    }

    /// Asks before something that cannot be undone.
    pub(super) fn ask(&mut self, login: &str, question: &str, yes: &str, command: String) {
        self.ask_warned(login, question, None, yes, command);
    }

    pub(super) fn ask_warned(
        &mut self,
        login: &str,
        question: &str,
        warning: Option<&str>,
        yes: &str,
        command: String,
    ) {
        if self.asked_dashboard(login, question, warning, yes, &command) {
            return;
        }
        let mut rows = vec![vec![cell(question)]];
        rows.extend(warning.map(|text| vec![cell(format!("$f44{text}"))]));
        rows.push(vec![]);
        rows.push(vec![button(yes, command), button("Cancel", "close"), cell("")]);
        self.open(
            login,
            OpenWindow::new("Are you sure?", ("Icons64x64_1", "TrackInfo"), &[0.35, 0.25, 0.4], rows).passing(),
        );
    }

    pub(super) fn records_window(&mut self, login: &str) {
        let rows = self.record_rows(&self.local, Source::Local, login, usize::MAX);
        self.show_records(login, "Local", "", rows, &self.local.clone());
    }

    /// Tells the player why there is none.
    pub(super) fn board_or_reason(&mut self, login: &str, source: Source) -> Option<Leaderboard> {
        let state = match source {
            Source::Local => return Some(self.local.clone()),
            Source::Tmx => match self.replays.board() {
                _ if !self.settings.tmx_replays => None,
                Some(board) => return Some(board.clone()),
                None if self.tmx_failed() => Some(&RemoteState::Failed),
                None => Some(&RemoteState::Loading),
            },
            Source::Remote(remote) => self.remote.get(&remote),
        };
        let name = match source {
            Source::Remote(remote) => remote.name(),
            _ => "TMX",
        };
        match state {
            None => self.refuse(login, format!("{name} records are disabled on this server!")),
            Some(RemoteState::UnknownMap) => self.refuse(login, format!("No {name} records on this track!")),
            Some(RemoteState::Failed) => self.refuse(login, format!("{name} records are unavailable!")),
            Some(RemoteState::Waiting | RemoteState::Loading) => {
                self.tell(login, format!("{name} records are loading..."));
            }
            Some(RemoteState::Ready { board, .. }) => return Some(board.clone()),
        }
        None
    }

    /// TMX gives no logins, and its list was read with the map.
    pub(super) fn tmx_window(&mut self, login: &str) {
        let Some(board) = self.board_or_reason(login, Source::Tmx) else { return };
        if board.all().is_empty() {
            return self.refuse(login, "No TMX records on this track!");
        }
        let mut rows = self.record_rows(&board, Source::Tmx, login, usize::MAX);
        for row in &mut rows {
            row.remove(2);
        }
        let title = format!("TMX Records on {}", self.map_link(self.tmx_page()));
        let window = OpenWindow::new(title, RECORDS_ICON, &[0.13, 0.61, 0.26], rows);
        self.open(login, window.heading(&["Rank", "Player", "Time"]));
    }

    pub(super) fn remote_window(&mut self, login: &str, remote: Remote) {
        let name = remote.name();
        let Some(board) = self.board_or_reason(login, Source::Remote(remote)) else { return };
        let stars = match self.remote.get(&remote) {
            Some(RemoteState::Ready { stars, .. }) => *stars,
            _ => None,
        };
        let mut rows = self.record_rows(&board, Source::Remote(remote), login, usize::MAX);
        if remote == Remote::Rpg {
            for (row, record) in rows.iter_mut().zip(board.all()) {
                let page = self.replay_page(record);
                row.push(page.map_or_else(|| cell(""), |page| link("Replay", page)));
            }
        }
        let stars = stars.filter(|&s| s > 0).map(|s| format!(" ({})", s));
        self.show_records(login, name, &stars.unwrap_or_default(), rows, &board);
    }

    /// Maps have the same number on tmrpg.com, which does not know them all.
    /// The game only opens addresses in http.
    fn tmrpg_page(&self) -> Option<String> {
        let track = self.replays.track?;
        let part = match self.remote.get(&Remote::Rpg) {
            Some(RemoteState::UnknownMap) => return None,
            Some(RemoteState::Ready { part, .. }) => *part,
            _ => None,
        };
        let part = part.or(self.settings.ranking).unwrap_or(Ranking::Rpg);
        Some(format!("http://tmrpg.com/maps?game={}&map={}", part.key(), track.id))
    }

    fn tmx_page(&self) -> Option<String> {
        Some(format!("http://tmnf.exchange/trackshow/{}", self.replays.track?.id))
    }

    /// The name of the map in a title, underlined when it leads to a page.
    fn map_link(&self, url: Option<String>) -> String {
        let name = text::plain(&self.map.name);
        match url {
            Some(url) => format!("$l[{url}]{name}$l"),
            None => name,
        }
    }

    fn show_records(&mut self, login: &str, name: &str, after: &str, rows: Vec<Row>, board: &Leaderboard) {
        if rows.is_empty() {
            return self.tell(login, "No records on this track!");
        }
        let own = board.of(login).map_or(0, |(rank, _)| rank - 1).min(rows.len() - 1);
        let title = format!("{name} Records on {}{after}", self.map_link(self.tmrpg_page()));
        let (columns, heading): (&[f32], &[&str]) = match rows[0].len() {
            5 => (&[0.1, 0.42, 0.34, 0.2, 0.16], &["Rank", "Player", "Login", "Time", ""]),
            _ => (&[0.11, 0.43, 0.42, 0.26], &["Rank", "Player", "Login", "Time"]),
        };
        let here = |(i, r): (usize, &Record)| (r.login != login && self.players.contains_key(&r.login)).then_some(i);
        let mut window = OpenWindow::new(title, RECORDS_ICON, columns, rows).wide().heading(heading).at_row(own);
        window.marked = board.all().iter().enumerate().filter_map(here).collect();
        self.open(login, window);
    }

    /// After a change made from it. False when it is not open.
    pub(super) fn refresh_players_window(&mut self, login: &str) -> bool {
        let window = self.players.get(login).and_then(|p| p.window.as_ref());
        let open = window.is_some_and(|w| w.title.starts_with(PLAYERS));
        if open {
            self.players_window(login);
        }
        open
    }

    pub(super) fn players_window(&mut self, login: &str) {
        let window = self.players_list(login);
        self.open(login, window);
    }

    fn players_list(&self, login: &str) -> OpenWindow {
        let moderator = self.can(login, Right::Moderate);
        let ranks = self.can(login, Right::ManageRanks);
        let rows = self
            .players
            .values()
            .map(|p| {
                let status = if p.spectator { " (spec)" } else { "" };
                let mut row = vec![
                    cell(format!("{}$z{status}", p.name())),
                    cell(&*p.login),
                    cell(self.with_weekly_title(&p.login, p.rank.title())),
                ];
                if moderator {
                    // Only what would not be refused.
                    let below = self.rank_of(login) > p.rank;
                    let mute = match self.muted.contains_key(&p.login) {
                        true => ("Unmute", "unmute", self.may_unmute(login, &p.login)),
                        false => ("Mute", "mute", below),
                    };
                    for (label, command, allowed) in
                        [("Warn", "warn", below), mute, ("Kick", "kick", below), ("Ban", "ban", below)]
                    {
                        let action = || button(label, format!("admin {command} {}", p.login));
                        row.push(if allowed { action() } else { cell("") });
                    }
                    if ranks {
                        row.push(match p.rank {
                            Rank::Player => button("Add friend", format!("admin friend {}", p.login)),
                            Rank::Friend => button("Unfriend", format!("admin unfriend {}", p.login)),
                            _ => cell(""),
                        });
                        // Moderators have more power: these ask once more.
                        row.push(match p.rank {
                            Rank::Player | Rank::Friend => button("Add mod", format!("help run admin mod {}", p.login)),
                            Rank::Moderator => button("Remove mod", format!("help run admin unmod {}", p.login)),
                            Rank::MasterAdmin => cell(""),
                        });
                    }
                } else {
                    row.push(cell(p.zone.strip_prefix("World|").unwrap_or(&p.zone)));
                }
                row
            })
            .collect::<Vec<_>>();
        let columns: &[f32] = match (moderator, ranks) {
            (_, true) => &[0.19, 0.14, 0.13, 0.085, 0.105, 0.075, 0.075, 0.135, 0.145],
            (true, _) => &[0.29, 0.2, 0.15, 0.09, 0.11, 0.08, 0.08],
            _ => &[0.35, 0.2, 0.15, 0.3],
        };
        let title = format!("{PLAYERS}{}", rows.len());
        OpenWindow::new(title, ("Icons128x128_1", "Buddies"), columns, rows).wide()
    }

    pub(super) fn queue_window(&mut self, login: &str) {
        if self.queue.is_empty() {
            return self.tell(login, "No tracks in the jukebox!");
        }
        let manager = self.can(login, Right::ManageQueue);
        let rows = self
            .queue
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let name = self.find_map(&q.uid).map_or_else(|| "?".into(), |m| text::colored(&m.name));
                let remove =
                    if manager || q.login == login { button("Remove", format!("drop {}", q.uid)) } else { cell("") };
                vec![cell(format!("{}.", i + 1)), cell(name), cell(self.name_of(&q.login)), remove]
            })
            .collect();
        self.open(
            login,
            OpenWindow::new("Jukebox", ("Icons128x128_1", "LoadTrack"), &[0.08, 0.47, 0.3, 0.15], rows).wide(),
        );
    }

    pub(super) fn map_window(&mut self, login: &str) {
        let none = || "-".to_owned();
        let m = &self.map;
        let (mut all, _) = self.store.time_on_map(&m.uid);
        let (mut own, finishes) = self.store.player_on_map(&m.uid, login);
        for player in self.players.values() {
            let lately = self.time_lately(player);
            all += lately;
            if player.login == login {
                own += lately;
            }
        }
        let left = self.time_left().map(|left| ("Time left", text::duration(left + 59)));
        let mut rows = vec![
            ("Name", text::colored(&m.name)),
            ("Author", m.author.clone()),
            ("Author time", m.author_time.map_or_else(none, text::time)),
        ];
        if let Some(track) = self.replays.track {
            rows.push(("TMX awards", track.awards.to_string()));
        }
        let best = self.personal_best(login);
        let rpg = self.board(Remote::Rpg);
        let rank = rpg.and_then(|b| b.of(login)).map(|(rank, _)| rank.to_string());
        let first = rpg.and_then(|b| b.best()).filter(|r| r.login != login);
        let gap = best.zip(first).map(|(own, first)| text::gap(i64::from(own) - i64::from(first.time)));
        rows.extend(left);
        rows.extend([
            ("Last played", self.last_driven.map_or_else(none, |at| text::ago(self.now - at))),
            ("Driven by all", text::duration(all.driving)),
            ("Spectated by all", text::duration(all.watching)),
            ("", String::new()),
            ("Your best time", best.map_or_else(none, text::time)),
            ("Your RPG rank", rank.unwrap_or_else(none)),
            ("Gap to RPG 1", gap.unwrap_or_else(none)),
            ("Your finishes", finishes.to_string()),
            ("You drove", text::duration(own.driving)),
            ("You spectated", text::duration(own.watching)),
        ]);
        let mut rows: Vec<Row> = rows.into_iter().map(|(name, value)| vec![cell(name), cell(value)]).collect();
        let mut buttons = Vec::new();
        buttons.extend(self.tmx_page().map(|url| link("TMX page", url)));
        buttons.extend(self.tmrpg_page().map(|url| link("tmrpg.com page", url)));
        if self.can(login, Right::ManageMaps) {
            buttons.push(button("Remove this track", "admin remove"));
        }
        while !buttons.is_empty() {
            let mut row: Row = buttons.drain(..buttons.len().min(2)).collect();
            row.resize(2, cell(""));
            rows.push(row);
        }
        let lines = rows.len();
        let window =
            OpenWindow::new("Current Track", ("Icons128x128_1", "Challenge"), &[0.4, 0.6], rows).rows_per_page(lines);
        self.open(login, window);
    }
}

impl Session {
    fn record_rows(&self, board: &Leaderboard, source: Source, login: &str, limit: usize) -> Vec<Row> {
        let row = |(i, r): (usize, &Record)| {
            let own = r.login == login;
            let compared = self.compares_with(login, source, &r.login);
            let mark = if compared {
                COMPARED
            } else if own {
                IN_WINDOW
            } else {
                ""
            };
            let name = text::colored(&r.nickname);
            vec![
                cell(format!("{mark}{}.", i + 1)),
                button(name, compare_command(source, &r.login)),
                cell(format!("{mark}{}", r.login)),
                match self.has_times(r) {
                    true => button(format!("{mark}{}", text::time(r.time)), times_command(source, &r.login)),
                    false => cell(format!("{mark}{}", text::time(r.time))),
                },
            ]
        };
        board.all().iter().take(limit).enumerate().map(row).collect()
    }
}
