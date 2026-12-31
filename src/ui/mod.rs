//! What players see.
//!
//! The rules describe a [`View`]; a [`Theme`] draws it. A new look only needs
//! a new theme. [`Screens`] remembers what each player has on screen, so a
//! panel is sent again only when it changed.

mod classic;
mod compact;
mod door;
mod film;
mod groups;
mod layout;
mod manialink;
mod skin;

use std::collections::HashMap;

pub use classic::LOGO;
pub use groups::Groups;
pub use layout::{Chat, Clearing, Edit, Editor, Nudge, Panel, Place, Size, TIME_ROOM};
pub use skin::{find_pictures_at, logo, use_logo};

/// Answers of the fixed buttons, the same numbers as XAseco where it has them.
/// From [`action::DYNAMIC`] on, numbers belong to the open window.
pub mod action {
    pub const CLOSE: i64 = 0;
    /// To the window this one was opened from.
    pub const BACK: i64 = 6;
    pub const FIRST_PAGE: i64 = -4;
    pub const BACK_FIVE: i64 = -3;
    pub const ON_FIVE: i64 = 3;
    pub const PREVIOUS_PAGE: i64 = -2;
    pub const NEXT_PAGE: i64 = 2;
    pub const LAST_PAGE: i64 = 4;
    pub const LOCAL_RECORDS: i64 = 8;
    pub const DEDIMANIA_RECORDS: i64 = 9;
    pub const RPG_RECORDS: i64 = 10;
    pub const COMPARE: i64 = 11;
    pub const MENU: i64 = 12;
    pub const MAP: i64 = 13;
    pub const TMX_RECORDS: i64 = 14;
    /// Compare with one's own best time.
    pub const OWN_BEST: i64 = 15;
    pub const SECTIONS: i64 = 16;
    pub const BEST_CPS: i64 = 17;
    pub const VOTE_YES: i64 = 18;
    pub const VOTE_NO: i64 = 19;
    pub const KARMA: i64 = 30;
    /// The six votes, from best to worst.
    pub const KARMA_VOTES: std::ops::RangeInclusive<i64> = 31..=36;
    pub const TRACKS: i64 = 40;
    pub const LIVE: i64 = 41;
    pub const WARDEN: i64 = 42;
    pub const FILM_PAUSE: i64 = 43;
    pub const FILM_STOP: i64 = 44;
    pub const SECTORS: i64 = 45;
    pub const SERVERS: i64 = 46;
    pub const WEEK: i64 = 47;
    pub const CLOSE_WEEK: i64 = 48;
    pub const CLEAR: i64 = 49;
    /// Plus the number of the server to go to.
    pub const JOIN: std::ops::Range<i64> = 60..70;
    pub const TOGGLE_PANELS: i64 = 90;
    /// Clicks while the panels are being arranged.
    pub const EDIT: std::ops::RangeInclusive<i64> = 500..=999;
    /// Plus the number of a button for admins.
    pub const ADMIN_BUTTONS: i64 = 50;
    pub const ADMIN_MAX: usize = 10;
    /// Plus the number of the player to watch.
    pub const WATCH: std::ops::RangeInclusive<i64> = 5_000..=9_999;
    pub const DYNAMIC: i64 = 10_000;
    /// Plus the number of the record to compare with.
    pub const RECORDS: i64 = 1_000_000;
}

/// One place on screen, holding at most one view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Window,
    Counter,
    Compare,
    Admin,
    /// The local records. The other lists have their own.
    Records,
    RpgRecords,
    DediRecords,
    TmxRecords,
    Map,
    Karma,
    Menu,
    Vote,
    Keys,
    Game,
    Tiles,
    Clock,
    ServerName,
    Live,
    Times,
    BestCps,
    Secrecs,
    Editor,
    Grid,
    Image,
    Pictures,
    TimeLeft,
    Film,
    Sectors,
    Servers,
    Week,
    /// The cross of the chat, which is drawn by the game.
    ChatCorner,
}

