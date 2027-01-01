//! What the session hears about, and what it asks for in return.

use super::{
    MapInfo, PlayerInfo, Remote, RemoteRecords, ServerTime,
    dashboard::Reply,
    hud::ServerDetails,
    news::News,
    others::{Crowd, Crowds},
    pay::Payment,
    records::Record,
    replays::{SiteRun, TmxMap, TmxRun},
    route::{Gate, Path},
    sections::Limits,
    text,
};
use crate::{
    config::Ranking,
    rpc::Call,
    services::{karma::GlobalKarma, tmrpg::Upload},
    store::{Bill, Facts, Prize, Write},
    ui::{Place, Slot, View},
};
use std::sync::Arc;

/// Why a bill failed, when the player said no.
pub const REFUSED: &str = "refused";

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
    /// Who is on the open servers of this Warden, this one included.
    Others(Crowds),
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
    /// Answer to [`Action::PayPlayer`].
    Payment {
        payment: Payment,
        result: BillResult,
    },
    /// Answer to [`Action::AskCoppers`] and [`Action::WatchBill`]. Without a
    /// number, the player was not even asked.
    Donation {
        bill: Option<i64>,
        login: String,
        coppers: u32,
        result: BillResult,
    },
    /// Answers to [`Action::ReadMap`], [`Action::ReadMapList`] and [`Action::ReadRanking`].
    Map(MapInfo),
    MapList(Vec<MapInfo>),
    /// Answer to [`Action::ReadNextMap`].
    NextMap {
        login: String,
        result: Result<MapInfo, String>,
    },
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
        /// Players whose way the game server no longer keeps on this track.
        full: Vec<String>,
    },
    /// Answer to [`Action::ReadRun`].
    Run {
        uid: String,
        path: Path,
        took: u32,
        places: Result<Vec<u16>, String>,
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
        result: Result<Option<SiteRun>, String>,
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
    /// Somebody of the Discord server talks to the players.
    Member {
        id: u64,
        name: String,
        words: String,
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
            Input::Others(crowds) => format!("players of {} servers", crowds.len()),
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
            Input::Payment { payment, result } => {
                format!("payment of {} coppers: {result:?}", payment.order.coppers)
            }
            Input::Donation { login, coppers, result, .. } => format!("{coppers} coppers from {login}: {result:?}"),
            Input::MapEnded => "map ended".into(),
            Input::Racing(on) => format!("racing: {on}"),
            Input::Map(map) => format!("details of map {}: {:?} checkpoints", map.uid, map.checkpoints),
            Input::MapList(maps) => format!("list of {} maps", maps.len()),
            Input::NextMap { login, result } => format!("next map for {login}: {}", outcome(result.is_ok())),
            Input::Maps(maps) => format!("details of {} maps", maps.len()),
            Input::Facts(facts) => {
                format!("statistics of {} finishes, {} visits", facts.finishes.len(), facts.visits.len())
            }
            Input::Gates { uid, gates } => format!("checkpoints of {uid}: {:?}", gates.as_ref().map(Vec::len)),
            Input::Paths { paths, took, places, .. } => {
                format!("ways of {} runs in {took} ms: {}", paths.len(), outcome(places.is_ok()))
            }
            Input::Run { path, took, places, .. } => {
                format!("way of one run of {} in {took} ms: {}", path.login, outcome(places.is_ok()))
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
            Input::Member { .. } => "words of a member of Discord".into(),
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

/// What a service that follows the players is told.
#[derive(Debug, Clone, PartialEq)]
pub enum Presence {
    Arrived(PlayerInfo),
    Left(String),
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
    /// Takes away what another server left on the screen, where nothing is shown.
    SweepScreen {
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
    /// Sends coppers to a player, once they are saved as sent.
    PayPlayer {
        payment: Payment,
        label: String,
    },
    /// The game asks this player whether they give coppers to the game server.
    AskCoppers {
        login: String,
        coppers: u32,
        label: String,
    },
    /// Waits for the end of a question asked before Warden came.
    WatchBill(Bill),
    ReadMap,
    ReadMapList,
    /// Asks which map the game server would play next, for this player.
    ReadNextMap {
        login: String,
    },
    /// Reads the details of these files, without hurry.
    ReadMaps {
        files: Vec<String>,
    },
    ReadRanking,
    /// Reads what the statistics are made of.
    ReadFacts(Limits),
    /// Reads the pages of these players on tmrpg.com, when it is time to. They go to the database.
    ReadPages {
        game: Ranking,
        logins: Vec<String>,
    },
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
    /// The same for one run alone, the best one of its player since the track began.
    ReadRun {
        uid: String,
        gates: Arc<Vec<Gate>>,
        path: Path,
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
        /// The checkpoints of the track, to find its route.
        gates: Option<Arc<Vec<Gate>>>,
    },
    ReadReplay {
        uid: String,
        login: String,
        time: u32,
        ids: Vec<i64>,
        gates: Option<Arc<Vec<Gate>>>,
    },
    /// Reads the records in Rounds at Dedimania, for their checkpoints.
    LoadRounds(MapInfo),
    /// Tells Dedimania who came and who left.
    TellDedimania(Vec<Presence>),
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
    /// Who is on this server, for the others.
    TellOthers(Crowd),
    Restart,
    /// Answer to [`Input::Dashboard`], [`Input::Discord`] or [`Input::Member`], once everything is saved.
    Reply {
        id: u64,
        reply: Reply,
    },
}
