//! One game server: who is there, which map is played, what happens next.

use super::{
    MapInfo, PlayerInfo, Remote, ServerTime,
    accounts::Accounts,
    activity::{Kind, Running},
    buttons::BarButton,
    chatlog::ChatLine,
    clear::Moving,
    cleared::Tallies,
    compare::RecordButtons,
    dashboard::{Asked, Awaited, Origin},
    door::Waiting,
    events::{Action, Input, Presence},
    fees::Fees,
    hud::{Extra, Hud},
    karma::{self, STEPS, SharedKarma},
    limit::{Limit, chosen_limit},
    others::Others,
    paths::Paths,
    pay::Payments,
    player::{OnScreen, Player},
    rank::Rank,
    records::{Leaderboard, Record},
    replay_queue::{ReplayClock, SlowReads},
    replays::ReplaySearch,
    run::Run,
    sections::{Drives, Limits},
    text::{self, color::*},
    vote::Vote,
    week::Week,
    week_prizes::WeekPrizes,
    windows::Click,
};
use crate::{
    config::{Ranking, WeeklyPrizes},
    rpc::{Call, Value},
    store::{Facts, Live, LivePlayer, Reader, Write},
    ui::{Panel, Place, Slot, View, action},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::Arc,
};

/// Seconds between two looks at what was chosen on another server.
const CHOICES_PERIOD: i64 = 5;
/// A map change is expected for this long after it was asked for.
pub(super) const CHANGE_WINDOW: i64 = 180;
/// A map change waits at most this long for the race to be on.
const CHANGE_WAIT: i64 = 30;
/// Where the time of the last change is saved.
pub(super) const CHANGE_ASKED: &str = "change asked";
/// Where the start of the race is saved.
pub(super) const RACE_BEGAN: &str = "race began";
/// When the track began, and which one.
pub(super) const PLAYED_SINCE: &str = "track began";
const PLAY_TIME_PERIOD: i64 = 5 * 60;
/// The dashboard hears from Warden at least this often.
const LIVE_PERIOD: i64 = 30;
/// A visit goes on when Warden was away for less than this.
const RELAUNCH_TIME: i64 = 2 * PLAY_TIME_PERIOD;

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
    /// Its name outside the game. Empty: the one it has there.
    pub plain_name: String,
    /// They take turns, in the same order at the same time on every server.
    pub names: Vec<String>,
    pub name_minutes: u32,
    /// The comment of the server, with `{key}` for the name of an open server. Empty: left alone.
    pub comment: String,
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
    /// The number of tracks cleared before each name in the chat.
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
    /// Dedimania hears who comes and leaves.
    pub tell_dedimania: bool,
    /// Look on TMX for the checkpoints of RPG records.
    pub tmx_replays: bool,
    /// Replays of tmrpg.com may be read for their checkpoints.
    pub rpg_replays: bool,
    /// They may also be read little by little when nobody asks.
    pub fill_replays: bool,
    pub replay_clock: Arc<ReplayClock>,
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
    /// Who plays with several accounts.
    pub(super) accounts: Accounts,
    /// Here, since they were last read.
    pub(super) accounts_changed: bool,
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
    pub(super) begun: bool,
    /// Filled while the panels are drawn.
    pub(super) record_buttons: RefCell<RecordButtons>,
    pub(super) tallies: RefCell<Tallies>,
    pub(super) map: MapInfo,
    /// Buttons below the chat.
    pub(super) bar: Vec<BarButton>,
    pub(super) map_since: i64,
    pub(super) local: Leaderboard,
    pub(super) remote: HashMap<Remote, RemoteState>,
    /// What was sent to them on this map, which may not be saved yet.
    pub(super) sent: Vec<(Remote, Record)>,
    /// Votes about this map, from -3 to 3.
    pub(super) ratings: HashMap<String, i64>,
    pub(super) shared_karma: SharedKarma,
    pub(super) maps: Vec<MapInfo>,
    pub(super) queue: Vec<Queued>,
    /// UIDs of the maps played before this one, latest last.
    pub(super) history: Vec<String>,
    pub(super) vote: Option<Vote>,
    /// To skip a track, and to extend it.
    pub(super) no_vote_before: [i64; 2],
    /// When Warden last asked for a map change.
    pub(super) change_asked: Option<i64>,
    /// The file of the map this change goes to, or `None` for the next one of the game server.
    pub(super) change_to: Option<String>,
    pub(super) going_back: bool,
    pub(super) racing: bool,
    /// From the end of the map until the next one begins.
    pub(super) ending: bool,
    /// Calls for a map change, kept until the race is on.
    pub(super) waiting: Vec<Call>,
    pub(super) held_at: i64,
    pub(super) race_since: i64,
    /// The same, but not again when the track was only replayed to stay on it.
    pub(super) played_since: i64,
    pub(super) limit: Limit,
    /// Strangers who wait for a member. They are not among the players.
    pub(super) door: BTreeMap<String, Waiting>,
    /// Tracks whose RPG ranks are still to be read, and when the next one may be.
    pub(super) unranked: Option<Vec<String>>,
    pub(super) next_ranks: i64,
    chosen_at: i64,
    pub(super) replays: ReplaySearch,
    /// Read when somebody asks for the sections of this map, and when that was.
    pub(super) drives: Option<(String, i64, Drives)>,
    pub(super) paths: Paths,
    /// Milliseconds since 1970, when what is handled now came in.
    clock: i64,
    /// When somebody last drove on the map, before it was loaded.
    pub(super) last_driven: Option<i64>,
    pub(super) chat_history: VecDeque<ChatLine>,
    pub(super) week: Week,
    pub(super) payments: Payments,
    pub(super) week_prizes: WeekPrizes,
    pub(super) fees: Option<Fees>,
    /// Those the game asks for coppers, and since when.
    pub(super) donating: HashMap<String, i64>,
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
    pub(super) others: Others,
    pub(super) no_replay_before: i64,
    /// The same for what nobody asked for, after a refusal of TMX.
    pub(super) tmx_rests_until: i64,
    pub(super) slow_reads: SlowReads,
    /// Forced to spectate since then, and not seen among the spectators yet.
    pub(super) leaving: BTreeMap<String, i64>,
    /// When the first came or left since the lists were last drawn.
    pub(super) people_changed: Option<i64>,
    /// Forced to spectate, to be set free at the next tick.
    pub(super) release: Vec<String>,
    /// Who just came: their screen may still hold the panels of another server.
    pub(super) arrivals: Vec<String>,
    pub(super) out: Vec<Action>,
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
        let payments = Payments::read(&store, &settings.key);
        let visitors = store.visitors();
        let queue = store.queue(&settings.key).into_iter().map(|(uid, login)| Queued { uid, login }).collect();
        Self {
            ranks: store.ranks(),
            accounts: store.accounts(),
            accounts_changed: false,
            muted: store.mutes().into_iter().collect(),
            ranks_at: 0,
            click: None,
            asked: None,
            awaited: Vec::new(),
            running: None,
            change_reason: None,
            begun: false,
            record_buttons: RefCell::default(),
            tallies: RefCell::default(),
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
            sent: Vec::new(),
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
            payments,
            week_prizes: WeekPrizes::default(),
            fees: None,
            donating: HashMap::new(),
            week_choice: None,
            mode_changes: HashMap::new(),
            facts: None,
            facts_asked: 0,
            facts_here: None,
            live: None,
            hud: Hud::new(visitors),
            others: Others::default(),
            no_replay_before: 0,
            tmx_rests_until: 0,
            slow_reads: SlowReads::default(),
            maps: Vec::new(),
            history: Vec::new(),
            vote: None,
            no_vote_before: [0; 2],
            limit: Limit::default(),
            door: BTreeMap::new(),
            change_asked: None,
            change_to: None,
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
            arrivals: Vec::new(),
            out: Vec::new(),
        }
    }

    /// Applies one input at the given Unix time and returns what to do, in order.
    pub fn handle(&mut self, now: i64, input: Input) -> Vec<Action> {
        self.now = now;
        match input {
            Input::Started { map, maps, players, ranking } => {
                self.started(map, maps, players, ranking);
                self.look_at_lost_prizes();
                self.look_at_lost_payment();
                self.ask_for_fees_again();
                self.watch_bills();
            }
            Input::Coppers(coppers) => {
                self.fees_read(&coppers);
                self.coppers_for_week(&coppers);
                self.coppers_to_pay(&coppers);
                self.coppers(coppers);
            }
            Input::Payment { payment, result } => self.payment_ended(&payment, result),
            Input::Prize { prize, result } => self.prize_paid(&prize, result),
            Input::Donation { bill, login, coppers, result } => self.donated(bill, &login, coppers, result),
            Input::Server(details) => self.server_details(details),
            Input::Others(crowds) => self.others_changed(crowds),
            Input::Joined(info) => self.joined(info),
            Input::Chat { login, text } if self.door.contains_key(&login) => self.forward_from_door(&login, &text),
            Input::Answer { login, .. } | Input::Checkpoint { login, .. } | Input::Finish { login, .. }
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
            Input::NextMap { login, result } => self.next_map_read(&login, result),
            Input::Maps(maps) => {
                for map in maps {
                    self.save(Write::Map(map));
                }
            }
            Input::Ranking(ranking) => self.confirm(ranking, false),
            Input::Facts(facts) => self.facts_read(facts),
            Input::Gates { uid, gates } => self.gates_read(&uid, gates),
            Input::Paths { uid, paths, ended, took, places, full } => {
                self.ways_end(&uid, full);
                self.paths_read(&uid, &paths, ended, took, places);
            }
            Input::Run { uid, path, took, places } => self.run_read(&uid, path, took, places),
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
            Input::Member { id, name, words } => self.member_says(id, &name, &words),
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
        self.refresh_others();
        self.refresh_week();
        for login in self.logins() {
            self.settle_places(&login);
        }
        // Last: the panels that are on both servers do not blink.
        for login in std::mem::take(&mut self.arrivals) {
            self.act(Action::SweepScreen { login });
        }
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
        if let Some(player) = self.players.get_mut(login) {
            let slot = view.slot();
            let place = Panel::of(slot).map_or_else(Place::default, |p| player.place_now(p));
            if place.hidden {
                return self.hide(login, slot);
            }
            let theme = player.theme.clone();
            if Panel::of(slot).is_some() {
                // Ready for when they stop.
                let aside = Panel::of(slot).is_some_and(|panel| player.clears(panel));
                let shown = OnScreen { view: view.clone(), aside };
                let before = player.on_screen.insert(slot, shown);
                player.unsettled |= before.is_none_or(|before| before.view.lines() != view.lines());
                if aside {
                    return self.act(Action::Hide { to: login.to_owned(), slot });
                }
            }
            self.act(Action::Show { to: login.to_owned(), theme, place, view });
        }
    }

    pub(super) fn hide(&mut self, login: &str, slot: Slot) {
        if let Some(player) = self.players.get_mut(login) {
            player.unsettled |= player.on_screen.remove(&slot).is_some();
        }
        self.act(Action::Hide { to: login.to_owned(), slot });
    }

    // ---- the server -------------------------------------------------------

    fn started(&mut self, map: MapInfo, maps: Vec<MapInfo>, players: Vec<PlayerInfo>, ranking: Vec<ServerTime>) {
        let mut before = std::mem::take(&mut self.players);
        self.live = None;
        self.forget_told();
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
        let began: Option<i64> = self.store.setting(&self.settings.key, RACE_BEGAN).and_then(|at| at.parse().ok());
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
        // Whatever track they are of, this one did not begin before.
        let played = saved.as_deref().and_then(|s| s.split(' ').next()?.parse().ok());
        let drivers: Vec<String> = players.iter().filter(|p| !p.spectator).map(|p| p.login.clone()).collect();
        self.count_paths_before(began.max(played).unwrap_or(self.now), &drivers);
        self.remember_track();
        self.resume_limit();
        let (players, waiting) = self.sort_at_start(players);
        // Warden left before it could set them free.
        self.leaving.clear();
        self.release.extend(players.iter().filter(|p| p.locked).map(|p| p.login.clone()));
        // Those who were there before the connection was lost are known already.
        let new = players.iter().filter(|p| !before.contains_key(&p.login));
        self.tell_dedimania(new.cloned().map(Presence::Arrived).collect());
        for info in players {
            let mut player = self.new_player(info);
            player.watching_unknown = player.spectator && player.watching.is_none();
            // Take up the run in progress. It is confirmed at the finish.
            let known = before.remove(&player.login);
            if let Some(old) = &known {
                player.joined_at = old.joined_at;
                player.panels_hidden = old.panels_hidden;
                player.extras = old.extras.clone();
                player.clearing = old.clearing.clone();
                player.chat_hidden = old.chat_hidden;
                player.sector_gap = old.sector_gap;
                player.sector_messages = old.sector_messages;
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
            player.moving = if player.on_the_way { Moving::Yes } else { Moving::No };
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
        self.route_chat();
        self.load_remote();
        self.read_server();
        self.read_facts();
        // Times driven while Warden was away.
        self.confirm(ranking, true);
    }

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
        self.look_at_fees();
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
        self.tell_others();
        self.change_comment();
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
            action::CLEAR => self.command(login, "cleared"),
            action::BEST_CPS => self.command(login, "best-cps"),
            action::KARMA => self.karma_window(login, "details"),
            n if action::KARMA_VOTES.contains(&n) => {
                self.rate(login, STEPS[(n - action::KARMA_VOTES.start()) as usize].0)
            }
            action::TRACKS => self.command(login, "list"),
            action::LIVE => self.close_extra(login, Extra::Live),
            action::FILM_PAUSE => self.pause_film(login),
            action::FILM_STOP => self.stop_film(login),
            action::SECTORS => self.close_extra(login, Extra::Sectors),
            action::SERVERS => self.close_extra(login, Extra::Servers),
            action::WEEK => self.command(login, "week"),
            action::CLOSE_WEEK => self.close_extra(login, Extra::Week),
            n if action::JOIN.contains(&n) => self.ask_to_leave(login, n),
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
