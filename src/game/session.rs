//! One game server: who is there, which map is played, what happens next.

use super::{
    MapInfo, PlayerInfo, Remote, RemoteRecords, ServerTime,
    activity::{Kind, Running},
    buttons::BarButton,
    chatlog::ChatLine,
    commands::ban_text,
    compare::{FLASH, RecordButtons, Reference, Source, Target},
    dashboard::{Asked, Awaited, Origin, Reply},
    door::Waiting,
    hud::{Extra, Hud, ServerDetails},
    ignore,
    karma::{self, STEPS, SharedKarma},
    limit::{Limit, chosen_limit},
    mode::Mode,
    news::{News, words},
    paths::Paths,
    rank::{Rank, Right},
    records::{Leaderboard, Record},
    replays::{ReplaySearch, TmxMap, TmxRun},
    route::{Gate, Path},
    run::{Finish, Run, is_complete},
    sections::{Choice, Driven, Drives, Limits},
    text::{self, color::*},
    vote::{Outcome, Vote},
    week::Week,
    welcome,
    windows::{Click, OpenWindow},
};
use crate::{
    config::{Ranking, WeeklyPrizes},
    rpc::{Call, Value},
    services::{dedimania, karma::GlobalKarma, tmrpg::Upload},
    store::{Facts, Live, LivePlayer, Prize, Reader, Spent, Write},
    ui::{
        BestTimes, GapLook, MapPanel, Panel, Place, RecordList, RecordRow, RecordsPanel, Slot, TIME_ROOM, View,
        VotePanel, action, theme,
    },
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    sync::Arc,
};

/// Seconds between two readings of the ranks and mutes.
const RANKS_PERIOD: i64 = 5;
/// Seconds between two looks at what was chosen on another server.
const CHOICES_PERIOD: i64 = 5;
/// Seconds until the pages are sent again, once the game had time to fetch the pictures.
const REDRAWS: [i64; 2] = [10, 40];
/// Without a checkpoint in the run and without any sign of life for this long,
/// a player is surely away: their play time stops until the next one.
const AWAY: i64 = 15 * 60;
/// The game server may tell twice that a player was put at the start.
const PLACED_TWICE: i64 = 2;
/// How long the game server may take to make somebody a spectator.
const TIME_TO_LEAVE: i64 = 5 * 60;
/// Without activity for this long, a player at the start no longer counts in votes.
const IDLE_IN_VOTES: i64 = 10 * 60;
/// A map change is expected for this long after it was asked for.
pub(super) const CHANGE_WINDOW: i64 = 180;
/// A map change waits at most this long for the race to be on.
const CHANGE_WAIT: i64 = 30;
/// Seconds between somebody who comes or leaves and the lists that show it.
const GATHER: i64 = 3;
/// Where the time of the last change is saved.
const CHANGE_ASKED: &str = "change asked";
/// The automatic return to a map is not tried more often than this.
const HOLD_PAUSE: i64 = 5 * 60;
/// The game server leaves a map by itself after 4 hours of race, whatever its
/// limits. It was only seen without players. When nobody is on the track, Warden
/// starts the map again before that.
const LONGEST_RACE: i64 = 4 * 3600 - 10 * 60;
/// Between two tracks whose RPG ranks are read, and after a failure.
const RANKS_PAUSE: i64 = 60;
const RANKS_AFTER_FAILURE: i64 = 30 * 60;
/// Where the start of the race is saved.
const RACE_BEGAN: &str = "race began";
/// When the track began, and which one.
const PLAYED_SINCE: &str = "track began";
/// Section times are read again after this long.
const SECTIONS_AGE: i64 = 5 * 60;
const VOTE_PAUSE: i64 = 60;
const PLAY_TIME_PERIOD: i64 = 5 * 60;
/// The dashboard hears from Warden at least this often.
const LIVE_PERIOD: i64 = 30;
/// A visit goes on when Warden was away for less than this.
const RELAUNCH_TIME: i64 = 2 * PLAY_TIME_PERIOD;
/// Better local ranks than this are announced to everybody.
pub(super) const LOCAL_TOP: usize = 100;
/// Dedimania refuses shorter runs, and maps with a shorter author time.
const DEDIMANIA_MIN_TIME: u32 = 6_000;
const DEDIMANIA_MIN_AUTHOR: u32 = 8_000;

#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// Short name of this server in the database.
    pub key: String,
    pub master_admins: Vec<String>,
    /// Strangers may only join while somebody with a rank is there.
    pub members_only: bool,
    /// Shown to strangers who are sent away.
    /// Name and login of the servers where strangers may play meanwhile.
    pub join_servers: Vec<(String, String)>,
    pub other_servers: String,
    /// Told to each player who joins, when there is one.
    pub join_message: String,
    /// The address that invites to Discord. Empty: there is none.
    pub discord_invite: String,
    /// The address of the picture on its button.
    pub discord_icon: Option<String>,
    /// Everybody sees the link to the favourites, not only master admins.
    pub favourite_link: bool,
    /// Its name outside the game. Empty: the one it has there.
    pub plain_name: String,
    /// They take turns, in the same order at the same time on every server.
    pub names: Vec<String>,
    pub name_minutes: u32,
    /// Go back to the map when the game server changes it by itself.
    pub hold_map: bool,
    /// Minutes a track lasts in Time Attack. 0 has no end.
    pub time_limit: u32,
    /// Minutes that a vote adds.
    pub extension: u32,
    /// Choose a track of the week.
    pub weekly_track: bool,
    /// The open servers, and the ranking of tmrpg.com each has. A player has
    /// statistics for each of them.
    pub open_servers: Vec<(String, Option<Ranking>)>,
    /// The server whose buttons, modes and characters this one has. Without it, its own.
    pub settings_from: Option<String>,
    /// Several servers have the same: another one may change them.
    pub settings_shared: bool,
    /// A symbol for the rank before each name in the chat.
    pub chat_prefix: bool,
    pub weekly_prizes: WeeklyPrizes,
    /// Players may give coppers to the game server.
    pub donations: bool,
    pub rpg: bool,
    /// The ranking of tmrpg.com this server shows.
    pub ranking: Option<Ranking>,
    /// Read the RPG ranks of the tracks nobody played here yet.
    pub fill_ranks: bool,
    pub dedimania: bool,
    /// Times that are not sent take no place in the records of the service.
    pub send_rpg: bool,
    pub send_dedimania: bool,
    /// Look on TMX for the checkpoints of RPG records.
    pub tmx_replays: bool,
    /// Replays of tmrpg.com may be read for their checkpoints.
    pub rpg_replays: bool,
    /// Rate a map only after a finish.
    pub vote_needs_finish: bool,
    /// Exchange the ratings with other servers.
    pub share_karma: bool,
    /// What makes a section time doubtful.
    pub section_limits: Limits,
    /// How long `/logs` goes back. 0 keeps nothing.
    pub activity_days: u32,
    /// Keep what players say to everybody.
    pub keep_chat: bool,
    /// Somebody outside the game wants to know what happens.
    pub news: bool,
    /// Where to save the map list, relative to the tracks folder.
    pub match_settings: String,
    /// Guesses of what the game can show, for `/chars`.
    pub characters_file: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BillResult {
    Paid,
    /// Nothing left.
    Failed(String),
    /// It may have left.
    Unknown(String),
}

#[derive(Debug, Clone)]
pub enum Input {
    /// Connected to the game server, with everything it says about now.
    Started {
        map: MapInfo,
        maps: Vec<MapInfo>,
        players: Vec<PlayerInfo>,
        ranking: Vec<ServerTime>,
    },
    /// Answer to [`Action::ReadServer`].
    Server(ServerDetails),
    Joined(PlayerInfo),
    Left {
        login: String,
    },
    Changed {
        login: String,
        nickname: String,
        spectator: bool,
        watching: Option<i64>,
    },
    Chat {
        login: String,
        text: String,
    },
    Answer {
        login: String,
        answer: i64,
    },
    Checkpoint {
        login: String,
        time: u32,
        index: usize,
    },
    /// `time` is 0 when the player gave up.
    Finish {
        login: String,
        time: u32,
    },
    MapBegan(MapInfo),
    MapEnded,
    /// Whether the race is on. During a map change, the game server refuses another one.
    Racing(bool),
    /// Answer to [`Action::ReadCoppers`].
    Coppers(Result<i64, String>),
    /// Answer to [`Action::Pay`].
    Prize {
        prize: Prize,
        result: BillResult,
    },
    /// Answer to [`Action::AskCoppers`].
    Donation {
        login: String,
        coppers: u32,
        result: BillResult,
    },
    /// Answers to [`Action::ReadMap`], [`Action::ReadMapList`] and [`Action::ReadRanking`].
    Map(MapInfo),
    MapList(Vec<MapInfo>),
    /// Answer to [`Action::ReadMaps`].
    Maps(Vec<MapInfo>),
    Ranking(Vec<ServerTime>),
    /// Answer to [`Action::ReadFacts`].
    Facts(Arc<Facts>),
    /// Answers to [`Action::ReadGates`] and [`Action::ReadPaths`].
    Gates {
        uid: String,
        gates: Result<Vec<Gate>, String>,
    },
    Paths {
        uid: String,
        paths: Vec<Path>,
        ended: usize,
        /// How long the game server needed, in milliseconds.
        took: u32,
        places: Result<Vec<Vec<u16>>, String>,
    },
    GlobalKarma {
        uid: String,
        result: Result<GlobalKarma, String>,
    },
    /// A vote reached the service.
    VoteSent {
        uid: String,
    },
    /// The replay of this record reached tmrpg.com.
    RpgReplaySent {
        uid: String,
        login: String,
        time: u32,
    },
    RemoteRecords {
        remote: Remote,
        uid: String,
        /// `None` when the service does not know the map.
        result: Result<Option<RemoteRecords>, String>,
    },
    /// Answers to [`Action::ListReplays`] and [`Action::ReadReplay`].
    Replays {
        uid: String,
        result: Result<TmxMap, String>,
    },
    /// Answer to [`Action::ReadRpgReplay`]. None when the site has no such replay.
    RpgReplay {
        uid: String,
        login: String,
        time: u32,
        result: Result<Option<(Upload, Vec<u32>)>, String>,
    },
    ReplayTimes {
        uid: String,
        login: String,
        time: u32,
        result: Result<Vec<TmxRun>, String>,
    },
    /// Answer to [`Action::LoadRounds`].
    RoundsRecords {
        uid: String,
        result: Result<Vec<Record>, String>,
    },
    /// Answer to [`Action::AddFromTmx`].
    TmxMap {
        by: String,
        id: i64,
        result: Result<TmxResult, String>,
    },
    /// A command from the dashboard, answered with [`Action::Reply`].
    Dashboard {
        id: u64,
        by: String,
        command: String,
    },
    /// The same from Discord, where less is possible.
    Discord {
        id: u64,
        by: String,
        command: String,
    },
    Tick,
    /// Warden is about to stop.
    Stopping,
}

