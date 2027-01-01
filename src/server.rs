//! Connects one game server to its [`Session`]: turns callbacks into inputs,
//! and carries out the actions.

use crate::{
    config::{self, Access, Config, Ranking},
    dashboard::Desks,
    discord::Discord,
    game::{
        Action, BILL_LIFE, BillResult, Crowds, Input, MapInfo, NOT_SAVED, Order, PAYMENT, PlayerInfo, Presence,
        REFUSED, Remote, RemoteRecords, ServerDetails, ServerTime, Session, Settings, TmxResult,
        dashboard::{Origin, Reply},
        mode::Mode,
        replay_queue::ReplayClock,
        replays::TmxRun,
        route::{self, Gate},
        spectator_status,
    },
    log::{SLOW_CALL, SLOW_STEP, timed, took},
    rpc::{Call, Callback, Client, RpcError, Value},
    services::{
        self, Failure, MAX_REFUSALS, dedimania, gbx, karma,
        replay::{self, Replay},
        retry_delay, tmrpg, tmx,
    },
    store::{Bill, OutboxItem, Reader, Store, Write},
    ui::{Screens, Slot},
};
use anyhow::{Context, Result, anyhow, bail};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, interval, sleep, timeout},
};

/// Calls grouped in one request to the game server.
const BATCH: usize = 20;
/// Tracks asked at once, and how often a list that changes meanwhile is read.
const MAPS_READ: i32 = 500;
const MAP_LIST_TRIES: usize = 5;
const DEDIMANIA_UPDATE: Duration = Duration::from_secs(240);
/// Seconds between two first records sent in the middle of a race. Meanwhile the best one waits.
const EARLY_PAUSE: i64 = 5 * 60;
/// Folder of Warden inside the replays of the game server.
const REPLAYS: &str = "Warden";
/// Before a replay that was not saved is asked for again.
const SAVE_AGAIN: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Until the clock of this machine shows another second.
fn to_next_second() -> Duration {
    let part = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_micros());
    // A little after, not to be there just before.
    Duration::from_micros(u64::from(1_002_000 - part))
}

/// The race going on. The same track played again is another race.
#[derive(Debug, Clone, Default, PartialEq)]
struct Race {
    uid: String,
    /// 0 when Warden did not see it begin.
    began: i64,
}

impl Race {
    /// The track that is there when Warden connects. Says whether it is another one than before.
    fn found(&mut self, uid: &str) -> bool {
        let other = self.uid != uid;
        if other {
            *self = Self { uid: uid.to_owned(), began: 0 };
        }
        other
    }

    /// Whether the race in which this time was driven has ended.
    fn is_over_for(&self, uid: &str, driven_at: i64) -> bool {
        self.uid != uid || driven_at <= self.began
    }
}

/// New first records of Dedimania, sent in the middle of the race.
#[derive(Debug, Default)]
struct Early {
    not_before: i64,
    /// Track and time of the last one that was taken: a slower one is not the record any more.
    sent: Option<(String, u32)>,
    /// Dedimania did not take one during this race: the others wait for its end.
    refused_in: Option<Race>,
}

impl Early {
    /// The best one that may leave now. All these times were driven in this race.
    fn choose(&self, waiting: &[(dedimania::Delivery, OutboxItem)], race: &Race, now: i64) -> Option<usize> {
        if now < self.not_before || self.refused_in.as_ref() == Some(race) {
            return None;
        }
        let beaten = |d: &dedimania::Delivery| self.sent.as_ref().is_some_and(|(uid, t)| *uid == d.uid && *t <= d.time);
        let times = waiting.iter().enumerate().filter(|(_, (d, _))| d.first && !beaten(d));
        times.min_by_key(|(_, (d, _))| d.time).map(|(i, _)| i)
    }

    /// What was not taken stays in the outbox, and is never given up before the end of the race.
    fn ended(
        &mut self,
        delivery: &dedimania::Delivery,
        race: Race,
        now: i64,
        result: Result<bool, Failure>,
    ) -> Result<bool, Failure> {
        self.not_before = now + EARLY_PAUSE;
        let refusal = match result {
            Ok(true) => {
                self.sent = Some((delivery.uid.clone(), delivery.time));
                return Ok(true);
            }
            Ok(false) => "not among the records".to_owned(),
            Err(Failure::Refused(e) | Failure::Final(e)) => e,
            Err(e @ Failure::Retry(_)) => return Err(e),
        };
        self.refused_in = Some(race);
        Err(Failure::Retry(format!("{refusal}, sent again at the end of the race")))
    }
}

/// What all game servers share.
pub struct Shared {
    pub config: Config,
    pub store: Store,
    pub http: reqwest::Client,
    pub tmx_url: String,
    pub desks: Desks,
    pub discord: Discord,
    /// Who is on the open servers that are connected.
    crowds: watch::Sender<Crowds>,
    /// Tracks whose RPG ranks a server reads or has read, so that no other one does.
    ranks_read: Mutex<HashSet<String>>,
    /// When a replay was last read without hurry.
    replay_clock: Arc<ReplayClock>,
    /// Players whose page on tmrpg.com is to be read.
    pages: Mutex<VecDeque<(Ranking, String)>>,
}

impl Shared {
    /// `tmx_url` is [`tmx::URL`], but never in a test.
    pub fn new(config: Config, store: Store, tmx_url: &str) -> Result<Self> {
        let discord = Discord::new(config.discord.is_some());
        Ok(Self {
            config,
            store,
            http: services::http()?,
            tmx_url: tmx_url.into(),
            desks: Desks::default(),
            discord,
            crowds: watch::Sender::default(),
            ranks_read: Mutex::default(),
            replay_clock: Arc::default(),
            pages: Mutex::default(),
        })
    }

    pub fn want_page(&self, game: Ranking, login: String) {
        let mut pages = self.pages.lock().unwrap();
        let page = (game, login);
        if self.config.tmrpg.player_pages && !pages.contains(&page) {
            pages.push_back(page);
        }
    }

    pub fn next_page(&self) -> Option<(Ranking, String)> {
        self.pages.lock().unwrap().pop_front()
    }
}