impl Slot {
    /// All but [`Slot::Game`], which is no page.
    pub const PAGES: [Self; 30] = [
        Self::Window,
        Self::Counter,
        Self::Compare,
        Self::Admin,
        Self::Records,
        Self::RpgRecords,
        Self::DediRecords,
        Self::TmxRecords,
        Self::Map,
        Self::Karma,
        Self::Menu,
        Self::Vote,
        Self::Keys,
        Self::Tiles,
        Self::Clock,
        Self::ServerName,
        Self::Live,
        Self::Times,
        Self::BestCps,
        Self::Secrecs,
        Self::Editor,
        Self::Grid,
        Self::Image,
        Self::Pictures,
        Self::TimeLeft,
        Self::Film,
        Self::Sectors,
        Self::Servers,
        Self::Week,
        Self::ChatCorner,
    ];

    pub fn id(self) -> u32 {
        match self {
            Slot::Window => 1,
            Slot::Counter => 2,
            Slot::Compare => 6,
            Slot::Admin => 3,
            Slot::Records => 4,
            Slot::Vote => 5,
            Slot::Map => 7,
            Slot::Menu => 8,
            Slot::Karma => 9,
            Slot::Tiles => 10,
            Slot::Clock => 11,
            Slot::ServerName => 12,
            Slot::Live => 13,
            Slot::Times => 14,
            Slot::Editor => 15,
            Slot::Grid => 16,
            Slot::RpgRecords => 17,
            Slot::DediRecords => 18,
            Slot::TmxRecords => 19,
            Slot::Image => 20,
            Slot::Pictures => 21,
            Slot::TimeLeft => 22,
            Slot::Film => 23,
            Slot::Sectors => 24,
            Slot::Servers => 25,
            Slot::Secrecs => 26,
            Slot::ChatCorner => 27,
            Slot::BestCps => 28,
            Slot::Week => 29,
            Slot::Keys => 90,
            Slot::Game => 0,
        }
    }
}

/// Style and name of an icon of the game.
pub type Icon = (&'static str, &'static str);

#[allow(clippy::large_enum_variant)] // Few of them live at the same time.
#[derive(Debug, Clone, PartialEq)]
pub enum View {
    Window(Window),
    /// In its place, for strangers who wait for a member.
    Door(Door),
    /// Checkpoints passed, right above the race time.
    Counter(Counter),
    /// The run against another one, above the counter.
    Compare(CompareLine),
    /// Buttons for those who have a rank.
    Admin(Vec<AdminButton>),
    /// One list of records, in the panel it belongs to.
    Records(RecordsPanel),
    /// The best time of each list, at the bottom right.
    Times(BestTimes),
    /// The button that opens the best times at each checkpoint.
    BestCps,
    /// The button that opens the best times of each section.
    Secrecs,
    /// The map being played.
    Map(MapPanel),
    /// The box of the game itself that shows the map at the top right.
    Game {
        map_box: bool,
        chat: bool,
        /// Its list of who passed a checkpoint first, at the bottom right.
        times: bool,
    },
    /// The cross next to the chat of the game, that hides it or brings it back.
    ChatCorner(Chat),
    /// What players think of the map.
    Karma(KarmaPanel),
    /// Opens the commands, and Discord when there is one.
    Menu(Option<DiscordButton>),
    Vote(VotePanel),
    /// Invisible, catches the key that hides the panels.
    Keys,
    Tiles(Tiles),
    Clock(Clock),
    ServerName(String),
    /// Checkpoints of everybody.
    Live(Live),
    Sectors(Sectors),
    /// The way to the other servers.
    Servers(Servers),
    /// The track of the week.
    Week(WeekPanel),
    /// To arrange the panels.
    Editor(Editor),
    /// Behind it, once a panel was clicked: where it can go.
    Grid,
    /// Whether the game shows the picture of this address.
    Image(String),
    /// Until the track ends.
    TimeLeft(TimeLeft),
    /// Over everything else.
    Film(Film),
    /// All pictures of the themes, out of sight: the game fetches them early.
    Pictures,
}