impl Input {
    /// For the log, without what players write.
    pub fn describe(&self) -> String {
        let outcome = |ok: bool| if ok { "ok" } else { "failed" };
        match self {
            Input::Started { map, players, .. } => format!("start on {} with {} players", map.uid, players.len()),
            Input::Server(s) => format!("server for {} players, {} spectators", s.max_players, s.max_spectators),
            Input::Joined(p) => format!("{} joined", p.login),
            Input::Left { login } => format!("{login} left"),
            Input::Changed { login, spectator, watching, .. } => {
                format!("{login} changed: spectator {spectator}, watching {watching:?}")
            }
            Input::Chat { login, text } => format!("chat of {login} ({} characters)", text.chars().count()),
            Input::Answer { login, answer } => format!("click of {login} on {answer}"),
            Input::Checkpoint { login, time, index } => format!("checkpoint {} of {login} at {time}", index + 1),
            Input::Finish { login, time: 0 } => format!("{login} is at the start"),
            Input::Finish { login, time } => format!("finish of {login} in {time}"),
            Input::MapBegan(map) => format!("map {} ({}) began", map.uid, text::plain(&map.name)),
            Input::Coppers(r) => format!("coppers of the server: {}", outcome(r.is_ok())),
            Input::Prize { prize, result } => format!("prize of {} coppers: {result:?}", prize.coppers),
            Input::Donation { login, coppers, result } => format!("{coppers} coppers from {login}: {result:?}"),
            Input::MapEnded => "map ended".into(),
            Input::Racing(on) => format!("racing: {on}"),
            Input::Map(map) => format!("details of map {}: {:?} checkpoints", map.uid, map.checkpoints),
            Input::MapList(maps) => format!("list of {} maps", maps.len()),
            Input::Maps(maps) => format!("details of {} maps", maps.len()),
            Input::Facts(facts) => {
                format!("statistics of {} finishes, {} visits", facts.finishes.len(), facts.visits.len())
            }
            Input::Gates { uid, gates } => format!("checkpoints of {uid}: {:?}", gates.as_ref().map(Vec::len)),
            Input::Paths { paths, took, places, .. } => {
                format!("ways of {} runs in {took} ms: {}", paths.len(), outcome(places.is_ok()))
            }
            Input::Ranking(list) => format!("ranking of {} players", list.len()),
            Input::GlobalKarma { uid, result } => {
                format!("ratings of all servers for {uid}: {}", outcome(result.is_ok()))
            }
            Input::VoteSent { uid } => format!("vote sent for {uid}"),
            Input::RpgReplaySent { uid, login, time } => format!("replay of {login} in {time} sent for {uid}"),
            Input::RemoteRecords { remote, uid, result } => {
                let count = result.as_ref().map(|r| r.as_ref().map(|r| r.records.len()));
                format!("{} records of {uid}: {count:?}", remote.name())
            }
            Input::Replays { uid, result } => {
                format!("TMX replays of {uid}: {:?}", result.as_ref().map(|m| m.replays.len()))
            }
            Input::RpgReplay { uid, login, result, .. } => {
                format!("tmrpg.com replay of {login} on {uid}: {}", outcome(result.is_ok()))
            }
            Input::ReplayTimes { uid, login, result, .. } => {
                format!("TMX replay of {login} on {uid}: {}", outcome(result.is_ok()))
            }
            Input::RoundsRecords { uid, result } => {
                format!("Rounds records of {uid} at Dedimania: {:?}", result.as_ref().map(Vec::len))
            }
            Input::TmxMap { by, id, result } => format!("TMX map {id} asked by {by}: {}", outcome(result.is_ok())),
            Input::Dashboard { by, command, .. } => {
                format!("{} of {by} from the dashboard", command.split_whitespace().next().unwrap_or("nothing"))
            }
            Input::Discord { by, command, .. } => {
                format!("{} of {by} from Discord", command.split_whitespace().next().unwrap_or("nothing"))
            }
            Input::Tick => "tick".into(),
            Input::Stopping => "stopping".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TmxResult {
    Added(MapInfo),
    /// Not known on tmrpg.com, so the map may not be an RPG one.
    NeedsConfirmation {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// To everybody without a login.
    Chat {
        to: Option<String>,
        text: String,
    },
    Show {
        to: String,
        theme: String,
        place: Place,
        view: View,
    },
    Hide {
        to: String,
        slot: Slot,
    },
    /// Sends again what the player already sees.
    Redraw {
        login: String,
    },
    ForgetScreen {
        login: String,
    },
    Call(Call),
    /// Asks how many coppers the game server has.
    ReadCoppers,
    /// Pays a prize that is already saved as sent.
    Pay {
        prize: Prize,
        label: String,
    },
    /// The game asks this player whether they give coppers to the game server.
    AskCoppers {
        login: String,
        coppers: u32,
        label: String,
    },
    ReadMap,
    ReadMapList,
    /// Reads the details of these files, without hurry.
    ReadMaps {
        files: Vec<String>,
    },
    ReadRanking,
    /// Reads what the statistics are made of.
    ReadFacts(Limits),
    /// Reads where the checkpoints of a track are, in its file.
    ReadGates {
        uid: String,
        file: String,
    },
    /// Asks where the cars were, to find the checkpoints of these runs. The
    /// first `ended` of them are over.
    ReadPaths {
        uid: String,
        gates: Arc<Vec<Gate>>,
        paths: Vec<Path>,
        ended: usize,
    },
    /// Reads the ratings of all servers, and the votes of these players there.
    LoadKarma {
        map: MapInfo,
        players: Vec<String>,
    },
    LoadRemote {
        remote: Remote,
        map: MapInfo,
    },
    /// The RPG records of a track that is not on, for the ranks they give. Read
    /// once for all servers; the answer is `RemoteRecords`, or nothing.
    ReadRanks(MapInfo),
    /// Asks the game server for its name and its number of places.
    ReadServer,
    /// Asks what TMX knows of this map, replays included.
    ListReplays {
        uid: String,
    },
    /// Reads these replays of TMX until one is this very run.
    /// The replay of one record of tmrpg.com.
    ReadRpgReplay {
        uid: String,
        login: String,
        time: u32,
        /// When it is known.
        from: Option<Upload>,
    },
    ReadReplay {
        uid: String,
        login: String,
        time: u32,
        ids: Vec<i64>,
    },
    /// Reads the records in Rounds at Dedimania, for their checkpoints.
    LoadRounds(MapInfo),
    AddFromTmx {
        by: String,
        id: i64,
        confirmed: bool,
    },
    /// Save the player's best replay of the map and send it to tmrpg.com.
    SendReplay {
        uid: String,
        login: String,
        time: u32,
    },
    Save(Write),
    News(News),
    Restart,
    /// Answer to [`Input::Dashboard`] or [`Input::Discord`], once everything is saved.
    Reply {
        id: u64,
        reply: Reply,
    },
}

pub(super) struct Player {
    pub login: String,
    pub nickname: String,
    pub zone: String,
    pub ladder: i64,
    pub spectator: bool,
    pub rank: Rank,
    pub theme: String,
    /// How they see the run against another one.
    pub gap_look: GapLook,
    /// Until when the gap at the last checkpoint is shown in large letters.
    pub flash: Option<i64>,
    /// When to send everything again, for pictures that came late.
    redraws: Vec<i64>,
    /// Without the reminder that a command has a shorter name.
    pub shortcuts_hidden: bool,
    /// Reads the statistics of all servers.
    pub all_stats: bool,
    /// Used a command once, so the welcome window stays away.
    pub knows_commands: bool,
    pub panels_hidden: bool,
    /// Panels this player moved, resized or hid.
    pub places: BTreeMap<Panel, Place>,
    /// Where the lists of records are now: those not moved follow each other.
    pub stack: Vec<(Panel, Place)>,
    /// Arranging the panels, and the one that was clicked.
    pub editing: Option<Option<Panel>>,
    /// The list of checkpoints is reduced to its title.
    pub live_closed: bool,
    /// Panels that are off until the player asks for them.
    pub extras: BTreeSet<Extra>,
    pub joined_at: i64,
    pub last_active: i64,
    /// When their play time was last saved.
    counted_from: i64,
    /// Seconds of play since the last save, up to `driven_until`.
    driven: i64,
    driven_until: i64,
    /// Went through a checkpoint in this run.
    on_the_way: bool,
    /// When the game put them at the start, which is no sign of life. Until
    /// then, nothing: on a new track, or back from the spectators.
    placed_at: Option<i64>,
    /// Characters going by.
    pub(super) film: Option<super::film::Showing>,
    pub run: Run,
    /// Checkpoints of the run that just ended, until the next one starts.
    pub arrived: Vec<u32>,
    /// The run before this one, until the first checkpoint, and what it was compared with.
    pub before: Option<(Reference, Vec<u32>)>,
    /// Over the finish line, until the next start.
    pub finished: bool,
    pub id: i64,
    pub watching: Option<i64>,
    /// They were already there when Warden came, and it was not said whom they watch.
    pub watching_unknown: bool,
    pub target: Target,
    /// The run `/compare` uses now.
    pub reference: Option<Reference>,
    /// Told what they compare with once its checkpoints are there, at this time at the latest.
    pub awaits_times: Option<i64>,
    /// Those whose messages this player does not want to read.
    pub ignored: Vec<String>,
    /// Who sent the last private message.
    pub answers_to: Option<String>,
    pub window: Option<OpenWindow>,
    /// Those it was opened from, the first one first.
    pub windows_before: Vec<OpenWindow>,
    windows_opened: i64,
}

/// Of a list that is too long: the first three, the last one, the player with the
/// one above and the one below, then others who are `here`, the nearest first.
/// What is left goes to those around the player. Counted from 0.
fn places_shown(count: usize, own: Option<usize>, here: &[usize], lines: usize) -> Vec<usize> {
    let usual = usual_places(count, own, lines);
    if count <= lines {
        return usual;
    }
    let near = |place: &usize| (place.abs_diff(own.unwrap_or(0)), *place);
    let sorted = |places: &[usize]| {
        let mut places = places.to_vec();
        places.sort_by_key(near);
        places
    };
    let beside = own.into_iter().flat_map(|own| [Some(own), own.checked_sub(1), Some(own + 1)]).flatten();
    let kept = (0..TOP).chain([count - 1]).chain(beside.filter(|i| *i < count));
    let mut shown = BTreeSet::new();
    for place in kept.chain(sorted(here)).chain(sorted(&usual)) {
        if shown.len() < lines {
            shown.insert(place);
        }
    }
    shown.into_iter().collect()
}

const TOP: usize = 3;

/// The same without anybody here.
fn usual_places(count: usize, own: Option<usize>, lines: usize) -> Vec<usize> {
    if count <= lines {
        return (0..count).collect();
    }
    let last = count - 1;
    let around = lines.saturating_sub(TOP + 1);
    let start = own.unwrap_or(0).saturating_sub(around / 2).clamp(TOP, last - around);
    let end = (lines > TOP).then_some(last);
    (0..TOP.min(lines)).chain(start..start + around).chain(end).collect()
}

fn places(preferences: &HashMap<String, String>) -> BTreeMap<Panel, Place> {
    let place = |p: Panel| Some((p, Place::parse(preferences.get(&p.preference())?)?));
    let mut places: BTreeMap<Panel, Place> = Panel::ALL.into_iter().filter_map(place).collect();
    // Both were one panel at first.
    if let Some(&together) = places.get(&Panel::Counter) {
        let other_look = preferences.get("gap").is_some_and(|look| look != "classic");
        let alone = !places.contains_key(&Panel::Compare);
        if alone {
            places.insert(Panel::Compare, together);
            // It was the place of that look, not of the counter.
            if other_look {
                places.remove(&Panel::Counter);
            }
        }
    }
    places
}

impl Player {
    /// As the player chose it.
    pub fn place(&self, panel: Panel) -> Place {
        Place { look: self.gap_look, ..self.places.get(&panel).copied().unwrap_or(panel.usual()) }
    }

    /// Where it is on the screen now.
    pub fn place_now(&self, panel: Panel) -> Place {
        let stacked = self.stack.iter().find(|(p, _)| *p == panel).map(|(_, place)| *place);
        stacked.unwrap_or_else(|| self.place(panel))
    }

    pub fn name(&self) -> String {
        text::colored(&self.nickname)
    }

    /// Times at the checkpoints passed so far, or of the run that just ended.
    pub fn progress(&self) -> &[u32] {
        if self.run.checkpoints().is_empty() { &self.arrived } else { self.run.checkpoints() }
    }

    pub fn forget_run(&mut self) {
        self.run = Run::default();
        self.before = None;
        self.arrived.clear();
        self.flash = None;
        self.finished = false;
    }

    /// Not one who only stands on the track.
    pub(super) fn is_driving(&self) -> bool {
        self.on_the_way && !self.spectator
    }

    /// Not counted yet. All of it, except when they are surely away.
    fn driving_since(&self, now: i64) -> i64 {
        let until = if self.on_the_way { now } else { now.min(self.last_active + AWAY) };
        if self.spectator { 0 } else { (until - self.driven_until).max(0) }
    }

    /// Before anything that changes the answer.
    fn count_driving(&mut self, now: i64) {
        self.driven += self.driving_since(now);
        self.driven_until = now;
    }

    fn wait_for_start(&mut self) {
        self.on_the_way = false;
        self.placed_at = None;
    }

    /// Put at the start by the game, not by themselves.
    fn is_placed(&mut self, now: i64) -> bool {
        now - *self.placed_at.get_or_insert(now) <= PLACED_TWICE
    }

    /// Number of the next window, starting again after `limit`.
    pub fn next_block(&mut self, limit: i64) -> i64 {
        self.windows_opened = (self.windows_opened + 1) % limit;
        self.windows_opened
    }
}

pub(super) struct Queued {
    pub uid: String,
    pub login: String,
}

pub struct Session {
    pub(super) settings: Settings,
    pub(super) store: Reader,
    pub(super) now: i64,
    pub(super) players: BTreeMap<String, Player>,
    pub(super) ranks: HashMap<String, Rank>,
    /// Who is muted, and by whom.
    pub(super) muted: HashMap<String, String>,
    /// When the ranks and mutes were last read or changed here.
    pub(super) ranks_at: i64,
    pub(super) click: Option<Click>,
    /// The request of the dashboard being carried out, and those that wait.
    pub(super) asked: Option<Asked>,
    pub(super) awaited: Vec<Awaited>,
    /// The command being run, for `/logs`.
    pub(super) running: Option<Running>,
    /// Why the map is about to change.
    pub(super) change_reason: Option<String>,
    begun: bool,
    /// Filled while the panels are drawn.
    record_buttons: RefCell<RecordButtons>,
    pub(super) map: MapInfo,
    /// Buttons below the chat.
    pub(super) bar: Vec<BarButton>,
    map_since: i64,
    pub(super) local: Leaderboard,
    pub(super) remote: HashMap<Remote, RemoteState>,
    /// Votes about this map, from -3 to 3.
    pub(super) ratings: HashMap<String, i64>,
    pub(super) shared_karma: SharedKarma,
    pub(super) maps: Vec<MapInfo>,
    pub(super) queue: Vec<Queued>,
    /// UIDs of the maps played before this one, latest last.
    history: Vec<String>,
    pub(super) vote: Option<Vote>,
    /// To skip a track, and to extend it.
    no_vote_before: [i64; 2],
    /// When Warden last asked for a map change.
    pub(super) change_asked: Option<i64>,
    going_back: bool,
    pub(super) racing: bool,
    /// From the end of the map until the next one begins.
    pub(super) ending: bool,
    /// Calls for a map change, kept until the race is on.
    waiting: Vec<Call>,
    held_at: i64,
    pub(super) race_since: i64,
    /// The same, but not again when the track was only replayed to stay on it.
    pub(super) played_since: i64,
    pub(super) limit: Limit,
    /// Strangers who wait for a member. They are not among the players.
    pub(super) door: BTreeMap<String, Waiting>,
    /// Tracks whose RPG ranks are still to be read, and when the next one may be.
    unranked: Option<Vec<String>>,
    next_ranks: i64,
    chosen_at: i64,
    pub(super) replays: ReplaySearch,
    /// Read when somebody asks for the sections of this map, and when that was.
    drives: Option<(String, i64, Drives)>,
    pub(super) paths: Paths,
    /// Milliseconds since 1970, when what is handled now came in.
    clock: i64,
    /// When somebody last drove on the map, before it was loaded.
    pub(super) last_driven: Option<i64>,
    pub(super) chat_history: VecDeque<ChatLine>,
    /// Whether the chat passes through Warden, once the game server was told.
    pub(super) routed: Option<bool>,
    pub(super) week: Week,
    /// Those the game asks for coppers now.
    pub(super) donating: HashSet<String>,
    /// The next one, when it was chosen since the start.
    pub(super) week_choice: Option<String>,
    /// Settings of `/mode` changed since the start.
    pub(super) mode_changes: HashMap<String, String>,
    /// Those the game can show, once changed.
    pub(super) characters: Option<String>,
    /// The turn of the name of the server, since 1970.
    pub(super) name_turn: i64,
    pub(super) checked: Option<String>,
    /// Clicked since the menu: they stay in the list of the guesses.
    pub(super) touched: HashSet<char>,
    pub(super) film_pages: Option<Vec<Vec<char>>>,
    /// What the statistics are made of, and when it was last asked for.
    pub(super) facts: Option<Arc<Facts>>,
    pub(super) facts_asked: i64,
    /// Only the tracks and the visits of this server.
    pub(super) facts_here: Option<Arc<Facts>>,
    /// What the dashboard knows, and since when.
    live: Option<(i64, Live)>,
    pub(super) hud: Hud,
    pub(super) no_replay_before: i64,
    /// Forced to spectate since then, and not seen among the spectators yet.
    leaving: BTreeMap<String, i64>,
    /// When the first came or left since the lists were last drawn.
    people_changed: Option<i64>,
    /// Forced to spectate, to be set free at the next tick.
    release: Vec<String>,
    out: Vec<Action>,
}

/// Ten lines: the first three records, then the others around the player's own.
/// A player without a record comes last, without a time.
pub(super) enum RemoteState {
    /// Nobody is there to look at it yet.
    Waiting,
    Loading,
    Ready {
        board: Leaderboard,
        stars: Option<i64>,
        /// The part of the site with the map.
        part: Option<Ranking>,
    },
    /// No ranking there, and nothing to send.
    UnknownMap,
    Failed,
}

impl Session {
    pub fn new(mut settings: Settings, store: Reader) -> Self {
        if let Some(chosen) = chosen_limit(&store, &settings.key) {
            (settings.time_limit, settings.extension) = chosen;
        }
        let week = Week::read(&store, &settings.key);
        let visitors = store.visitors();
        let queue = store.queue(&settings.key).into_iter().map(|(uid, login)| Queued { uid, login }).collect();
        Self {
            ranks: store.ranks(),
            muted: store.mutes().into_iter().collect(),
            ranks_at: 0,
            click: None,
            asked: None,
            awaited: Vec::new(),
            running: None,
            change_reason: None,
            begun: false,
            record_buttons: RefCell::default(),
            settings,
            store,
            queue,
            now: 0,
            players: BTreeMap::new(),
            map: MapInfo::default(),
            bar: Vec::new(),
            map_since: 0,
            local: Leaderboard::default(),
            remote: HashMap::new(),
            ratings: HashMap::new(),
            shared_karma: SharedKarma::default(),
            replays: ReplaySearch::default(),
            drives: None,
            paths: Paths::default(),
            clock: 0,
            last_driven: None,
            chat_history: VecDeque::new(),
            characters: None,
            name_turn: 0,
            checked: None,
            touched: HashSet::new(),
            film_pages: None,
            week,
            donating: HashSet::new(),
            week_choice: None,
            mode_changes: HashMap::new(),
            routed: None,
            facts: None,
            facts_asked: 0,
            facts_here: None,
            live: None,
            hud: Hud::new(visitors),
            no_replay_before: 0,
            maps: Vec::new(),
            history: Vec::new(),
            vote: None,
            no_vote_before: [0; 2],
            limit: Limit::default(),
            door: BTreeMap::new(),
            change_asked: None,
            going_back: false,
            racing: true,
            ending: false,
            waiting: Vec::new(),
            held_at: i64::MIN / 2,
            race_since: 0,
            played_since: 0,
            unranked: None,
            next_ranks: 0,
            chosen_at: 0,
            leaving: BTreeMap::new(),
            people_changed: None,
            release: Vec::new(),
            out: Vec::new(),
        }
    }

    /// Applies one input at the given Unix time and returns what to do, in order.
    pub fn handle(&mut self, now: i64, input: Input) -> Vec<Action> {
        self.now = now;
        match input {
            Input::Started { map, maps, players, ranking } => {
                self.forget_payment();
                self.donating.clear();
                self.started(map, maps, players, ranking);
            }
            Input::Coppers(coppers) => self.coppers(coppers),
            Input::Prize { prize, result } => self.prize_paid(&prize, result),
            Input::Donation { login, coppers, result } => self.donated(&login, coppers, result),
            Input::Server(details) => self.server_details(details),
            Input::Joined(info) => self.joined(info),
            Input::Chat { login, .. }
            | Input::Answer { login, .. }
            | Input::Checkpoint { login, .. }
            | Input::Finish { login, .. }
                if self.door.contains_key(&login) => {}
            Input::Changed { login, nickname, spectator, watching } if self.door.contains_key(&login) => {
                self.door_changed(&login, nickname, spectator, watching);
            }
            Input::Left { login } if self.door.contains_key(&login) => self.door_left(&login),
            Input::Left { login } => self.left(&login),
            Input::Changed { login, nickname, spectator, watching } => {
                self.changed(&login, nickname, spectator, watching)
            }
            Input::Chat { login, text } => {
                self.active(&login);
                if !text.trim_start().starts_with('/') {
                    self.forward_chat(&login, &text);
                }
                if let Some(line) = text.trim().strip_prefix('/') {
                    match self.answered(&login, line) {
                        Some(command) => self.click(&login, &command),
                        None => {
                            self.command(&login, line);
                            self.suggest_short(&login, line);
                        }
                    }
                } else if let Some(value) = karma::step(text.trim()) {
                    self.rate(&login, value);
                } else {
                    self.remember_chat(&login, &text);
                }
            }
            Input::Answer { login, answer } => {
                self.active(&login);
                self.answer(&login, answer);
            }
            Input::Checkpoint { login, time, index } => self.checkpoint(&login, time, index),
            Input::Finish { login, time } => self.finish(&login, time),
            Input::MapBegan(map) => self.map_began(map),
            Input::MapEnded => self.map_ended(),
            Input::Racing(on) => {
                self.racing = on;
                if on {
                    self.race_began();
                    self.send_waiting();
                }
            }
            Input::Map(map) => {
                if map.uid == self.map.uid && map.checkpoints.is_some() {
                    self.save(Write::Map(map.clone()));
                    self.map = map;
                    self.refresh_all_compare();
                }
            }
            Input::MapList(maps) => self.maps_listed(maps),
            Input::Maps(maps) => {
                for map in maps {
                    self.save(Write::Map(map));
                }
            }
            Input::Ranking(ranking) => self.confirm(ranking, false),
            Input::Facts(facts) => self.facts_read(facts),
            Input::Gates { uid, gates } => self.gates_read(&uid, gates),
            Input::Paths { uid, paths, ended, took, places } => self.paths_read(&uid, &paths, ended, took, places),
            Input::GlobalKarma { uid, result } => self.karma_loaded(&uid, result),
            Input::RpgReplaySent { uid, login, time } => self.replay_on_site(&uid, &login, time),
            Input::VoteSent { uid } => {
                if uid == self.map.uid {
                    self.shared_karma.wanted = true;
                }
            }
            Input::RemoteRecords { remote, uid, result } => self.remote_loaded(remote, &uid, result),
            Input::Replays { uid, result } => self.replays_listed(&uid, result),
            Input::RpgReplay { uid, login, time, result } => self.site_replay_read(uid, login, time, result),
            Input::ReplayTimes { uid, login, time, result } => self.replay_read(uid, login, time, result),
            Input::RoundsRecords { uid, result } => self.rounds_loaded(&uid, result),
            Input::TmxMap { by, id, result } => self.tmx_answered(&by, id, result),
            Input::Dashboard { id, by, command } => self.remote_request(id, &by, Origin::Dashboard, &command),
            Input::Discord { id, by, command } => self.remote_request(id, &by, Origin::Discord, &command),
            Input::Tick => {
                // First: players see when a second is late.
                self.refresh_time_left();
                self.tick();
            }
            Input::Stopping => {
                self.keep(Kind::Warden, "", "Warden stops", "");
                for login in self.logins() {
                    self.count_play_time(&login);
                }
            }
        }
        self.refresh_hud();
        std::mem::take(&mut self.out)
    }

    /// To be told before what came in then is handled.
    pub fn set_clock(&mut self, clock: i64) {
        self.clock = clock;
    }

    pub(super) fn clock(&self) -> i64 {
        if self.clock == 0 { self.now * 1000 } else { self.clock }
    }

    // ---- output -----------------------------------------------------------

    pub(super) fn act(&mut self, action: Action) {
        self.out.push(action);
    }

    pub(super) fn save(&mut self, write: Write) {
        self.add_to_sections(&write);
        self.act(Action::Save(write));
    }

    pub(super) fn call(&mut self, method: &str, params: impl Into<Vec<Value>>) {
        self.act(Action::Call(Call::new(method, params)));
    }

    pub(super) fn say(&mut self, message: impl AsRef<str>) {
        tracing::debug!("chat: {}", text::plain(message.as_ref()));
        self.tell_dashboard_too(&text::sentence(message.as_ref()));
        self.act(Action::Chat { to: None, text: format!("{SERVER}>> {MESSAGE}{}", text::sentence(message.as_ref())) });
    }

    pub(super) fn tell(&mut self, login: &str, message: impl AsRef<str>) {
        self.whisper(login, text::sentence(message.as_ref()));
    }

    /// Without a full stop: these are the words of a player.
    pub(super) fn whisper(&mut self, login: &str, message: impl AsRef<str>) {
        if self.told_dashboard(login, message.as_ref()) {
            return;
        }
        let text = format!("{SERVER}> {MESSAGE}{}", message.as_ref());
        self.act(Action::Chat { to: Some(login.to_owned()), text });
    }

    pub(super) fn refuse(&mut self, login: &str, message: impl AsRef<str>) {
        tracing::debug!("refused to {login}: {}", text::plain(message.as_ref()));
        self.note_failure(login, message.as_ref());
        self.fail_request(login);
        self.tell(login, format!("{ERROR}{}", message.as_ref()));
    }

    pub(super) fn show(&mut self, login: &str, view: View) {
        if let Some(player) = self.players.get(login) {
            let slot = view.slot();
            let place = Panel::of(slot).map_or_else(Place::default, |p| player.place_now(p));
            if place.hidden {
                return self.hide(login, slot);
            }
            let theme = player.theme.clone();
            self.act(Action::Show { to: login.to_owned(), theme, place, view });
        }
    }

    pub(super) fn hide(&mut self, login: &str, slot: Slot) {
        self.act(Action::Hide { to: login.to_owned(), slot });
    }

    // ---- players ----------------------------------------------------------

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

    fn active(&mut self, login: &str) {
        if let Some(p) = self.players.get_mut(login) {
            p.count_driving(self.now);
            p.last_active = self.now;
        }
    }

    fn started(&mut self, map: MapInfo, maps: Vec<MapInfo>, players: Vec<PlayerInfo>, ranking: Vec<ServerTime>) {
        let mut before = std::mem::take(&mut self.players);
        self.live = None;
        // Their answers were lost with the last connection.
        self.awaited.clear();
        let same_map = self.map.uid == map.uid;
        self.maps_listed(maps);
        self.load_buttons();
        self.read_names();
        self.vote = None;
        // It may have been asked just before Warden was relaunched.
        let asked = self.store.setting(&self.settings.key, CHANGE_ASKED).and_then(|at| at.parse().ok());
        self.change_asked = asked.filter(|at| self.now - at <= CHANGE_WINDOW);
        self.going_back = false;
        self.racing = true;
        // A race that is older than possible is not the one going on.
        let began = self.store.setting(&self.settings.key, RACE_BEGAN).and_then(|at| at.parse().ok());
        self.race_since = began.filter(|at| (0..4 * 3600).contains(&(self.now - at))).unwrap_or(self.now);
        self.ending = false;
        self.waiting.clear();
        if !same_map {
            self.open_map(map);
        }
        self.paths.answer_lost();
        // Without any, it was a version before 0.27. That of another track says
        // that this one began while Warden was away.
        let saved = self.store.setting(&self.settings.key, PLAYED_SINCE);
        self.played_since = match saved.as_deref().and_then(|s| s.split_once(' ')) {
            Some((at, uid)) if uid == self.map.uid => at.parse().unwrap_or(self.now).min(self.now),
            Some(_) => self.now,
            None => self.race_since,
        };
        self.remember_track();
        self.resume_limit();
        let (players, waiting) = self.sort_at_start(players);
        // Warden left before it could set them free.
        self.leaving.clear();
        self.release.extend(players.iter().filter(|p| p.locked).map(|p| p.login.clone()));
        for info in players {
            let mut player = self.new_player(info);
            player.watching_unknown = player.spectator && player.watching.is_none();
            // Take up the run in progress. It is confirmed at the finish.
            let known = before.remove(&player.login);
            if let Some(old) = &known {
                player.joined_at = old.joined_at;
                player.panels_hidden = old.panels_hidden;
                player.live_closed = old.live_closed;
                player.extras = old.extras.clone();
                player.driven = old.driven;
                player.last_active = old.last_active;
            }
            // Warden was relaunched during a visit.
            if known.is_none()
                && let Some(at) = self.store.visit(&self.settings.key, &player.login, self.now - RELAUNCH_TIME)
            {
                player.joined_at = at;
            }
            let checkpoints = match known {
                Some(old) if same_map => Some(old.run.checkpoints().to_vec()),
                _ => self.store.live_run(&self.settings.key, &player.login, &self.map.uid),
            };
            player.run = Run::resumed(checkpoints.unwrap_or_default());
            player.on_the_way = !player.run.checkpoints().is_empty();
            // They are at the start already.
            player.placed_at = Some(self.now);
            let login = player.login.clone();
            self.hud.visitors += usize::from(self.store.player(&login).is_none());
            self.players.insert(login.clone(), player);
            self.show_panels(&login);
            self.fetch_pictures(&login);
            self.settle(&login);
        }
        for info in waiting {
            self.wait(info);
        }
        // Whoever they watch may have come later in the list.
        for (login, watching) in self.watchers() {
            tracing::info!("{login} watches {watching:?} at the start");
            self.show_compare(&login);
        }
        let what = if std::mem::replace(&mut self.begun, true) {
            "Connected to the game server again"
        } else {
            "Warden started"
        };
        self.keep(Kind::Warden, "", &format!("{what}, {} players", self.players.len()), "");
        self.routed = None;
        self.route_chat();
        self.load_remote();
        self.read_server();
        self.read_facts();
        // Times driven while Warden was away.
        self.confirm(ranking, true);
    }

    pub(super) fn watchers(&self) -> Vec<(String, Option<i64>)> {
        self.players.values().filter(|p| p.spectator).map(|p| (p.login.clone(), p.watching)).collect()
    }

    fn new_player(&self, info: PlayerInfo) -> Player {
        let mut preferences = self.store.preferences(&info.login);
        Player {
            rank: self.rank_of(&info.login),
            gap_look: preferences.get("gap").and_then(|v| GapLook::named(v)).unwrap_or_default(),
            flash: None,
            redraws: Vec::new(),
            theme: preferences.remove("theme").unwrap_or_else(|| theme("").name().to_owned()),
            stack: Vec::new(),
            places: places(&preferences),
            editing: None,
            extras: Extra::ALL
                .into_iter()
                .filter(|e| preferences.get(e.preference()).map_or(e.by_default(), |v| v == "on"))
                .collect(),
            live_closed: preferences.get("live").is_some_and(|v| v == "closed"),
            all_stats: false,
            shortcuts_hidden: preferences.get("shortcuts").is_some_and(|v| v == "off"),
            knows_commands: preferences.contains_key(welcome::KNOWS),
            panels_hidden: preferences.get("panels").is_some_and(|v| v == "hidden"),
            login: info.login,
            nickname: info.nickname,
            zone: info.zone,
            ladder: info.ladder,
            spectator: info.spectator,
            joined_at: self.now,
            last_active: self.now,
            counted_from: self.now,
            driven: 0,
            driven_until: self.now,
            on_the_way: false,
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
            reference: None,
            awaits_times: None,
            ignored: ignore::read(preferences.get("ignored")),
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
            line += &format!("  Ladder: {HIGHLIGHT}{}", player.ladder);
        }
        self.say(line);
        if let Some(average) = self.arrival_average(&login) {
            self.say(format!("{}$z$s{MESSAGE}  {average}", player.name()));
        }
        self.keep(Kind::Player, &login, if first_visit { "Joined for the first time" } else { "Joined" }, "");
        self.tell_outside(|_| News::Joined { name: words(&player.nickname), first_visit });
        self.players.insert(login.clone(), player);
        self.settle(&login);
        self.pay_soon(&login);
        self.route_chat();
        self.show_panels(&login);
        self.fetch_pictures(&login);
        self.load_remote();
        self.shared_karma.wanted |= self.settings.share_karma;
        self.refresh_vote();
        if !self.settings.join_message.is_empty() {
            self.whisper(&login, self.settings.join_message.clone());
        }
        self.welcome(&login);
    }

    /// Things to do for each player who is there, new or not.
    fn settle(&mut self, login: &str) {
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

    fn left(&mut self, login: &str) {
        self.keep_attempt(login);
        self.count_play_time(login);
        self.stop_film(login);
        let Some(player) = self.players.remove(login) else { return };
        self.people_changed.get_or_insert(self.now);
        self.leaving.remove(login);
        self.route_chat();
        let stay = text::duration(self.now - player.joined_at);
        self.say(format!("{HIGHLIGHT}{}$z$s{MESSAGE} left after {HIGHLIGHT}{stay}{MESSAGE}.", player.name()));
        self.keep(Kind::Player, login, &format!("Left after {stay}"), "");
        self.act(Action::ForgetScreen { login: login.to_owned() });
        self.save(Write::ClearLiveRun { server: self.settings.key.clone(), login: login.to_owned() });
        self.refresh_vote();
    }

    fn changed(&mut self, login: &str, nickname: String, spectator: bool, watching: Option<i64>) {
        let Some(player) = self.players.get(login) else { return };
        if player.spectator != spectator {
            self.keep_attempt(login);
            self.count_play_time(login);
            self.players.get_mut(login).unwrap().wait_for_start();
        }
        let player = self.players.get_mut(login).unwrap();
        let view_changed = (player.spectator, player.watching) != (spectator, watching);
        player.watching = watching;
        player.watching_unknown = false;
        if player.spectator != spectator {
            player.spectator = spectator;
            player.forget_run();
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
    }

    /// Ranks and mutes hold on every server of the program: takes the changes
    /// made from another one. Not right after a change made here, which may
    /// still be on its way to the database.
    fn share_ranks(&mut self) {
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

    // ---- panels -----------------------------------------------------------

    /// What the game itself draws.
    pub(super) fn show_game(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        self.show(login, View::Game { map_box: player.panels_hidden, chat: !player.film.is_some_and(|f| f.rolls()) });
    }

    pub(super) fn show_panels(&mut self, login: &str) {
        let Some(player) = self.players.get(login) else { return };
        let hidden = player.panels_hidden;
        self.show(login, View::Keys);
        // Warden shows the same things at the same place.
        self.show_game(login);
        if hidden {
            for slot in [Slot::Times, Slot::Map, Slot::Karma, Slot::Menu, Slot::Admin] {
                self.hide(login, slot);
            }
            self.hide_lists(login);
            self.hide_hud(login);
        } else {
            self.show_hud(login);
            self.show_records_panel(login);
            let map = MapPanel {
                width: self.players[login].place(Panel::Map).width,
                name: text::colored(&self.map.name),
                author: self.map.author.clone(),
                author_time: self.map.author_time,
            };
            self.show(login, View::Map(map));
            self.show_karma(login);
            self.show(login, View::Menu(self.discord_button()));
            self.show_bar(login);
        }
        self.show_time_left(login);
        self.refresh_compare(login);
        self.show_vote(login);
    }

    /// For a theme made of pictures, or a logo.
    pub(super) fn fetch_pictures(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login) else { return };
        let pictures = crate::ui::theme(&player.theme).has_pictures();
        let icon = self.settings.discord_icon.is_some();
        if pictures || icon || crate::ui::logo().is_some() {
            player.redraws = REDRAWS.map(|wait| self.now + wait).into();
        }
        if pictures {
            self.show(login, View::Pictures);
        }
    }

    fn end_redraws(&mut self) {
        for login in self.logins() {
            let player = self.players.get_mut(&login).unwrap();
            let before = player.redraws.len();
            player.redraws.retain(|&at| at > self.now);
            if player.redraws.len() < before {
                self.act(Action::Redraw { login });
            }
        }
    }

    pub(super) fn toggle_panels(&mut self, login: &str) {
        // A way out, even if they do not see its buttons.
        if self.players.get(login).is_some_and(|p| p.film.is_some()) {
            return self.stop_film(login);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        player.panels_hidden = !player.panels_hidden;
        let value = if player.panels_hidden { "hidden" } else { "shown" };
        self.save(Write::Preference { login: login.into(), name: "panels".into(), value: value.into() });
        self.show_panels(login);
        if value == "hidden" {
            self.tell(login, format!("Press {HIGHLIGHT}F7{MESSAGE} to show the panels."));
        }
    }

    pub(super) fn board(&self, remote: Remote) -> Option<&Leaderboard> {
        match self.remote.get(&remote) {
            Some(RemoteState::Ready { board, .. }) => Some(board),
            _ => None,
        }
    }

    /// The player's best time on this map, on any service.
    pub(super) fn personal_best(&self, login: &str) -> Option<u32> {
        [Some(&self.local), self.board(Remote::Rpg), self.board(Remote::Dedimania)]
            .into_iter()
            .flatten()
            .filter_map(|b| b.of(login).map(|(_, r)| r.time))
            .min()
    }

    pub(super) fn show_records_panel(&mut self, login: &str) {
        let Some(player) = self.players.get(login).filter(|p| !p.panels_hidden) else { return };
        let best = |board: Option<&Leaderboard>| board.and_then(|b| b.best()).map(|r| r.time);
        let times = BestTimes {
            personal: self.personal_best(login),
            dedimania: best(self.board(Remote::Dedimania)),
            tmx: self.replays.best,
            rpg: best(self.board(Remote::Rpg)),
        };
        let lists = Panel::LISTS.map(|panel| {
            let place = player.place(panel);
            let list = (!place.hidden).then(|| self.list_of(player, panel, place.lines as usize)).flatten();
            (panel, place, list)
        });
        // While they are arranged, each one has the room it may need.
        let rows = |place: Place, list: &RecordList| match player.editing {
            Some(_) => place.lines as usize,
            None => list.rows.len(),
        };
        let shown = |(panel, place, list): &(Panel, Place, Option<RecordList>)| match list {
            Some(list) => (*panel, *place, rows(*place, list)),
            None if player.editing.is_some() => (*panel, *place, place.lines as usize),
            None => (*panel, Place { hidden: true, ..*place }, 0),
        };
        // It is in its usual place, above them.
        let clock = Some(player.place(Panel::TimeLeft)).filter(|p| !p.hidden && !p.moved && self.time_left().is_some());
        let lower = clock.map_or(0, |p| TIME_ROOM * p.scale / 100);
        let stack = Place::stacked(lists.iter().map(shown), lower);
        if let Some(player) = self.players.get_mut(login) {
            player.stack = stack;
        }
        self.show(login, View::Times(times));
        for (panel, place, list) in lists {
            match list {
                Some(list) => self.show(login, View::Records(RecordsPanel { panel, width: place.width, list })),
                None => self.hide(login, panel.slots()[0]),
            }
        }
    }

    fn hide_lists(&mut self, login: &str) {
        for panel in Panel::LISTS {
            self.hide(login, panel.slots()[0]);
        }
    }

    /// Without any record, only the local list is there. The one of tmrpg.com
    /// gives its place to Dedimania on a map it does not have.
    fn list_of(&self, player: &Player, panel: Panel, lines: usize) -> Option<RecordList> {
        let filled = |board: Option<&'_ Leaderboard>| board.is_some_and(|b| !b.all().is_empty());
        let remote = |remote| self.board(remote).filter(|b| filled(Some(b)));
        let dedimania = || {
            let (board, source) = (remote(Remote::Dedimania)?, Source::Remote(Remote::Dedimania));
            Some(self.record_list("Dedimania Records", action::DEDIMANIA_RECORDS, source, board, player, lines))
        };
        match panel {
            Panel::Local => {
                let (title, action) = ("Local Records", action::LOCAL_RECORDS);
                Some(self.record_list(title, action, Source::Local, &self.local, player, lines))
            }
            Panel::Rpg => {
                let Some(board) = remote(Remote::Rpg) else {
                    return dedimania().filter(|_| player.place(Panel::Dedi).hidden);
                };
                let stars = match self.remote.get(&Remote::Rpg) {
                    Some(RemoteState::Ready { stars: Some(stars @ 1..), .. }) => format!(" ({stars})"),
                    _ => String::new(),
                };
                let (title, source) = (format!("RPG Records{stars}"), Source::Remote(Remote::Rpg));
                Some(self.record_list(title, action::RPG_RECORDS, source, board, player, lines))
            }
            Panel::Dedi => dedimania(),
            Panel::Tmx => {
                let board = self.replays.board().filter(|b| filled(Some(b)))?;
                Some(self.record_list("TMX Records", action::TMX_RECORDS, Source::Tmx, board, player, lines))
            }
            _ => None,
        }
    }

    fn record_list(
        &self,
        title: impl Into<String>,
        action: i64,
        source: Source,
        board: &Leaderboard,
        player: &Player,
        lines: usize,
    ) -> RecordList {
        let login = &*player.login;
        // The replays of TMX have no login.
        let missing = board.of(login).is_none() && source != Source::Tmx;
        let own = board.of(login).map(|(rank, _)| rank - 1);
        let is_here = |r: &Record| r.login != login && self.players.contains_key(&r.login);
        let here: Vec<usize> = board.all().iter().enumerate().filter(|(_, r)| is_here(r)).map(|(i, _)| i).collect();
        let shown = places_shown(board.all().len(), own, &here, lines - usize::from(missing));
        let rows = shown.into_iter().map(|i| (i, &board.all()[i]));
        let row = |(i, r): (usize, &Record)| RecordRow {
            rank: Some(i + 1),
            time: Some(r.time),
            name: text::colored(&r.nickname),
            own: r.login == login,
            here: is_here(r),
            compared: self.compares_with(login, source, &r.login),
            action: Some(self.record_buttons.borrow_mut().action(source, &r.login)),
            replay: (source == Source::Remote(Remote::Rpg)).then(|| self.replay_page(r)).flatten(),
        };
        let last = missing.then(|| RecordRow {
            rank: None,
            time: None,
            name: player.name(),
            own: true,
            here: false,
            compared: false,
            action: None,
            replay: None,
        });
        RecordList { title: title.into(), action, rows: rows.map(row).chain(last).collect() }
    }

    /// Several who come or leave at once change the lists of the others once.
    fn mark_who_is_here(&mut self) {
        if !self.racing || self.people_changed.is_none_or(|at| self.now < at + GATHER) {
            return;
        }
        self.people_changed = None;
        for login in self.logins() {
            self.show_records_panel(&login);
        }
    }

    pub(super) fn refresh_records_panels(&mut self) {
        for login in self.logins() {
            self.show_records_panel(&login);
            self.show_karma(&login);
        }
        self.refresh_all_compare();
    }

    pub(super) fn logins(&self) -> Vec<String> {
        self.players.keys().cloned().collect()
    }

    // ---- maps -------------------------------------------------------------

    fn open_map(&mut self, map: MapInfo) {
        self.save(Write::Map(map.clone()));
        self.local = Leaderboard::new(self.store.records(&map.uid));
        self.map = map;
        self.map_since = self.now;
        self.played_since = self.now;
        // Nobody played while the scoreboard was there.
        for player in self.players.values_mut() {
            (player.driven, player.driven_until) = (0, self.now);
        }
        self.remote.clear();
        self.new_replay_search();
        self.last_driven = self.store.time_on_map(&self.map.uid).1;
        self.record_buttons.get_mut().new_map();
        self.load_ratings();
        self.new_paths();
        if self.settings.rpg {
            self.remote.insert(Remote::Rpg, RemoteState::Waiting);
        }
        if self.settings.dedimania {
            self.remote.insert(Remote::Dedimania, RemoteState::Waiting);
        }
        if self.map.checkpoints.is_none() {
            self.act(Action::ReadMap);
        }
    }

    /// One read per map, and only when somebody is there to see it.
    fn load_remote(&mut self) {
        if self.players.is_empty() {
            return;
        }
        for remote in [Remote::Rpg, Remote::Dedimania] {
            if let Some(state @ RemoteState::Waiting) = self.remote.get_mut(&remote) {
                *state = RemoteState::Loading;
                self.act(Action::LoadRemote { remote, map: self.map.clone() });
            }
        }
    }

    /// The ranks of one more track, for `/list`.
    /// What the master admin chose for this server, or for those that share it.
    pub(super) fn choice(&self, name: &str) -> Option<String> {
        self.store.setting(self.settings.settings_from.as_ref().unwrap_or(&self.settings.key), name)
    }

    pub(super) fn choose(&mut self, name: &str, value: String) {
        let server = self.settings.settings_from.as_ref().unwrap_or(&self.settings.key).clone();
        self.chosen_at = self.now;
        self.save(Write::Setting { server, name: name.into(), value });
    }

    /// Those made from another server.
    fn read_choices(&mut self) {
        // What was chosen here may not be written yet.
        let recent = self.now - self.chosen_at < CHOICES_PERIOD;
        if self.settings.settings_shared && !recent && self.now % CHOICES_PERIOD == 0 {
            (self.characters, self.checked) = (None, None);
            self.mode_changes.clear();
            self.reload_buttons();
        }
    }

    fn fill_ranks(&mut self) {
        if !self.settings.fill_ranks || self.now < self.next_ranks {
            return;
        }
        self.next_ranks = self.now + RANKS_PAUSE;
        if self.store.site_rest() > self.now {
            return;
        }
        if self.unranked.is_none() {
            let known = self.store.maps_with_ranks();
            let there = self.maps.iter().map(|m| m.uid.clone()).filter(|uid| !known.contains(uid));
            let there: Vec<String> = there.collect();
            tracing::info!("RPG ranks to read: {} of {} tracks", there.len(), self.maps.len());
            self.unranked = Some(there);
        }
        if self.unranked.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        // The other servers of this Warden read some of them too.
        let known = self.store.maps_with_ranks();
        while let Some(uid) = self.unranked.as_mut().and_then(Vec::pop) {
            let wanted = uid != self.map.uid && !known.contains(&uid);
            if let Some(map) = self.find_map(&uid).filter(|_| wanted).cloned() {
                return self.act(Action::ReadRanks(map));
            }
        }
    }

    fn remote_loaded(&mut self, remote: Remote, uid: &str, result: Result<Option<RemoteRecords>, String>) {
        if let (Remote::Rpg, Ok(found)) = (remote, &result) {
            self.save(Write::MapOnRpg { uid: uid.into(), known: found.is_some() });
        }
        if let Ok(Some(RemoteRecords { stars: Some(stars @ 1..), .. })) = &result {
            self.save(Write::MapStars { uid: uid.into(), stars: *stars });
        }
        if uid != self.map.uid {
            match result {
                // Another track, but its ranks are worth keeping.
                Ok(Some(found)) if remote == Remote::Rpg => {
                    let logins = Leaderboard::new(found.records).all().iter().map(|r| r.login.clone()).collect();
                    self.save(Write::RpgRanks { uid: uid.into(), logins });
                }
                Err(e) if remote == Remote::Rpg => {
                    tracing::warn!("{} ranks of {uid} unavailable: {e}", remote.name());
                    self.next_ranks = self.now + RANKS_AFTER_FAILURE;
                    self.unranked.get_or_insert_default().push(uid.into());
                }
                _ => {}
            }
            return;
        }
        let Some(state) = self.remote.get_mut(&remote) else { return };
        *state = match result {
            Ok(None) => RemoteState::UnknownMap,
            Ok(Some(r)) => RemoteState::Ready { board: Leaderboard::new(r.records), stars: r.stars, part: r.part },
            Err(e) => {
                tracing::warn!("{} records unavailable: {e}", remote.name());
                RemoteState::Failed
            }
        };
        if remote == Remote::Rpg
            && let Some(board) = self.board(remote)
        {
            let logins = board.all().iter().map(|r| r.login.clone()).collect();
            self.save(Write::RpgRanks { uid: uid.into(), logins });
        }
        self.complete_rpg_records();
        if !self.is_loading(Remote::Rpg) && !self.is_loading(Remote::Dedimania) {
            self.log_incomplete(uid);
        }
        self.refresh_records_panels();
        self.tell_waiting();
    }

    fn map_began(&mut self, map: MapInfo) {
        self.door_map_began();
        self.keep_attempts();
        self.racing = false;
        self.ending = false;
        let asked = self.change_asked.take().is_some_and(|at| self.now - at <= CHANGE_WINDOW);
        if asked {
            self.remember_change(0);
        }
        let previous = std::mem::take(&mut self.map);
        if !asked && self.mode() == Mode::TimeAttack && !previous.uid.is_empty() && !self.players.is_empty() {
            let watching = self.players.values().filter(|p| p.spectator).count();
            tracing::warn!(
                "the game server ended {} by itself after {} s, with {} players and {watching} spectators",
                previous.uid,
                self.now - self.race_since,
                self.players.len() - watching,
            );
        }
        self.limit.goes_on = previous.uid == map.uid && (!asked || self.limit.goes_on);
        let queued = self.queue.iter().find(|q| q.uid == map.uid).map(|q| format!("chosen by {}", q.login));
        let reasons: Vec<_> = self.change_reason.take().into_iter().chain(queued).collect();
        let reasons = if reasons.is_empty() { String::new() } else { format!(" ({})", reasons.join(", ")) };
        self.keep(Kind::Track, "", &format!("{} started{reasons}", text::plain(&map.name)), "");
        for login in self.logins() {
            let player = self.players.get_mut(&login).unwrap();
            player.forget_run();
            player.reference = None;
            player.awaits_times = None;
        }
        if previous.uid == map.uid {
            // Replayed, by us or by the game server.
            self.map = previous;
            self.new_paths();
            self.leave_queue(&map.uid);
            // Perhaps in another mode.
            self.read_server();
            for login in self.logins() {
                self.show_panels(&login);
            }
            return;
        }
        // In rounds, a track ends by itself.
        let expected = asked || self.mode() != Mode::TimeAttack;
        let must_return =
            self.settings.hold_map && !expected && !previous.file.is_empty() && self.now - self.held_at >= HOLD_PAUSE;
        if must_return {
            tracing::warn!("the game server left {} by itself, going back", previous.uid);
            self.change_reason = Some("back to it".into());
            self.held_at = self.now;
            // Not a map that was really played.
            self.going_back = true;
            self.request_change(vec![
                Call::new("ChooseNextChallenge", vec![previous.file.as_str().into()]),
                Call::new("NextChallenge", vec![]),
            ]);
        } else if !previous.uid.is_empty() && !std::mem::take(&mut self.going_back) {
            self.history.push(previous.uid);
            let extra = self.history.len().saturating_sub(50);
            self.history.drain(..extra);
        }
        self.leave_queue(&map.uid);
        self.open_map(map);
        self.load_remote();
        self.tell_week();
        // New limits count from the next map on.
        self.read_server();
        self.refresh_records_panels();
        for login in self.logins() {
            self.show_panels(&login);
        }
    }

    fn map_ended(&mut self) {
        self.keep_attempts();
        self.look_at_last_paths();
        self.read_facts();
        self.racing = false;
        self.ending = true;
        if self.change_asked.is_none() {
            self.choose_after_rounds();
        }
        for login in self.logins() {
            self.count_play_time(&login);
            self.players.get_mut(&login).unwrap().wait_for_start();
            self.close_window(&login);
            // The scoreboard comes now.
            for slot in [Slot::Times, Slot::Map, Slot::Karma, Slot::Counter, Slot::Compare] {
                self.hide(&login, slot);
            }
            self.hide_lists(&login);
        }
        self.end_vote();
    }

    pub(super) fn find_map(&self, uid: &str) -> Option<&MapInfo> {
        self.maps.iter().find(|m| m.uid == uid)
    }

    /// Its turn has come.
    fn leave_queue(&mut self, uid: &str) {
        if let Some(i) = self.queue.iter().position(|q| q.uid == uid) {
            self.queue.remove(i);
            self.save_queue();
        }
    }

    pub(super) fn save_queue(&mut self) {
        let entries = self.queue.iter().map(|q| (q.uid.clone(), q.login.clone())).collect();
        self.save(Write::Queue { server: self.settings.key.clone(), entries });
    }

    /// Goes to the first map of the queue that still exists, or to the next one of the list.
    pub(super) fn next_map(&mut self) {
        let known: HashSet<&str> = self.maps.iter().map(|m| m.uid.as_str()).collect();
        let before = self.queue.len();
        self.queue.retain(|q| known.contains(q.uid.as_str()));
        if self.queue.len() != before {
            self.save_queue();
        }
        let file = self.queue.first().and_then(|q| self.find_map(&q.uid)).map(|m| m.file.clone());
        self.change_map(file);
    }

    fn change_map(&mut self, file: Option<String>) {
        self.end_vote();
        let choose = file.map(|file| Call::new("ChooseNextChallenge", vec![file.into()]));
        self.request_change(choose.into_iter().chain([Call::new("NextChallenge", self.cup_goes_on())]).collect());
    }

    /// Now, or as soon as the race is on. A later request takes the place of a waiting one.
    fn request_change(&mut self, calls: Vec<Call>) {
        self.change_asked = Some(self.now);
        self.waiting = calls;
        if self.racing {
            self.send_waiting();
        }
    }

    fn race_began(&mut self) {
        self.race_since = self.now;
        if !self.limit.goes_on {
            self.played_since = self.now;
            self.remember_track();
        }
        self.begin_limit();
        if self.settings.hold_map || self.settings.time_limit > 0 {
            let (server, name) = (self.settings.key.clone(), RACE_BEGAN.to_owned());
            self.save(Write::Setting { server, name, value: self.now.to_string() });
        }
    }

    fn remember_track(&mut self) {
        let (server, name) = (self.settings.key.clone(), PLAYED_SINCE.to_owned());
        self.save(Write::Setting { server, name, value: format!("{} {}", self.played_since, self.map.uid) });
    }

    /// `/playtime`, in the words of XAseco.
    pub(super) fn tell_play_time(&mut self, login: &str) {
        let (name, time) = (text::plain(&self.map.name), text::countdown(self.now - self.played_since));
        self.tell(
            login,
            format!("Current track {HIGHLIGHT}{name}{MESSAGE} has been played for {HIGHLIGHT}{time}{MESSAGE}."),
        );
    }

    /// No run is lost, and the game server counts from zero again.
    fn stay_on_map(&mut self) {
        let changing = self.change_asked.is_some_and(|at| self.now - at <= CHANGE_WINDOW);
        let long = self.now - self.race_since >= LONGEST_RACE;
        let free = self.racing && !changing && self.mode() == Mode::TimeAttack;
        if self.settings.hold_map && long && free && self.players.values().all(|p| p.spectator) {
            // Tried again later if the game server refuses.
            self.race_since += HOLD_PAUSE;
            self.change_reason = Some("again, to stay on it".into());
            self.limit.goes_on = true;
            self.replay_map();
        }
    }

    fn remember_change(&mut self, at: i64) {
        let (server, name) = (self.settings.key.clone(), CHANGE_ASKED.to_owned());
        self.save(Write::Setting { server, name, value: at.to_string() });
    }

    fn send_waiting(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        self.change_asked = Some(self.now);
        self.remember_change(self.now);
        // Another one would be refused until the next race.
        self.racing = false;
        for call in std::mem::take(&mut self.waiting) {
            self.act(Action::Call(call));
        }
    }

    pub(super) fn previous_map(&mut self) -> bool {
        while let Some(uid) = self.history.pop() {
            if let Some(file) = self.find_map(&uid).map(|m| m.file.clone()) {
                self.change_map(Some(file));
                self.going_back = true;
                return true;
            }
        }
        false
    }

    /// A cup keeps its scores when somebody skips or restarts a track.
    fn cup_goes_on(&self) -> Vec<Value> {
        if self.mode() == Mode::Cup { vec![true.into()] } else { vec![] }
    }

    pub(super) fn replay_map(&mut self) {
        self.end_vote();
        self.request_change(vec![Call::new("ChallengeRestart", self.cup_goes_on())]);
    }

    /// The scores start again too.
    pub(super) fn restart_match(&mut self) {
        self.end_vote();
        self.request_change(vec![Call::new("ChallengeRestart", vec![])]);
    }

    /// For the dashboard.
    pub(super) fn tell_maps(&mut self) {
        let uids = self.maps.iter().map(|m| m.uid.clone()).collect();
        self.save(Write::ServerMaps { server: self.settings.key.clone(), uids });
    }

    pub(super) fn save_map_list(&mut self) {
        let file = self.settings.match_settings.clone();
        if !file.is_empty() {
            self.call("SaveMatchSettings", vec![file.into()]);
        }
        self.tell_maps();
        self.act(Action::ReadMapList);
    }

    // ---- driving ----------------------------------------------------------

    fn checkpoint(&mut self, login: &str, time: u32, index: usize) {
        self.active(login);
        if index == 0 {
            self.keep_attempt(login);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        if index == 0 {
            player.forget_run();
            // The reference may have changed since the last run.
            player.reference = None;
        }
        let counts = self.path_goes_on(login, time, index);
        if let Some(section) = self.section_time(login, time, index)
            && !self.warn_if_too_fast(login, index, section)
        {
            self.tell_section_record(login, index, section);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        player.run.checkpoint(index, time);
        player.on_the_way = true;
        player.flash = Some(self.now + FLASH);
        let checkpoints = player.run.checkpoints().to_vec();
        self.save(Write::LiveRun {
            server: self.settings.key.clone(),
            login: login.to_owned(),
            uid: self.map.uid.clone(),
            checkpoints,
        });
        self.refresh_compare(login);
        if counts {
            self.look_at_paths();
        }
    }

    /// Most runs end before the finish line, and still have good sections.
    fn keep_attempt(&mut self, login: &str) {
        let Some(checkpoints) = self.players.get_mut(login).and_then(|p| p.run.give_up()) else { return };
        tracing::debug!("{login} gave up after {} checkpoints", checkpoints.len());
        self.path_ends(login, &checkpoints, false);
        self.save(Write::Attempt {
            server: self.settings.key.clone(),
            login: login.to_owned(),
            uid: self.map.uid.clone(),
            checkpoints,
            at: self.now,
        });
    }

    /// The sections of this map. Other servers may add some, so they are read again sometimes.
    pub(super) fn drives(&mut self) -> &Drives {
        self.drives_mut()
    }

    pub(super) fn drives_mut(&mut self) -> &mut Drives {
        let (uid, now) = (&self.map.uid, self.now);
        if self.drives.as_ref().is_none_or(|(of, at, _)| of != uid || now - at > SECTIONS_AGE) {
            self.drives = Some((uid.clone(), now, self.store.drives(uid)));
        }
        &mut self.drives.as_mut().unwrap().2
    }

    /// Keeps them up to date: what was just saved cannot be read yet.
    fn add_to_sections(&mut self, write: &Write) {
        if matches!(
            write,
            Write::Run { .. }
                | Write::Attempt { .. }
                | Write::SectionPlaces { .. }
                | Write::Route { .. }
                | Write::SectionChoice { .. }
                | Write::SectionsSince { .. }
                | Write::DeleteRecord { .. }
        ) {
            self.paths.forget_bests();
        }
        let Some((of, _, drives)) = &mut self.drives else { return };
        match write {
            Write::SectionPlaces { uid, login, sections } if uid == of => {
                let who = drives.person(login, self.players.get(login).map_or("", |p| &p.nickname));
                drives.places.extend(sections.iter().map(|&(i, time, from, to)| ((who, i, time), (from, to))));
            }
            Write::Route { uid, gates, time, old } if uid == of => {
                drives.know_route(gates, *time, (!old).then_some(*time));
            }
            Write::Run { uid, login, checkpoints, at, .. } | Write::Attempt { uid, login, checkpoints, at, .. }
                if uid == of && !checkpoints.is_empty() =>
            {
                let who = drives.person(login, self.players.get(login).map_or("", |p| &p.nickname));
                drives.runs.push(Driven { who, at: *at, checkpoints: checkpoints.clone() });
            }
            Write::SectionChoice { uid, login, section, time, kept, by, .. } if uid == of => {
                let who = drives.person(login, "");
                drives.choices.insert((who, *section, *time), Choice { kept: *kept, own: by == login });
            }
            Write::SectionsSince { uid, at } if uid == of => drives.count_from(*at),
            Write::DeleteRecord { uid, login } if uid == of => drives.forget(login),
            _ => {}
        }
    }

    fn keep_attempts(&mut self) {
        for login in self.logins() {
            self.keep_attempt(&login);
        }
    }

    fn finish(&mut self, login: &str, time: u32) {
        let placed = time == 0 && self.players.get_mut(login).is_some_and(|p| p.is_placed(self.now));
        if !placed {
            self.active(login);
        }
        let count = self.map.checkpoints;
        let Some(player) = self.players.get_mut(login) else { return };
        let had_checkpoints = !player.run.checkpoints().is_empty();
        let ended = player.progress().to_vec();
        if time == 0 {
            self.keep_attempt(login);
        }
        let Some(player) = self.players.get_mut(login) else { return };
        player.on_the_way = false;
        let finish = player.run.finish(time, count);
        if had_checkpoints || time > 0 {
            self.save(Write::ClearLiveRun { server: self.settings.key.clone(), login: login.to_owned() });
        }
        match finish {
            Finish::Abandoned => {
                let player = self.players.get_mut(login).unwrap();
                // Leaving again before the first checkpoint changes nothing.
                let before =
                    if ended.is_empty() { player.before.take() } else { player.reference.clone().zip(Some(ended)) };
                player.forget_run();
                player.before = before;
                self.refresh_compare(login);
            }
            Finish::Valid { time, checkpoints } => {
                let player = self.players.get_mut(login).unwrap();
                player.arrived.clone_from(&checkpoints);
                player.finished = true;
                player.flash = Some(self.now + FLASH);
                let nickname = player.nickname.clone();
                self.show_compare(login);
                // Before: what is saved cannot be read at once.
                self.path_ends(login, &checkpoints, true);
                self.record(ServerTime { login: login.to_owned(), nickname, time, checkpoints }, false);
            }
            Finish::ToConfirm { time } => {
                tracing::info!("checking a finish of {login} ({time} ms) with the game server");
                self.players.get_mut(login).unwrap().finished = true;
                self.show_compare(login);
                self.act(Action::ReadRanking);
            }
        }
    }

    /// Takes the best times known to the game server that Warden missed.
    fn confirm(&mut self, ranking: Vec<ServerTime>, quiet: bool) {
        for entry in ranking {
            let better = self.local.of(&entry.login).is_none_or(|(_, r)| entry.time < r.time);
            if !better {
                continue;
            }
            if !is_complete(&entry.checkpoints, entry.time, self.map.checkpoints) {
                tracing::warn!("time of {} refused: its checkpoints do not match", entry.login);
                continue;
            }
            // A record deleted by an admin stays in the ranking of the game server.
            let deleted = self.store.preferences(&entry.login).remove(&format!("deleted:{}", self.map.uid));
            if deleted.is_some_and(|t| t == entry.time.to_string()) {
                continue;
            }
            self.record(entry, quiet);
        }
    }

    /// Saves a complete run, and announces it when it is a new record of the player.
    fn record(&mut self, run: ServerTime, quiet: bool) {
        self.save(Write::Run {
            server: self.settings.key.clone(),
            uid: self.map.uid.clone(),
            login: run.login.clone(),
            time: run.time,
            checkpoints: run.checkpoints.clone(),
            at: self.now,
        });
        let best = self.personal_best(&run.login);
        let record = Record {
            login: run.login.clone(),
            nickname: run.nickname.clone(),
            time: run.time,
            set_at: self.now,
            checkpoints: run.checkpoints,
        };
        // One message for all rankings. The remote ranks come from the lists
        // already loaded, so nobody waits for a web site.
        let mut ranks = Vec::new();
        let mut announce_all = false;
        let mut equaled: Vec<String> = Vec::new();
        if let Some(rank) = self.local.equaled(&record.login, record.time) {
            equaled.push(format!("{RANK}{rank}.{RECORD} Local"));
            announce_all |= rank <= LOCAL_TOP;
        }
        let local = self.local.submit(record.clone());
        if let Some(gain) = &local {
            ranks.push(format!("{RANK}{}.{RECORD} Local", gain.rank));
            announce_all |= gain.rank <= LOCAL_TOP;
        }
        for remote in [Remote::Rpg, Remote::Dedimania] {
            // Only what was driven live goes to Dedimania, not what is caught up at the start.
            if !self.sends(remote) || (remote == Remote::Dedimania && (quiet || !self.fits_dedimania(&record))) {
                continue;
            }
            let mut moved = None;
            let gain = match self.remote.get_mut(&remote) {
                Some(RemoteState::Ready { board, .. }) => match board.submit(record.clone()) {
                    Some(gain) if remote == Remote::Dedimania && gain.rank > dedimania::MAX_RANK as usize => {
                        board.remove(&record.login);
                        false
                    }
                    Some(gain) => {
                        ranks.push(format!("{RANK}{}.{RECORD} {}", gain.rank, remote.name()));
                        announce_all = true;
                        if let Some(game) = self.settings.ranking.filter(|_| remote == Remote::Rpg) {
                            let before = gain.previous.map(|(rank, _)| rank);
                            let passed = &board.all()[gain.rank..before.unwrap_or(board.all().len())];
                            moved = Some(Write::RankingMoved {
                                game,
                                login: record.login.clone(),
                                rank: gain.rank,
                                before,
                                passed: passed.iter().map(|r| r.login.clone()).collect(),
                            });
                        }
                        true
                    }
                    None => {
                        if let Some(rank) = board.equaled(&record.login, record.time) {
                            equaled.push(format!("{RANK}{rank}.{RECORD} {}", remote.name()));
                            announce_all = true;
                        }
                        false
                    }
                },
                // The other time is unknown: a new local record is worth sending.
                Some(RemoteState::Waiting | RemoteState::Loading | RemoteState::Failed) => local.is_some(),
                Some(RemoteState::UnknownMap) | None => false,
            };
            if let Some(moved) = moved {
                self.save(moved);
            }
            if gain {
                self.deliver(remote, &record);
            }
        }
        if best.is_none_or(|b| record.time < b) {
            self.tell_outside(|s| News::Record {
                name: words(&record.nickname),
                map: words(&s.map.name),
                time: record.time,
                gain: best.map(|b| b - record.time),
                ranks: words(&ranks.join(", ")),
            });
        }
        if ranks.is_empty() && equaled.is_empty() {
            return;
        }
        if !quiet {
            let nickname = text::colored(&record.nickname);
            let time = text::time(record.time);
            let gain = best.filter(|&b| b > record.time).map(|b| format!(" $n(-{})$m", text::time(b - record.time)));
            let message = if ranks.is_empty() {
                format!(
                    "{RECORD}{HIGHLIGHT}{nickname}$z$s{RECORD} equaled his/her {} Record!  Time: {HIGHLIGHT}{time}",
                    equaled.join(", ")
                )
            } else {
                ranks.extend(equaled.iter().map(|rank| format!("equaled {rank}")));
                format!(
                    "{RECORD}{HIGHLIGHT}{nickname}$z$s{RECORD} finished in {HIGHLIGHT}{time}{RECORD}{}: {} Record!",
                    gain.unwrap_or_default(),
                    ranks.join(", ")
                )
            };
            if announce_all {
                self.say(message);
            } else {
                self.tell(&record.login, message);
            }
        }
        self.refresh_records_panels();
    }

    fn fits_dedimania(&self, record: &Record) -> bool {
        // The login of a player on the local network ends with an address.
        let lan = record.login.contains('/') || record.login.rsplit('_').nth(1).is_some_and(|ip| ip.contains('.'));
        self.map.author_time.is_none_or(|t| t >= DEDIMANIA_MIN_AUTHOR)
            && record.time >= DEDIMANIA_MIN_TIME
            && is_complete(&record.checkpoints, record.time, self.map.checkpoints)
            && !lan
    }

    fn deliver(&mut self, remote: Remote, record: &Record) {
        match remote {
            Remote::Rpg => self.act(Action::SendReplay {
                uid: self.map.uid.clone(),
                login: record.login.clone(),
                time: record.time,
            }),
            Remote::Dedimania => {
                let payload = dedimania::Delivery::new(&self.map, record);
                self.save(Write::Deliver {
                    server: self.settings.key.clone(),
                    service: remote.key().into(),
                    subject: format!("{}/{}", self.map.uid, record.login),
                    payload: serde_json::to_string(&payload).unwrap_or_default(),
                    at: self.now,
                });
            }
        }
    }

    /// Time on the map since it was last saved.
    pub(super) fn time_lately(&self, player: &Player) -> Spent {
        if player.spectator {
            let seconds = (self.now - player.counted_from.max(self.map_since)).max(0);
            Spent { watching: seconds, ..Spent::default() }
        } else {
            Spent { driving: player.driven + player.driving_since(self.now), ..Spent::default() }
        }
    }

    fn count_play_time(&mut self, login: &str) {
        let now = self.now;
        let Some(player) = self.players.get_mut(login) else { return };
        player.count_driving(now);
        let watched = (now - player.counted_from.max(self.map_since)).max(0);
        player.counted_from = now;
        let spectating = player.spectator;
        let driven = std::mem::take(&mut player.driven);
        let seconds = if spectating { watched } else { driven };
        let joined_at = player.joined_at;
        self.save(Write::Visit {
            server: self.settings.key.clone(),
            login: login.to_owned(),
            joined_at,
            spectating,
            seconds,
            at: now,
        });
        if seconds > 0 && !self.map.uid.is_empty() {
            self.save(Write::PlayTime {
                uid: self.map.uid.clone(),
                login: login.to_owned(),
                spectating,
                seconds,
                at: now,
            });
        }
    }

    // ---- votes ------------------------------------------------------------

    /// Players who are really driving. When nobody is, everybody votes.
    fn voters(&self) -> Vec<&str> {
        let driving =
            |p: &&Player| !p.spectator && (!p.run.checkpoints().is_empty() || self.now - p.last_active < IDLE_IN_VOTES);
        let voters: Vec<&str> = self.players.values().filter(driving).map(|p| p.login.as_str()).collect();
        if voters.is_empty() { self.players.keys().map(String::as_str).collect() } else { voters }
    }

    pub(super) fn start_vote(&mut self, login: &str, extends: bool) {
        match &self.vote {
            Some(vote) if vote.extends == extends => return self.cast(login, true),
            Some(_) => return self.refuse(login, "There is already another vote!"),
            None => {}
        }
        let wait = self.no_vote_before[usize::from(extends)] - self.now;
        if wait > 0 {
            return self.refuse(login, format!("Next vote available in {wait} seconds!"));
        }
        // One who watches may want to stay as well.
        if !extends && !self.voters().contains(&login) {
            return self.refuse(login, "Spectators not allowed to start votes!");
        }
        self.vote = Some(Vote::new(login, self.now, extends));
        let what = if extends { "extend" } else { "skip" };
        self.note(Kind::Vote, login, format!("Asked to {what} the track"));
        if self.voters().iter().any(|v| *v != login) {
            let name = self.name_of(login);
            let keys = format!("{HIGHLIGHT}F5{VOTE}: yes, {HIGHLIGHT}F6{VOTE}: no.");
            self.say(format!("{HIGHLIGHT}{name}$z$s{VOTE} is requesting to {what} this track. {keys}"));
        }
        self.refresh_vote();
    }

    pub(super) fn cast(&mut self, login: &str, yes: bool) {
        if self.vote.is_none() {
            return self.refuse(login, "There is no vote right now!");
        }
        if !self.voters().contains(&login) {
            return self.refuse(login, "Spectators not allowed to vote!");
        }
        if self.vote.as_mut().unwrap().cast(login, yes) {
            self.note(Kind::Vote, login, if yes { "Voted Yes" } else { "Voted No" });
            self.refresh_vote();
        }
    }

    fn show_vote(&mut self, login: &str) {
        let Some(vote) = &self.vote else { return };
        let voters = self.voters();
        let (yes, needed) = vote.count(&voters);
        let may_vote = voters.contains(&login);
        let panel =
            VotePanel { extends: vote.extends, yes, needed, left: vote.left(self.now), own: vote.of(login), may_vote };
        self.show(login, View::Vote(panel));
    }

    fn refresh_vote(&mut self) {
        let Some(vote) = &self.vote else { return };
        let (yes, needed) = vote.count(&self.voters());
        let (asked_by, extends) = (vote.started_by.clone(), vote.extends);
        let what = if extends { "extend" } else { "skip" };
        match vote.outcome(&self.voters(), self.now) {
            Some(Outcome::Passed) => {
                self.say(format!("{VOTE}Vote Passed!"));
                self.keep(Kind::Vote, "", &format!("Vote to {what} passed, {yes}/{needed}"), "");
                if extends {
                    self.end_vote();
                    return self.extend();
                }
                self.change_reason = Some(format!("vote of {asked_by}"));
                self.next_map();
            }
            Some(Outcome::Failed) => {
                self.say(format!("{VOTE}Vote Failed!"));
                self.keep(Kind::Vote, "", &format!("Vote to {what} failed, {yes}/{needed}"), "");
                self.no_vote_before[usize::from(extends)] = self.now + VOTE_PAUSE;
                self.end_vote();
            }
            None => {
                for login in self.logins() {
                    self.show_vote(&login);
                }
            }
        }
    }

    /// Closes the vote without a result.
    pub(super) fn end_vote(&mut self) {
        if self.vote.take().is_some() {
            for login in self.logins() {
                self.hide(&login, Slot::Vote);
            }
        }
    }

    // ---- time passing -----------------------------------------------------

    /// What the dashboard shows. Saved when it changes, and sometimes to tell
    /// that Warden is there.
    fn save_live(&mut self) {
        let player = |p: &Player| LivePlayer {
            login: p.login.clone(),
            nickname: p.nickname.clone(),
            joined_at: p.joined_at,
            spectator: p.spectator,
        };
        let live = Live {
            name: match &self.settings.plain_name {
                name if name.is_empty() => self.hud.server.name.clone(),
                name => name.clone(),
            },
            map: self.map.uid.clone(),
            map_since: self.played_since,
            max_players: self.hud.server.max_players,
            players: self.players.values().map(player).collect(),
        };
        if self.live.as_ref().is_some_and(|(at, before)| self.now - at < LIVE_PERIOD && *before == live) {
            return;
        }
        self.live = Some((self.now, live.clone()));
        self.save(Write::Live { server: self.settings.key.clone(), live, at: self.now });
    }

    fn tick(&mut self) {
        self.count_paths();
        self.check_week();
        self.share_ranks();
        self.save_live();
        if self.change_asked.is_some_and(|at| self.now - at >= CHANGE_WAIT) {
            self.racing = true;
            self.send_waiting();
        }
        self.stay_on_map();
        self.check_limit();
        self.fill_ranks();
        self.read_choices();
        self.watch_door();
        self.end_leaving();
        self.roll_films();
        self.change_name();
        for login in std::mem::take(&mut self.release) {
            // Gone, and back at the door.
            if self.door.contains_key(&login) {
                continue;
            }
            // Lets the player come back to the track whenever they want.
            self.call("ForceSpectator", vec![login.into(), 0.into()]);
        }
        self.refresh_vote();
        self.end_questions();
        self.search_replays();
        self.end_waits();
        self.mark_who_is_here();
        self.end_flashes();
        self.end_redraws();
        self.load_karma();
        if !self.players.is_empty() && self.now - self.facts_asked >= PLAY_TIME_PERIOD {
            self.read_facts();
        }
        for login in self.logins() {
            let player = &self.players[&login];
            if self.now - player.counted_from >= PLAY_TIME_PERIOD {
                self.count_play_time(&login);
            }
        }
    }

    /// Freed once they are one, so that they come back whenever they want.
    /// Freed before, they would stay on the track.
    pub(super) fn make_spectator(&mut self, login: &str) {
        self.call("ForceSpectator", vec![login.into(), 1.into()]);
        self.leaving.insert(login.to_owned(), self.now);
    }

    /// Nobody stays locked when the game server never tells.
    fn end_leaving(&mut self) {
        let late = |since: i64| self.now - since >= TIME_TO_LEAVE;
        let late: Vec<String> =
            self.leaving.iter().filter(|(_, l)| late(**l)).map(|(login, _)| login.clone()).collect();
        for login in late {
            tracing::warn!("{login} was sent to the spectators, but the game server left them on the track");
            self.leaving.remove(&login);
            self.release.push(login);
        }
    }

    // ---- buttons ----------------------------------------------------------

    fn answer(&mut self, login: &str, answer: i64) {
        if !self.players.contains_key(login) {
            return;
        }
        match answer {
            action::CLOSE => self.close_window(login),
            action::BACK => self.go_back(login),
            action::FIRST_PAGE..=action::LAST_PAGE => self.turn_page(login, answer),
            action::LOCAL_RECORDS => self.command(login, "recs"),
            action::DEDIMANIA_RECORDS => self.command(login, "dedirecs"),
            action::RPG_RECORDS => self.command(login, "rpgrecs"),
            action::TMX_RECORDS => self.command(login, "tmxrecs"),
            action::OWN_BEST => self.command(login, "compare me"),
            action::MENU => self.command(login, "help"),
            action::WARDEN => self.command(login, "warden"),
            action::MAP => self.command(login, "map"),
            action::SECTIONS => self.command(login, "secrecs"),
            action::KARMA => self.karma_window(login, "details"),
            n if action::KARMA_VOTES.contains(&n) => {
                self.rate(login, STEPS[(n - action::KARMA_VOTES.start()) as usize].0)
            }
            action::TRACKS => self.command(login, "list"),
            action::LIVE => self.toggle_live(login),
            action::FILM_PAUSE => self.pause_film(login),
            action::FILM_STOP => self.stop_film(login),
            action::SECTORS => self.close_sectors(login),
            n if action::WATCH.contains(&n) => self.watch(login, n),
            action::COMPARE => self.command(login, "compare"),
            action::VOTE_YES if self.vote.is_some() => self.cast(login, true),
            action::VOTE_NO if self.vote.is_some() => self.cast(login, false),
            action::TOGGLE_PANELS => self.toggle_panels(login),
            n if action::EDIT.contains(&n) => self.arrange(login, n),
            n if (action::ADMIN_BUTTONS..action::ADMIN_BUTTONS + action::ADMIN_MAX as i64).contains(&n) => {
                self.press_bar(login, n - action::ADMIN_BUTTONS);
            }
            n if n >= action::RECORDS => {
                let command = self.record_buttons.get_mut().command(n);
                if let Some(command) = command {
                    self.command(login, &command);
                }
            }
            n if n >= action::DYNAMIC => {
                if let Some(command) = self.window_command(login, n) {
                    self.click(login, &command);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::places_shown;

    #[test]
    fn those_who_are_here_come_first() {
        let ranks = |own: Option<usize>, here: &[usize], lines| -> Vec<usize> {
            let here: Vec<usize> = here.iter().map(|rank| rank - 1).collect();
            places_shown(30, own.map(|rank| rank - 1), &here, lines).into_iter().map(|i| i + 1).collect()
        };
        assert_eq!(ranks(Some(15), &[7, 25], 10), [1, 2, 3, 7, 13, 14, 15, 16, 25, 30]);
        // Too many of them: the nearest.
        assert_eq!(ranks(Some(15), &[5, 6, 8, 20, 21, 22], 10), [1, 2, 3, 8, 14, 15, 16, 20, 21, 30]);
        assert_eq!(ranks(None, &[2, 9, 20], 7), [1, 2, 3, 4, 9, 20, 30]);
        assert_eq!(ranks(Some(1), &[30, 12], 6), [1, 2, 3, 4, 12, 30]);
        for (own, lines) in (1..=30).flat_map(|own| (3..29).map(move |lines| (own, lines))) {
            let shown = ranks(Some(own), &[4, 11, 12, 29], lines);
            assert!(shown.len() == lines && shown.is_sorted_by(|a, b| a < b), "{own} {lines}");
        }
    }

    #[test]
    fn a_long_list_keeps_its_first_and_last_places() {
        let ranks = |count, own: Option<usize>, lines| -> Vec<usize> {
            places_shown(count, own.map(|rank| rank - 1), &[], lines).into_iter().map(|i| i + 1).collect()
        };
        assert_eq!(ranks(30, Some(15), 10), [1, 2, 3, 12, 13, 14, 15, 16, 17, 30]);
        // At the top, at the end, and without a time.
        assert_eq!(ranks(30, Some(2), 10), [1, 2, 3, 4, 5, 6, 7, 8, 9, 30]);
        assert_eq!(ranks(30, Some(30), 10), [1, 2, 3, 24, 25, 26, 27, 28, 29, 30]);
        assert_eq!(ranks(30, Some(29), 10), [1, 2, 3, 24, 25, 26, 27, 28, 29, 30]);
        assert_eq!(ranks(30, None, 9), [1, 2, 3, 4, 5, 6, 7, 8, 30]);
        // Short lists, small and large panels.
        assert_eq!(ranks(4, Some(4), 10), [1, 2, 3, 4]);
        assert_eq!(ranks(11, Some(6), 10), [1, 2, 3, 4, 5, 6, 7, 8, 9, 11]);
        assert_eq!(ranks(30, Some(15), 5), [1, 2, 3, 15, 30]);
        assert_eq!(ranks(30, None, 4), [1, 2, 3, 30]);
        for (count, lines) in (0..40).flat_map(|count| (3..26).map(move |lines| (count, lines))) {
            for own in (1..=count).map(Some).chain([None]) {
                let shown = ranks(count, own, lines);
                assert!(shown.len() == count.min(lines) && shown.is_sorted_by(|a, b| a < b), "{count} {own:?} {lines}");
                assert!(lines < 5 || own.is_none_or(|own| shown.contains(&own)));
            }
        }
    }
}