/// Looks after one game server until `stop` becomes true. A lost connection is
/// opened again, for as long as it takes.
pub async fn run(
    shared: Arc<Shared>,
    server: config::Server,
    mut stop: watch::Receiver<bool>,
    restart: mpsc::Sender<()>,
) -> Result<()> {
    let settings = Settings {
        key: server.key.clone(),
        master_admins: shared.config.master_admins.clone(),
        members_only: server.access == Access::Members,
        join_servers: server.join_servers.iter().map(|s| (s.name.clone(), s.login.clone())).collect(),
        other_servers: server.other_servers.clone(),
        join_message: server.join_message.clone(),
        discord_invite: shared.config.discord.as_ref().map(|d| d.invite.clone()).unwrap_or_default(),
        discord_icon: shared.config.discord.as_ref().and_then(|d| d.icon.clone()),
        plain_name: server.plain_name.clone().unwrap_or_default(),
        names: server.names.clone(),
        name_minutes: server.name_minutes,
        comment: server.comment.clone(),
        hold_map: server.hold_map,
        chat_prefix: server.chat_prefix,
        time_limit: server.time_limit,
        extension: server.extension,
        weekly_track: server.weekly_track,
        open_servers: shared.config.open_servers(),
        settings_from: server.settings_from.clone(),
        settings_shared: shared.config.shares_settings(&server),
        weekly_prizes: server.weekly_prizes.clone().unwrap_or_default(),
        donations: server.donations,
        rpg: shared.config.tmrpg.read,
        ranking: server.ranking.filter(|_| shared.config.tmrpg.read),
        fill_ranks: shared.config.tmrpg.read && shared.config.tmrpg.fill_ranks,
        dedimania: server.dedimania.is_some(),
        send_rpg: server.sends_rpg(&shared.config.tmrpg),
        send_dedimania: server.dedimania.as_ref().is_some_and(|d| d.send),
        tell_dedimania: server.tells_players(),
        tmx_replays: shared.config.tmx_replays,
        rpg_replays: shared.config.tmrpg.read && shared.config.tmrpg.replays,
        fill_replays: shared.config.tmrpg.fill_replays,
        replay_clock: shared.replay_clock.clone(),
        vote_needs_finish: server.vote_needs_finish,
        share_karma: server.karma.is_some(),
        activity_days: shared.config.activity_days,
        keep_chat: shared.config.chat_days > 0,
        news: shared.config.discord.is_some(),
        section_limits: shared.config.sections.clone(),
        match_settings: server.match_settings.clone(),
        characters_file: Some(shared.config.database.with_file_name("characters.json")),
    };
    let (current_race, race_seen) = watch::channel(Race::default());
    let (inputs, mut answers) = mpsc::unbounded_channel();
    let (presence, told) = mpsc::unbounded_channel();
    let karma = server.karma.clone().map(|config| Arc::new(karma::Link::new(config)));
    let mut runner = Runner {
        step_started: watch_steps(server.key.clone()),
        session: Session::new(settings, shared.store.reader()?),
        screens: Screens::default(),
        joining: HashSet::new(),
        shared: shared.clone(),
        server: server.clone(),
        inputs: inputs.clone(),
        karma: karma.clone(),
        restart,
        current_race,
        presence,
        tracks: None,
        minute: Minute::default(),
        requests: 0,
        replies: HashMap::new(),
    };
    let teller = tokio::spawn(tell_dedimania(shared.clone(), server.clone(), told));
    let sender = tokio::spawn(deliver(shared, server.clone(), race_seen, karma, inputs));

    let not_live = |store: &Store| store.write(Write::NotLive { server: server.key.clone(), at: now() });
    not_live(&runner.shared.store);
    let mut pause = Duration::from_secs(1);
    let mut crowds = runner.shared.crowds.subscribe();
    while !*stop.borrow() {
        let started = Instant::now();
        let end = tokio::select! {
            end = runner.connection(&mut answers, &mut crowds) => end,
            _ = stop.wait_for(|&s| s) => break,
        };
        not_live(&runner.shared.store);
        // The others no longer lead there.
        runner.shared.crowds.send_if_modified(|crowds| crowds.remove(&server.key).is_some());
        runner.replies.clear();
        if let Err(e) = end {
            tracing::warn!(server = server.key, "{e:#}; trying again in {} s", pause.as_secs());
        }
        if started.elapsed() > Duration::from_secs(60) {
            pause = Duration::from_secs(1);
        }
        tokio::select! {
            () = sleep(pause) => {}
            _ = stop.wait_for(|&s| s) => break,
        }
        pause = (pause * 2).min(Duration::from_secs(30));
    }
    sender.abort();
    teller.abort();
    // Otherwise the chat stays silent until Warden is back.
    if runner.session.chat_is_routed()
        && let Err(e) = free_chat(&server).await
    {
        tracing::warn!(server = server.key, "the chat was not given back to the game server: {e:#}");
    }
    runner.session.handle(now(), Input::Stopping).into_iter().for_each(|action| match action {
        Action::Save(write) => runner.shared.store.write(write),
        Action::News(news) => runner.shared.discord.tell(Some(&server.key), now(), news),
        _ => {}
    });
    not_live(&runner.shared.store);
    Ok(())
}

/// The game server delivers the chat by itself again.
pub async fn free_chat(server: &config::Server) -> Result<()> {
    let free = async {
        let (client, _callbacks) = Client::connect(&server.address).await?;
        let login = vec![server.user.as_str().into(), server.password.0.as_str().into()];
        client.call("Authenticate", login).await?;
        client.call("ChatEnableManualRouting", vec![false.into(), true.into()]).await?;
        Ok(())
    };
    timeout(Duration::from_secs(3), free).await.context("no answer")?
}

/// Ends the program when one step takes this long: it would never end, and the
/// service manager starts Warden again.
const STUCK: u64 = 30;