impl View {
    /// The lines of a panel that is not always as high.
    pub fn lines(&self) -> usize {
        match self {
            View::Records(r) => r.list.rows.len(),
            View::Live(l) => l.rows.len(),
            View::Sectors(s) => s.rows.len(),
            View::Servers(s) => s.rows.len(),
            _ => 0,
        }
    }

    pub fn slot(&self) -> Slot {
        match self {
            View::Window(_) | View::Door(_) => Slot::Window,
            View::Counter(_) => Slot::Counter,
            View::Compare(_) => Slot::Compare,
            View::Admin(_) => Slot::Admin,
            View::Records(r) => r.panel.slots()[0],
            View::Map(_) => Slot::Map,
            View::Karma(_) => Slot::Karma,
            View::Game { .. } => Slot::Game,
            View::Menu(_) => Slot::Menu,
            View::Vote(_) => Slot::Vote,
            View::Keys => Slot::Keys,
            View::Tiles(_) => Slot::Tiles,
            View::Clock(_) => Slot::Clock,
            View::ServerName(_) => Slot::ServerName,
            View::Live(_) => Slot::Live,
            View::Sectors(_) => Slot::Sectors,
            View::Servers(_) => Slot::Servers,
            View::Week(_) => Slot::Week,
            View::Times(_) => Slot::Times,
            View::BestCps => Slot::BestCps,
            View::Secrecs => Slot::Secrecs,
            View::Editor(_) => Slot::Editor,
            View::Grid => Slot::Grid,
            View::Image(_) => Slot::Image,
            View::Pictures => Slot::Pictures,
            View::TimeLeft(_) => Slot::TimeLeft,
            View::Film(_) => Slot::Film,
            View::ChatCorner(_) => Slot::ChatCorner,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Door {
    /// Name and login of the servers where they may play.
    pub servers: Vec<(String, String)>,
    /// The same as a text, without servers above.
    pub others: String,
}

/// Characters to film, see `/chars film`.
#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    /// From 0.
    pub page: usize,
    pub pages: usize,
    pub characters: Vec<char>,
    pub paused: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimeLeft {
    pub text: String,
    /// `fff`, and others when the end is near.
    pub colour: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdminButton {
    pub icon: Icon,
    pub action: i64,
}

/// Both without the finish line, which players do not count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Counter {
    pub passed: usize,
    pub total: Option<usize>,
    /// Higher on the screen: the game shows its cameras at the usual place.
    pub raised: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompareLine {
    /// `RPG 51`
    pub reference: String,
    pub comparison: Comparison,
    /// With the gap of the last section too, for who asked for it.
    pub with_section: bool,
    /// Higher on the screen: the game shows its cameras at the usual place.
    pub raised: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Comparison {
    /// The checkpoint times of the reference are being read.
    Loading,
    /// The checkpoint times of the reference are not known.
    Unavailable,
    /// Not started yet: the final time of the reference.
    ToBeat(u32),
    Gap(Gap),
}

/// In milliseconds, negative when ahead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub total: i64,
    /// Since the previous checkpoint alone.
    pub section: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BestTimes {
    pub personal: Option<u32>,
    pub dedimania: Option<u32>,
    pub tmx: Option<u32>,
    pub rpg: Option<u32>,
    /// The time that clears the track, and whether the player has one as good.
    pub clear: Option<(u32, bool)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordsPanel {
    pub panel: Panel,
    /// 100 is the usual width.
    pub width: i32,
    /// The first records and those around the player.
    pub list: RecordList,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordList {
    pub title: String,
    /// Button that opens the whole list.
    pub action: i64,
    pub rows: Vec<RecordRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordRow {
    /// Without a rank nor a time: the player, who has no record yet.
    pub rank: Option<usize>,
    pub time: Option<u32>,
    pub name: String,
    pub own: bool,
    /// Somebody else who is on the server.
    pub here: bool,
    /// Whether the player compares with this one.
    pub compared: bool,
    /// Compares with it.
    pub action: Option<i64>,
    /// The page that plays it.
    pub replay: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapPanel {
    /// 100 is the usual width.
    pub width: i32,
    pub name: String,
    pub author: String,
    pub author_time: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GlobalScore {
    Loading,
    Unavailable,
    Known { karma: usize, votes: usize },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KarmaPanel {
    /// From 0 to 100.
    pub karma: Option<usize>,
    pub votes: usize,
    /// Karma and votes of all servers, when this one shares its ratings.
    pub global: Option<GlobalScore>,
    /// The vote of this player, from -3 to 3.
    pub own: Option<i64>,
    /// This player may not vote yet.
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VotePanel {
    /// To stay on the track, not to skip it.
    pub extends: bool,
    pub yes: usize,
    pub needed: usize,
    /// Seconds left, in steps.
    pub left: i64,
    /// What this player voted.
    pub own: Option<bool>,
    /// Spectators only watch.
    pub may_vote: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub title: String,
    /// 1 is half the height of the screen.
    pub width: f32,
    /// Rows of the first page, so that the window keeps its size.
    pub lines: usize,
    pub icon: Icon,
    /// An arrow to the window before takes the place of the icon.
    pub back: bool,
    /// Relative widths of the columns.
    pub columns: Vec<f32>,
    /// Names of the columns, if any.
    pub heading: Vec<String>,
    /// Lines of buttons above the list.
    pub bars: Vec<Vec<Group>>,
    /// Moves through the columns.
    pub pager: Option<Pager>,
    /// Rows of the current page. A row with a single cell spans the window.
    pub rows: Vec<Vec<Cell>>,
    /// Those of the players who are there now.
    pub marked: Vec<usize>,
    pub page: usize,
    pub pages: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tiles {
    pub visitors: usize,
    pub tracks: usize,
    /// How many are there, and places.
    pub players: (usize, i64),
    pub spectators: (usize, i64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clock {
    pub time: String,
    pub zone: String,
    pub beat: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Servers {
    pub rows: Vec<OtherServer>,
    /// The player has a run to lose: a click asks first.
    pub asks: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OtherServer {
    /// As in the list of the game.
    pub name: String,
    pub login: String,
    /// Spectators included.
    pub players: usize,
    /// Nobody else can drive there.
    pub full: bool,
}

/// What the track of the week shows without a click.
#[derive(Debug, Clone, PartialEq)]
pub struct WeekPanel {
    pub track: String,
    /// `4 days left`
    pub left: String,
    /// Coppers for the first one, if any.
    pub prize: Option<u32>,
}

/// The address that sends a player to the server with this login.
pub fn join_link(login: &str) -> String {
    format!("{GAME_LINK}#join={login}")
}

/// The last checkpoints of a run against those of a record.
#[derive(Debug, Clone, PartialEq)]
pub struct Sectors {
    /// 100 is the usual width.
    pub width: i32,
    /// Whom the player is watching.
    pub driver: String,
    /// `RPG 1`
    pub reference: Option<String>,
    /// The latest first.
    pub rows: Vec<Sector>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sector {
    /// The checkpoint at its end, `F` for the finish.
    pub end: String,
    /// Since the start.
    pub time: u32,
    pub gap: Option<Gap>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    /// 100 is the usual width.
    pub width: i32,
    /// Checkpoints of the map, without the finish line.
    pub total: Option<usize>,
    /// Drivers can be clicked to watch them.
    pub clickable: bool,
    pub rows: Vec<LiveRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveRow {
    pub id: i64,
    pub name: String,
    pub passed: usize,
    /// At the last checkpoint.
    pub time: Option<u32>,
    pub finished: bool,
    pub spectator: bool,
    /// Whom this spectator watches.
    pub watching: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub text: String,
    pub action: i64,
    pub selected: bool,
}

/// Buttons that belong together.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub tabs: Vec<Tab>,
    /// One of them is chosen. Otherwise each does something of its own.
    pub choice: bool,
}

impl Window {
    pub fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.bars.iter().flatten().flat_map(|g| &g.tabs)
    }
}

/// Between arrows, above the columns it moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Pager {
    pub text: String,
    /// The first of these columns.
    pub column: usize,
    /// First, previous, next and last, unless already there.
    pub actions: [Option<i64>; 4],
}

/// At the end of the buttons at the top left.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscordButton {
    pub url: String,
    /// Its address. Without it, an icon of the game.
    pub picture: Option<String>,
}

/// The start of addresses which the game follows itself.
pub const GAME_LINK: &str = "tmtp://";

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub text: String,
    pub action: Option<i64>,
    /// Opens a web page instead, or a server with [`GAME_LINK`].
    pub url: Option<String>,
    /// Drawn in the middle.
    pub icon: Option<Icon>,
}

pub trait Theme: Sync {
    fn name(&self) -> &'static str;
    fn draw(&'static self, view: &View) -> String;
    /// Without the pictures it needs, it is not there.
    fn is_ready(&self) -> bool {
        true
    }
    /// The game shows a picture that came late only once the page comes again.
    fn has_pictures(&self) -> bool {
        false
    }
}

static THEMES: [&dyn Theme; 6] =
    [&classic::Classic, &skin::SMOKE, &skin::VEIL, &skin::MIDNIGHT, &skin::PARCHMENT, &compact::Compact];

/// Themes a player can choose. The first one is the default, the last one is not offered.
pub fn themes() -> impl Iterator<Item = &'static dyn Theme> {
    THEMES[..5].iter().copied().filter(|t| t.is_ready())
}

pub fn theme(name: &str) -> &'static dyn Theme {
    THEMES.iter().copied().find(|t| t.name().eq_ignore_ascii_case(name) && t.is_ready()).unwrap_or(THEMES[0])
}

/// What each player currently has on screen.
#[derive(Default)]
pub struct Screens {
    shown: HashMap<(String, Slot), String>,
}

impl Screens {
    /// The page to send, or `None` when the player already sees it.
    pub fn show(&mut self, login: &str, theme: &str, place: Place, view: &View) -> Option<String> {
        let page = self::theme(theme).draw(view);
        let page = match Panel::of(view.slot()) {
            Some(panel) => place.apply(panel, page),
            None => page,
        };
        let shown = self.shown.entry((login.to_owned(), view.slot())).or_default();
        if *shown == page {
            return None;
        }
        shown.clone_from(&page);
        Some(page)
    }

    pub fn hide(&mut self, login: &str, slot: Slot) -> Option<String> {
        self.shown.remove(&(login.to_owned(), slot)).map(|_| manialink::empty(slot))
    }

    /// One page that empties every place where this player has nothing. The game
    /// keeps the pages of the server they come from.
    pub fn sweep(&self, login: &str) -> String {
        let unused = Slot::PAGES.into_iter().filter(|slot| !self.shown.contains_key(&(login.to_owned(), *slot)));
        format!("<manialinks>{}</manialinks>", unused.map(manialink::empty).collect::<String>())
    }

    /// Everything this player sees, to send it again.
    pub fn all(&self, login: &str) -> Vec<String> {
        self.shown.iter().filter(|((l, _), _)| l == login).map(|(_, page)| page.clone()).collect()
    }

    /// The player left: their screen is gone.
    pub fn forget(&mut self, login: &str) {
        self.shown.retain(|(l, _), _| l != login);
    }

    pub fn forget_all(&mut self) {
        self.shown.clear();
    }
}