/// Watches the steps from outside, on a thread that nothing else can hold up.
fn watch_steps(server: String) -> Arc<AtomicU64> {
    let started = Arc::new(AtomicU64::new(0));
    let watched = Arc::downgrade(&started);
    std::thread::spawn(move || {
        while let Some(started) = watched.upgrade() {
            let start = started.load(Ordering::Relaxed);
            if start > 0 && (now() as u64).saturating_sub(start) > STUCK && started.load(Ordering::Relaxed) == start {
                eprintln!("{server}: one step takes more than {STUCK} s, Warden ends");
                std::process::abort();
            }
            drop(started);
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    started
}

struct Runner {
    /// When the step being done began, or 0.
    step_started: Arc<AtomicU64>,
    session: Session,
    screens: Screens,
    /// Players whose details are being read.
    joining: HashSet<String>,
    shared: Arc<Shared>,
    server: config::Server,
    inputs: mpsc::UnboundedSender<Input>,
    karma: Option<Arc<karma::Link>>,
    restart: mpsc::Sender<()>,
    current_race: watch::Sender<Race>,
    /// For Dedimania.
    presence: mpsc::UnboundedSender<Presence>,
    /// Tracks folder of the game server, when it is on this machine.
    tracks: Option<PathBuf>,
    minute: Minute,
    /// Of the dashboard, numbered from the start of Warden.
    requests: u64,
    replies: HashMap<u64, oneshot::Sender<Reply>>,
}

/// What happened since the last summary in the log.
#[derive(Default)]
struct Minute {
    inputs: usize,
    calls: usize,
    pages: usize,
    /// Of the pages, in bytes.
    size: usize,
    /// Longest time between the arrival of an event and its handling.
    wait: Duration,
    /// Longest handling.
    step: Duration,
}

impl Runner {
    /// One connection, from the first call until it is lost.
    async fn connection(
        &mut self,
        answers: &mut mpsc::UnboundedReceiver<Input>,
        crowds: &mut watch::Receiver<Crowds>,
    ) -> Result<()> {
        let (client, mut callbacks) =
            Client::connect(&self.server.address).await.context("the game server cannot be reached")?;
        let started = self.start(&client).await.context("the game server did not accept Warden")?;
        tracing::info!(server = self.server.key, "connected to the game server");
        // Answers meant for the previous connection no longer matter.
        while answers.try_recv().is_ok() {}
        self.joining.clear();
        self.screens.forget_all();
        self.apply(&client, started);
        crowds.mark_changed();
        let mut desk = self.shared.desks.open(&self.server.key);

        let mut second = Box::pin(sleep(to_next_second()));
        let mut minute = interval(Duration::from_secs(60));
        minute.tick().await;
        let mut dedimania = interval(DEDIMANIA_UPDATE);
        dedimania.tick().await;
        loop {
            let input = tokio::select! {
                biased;
                // Before the rest, for the clock of the players.
                () = &mut second => {
                    second.set(sleep(to_next_second()));
                    Input::Tick
                }
                callback = callbacks.recv() => match callback {
                    Some(callback) => {
                        self.session.set_clock(milliseconds() - callback.received.elapsed().as_millis() as i64);
                        match self.receive(&client, callback) {
                            Some(input) => input,
                            None => continue,
                        }
                    }
                    None => bail!("connection to the game server lost"),
                },
                Some(input) = answers.recv() => {
                    if let Input::Joined(player) = &input
                        && !self.joining.remove(&player.login)
                    {
                        // They left before we knew who they were.
                        continue;
                    }
                    input
                }
                Some(request) = desk.recv() => {
                    self.requests += 1;
                    self.replies.insert(self.requests, request.reply);
                    let (id, by, command) = (self.requests, request.by, request.command);
                    match request.origin {
                        Origin::Dashboard => Input::Dashboard { id, by, command },
                        Origin::Discord => Input::Discord { id, by, command },
                        Origin::Member => Input::Member { id, name: by, words: command },
                    }
                }
                Ok(()) = crowds.changed() => Input::Others(crowds.borrow_and_update().clone()),
                _ = minute.tick() => {
                    self.sum_up();
                    continue;
                }
                _ = dedimania.tick() => {
                    self.update_dedimania(&client);
                    continue;
                }
            };
            self.apply(&client, input);
        }
    }

    /// Logs in, sets what Warden relies on, and reads the current state.
    async fn start(&mut self, client: &Client) -> Result<Input> {
        client
            .call("Authenticate", vec![self.server.user.as_str().into(), self.server.password.0.as_str().into()])
            .await
            .context("wrong user or password")?;
        client.call("EnableCallbacks", vec![true.into()]).await?;
        let wait = async {
            // 3 to 5: a map is loaded.
            while !(3..=5).contains(&client.call("GetStatus", vec![]).await?.get("Code").int()) {
                sleep(Duration::from_secs(1)).await;
            }
            Ok::<_, RpcError>(())
        };
        timeout(Duration::from_secs(120), wait).await.context("the game server is not ready")??;

        // No time limit, and no vote of the game itself: Warden has its own.
        for (method, value) in [
            ("SetTimeAttackLimit", Value::Int(0)),
            ("SetCallVoteTimeOut", Value::Int(0)),
            ("SetDisableRespawn", Value::Bool(false)),
        ] {
            if let Err(e) = client.call(method, vec![value]).await {
                tracing::warn!("{method}: {e}");
            }
        }
        let _ = client.call("SendHideManialinkPage", vec![]).await;

        let tracks = client.call("GetTracksDirectory", vec![]).await?;
        self.tracks = Some(PathBuf::from(tracks.str())).filter(|p| p.is_absolute() && p.is_dir());
        let map = MapInfo::from_value(&client.call("GetCurrentChallengeInfo", vec![]).await?);
        let maps = map_list(client).await?;
        let ranking = ServerTime::list(&client.call("GetCurrentRanking", vec![300.into(), 0.into()]).await?);
        let mut players = Vec::new();
        for entry in player_list(client).await? {
            match client.call("GetDetailedPlayerInfo", vec![entry.login.as_str().into()]).await {
                Ok(details) => {
                    // Only the list tells whom a spectator watches.
                    let PlayerInfo { spectator, watching, locked, .. } = entry;
                    players.push(PlayerInfo { spectator, watching, locked, ..PlayerInfo::from_detailed(&details) });
                }
                Err(RpcError::Fault { .. }) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(Input::Started { map, maps, players, ranking })
    }

    fn receive(&mut self, client: &Client, callback: Callback) -> Option<Input> {
        let wait = callback.received.elapsed();
        self.minute.wait = self.minute.wait.max(wait);
        if wait >= SLOW_STEP {
            tracing::warn!("slow: {} waited {} ms", callback.method, wait.as_millis());
        }
        self.read(client, callback)
    }

    fn sum_up(&mut self) {
        let m = std::mem::take(&mut self.minute);
        tracing::debug!(
            server = self.server.key,
            "last minute: {} events, {} calls, {} panels ({} KB), longest wait {:.1} ms, longest step {:.1} ms",
            m.inputs,
            m.calls,
            m.pages,
            m.size / 1024,
            m.wait.as_secs_f64() * 1000.0,
            m.step.as_secs_f64() * 1000.0,
        );
    }

    /// Turns a callback into an input. A new player's details are read first.
    fn read(&mut self, client: &Client, callback: Callback) -> Option<Input> {
        let p = |i: usize| callback.params.get(i).cloned().unwrap_or(Value::Array(Vec::new()));
        let login = |i: usize| p(i).str().to_owned();
        let time = |i: usize| u32::try_from(p(i).int()).unwrap_or(0);
        Some(match callback.method.strip_prefix("TrackMania.")? {
            "PlayerConnect" => {
                let login = login(0);
                self.joining.insert(login.clone());
                let details = client.send(&Call::new("GetDetailedPlayerInfo", vec![login.as_str().into()]));
                self.answer(async move {
                    match details.await {
                        Ok(Ok(v)) => Some(Input::Joined(PlayerInfo::from_detailed(&v))),
                        _ => None,
                    }
                });
                return None;
            }
            "PlayerDisconnect" => {
                self.joining.remove(&login(0));
                Input::Left { login: login(0) }
            }
            // Messages of the server itself come with player number 0.
            "PlayerChat" if p(0).int() != 0 => Input::Chat { login: login(1), text: p(2).str().to_owned() },
            "PlayerManialinkPageAnswer" => Input::Answer { login: login(1), answer: p(2).int() },
            "PlayerCheckpoint" => {
                Input::Checkpoint { login: login(1), time: time(2), index: usize::try_from(p(4).int()).ok()? }
            }
            // Number 0 marks results that are not from a player.
            "PlayerFinish" if p(0).int() != 0 => Input::Finish { login: login(1), time: time(2) },
            "BeginChallenge" => Input::MapBegan(MapInfo::from_value(&p(0))),
            "EndChallenge" => Input::MapEnded,
            // 4 is the race itself; the others are steps of a map change.
            "StatusChanged" => Input::Racing(p(0).int() == 4),
            "PlayerInfoChanged" => {
                let info = p(0);
                let (spectator, watching) = spectator_status(info.get("SpectatorStatus").int());
                Input::Changed {
                    login: info.get("Login").str().to_owned(),
                    nickname: info.get("NickName").str().to_owned(),
                    spectator,
                    watching,
                }
            }
            _ => return None,
        })
    }

    /// Runs something slow, whose result comes back as an input.
    fn answer(&self, work: impl Future<Output = Option<Input>> + Send + 'static) {
        let inputs = self.inputs.clone();
        tokio::spawn(async move {
            if let Some(input) = work.await {
                let _ = inputs.send(input);
            }
        });
    }

    fn apply(&mut self, client: &Client, input: Input) {
        match &input {
            Input::Started { map, .. } => {
                self.current_race.send_if_modified(|race| race.found(&map.uid));
            }
            Input::MapBegan(map) => {
                self.current_race.send_replace(Race { uid: map.uid.clone(), began: now() });
            }
            _ => {}
        }
        let (start, tick, what) = (Instant::now(), matches!(input, Input::Tick), input.describe());
        let mut calls = Vec::new();
        self.step_started.store(now() as u64, Ordering::Relaxed);
        let mut read_maps = false;
        for action in self.session.handle(now(), input) {
            match action {
                Action::ReadMapList => read_maps = true,
                action => self.carry_out(client, action, &mut calls),
            }
        }
        self.step_started.store(0, Ordering::Relaxed);
        let (step, count) = (start.elapsed(), calls.len());
        self.minute.inputs += usize::from(!tick);
        self.minute.calls += count;
        self.minute.step = self.minute.step.max(step);
        if step >= SLOW_STEP {
            tracing::warn!("slow: {what} took {} ms", step.as_millis());
        } else if !tick || count > 0 {
            tracing::debug!("{what}: {count} calls in {:.1} ms", step.as_secs_f64() * 1000.0);
        }
        let mut sent = Vec::new();
        while !calls.is_empty() {
            let rest = calls.split_off(calls.len().min(BATCH));
            sent.push(send(client, std::mem::replace(&mut calls, rest)));
        }
        if read_maps {
            let client = client.clone();
            self.answer(async move {
                // A track being removed would still be in the list.
                for answered in sent {
                    let _ = answered.await;
                }
                match map_list(&client).await {
                    Ok(maps) => Some(Input::MapList(maps)),
                    Err(e) => {
                        tracing::warn!("the list of tracks was not read: {e:#}");
                        None
                    }
                }
            });
        }
    }

    fn note_page(&mut self, login: &str, slot: Slot, size: usize) {
        self.minute.pages += 1;
        self.minute.size += size;
        tracing::trace!("panel {slot:?} of {login}: {size} bytes");
    }

    fn carry_out(&mut self, client: &Client, action: Action, calls: &mut Vec<Call>) {
        match action {
            Action::Chat { to: None, text } => calls.push(Call::new("ChatSendServerMessage", vec![text.into()])),
            Action::Chat { to: Some(login), text } => {
                calls.push(Call::new("ChatSendServerMessageToLogin", vec![text.into(), login.into()]));
            }
            Action::Show { to, theme, place, view } => {
                if let Some(page) = self.screens.show(&to, &theme, place, &view) {
                    self.note_page(&to, view.slot(), page.len());
                    calls.push(display(to, page));
                }
            }
            Action::Hide { to, slot } => {
                if let Some(page) = self.screens.hide(&to, slot) {
                    self.note_page(&to, slot, page.len());
                    calls.push(display(to, page));
                }
            }
            Action::Redraw { login } => {
                calls.extend(self.screens.all(&login).into_iter().map(|page| display(login.clone(), page)));
            }
            Action::ForgetScreen { login } => self.screens.forget(&login),
            Action::SweepScreen { login } => {
                let page = self.screens.sweep(&login);
                calls.push(display(login, page));
            }
            Action::Call(call) => calls.push(call),
            Action::TellDedimania(news) => news.into_iter().for_each(|p| drop(self.presence.send(p))),
            Action::ReadMap => {
                let client = client.clone();
                self.answer(async move {
                    // The number of checkpoints comes once the map is loaded.
                    for _ in 0..30 {
                        let info = client.call("GetCurrentChallengeInfo", vec![]).await.ok()?;
                        let map = MapInfo::from_value(&info);
                        if map.checkpoints.is_some() {
                            return Some(Input::Map(map));
                        }
                        sleep(Duration::from_secs(1)).await;
                    }
                    None
                });
            }
            // See `apply`: it waits for the calls made with it.
            Action::ReadMapList => {}
            Action::ReadNextMap { login } => {
                let client = client.clone();
                self.answer(async move {
                    let next = client.call("GetNextChallengeInfo", vec![]).await;
                    let result = next.map(|map| MapInfo::from_value(&map)).map_err(|e| e.to_string());
                    Some(Input::NextMap { login, result })
                });
            }
            Action::ReadMaps { files } => {
                let client = client.clone();
                self.answer(async move {
                    let mut maps = Vec::new();
                    for file in files {
                        match client.call("GetChallengeInfo", vec![file.as_str().into()]).await {
                            Ok(map) => maps.push(MapInfo::from_value(&map)),
                            Err(e) => tracing::warn!("GetChallengeInfo {file}: {e}"),
                        }
                        // The game server has players to serve first.
                        sleep(Duration::from_millis(50)).await;
                    }
                    Some(Input::Maps(maps))
                });
            }
            Action::ReadRanking => {
                let reply = client.send(&Call::new("GetCurrentRanking", vec![300.into(), 0.into()]));
                self.answer(async move { Some(Input::Ranking(ServerTime::list(&reply.await.ok()?.ok()?))) });
            }
            Action::ReadGates { uid, file } => {
                let track = self.tracks.as_ref().map(|t| t.join(&file));
                self.answer(async move {
                    let read = move || {
                        let track = track.context("the game server is on another machine")?;
                        gbx::gates(&std::fs::read(track)?)
                    };
                    let gates = tokio::task::spawn_blocking(read).await.ok()?.map_err(|e| format!("{e:#}"));
                    Some(Input::Gates { uid, gates })
                });
            }
            Action::ReadPaths { uid, gates, paths, ended } => {
                let (client, tracks) = (client.clone(), self.tracks.clone());
                self.answer(async move {
                    let (took, read) = match tracks {
                        Some(tracks) => read_paths(&client, &tracks, gates, paths.clone()).await,
                        None => (0, Err(anyhow!("the game server is on another machine"))),
                    };
                    let (places, full) = match read {
                        Ok((places, full)) => (Ok(places), full),
                        Err(e) => (Err(format!("{e:#}")), vec![]),
                    };
                    Some(Input::Paths { uid, paths, ended, took, places, full })
                });
            }
            Action::ReadRun { uid, gates, path } => {
                let (client, tracks) = (client.clone(), self.tracks.clone());
                self.answer(async move {
                    let (took, places) = match tracks {
                        Some(tracks) => read_run(&client, &tracks, &uid, gates, path.clone()).await,
                        None => (0, Err(anyhow!("the game server is on another machine"))),
                    };
                    Some(Input::Run { uid, path, took, places: places.map_err(|e| format!("{e:#}")) })
                });
            }
            Action::ReadFacts(limits) => {
                let shared = self.shared.clone();
                self.answer(async move {
                    let read = move || Ok::<_, anyhow::Error>(shared.store.reader()?.facts(now(), &limits));
                    let start = Instant::now();
                    match tokio::task::spawn_blocking(read).await {
                        Ok(Ok(facts)) => {
                            tracing::debug!("read the statistics in {} ms", start.elapsed().as_millis());
                            Some(Input::Facts(Arc::new(facts)))
                        }
                        Ok(Err(e)) => {
                            tracing::error!("could not read the statistics: {e:#}");
                            None
                        }
                        Err(e) => {
                            tracing::error!("could not read the statistics: {e}");
                            None
                        }
                    }
                });
            }
            Action::LoadKarma { map, players } => {
                let Some(link) = self.karma.clone() else { return };
                let (shared, client) = (self.shared.clone(), client.clone());
                self.answer(async move {
                    let uid = map.uid.clone();
                    let result = async {
                        if !link.is_introduced().await {
                            let identity = identity(&client).await.map_err(|e| e.to_string())?;
                            link.introduce(identity).await;
                        }
                        timed("reading ManiaKarma".into(), link.read(&shared.http, &map, &players)).await.map_err(|e| {
                            match e {
                                Failure::Retry(e) | Failure::Refused(e) | Failure::Final(e) => e,
                            }
                        })
                    };
                    Some(Input::GlobalKarma { uid, result: result.await })
                });
            }
            Action::LoadRemote { remote, map } => {
                let (shared, server, client) = (self.shared.clone(), self.server.clone(), client.clone());
                self.answer(async move {
                    let uid = map.uid.clone();
                    let result = timed(
                        format!("reading {} records", remote.name()),
                        load_remote(&shared, &server, &client, remote, &map),
                    )
                    .await
                    .map_err(|e| format!("{e:#}"));
                    Some(Input::RemoteRecords { remote, uid, result })
                });
            }
            Action::ReadRanks(map) => {
                if !self.shared.ranks_read.lock().unwrap().insert(map.uid.clone()) {
                    tracing::debug!("the RPG ranks of {} are read for another server", map.uid);
                    return;
                }
                let shared = self.shared.clone();
                self.answer(async move {
                    let reading = tmrpg::records(&shared, &map.uid);
                    let result = timed("reading RPG ranks".into(), reading).await.map_err(|e| format!("{e:#}"));
                    if result.is_err() {
                        shared.ranks_read.lock().unwrap().remove(&map.uid);
                    }
                    Some(Input::RemoteRecords { remote: Remote::Rpg, uid: map.uid, result })
                });
            }
            Action::ListReplays { uid } => {
                let shared = self.shared.clone();
                self.answer(async move {
                    let result = timed("asking TMX for the map".into(), tmx::map(&shared, &uid)).await;
                    Some(Input::Replays { uid, result: result.map_err(|e| format!("{e:#}")) })
                });
            }
            Action::ReadServer => {
                let client = client.clone();
                self.answer(async move {
                    // Only what is needed: the answer holds the passwords too.
                    let mode = client.call("GetGameMode", vec![]).await.map(|m| Mode::from_number(m.int()));
                    let system = client.call("GetSystemInfo", vec![]).await;
                    match client.call("GetServerOptions", vec![]).await {
                        Ok(options) => Some(Input::Server(ServerDetails {
                            login: system.map(|s| s.get("ServerLogin").str().to_owned()).unwrap_or_default(),
                            name: options.get("Name").str().to_owned(),
                            max_players: options.get("CurrentMaxPlayers").int(),
                            max_spectators: options.get("CurrentMaxSpectators").int(),
                            mode: mode.unwrap_or_default(),
                        })),
                        Err(e) => {
                            tracing::warn!("GetServerOptions: {e}");
                            None
                        }
                    }
                });
            }
            Action::ReadReplay { uid, login, time, ids, gates } => {
                let shared = self.shared.clone();
                self.answer(async move {
                    let result =
                        timed("reading TMX replays".into(), replay_times(&shared, &uid, &login, time, ids, gates))
                            .await;
                    Some(Input::ReplayTimes { uid, login, time, result: result.map_err(|e| format!("{e:#}")) })
                });
            }
            Action::ReadRpgReplay { uid, login, time, from, gates } => {
                let shared = self.shared.clone();
                self.answer(async move {
                    let read = tmrpg::checkpoints(&shared, &uid, &login, time, from, gates);
                    let result = timed("reading a replay of tmrpg.com".into(), read).await;
                    Some(Input::RpgReplay { uid, login, time, result: result.map_err(|e| format!("{e:#}")) })
                });
            }
            Action::LoadRounds(map) => {
                let Some(account) = self.server.dedimania.clone() else { return };
                let (shared, client) = (self.shared.clone(), client.clone());
                self.answer(async move {
                    let read = async {
                        let info = server_info(&client).await?;
                        let read = dedimania::rounds_records(&shared.http, &account, &map, &info).await;
                        read.map_err(failed)
                    };
                    let result = timed("reading the Rounds records of Dedimania".into(), read).await;
                    Some(Input::RoundsRecords { uid: map.uid, result: result.map_err(|e| format!("{e:#}")) })
                });
            }
            Action::AddFromTmx { by, id, confirmed } => {
                let (shared, client, tracks) = (self.shared.clone(), client.clone(), self.tracks.clone());
                self.answer(async move {
                    let result = timed(
                        "adding a TMX map".into(),
                        add_from_tmx(&shared, &client, tracks.as_deref(), id, confirmed),
                    )
                    .await;
                    if let Err(e) = &result {
                        tracing::warn!("map {id} of TMX was not added: {e:#}");
                    }
                    Some(Input::TmxMap { by, id, result: result.map_err(|e| tmx::explain(&e)) })
                });
            }
            Action::SendReplay { uid, login, time } => self.save_replay(client, uid, login, time),
            Action::Save(write) => self.shared.store.write(write),
            Action::News(news) => self.shared.discord.tell(Some(&self.server.key), now(), news),
            Action::ReadCoppers => {
                let client = client.clone();
                self.answer(async move {
                    let coppers = client.call("GetServerCoppers", vec![]).await;
                    Some(Input::Coppers(coppers.map(|n| n.int()).map_err(|e| e.to_string())))
                });
            }
            Action::Pay { prize, label } => {
                let (client, store, server) = (client.clone(), self.shared.store.clone(), self.server.key.clone());
                self.answer(async move {
                    let (week, place) = (prize.week, prize.place);
                    tracing::info!("paying {} coppers for week {week}, place {place}", prize.coppers);
                    let sent =
                        move |db: &Reader| db.prize_state(&server, week, place).is_some_and(|state| state == "sent");
                    let result = pay(&client, store, sent, &prize.login, prize.coppers, &label).await;
                    tracing::info!("prize of week {}, place {}: {result:?}", prize.week, prize.place);
                    Some(Input::Prize { prize, result })
                });
            }
            Action::PayPlayer { payment, label } => {
                let (client, store, server) = (client.clone(), self.shared.store.clone(), self.server.key.clone());
                self.answer(async move {
                    let Order { login, coppers, .. } = payment.order.clone();
                    tracing::info!("paying {coppers} coppers to {login}");
                    let saved = payment.saved();
                    let sent = move |db: &Reader| db.setting(&server, PAYMENT).is_some_and(|value| value == saved);
                    let result = pay(&client, store, sent, &login, coppers, &label).await;
                    tracing::info!("payment of {coppers} coppers to {login}: {result:?}");
                    Some(Input::Payment { payment, result })
                });
            }
            Action::AskCoppers { login, coppers, label } => {
                let (client, store, server) = (client.clone(), self.shared.store.clone(), self.server.key.clone());
                self.answer(async move {
                    let asked = i32::try_from(coppers).unwrap_or(0);
                    let to_the_server = "".into();
                    let bill = vec![login.as_str().into(), asked.into(), label.as_str().into(), to_the_server];
                    let (bill, result) = match client.call("SendBill", bill).await {
                        Ok(id) => {
                            let bill = Bill { id: id.int(), login: login.clone(), coppers, at: now() };
                            store.write(Write::Bill { server, bill: bill.clone() });
                            (Some(bill.id), bill_ended(&client, &bill).await)
                        }
                        Err(RpcError::Fault { message, .. }) => (None, BillResult::Failed(message)),
                        Err(e) => (None, BillResult::Unknown(e.to_string())),
                    };
                    tracing::info!("{coppers} coppers from {login}: {result:?}");
                    Some(Input::Donation { bill, login, coppers, result })
                });
            }
            Action::WatchBill(bill) => {
                let client = client.clone();
                self.answer(async move {
                    let result = match client.call("GetNetworkStats", vec![]).await {
                        // The number may be the one of somebody else now.
                        Ok(stats) if bill.at < now() - stats.get("Uptime").int() => {
                            BillResult::Unknown("the game server restarted".into())
                        }
                        Ok(_) => bill_ended(&client, &bill).await,
                        Err(e) => BillResult::Unknown(e.to_string()),
                    };
                    let Bill { id, login, coppers, .. } = bill;
                    tracing::info!("{coppers} coppers from {login}, asked before: {result:?}");
                    Some(Input::Donation { bill: Some(id), login, coppers, result })
                });
            }
            Action::TellOthers(crowd) => {
                self.shared.crowds.send_modify(|crowds| _ = crowds.insert(self.server.key.clone(), crowd));
            }
            Action::ReadPages { game, logins } => {
                logins.into_iter().for_each(|login| self.shared.want_page(game, login));
            }
            Action::Restart => {
                let _ = self.restart.try_send(());
            }
            Action::Reply { id, reply } => {
                let (to, store) = (self.replies.remove(&id), self.shared.store.clone());
                // The page is read again right after the answer: it must show what changed.
                tokio::task::spawn_blocking(move || {
                    store.flush();
                    if let Some(to) = to {
                        let _ = to.send(reply);
                    }
                });
            }
        }
    }

    /// Asks the game server for the replay at once, then queues it for
    /// tmrpg.com when the file is complete.
    fn save_replay(&self, client: &Client, uid: String, login: String, time: u32) {
        if !self.server.sends_rpg(&self.shared.config.tmrpg) {
            return;
        }
        let Some(tracks) = &self.tracks else {
            tracing::warn!("replays cannot be sent: the game server is on another machine");
            return;
        };
        let name = format!("{REPLAYS}/{}", replay_name(&uid, &login, time));
        let file = tracks.join("Replays").join(&name);
        let start = Instant::now();
        let reply = client.send(&Call::new("SaveBestGhostsReplay", vec![login.as_str().into(), name.as_str().into()]));
        let (store, key) = (self.shared.store.clone(), self.server.key.clone());
        let (client, tracks) = (client.clone(), tracks.clone());
        tokio::spawn(async move {
            let reply = reply.await;
            // The game server may do nothing else meanwhile, as when it saves the ways of the cars.
            tracing::info!("{key}: the replay of a run of {time} ms was asked in {} ms", start.elapsed().as_millis());
            let run = tmrpg::Delivery { file, uid, login, time };
            let mut saved = match reply {
                Ok(Ok(_)) if wait_for_file(&run.file).await => Ok(()),
                Ok(Err(e)) => Err(e.to_string()),
                _ => Err("no file".to_owned()),
            };
            // "No new replay": the game server may not be done with a run that just ended.
            for wait in SAVE_AGAIN {
                let Err(e) = &saved else { break };
                tracing::warn!("{key}: the replay of a run of {time} ms was not saved, it is asked again: {e}");
                sleep(wait).await;
                saved = save_again(&client, &name, &run).await;
            }
            if let Err(e) = saved {
                tracing::error!("the replay of {} was not saved: {e}", run.login);
                return;
            }
            complete_times(&client, &tracks, &run).await;
            store.write(Write::Deliver {
                server: key,
                service: Remote::Rpg.key().into(),
                subject: format!("{}/{}", run.uid, run.login),
                payload: serde_json::to_string(&run).unwrap_or_default(),
                at: now(),
            });
        });
    }

    fn update_dedimania(&self, client: &Client) {
        let Some(account) = self.server.dedimania.clone().filter(|d| d.send) else { return };
        let (shared, client) = (self.shared.clone(), client.clone());
        tokio::spawn(async move {
            let Ok(info) = server_info(&client).await else { return };
            if !info.players.is_empty()
                && let Err(Failure::Retry(e) | Failure::Refused(e) | Failure::Final(e)) =
                    dedimania::update(&shared.http, &account, &info).await
            {
                tracing::warn!("Dedimania update failed: {e}");
            }
        });
    }
}

fn display(login: String, page: String) -> Call {
    Call::new("SendDisplayManialinkPageToLogin", vec![login.into(), page.into(), 0.into(), false.into()])
}

/// Sends calls in one request. Only errors are looked at, later: the task ends
/// once the game server has answered.
fn send(client: &Client, calls: Vec<Call>) -> tokio::task::JoinHandle<()> {
    // Which player and which panel, so that an error of the game tells what to look at.
    let name = |c: &Call| {
        let id = |page: &str| page.split('"').nth(1).unwrap_or("?").to_owned();
        match (c.method.as_str(), &c.params[..]) {
            ("SendDisplayManialinkPageToLogin", [to, page, ..]) => format!("panel {} of {}", id(page.str()), to.str()),
            (method, _) => method.to_owned(),
        }
    };
    let names: Vec<String> = calls.iter().map(name).collect();
    let start = Instant::now();
    let list = calls.into_iter().map(Call::into_value).collect::<Vec<_>>();
    let reply = client.send(&Call::new("system.multicall", vec![Value::Array(list)]));
    tokio::spawn(async move {
        match reply.await {
            Ok(Ok(reply)) => {
                took(&names.join(", "), start.into(), SLOW_CALL);
                for (name, result) in names.iter().zip(crate::rpc::client::split_multicall(&reply)) {
                    if let Err(e) = result {
                        // Usual when a player just left.
                        tracing::warn!("{name}: {e}");
                    }
                }
            }
            Ok(Err(e)) => tracing::warn!("{}: {e}", names.join(", ")),
            Err(_) => {}
        }
    })
}

/// The list comes in parts, and may change between two of them. Each part
/// starts with the last track of the one before: when it is another track, the
/// list has moved and is read again.
async fn map_list(client: &Client) -> Result<Vec<MapInfo>> {
    for _ in 0..MAP_LIST_TRIES {
        let mut maps: Vec<MapInfo> = Vec::new();
        loop {
            let start = maps.len().saturating_sub(1);
            let part = match client.call("GetChallengeList", vec![MAPS_READ.into(), (start as i32).into()]).await {
                Ok(part) => part,
                // The list may have become shorter than that.
                Err(RpcError::Fault { .. }) if start > 0 => break,
                Err(e) => return Err(e.into()),
            };
            let part: Vec<MapInfo> = part.items().iter().map(MapInfo::from_value).collect();
            let count = part.len();
            let last = maps.pop();
            if last.is_some_and(|last| part.first().is_none_or(|first| first.uid != last.uid)) {
                break;
            }
            maps.extend(part);
            if count < MAPS_READ as usize {
                return Ok(maps);
            }
        }
        tracing::info!("the list of tracks changed while it was read: reading it again");
    }
    anyhow::bail!("it kept changing")
}

async fn player_list(client: &Client) -> Result<Vec<PlayerInfo>> {
    let list = client.call("GetPlayerList", vec![300.into(), 0.into(), 1.into()]).await?;
    Ok(list
        .items()
        .iter()
        // The server lists itself too, marked in the flags.
        .filter(|p| p.get("Flags").int() / 100_000 % 10 == 0)
        .map(|p| {
            let (spectator, watching) = spectator_status(p.get("SpectatorStatus").int());
            PlayerInfo {
                login: p.get("Login").str().to_owned(),
                nickname: p.get("NickName").str().to_owned(),
                zone: String::new(),
                ladder: p.get("LadderRanking").int(),
                united: false,
                spectator,
                id: p.get("PlayerId").int(),
                watching,
                locked: p.get("Flags").int() % 10 == 1,
            }
        })
        .collect())
}

/// Coppers that left cannot come back, so anything unclear counts as sent.
/// So nothing is asked before the database says that it was `sent`.
async fn pay(
    client: &Client,
    store: Store,
    sent: impl FnOnce(&Reader) -> bool + Send + 'static,
    login: &str,
    coppers: u32,
    label: &str,
) -> BillResult {
    let saved =
        tokio::task::spawn_blocking(move || store.flush_for_good().is_ok() && store.reader().is_ok_and(|db| sent(&db)));
    if !saved.await.unwrap_or(false) {
        return BillResult::Failed(NOT_SAVED.into());
    }
    let coppers = i32::try_from(coppers).unwrap_or(0);
    bill_paid(client, "Pay", vec![login.into(), coppers.into(), label.into()]).await
}

/// Waits for the answer of a player who was asked for coppers. Nothing leaves
/// the account of the server here, so an error is a failure.
async fn bill_ended(client: &Client, bill: &Bill) -> BillResult {
    let id = i32::try_from(bill.id).unwrap_or(0);
    loop {
        match client.call("GetBillState", vec![id.into()]).await {
            Ok(state) => match state.get("StateName").str() {
                "Payed" => return BillResult::Paid,
                "Refused" => return BillResult::Failed(REFUSED.into()),
                "Error" => return BillResult::Failed("error".into()),
                _ => {}
            },
            Err(RpcError::Fault { .. }) => {}
            Err(e) => return BillResult::Unknown(e.to_string()),
        }
        let age = now() - bill.at;
        if age > BILL_LIFE {
            return BillResult::Unknown("no answer".into());
        }
        // The window of the game stays open: they may still say yes.
        sleep(Duration::from_secs(if age < 300 { 2 } else { 60 })).await;
    }
}

/// Starts a transaction and waits for its end, up to five minutes.
async fn bill_paid(client: &Client, method: &str, arguments: Vec<Value>) -> BillResult {
    let bill = match client.call(method, arguments).await {
        Ok(bill) => bill,
        // The game server refused it.
        Err(RpcError::Fault { code, message }) if code != 0 => return BillResult::Failed(message),
        Err(e) => return BillResult::Unknown(e.to_string()),
    };
    for _ in 0..150 {
        sleep(Duration::from_secs(2)).await;
        match client.call("GetBillState", vec![bill.clone()]).await {
            Ok(state) => match state.get("StateName").str() {
                "Payed" => return BillResult::Paid,
                "Refused" => return BillResult::Failed(REFUSED.into()),
                "Error" => return BillResult::Unknown("error".into()),
                _ => {}
            },
            Err(RpcError::Fault { .. }) => {}
            Err(e) => return BillResult::Unknown(e.to_string()),
        }
    }
    BillResult::Unknown("no answer after 5 minutes".into())
}

async fn identity(client: &Client) -> Result<karma::Identity> {
    let login = client.call("GetSystemInfo", vec![]).await?.get("ServerLogin").str().to_owned();
    anyhow::ensure!(!login.is_empty(), "the game server has no login");
    // The zone is a detail, the service can do without.
    let details = client.call("GetDetailedPlayerInfo", vec![login.as_str().into()]).await;
    let path = details.map(|d| d.get("Path").str().to_owned()).unwrap_or_default();
    let name = client.call("GetServerName", vec![]).await?.str().to_owned();
    let zone = path.strip_prefix("World|").unwrap_or(&path).to_owned();
    Ok(karma::Identity { login, name, zone })
}

async fn server_info(client: &Client) -> Result<dedimania::ServerInfo> {
    let options = client.call("GetServerOptions", vec![]).await?;
    let next = client.call("GetNextChallengeInfo", vec![]).await?;
    let number = |key: &str| options.get(key).int() as i32;
    Ok(dedimania::ServerInfo {
        name: options.get("Name").str().to_owned(),
        comment: options.get("Comment").str().to_owned(),
        private: !options.get("Password").str().is_empty(),
        max_players: number("CurrentMaxPlayers"),
        max_spectators: number("CurrentMaxSpectators"),
        ladder_mode: number("CurrentLadderMode"),
        next_uid: next.get("UId").str().to_owned(),
        players: player_list(client).await?,
    })
}

fn failed(failure: Failure) -> anyhow::Error {
    let (Failure::Retry(e) | Failure::Refused(e) | Failure::Final(e)) = failure;
    anyhow::anyhow!(e)
}

async fn load_remote(
    shared: &Shared,
    server: &config::Server,
    client: &Client,
    remote: Remote,
    map: &MapInfo,
) -> Result<Option<RemoteRecords>> {
    match remote {
        Remote::Rpg => tmrpg::records(shared, &map.uid).await,
        Remote::Dedimania => {
            let account = server.dedimania.as_ref().context("not configured")?;
            let info = server_info(client).await?;
            dedimania::records(&shared.http, account, map, &info).await.map(Some).map_err(failed)
        }
    }
}

/// Checkpoints of this very run. Only the file tells for sure who drove it.
/// The runs of these replays that are on this map with this time, up to the one of this player.
async fn replay_times(
    shared: &Shared,
    uid: &str,
    login: &str,
    time: u32,
    ids: Vec<i64>,
    gates: Option<Arc<Vec<Gate>>>,
) -> Result<Vec<TmxRun>> {
    let mut runs = Vec::new();
    for id in ids {
        let file = match tmx::replay(shared, id).await {
            Err(e) if e.is::<tmx::Refused>() => {
                tracing::info!("replay {id} of TMX: {e}");
                continue;
            }
            file => file?,
        };
        let gates = gates.clone();
        let read = move || {
            let run = replay::read(&file)?;
            let order = gates.map(|g| replay::order(&file, &run, &g)).unwrap_or_default();
            anyhow::Ok((run, order))
        };
        match tokio::task::spawn_blocking(read).await? {
            Ok((r, gates)) => {
                let count = r.checkpoints.len();
                tracing::info!("replay {id} of TMX: {} in {} on {}, {count} checkpoints", r.login, r.time, r.uid);
                if r.uid == uid && r.time == time {
                    let found = r.login.eq_ignore_ascii_case(login);
                    runs.push(TmxRun { id, login: r.login, checkpoints: r.checkpoints, gates });
                    if found {
                        break;
                    }
                }
            }
            Err(e) => tracing::warn!("replay {id} of TMX cannot be read: {e:#}"),
        }
        sleep(tmx::PAUSE).await;
    }
    Ok(runs)
}

async fn add_from_tmx(
    shared: &Shared,
    client: &Client,
    tracks: Option<&Path>,
    id: i64,
    confirmed: bool,
) -> Result<TmxResult> {
    let (mut map, bytes) = tmx::download(shared, id).await?;
    if !confirmed && shared.config.tmrpg.read {
        let known = tmrpg::records(shared, &map.uid).await;
        // When the site does not answer, the admin decides too.
        if !matches!(known, Ok(Some(_))) {
            return Ok(TmxResult::NeedsConfirmation { name: map.name });
        }
    }
    let file = format!("Challenges/Warden/{id}.Challenge.Gbx");
    match tracks {
        Some(tracks) => {
            let path = tracks.join(&file);
            tokio::fs::create_dir_all(path.parent().context("no folder")?).await?;
            tokio::fs::write(&path, &bytes).await.with_context(|| format!("cannot write {}", path.display()))?;
        }
        // Limited to small maps by the size of a request.
        None => {
            client.call("WriteFile", vec![file.as_str().into(), Value::Base64(bytes)]).await?;
        }
    }
    client.call("AddChallenge", vec![file.as_str().into()]).await?;
    map.file = file;
    Ok(TmxResult::Added(map))
}

/// The track may have changed meanwhile, or the player: only the same run counts.
async fn save_again(client: &Client, name: &str, run: &tmrpg::Delivery) -> Result<(), String> {
    let reply = client.call("SaveBestGhostsReplay", vec![run.login.as_str().into(), name.into()]).await;
    reply.map_err(|e| e.to_string())?;
    if !wait_for_file(&run.file).await {
        return Err("no file".into());
    }
    if times_in(&run.file, run).await.is_some_and(|(same, _)| same) {
        return Ok(());
    }
    let _ = tokio::fs::remove_file(&run.file).await;
    Err("the game server gave another run".into())
}

/// The game server often writes the best run of a player without the times of its checkpoints. The
/// one file that had them was asked for a second time, so that is done here when they are missing.
/// The new file takes the place of the first one only when it is the same run and has them.
async fn complete_times(client: &Client, tracks: &Path, run: &tmrpg::Delivery) {
    let Some((_, count)) = times_in(&run.file, run).await else { return };
    if count > 0 {
        return;
    }
    sleep(Duration::from_secs(1)).await;
    let name = format!("{REPLAYS}-{}-again.Replay.Gbx", milliseconds());
    let file = tracks.join("Replays").join(&name);
    let start = Instant::now();
    let reply = client.call("SaveBestGhostsReplay", vec![run.login.as_str().into(), name.as_str().into()]).await;
    let took = start.elapsed().as_millis();
    if let Err(e) = reply {
        tracing::info!("the replay of a run of {} ms was not saved again: {e}", run.time);
        return;
    }
    if !wait_for_file(&file).await {
        tracing::info!("the replay of a run of {} ms was not saved again: no file", run.time);
        return;
    }
    let (same, count) = times_in(&file, run).await.unwrap_or((false, 0));
    tracing::info!(
        "the replay of a run of {} ms was asked again in {took} ms: {count} times, the same run: {same}",
        run.time
    );
    let done =
        if same && count > 0 { tokio::fs::rename(&file, &run.file).await } else { tokio::fs::remove_file(&file).await };
    if let Err(e) = done {
        tracing::warn!("{} stays there: {e}", file.display());
    }
}

/// Whether a replay is of this run, and how many times of checkpoints it has.
async fn times_in(file: &Path, run: &tmrpg::Delivery) -> Option<(bool, usize)> {
    let (file, run) = (file.to_owned(), run.clone());
    let look = move || {
        let file = std::fs::read(&file).ok()?;
        let saved = replay::read(&file).ok()?;
        let (count, found) = (saved.checkpoints.len(), replay::describe_times(&file));
        tracing::debug!("the replay of a run of {} ms for tmrpg.com has {count} times: {found}", run.time);
        let same = saved.uid == run.uid && saved.time == run.time && saved.login.eq_ignore_ascii_case(&run.login);
        Some((same, count))
    };
    tokio::task::spawn_blocking(look).await.ok()?
}

/// Logins may hold characters that file systems refuse.
fn replay_name(uid: &str, login: &str, time: u32) -> String {
    let safe = |s: &str| -> String {
        s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_".contains(c) { c } else { '.' }).collect()
    };
    format!("{}__{}__{time}.Replay.Gbx", safe(uid), safe(login))
}

/// Removes a sent replay, and the slower ones it replaced before they left.
async fn remove_replays(sent: &tmrpg::Delivery) {
    let prefix = replay_name(&sent.uid, &sent.login, 0).replace("0.Replay.Gbx", "");
    let Some(folder) = sent.file.parent() else { return };
    let Ok(mut files) = tokio::fs::read_dir(folder).await else { return };
    while let Ok(Some(file)) = files.next_entry().await {
        let name = file.file_name();
        let time =
            name.to_str().and_then(|n| n.strip_prefix(&prefix)?.strip_suffix(".Replay.Gbx")?.parse::<u32>().ok());
        if time.is_some_and(|t| t >= sent.time) {
            let _ = tokio::fs::remove_file(file.path()).await;
        }
    }
}

/// How long the game server needed, in milliseconds, then the checkpoints of
/// each run, and the players whose way it no longer keeps.
async fn read_paths(
    client: &Client,
    tracks: &Path,
    gates: Arc<Vec<Gate>>,
    paths: Vec<route::Path>,
) -> (u32, Result<(Vec<Vec<u16>>, Vec<String>)>) {
    // The car has to be through the checkpoint.
    sleep(Duration::from_millis(300)).await;
    let name = format!("{REPLAYS}-{}.Replay.Gbx", milliseconds());
    let start = Instant::now();
    let reply = client.call("SaveCurrentReplay", vec![name.as_str().into()]).await;
    let took = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
    let end = milliseconds();
    let replays = tracks.join("Replays");
    let read = move || {
        reply?;
        let path = find_replay(&replays, &name).context("the game server did not write the file")?;
        let file = std::fs::read(&path);
        if let Err(e) = std::fs::remove_file(&path) {
            tracing::info!("{} stays there: {e}", path.display());
        }
        let ways = gbx::ways(&file?)?;
        for route::Way { login, points, .. } in &ways {
            let (from, to) = (points.first().map_or(0, |p| p.0), points.last().map_or(0, |p| p.0));
            tracing::debug!("the way of {login} has {} points, from {from} to {to} ms", points.len());
        }
        let full = route::full(&ways);
        Ok((route::place(&gates, &ways, &full, end, &paths), full))
    };
    let places = tokio::task::spawn_blocking(read).await.unwrap_or_else(|e| Err(e.into()));
    (took, places)
}

/// The same for the best run of a player since the track began, when it is this one.
async fn read_run(
    client: &Client,
    tracks: &Path,
    uid: &str,
    gates: Arc<Vec<Gate>>,
    run: route::Path,
) -> (u32, Result<Vec<u16>>) {
    let time = run.checkpoints.last().copied().unwrap_or(0);
    // It may be on its way to tmrpg.com. That file is enough then: two calls at once both failed.
    sleep(Duration::from_millis(300)).await;
    let sent = tracks.join("Replays").join(REPLAYS).join(replay_name(uid, &run.login, time));
    let sent = tokio::fs::read(sent).await.ok().filter(|f| replay::read(f).is_ok());
    let (file, took) = match sent {
        Some(file) => (Ok(file), 0),
        None => own_replay(client, tracks, &run.login).await,
    };
    let read = move || {
        let file = file?;
        let saved = replay::read(&file)?;
        anyhow::ensure!(saved.time == time, "the game server gave a run of {} ms and not of {time} ms", saved.time);
        // The run was asked for by its player, and the times of the game server are known already: what
        // the file says of both is only good to know: often it has no times of checkpoints.
        // The car still has to be there at these times.
        if !saved.login.eq_ignore_ascii_case(&run.login) || saved.checkpoints != run.checkpoints {
            let (all, count) = (run.checkpoints.len(), saved.checkpoints.len());
            let found = replay::describe_times(&file);
            tracing::debug!("the replay of a run of {time} ms has {count} times for {all}: {found}");
        }
        let known = Replay { login: run.login, checkpoints: run.checkpoints, ..saved };
        let order = replay::order(&file, &known, &gates);
        anyhow::ensure!(order.len() == known.checkpoints.len(), "the car was not where the game says, in {time} ms");
        Ok(order)
    };
    (took, tokio::task::spawn_blocking(read).await.unwrap_or_else(|e| Err(e.into())))
}

/// The replay of the best run of a player since the track began, which does not stay on the disk, and
/// how long the game server took.
async fn own_replay(client: &Client, tracks: &Path, login: &str) -> (Result<Vec<u8>>, u32) {
    let name = format!("{REPLAYS}-{}-run.Replay.Gbx", milliseconds());
    let start = Instant::now();
    let reply = client.call("SaveBestGhostsReplay", vec![login.into(), name.as_str().into()]).await;
    let took = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
    if let Err(e) = reply {
        return (Err(e.into()), took);
    }
    let path = tracks.join("Replays").join(&name);
    let complete = wait_for_file(&path).await;
    let file = tokio::fs::read(&path).await;
    if let Err(e) = tokio::fs::remove_file(&path).await {
        tracing::info!("{} stays there: {e}", path.display());
    }
    if !complete {
        return (Err(anyhow::anyhow!("the game server did not write the file")), took);
    }
    (file.map_err(Into::into), took)
}

/// The game server puts it in a folder with its own name, which may have just changed.
fn find_replay(replays: &Path, name: &str) -> Option<PathBuf> {
    let folders = std::fs::read_dir(replays).ok()?.flatten().map(|f| f.path());
    let places = folders.flat_map(|f| [f.join("Autosaves").join(name), f.join(name)]);
    std::iter::once(replays.join(name)).chain(places).find(|p| p.is_file())
}

/// Since 1970.
fn milliseconds() -> i64 {
    UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as i64)
}

async fn wait_for_file(path: &Path) -> bool {
    let mut last = 0;
    for _ in 0..60 {
        sleep(Duration::from_millis(350)).await;
        let size = tokio::fs::metadata(path).await.map_or(0, |m| m.len());
        if size > 0 && size == last {
            return true;
        }
        last = size;
    }
    false
}

/// Tells Dedimania who came and who left, one request at a time to keep the order. Those of the
/// same moment go together. One that is lost is not worth another try.
async fn tell_dedimania(shared: Arc<Shared>, server: config::Server, mut told: mpsc::UnboundedReceiver<Presence>) {
    let Some(account) = &server.dedimania else { return };
    while let Some(first) = told.recv().await {
        sleep(Duration::from_secs(2)).await;
        let mut news = vec![first];
        while let Ok(next) = told.try_recv() {
            news.push(next);
        }
        if let Err(Failure::Retry(e) | Failure::Refused(e) | Failure::Final(e)) =
            dedimania::tell(&shared.http, account, &news).await
        {
            tracing::warn!("Dedimania was not told who is here: {e}");
        }
    }
}

/// Sends what waits in the outbox, one at a time and oldest first.
async fn deliver(
    shared: Arc<Shared>,
    server: config::Server,
    current_race: watch::Receiver<Race>,
    karma: Option<Arc<karma::Link>>,
    inputs: mpsc::UnboundedSender<Input>,
) {
    let Ok(outbox) = shared.store.reader() else { return };
    let mut early = Early::default();
    loop {
        sleep(Duration::from_secs(3)).await;
        if server.sends_rpg(&shared.config.tmrpg) && outbox.site_rest() <= now() {
            let next = outbox.deliveries(&server.key, Remote::Rpg.key(), now()).into_iter().next();
            if let Some(item) = next {
                let delivery = serde_json::from_str::<tmrpg::Delivery>(&item.payload);
                let result = match &delivery {
                    Ok(d) => timed("sending to tmrpg.com".into(), tmrpg::send(&shared, d)).await,
                    Err(e) => Err(Failure::Final(e.to_string())),
                };
                if result.is_ok()
                    && let Ok(d) = delivery
                {
                    tracing::info!("replay of {} sent to tmrpg.com", d.login);
                    remove_replays(&d).await;
                    let _ = inputs.send(Input::RpgReplaySent { uid: d.uid, login: d.login, time: d.time });
                }
                // A refusal has to be known before the next one.
                shared.store.flush();
                finish_delivery(&shared, item.id, item.attempts, result);
            }
        }
        if let Some(link) = &karma
            && link.is_introduced().await
            && let Some(item) = outbox.deliveries(&server.key, karma::KEY, now()).into_iter().next()
        {
            let result = match serde_json::from_str::<karma::Delivery>(&item.payload) {
                Ok(d) => timed("sending to ManiaKarma".into(), link.send(&shared.http, &d)).await.map(|()| d.uid),
                Err(e) => Err(Failure::Final(e.to_string())),
            };
            if let Ok(uid) = &result {
                let _ = inputs.send(Input::VoteSent { uid: uid.clone() });
            }
            finish_delivery(&shared, item.id, item.attempts, result.map(|_| ()));
        }
        if let Some(account) = server.dedimania.as_ref().filter(|d| d.send) {
            let race = current_race.borrow().clone();
            let mut waiting: Vec<(dedimania::Delivery, OutboxItem)> = outbox
                .deliveries(&server.key, Remote::Dedimania.key(), now())
                .into_iter()
                .filter_map(|item| Some((serde_json::from_str(&item.payload).ok()?, item)))
                .collect();
            let over = waiting.iter().position(|(d, item)| race.is_over_for(&d.uid, item.created_at));
            let first = || early.choose(&waiting, &race, now()).filter(|_| account.send_during_map);
            if let Some(i) = over.or_else(first) {
                let (delivery, item) = waiting.swap_remove(i);
                let mut result =
                    timed("sending to Dedimania".into(), dedimania::send(&shared.http, account, &delivery)).await;
                if over.is_none() {
                    result = early.ended(&delivery, race, now(), result);
                }
                finish_delivery(&shared, item.id, item.attempts, result.map(|_| ()));
            }
        }
    }
}

fn finish_delivery(shared: &Shared, id: i64, attempts: u32, result: Result<(), Failure>) {
    let (error, give_up) = match result {
        Ok(()) => {
            shared.store.write(Write::Delivered { id });
            shared.store.flush();
            return;
        }
        Err(Failure::Retry(e)) => (e, false),
        Err(Failure::Refused(e)) => (e, attempts + 1 >= MAX_REFUSALS),
        Err(Failure::Final(e)) => (e, true),
    };
    tracing::warn!("delivery {id} failed{}: {error}", if give_up { ", given up" } else { "" });
    shared.store.write(Write::DeliveryFailed { id, error, not_before: now() + retry_delay(attempts), give_up });
    shared.store.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::records::Record;

    fn waiting(login: &str, time: u32, first: bool) -> (dedimania::Delivery, OutboxItem) {
        let map = MapInfo { uid: "uid1".into(), ..MapInfo::default() };
        let record = Record { login: login.into(), nickname: login.into(), time, set_at: 0, checkpoints: vec![time] };
        let item = OutboxItem { id: 1, payload: String::new(), attempts: 0, created_at: 0 };
        (dedimania::Delivery::new(&map, &record, first), item)
    }

    #[test]
    fn a_first_record_leaves_during_the_race() {
        let race = Race { uid: "uid1".into(), began: 100 };
        let mut early = Early::default();
        assert_eq!(early.choose(&[waiting("ann", 30_000, false)], &race, 200), None, "not the first");
        let mut list = vec![waiting("ann", 30_000, true), waiting("bob", 29_000, true), waiting("cid", 28_000, false)];
        assert_eq!(early.choose(&list, &race, 200), Some(1), "the best of the first ones");
        assert!(matches!(early.ended(&list.remove(1).0, race.clone(), 200, Ok(true)), Ok(true)));

        // Beaten several times in a row: one request for all, and none for those already beaten.
        assert_eq!(early.choose(&list, &race, 200 + EARLY_PAUSE), None, "not the record any more");
        list.extend([waiting("ann", 27_500, true), waiting("dan", 27_000, true)]);
        assert_eq!(early.choose(&list, &race, 199 + EARLY_PAUSE), None);
        assert_eq!(early.choose(&list, &race, 200 + EARLY_PAUSE), Some(3));
    }

    #[test]
    fn a_first_record_that_is_not_taken_waits_for_the_end() {
        let race = Race { uid: "uid1".into(), began: 100 };
        let list = [waiting("ann", 30_000, true)];
        for refusal in [Ok(false), Err(Failure::Refused("no".into())), Err(Failure::Final("no".into()))] {
            let mut early = Early::default();
            let kept = early.ended(&list[0].0, race.clone(), 200, refusal);
            assert!(matches!(kept, Err(Failure::Retry(_))), "never given up");
            assert_eq!(early.choose(&list, &race, 10_000), None, "not asked again in this race");
            let next = Race { began: 9_000, ..race.clone() };
            assert_eq!(early.choose(&list, &next, 10_000), Some(0));
        }
        // The site is down: tried again in the same race.
        let mut early = Early::default();
        let down = early.ended(&list[0].0, race.clone(), 200, Err(Failure::Retry("down".into())));
        assert!(matches!(down, Err(Failure::Retry(_))));
        assert_eq!(early.choose(&list, &race, 200 + EARLY_PAUSE), Some(0));
    }

    #[test]
    fn a_race_ends_when_another_track_or_the_same_one_begins() {
        let mut race = Race::default();
        assert!(race.found("uid1"));
        assert!(!race.is_over_for("uid1", 50), "Warden came during the race");
        race = Race { uid: "uid1".into(), began: 100 };
        assert!(!race.found("uid1"), "the connection came back");
        assert!(race.is_over_for("uid1", 100) && !race.is_over_for("uid1", 101) && race.is_over_for("uid2", 101));
    }
}
