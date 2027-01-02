//! The rules, played without any server.

use warden::{
    config::{Ranking, WeeklyPrizes},
    game::{
        Action, BillResult, Crowd, Crowds, Input, MapInfo, NOT_SAVED, News, PAYMENT, Payment, PlayerInfo, Presence,
        REFUSED, Remote, RemoteRecords, ServerDetails, ServerTime, Session, Settings, TOLD, TmxResult,
        dashboard::Reply,
        prizes_setting,
        rank::Rank,
        records::Record,
        replay_queue::ReplaySite,
        replays::{TmxMap, TmxReplay, TmxRun, TmxTrack},
        route::{FINISH, Gate, Path},
        text,
    },
    rpc::{Call, Value},
    services::{karma::GlobalKarma, ranking::Ranked, tmrpg::Upload},
    store::{self, ActivityFilter, Bill, Prize, Store, WeeklyPlace, Write},
    ui::{
        CompareLine, Comparison, Counter, Gap, GlobalScore, KarmaPanel, Live, Panel, Slot, Tiles, View, VotePanel,
        action,
    },
};

const START: i64 = 1_800_000_000;

struct Game {
    session: Session,
    store: Store,
    now: i64,
    /// Play time saved by `pass_time`.
    saved: i64,
    _dir: tempfile::TempDir,
}

fn map(n: u32) -> MapInfo {
    MapInfo {
        uid: format!("uid{n}"),
        name: format!("$f00Map {n}"),
        author: "author".into(),
        environment: "Stadium".into(),
        file: format!("Challenges/{n}.Challenge.Gbx"),
        author_time: Some(60_000),
        checkpoints: Some(3),
        ..MapInfo::default()
    }
}

fn person(login: &str) -> PlayerInfo {
    PlayerInfo {
        login: login.into(),
        nickname: format!("$0f0{login}"),
        zone: "World|France".into(),
        ladder: 42,
        united: true,
        spectator: false,
        id: login.bytes().map(i64::from).sum(),
        watching: None,
        locked: false,
    }
}

fn settings() -> Settings {
    Settings {
        key: "test".into(),
        master_admins: vec!["boss".into()],
        hold_map: true,
        rpg: true,
        dedimania: true,
        send_rpg: true,
        send_dedimania: true,
        tmx_replays: true,
        match_settings: "MatchSettings/warden.txt".into(),
        ..Settings::default()
    }
}

impl Game {
    fn new(settings: Settings) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = Store::start(&dir.path().join("w.db")).unwrap();
        let session = Session::new(settings, store.reader().unwrap());
        Self { session, store, now: START, saved: 0, _dir: dir }
    }

    /// On map 1 of 3, with these players.
    fn with(players: &[&str]) -> Self {
        let mut game = Self::new(settings());
        // Most tests are not about the records in Rounds.
        for n in 1..=3 {
            game.store.write(Write::Map(map(n)));
            game.store.write(Write::RoundsRead { uid: map(n).uid, at: START });
        }
        game.store.flush();
        game.start(players);
        game
    }

    /// Warden comes back, with what the database holds.
    fn relaunch(&mut self, settings: Settings) {
        self.session = Session::new(settings, self.store.reader().unwrap());
    }

    fn tick(&mut self) -> Vec<Action> {
        self.now += 1;
        self.input(Input::Tick)
    }

    fn start(&mut self, players: &[&str]) -> Vec<Action> {
        self.input(Input::Started {
            map: map(1),
            maps: vec![map(1), map(2), map(3)],
            players: players.iter().map(|p| person(p)).collect(),
            ranking: vec![],
        })
    }

    fn click(&mut self, login: &str, answer: i64) -> Vec<Action> {
        self.input(Input::Answer { login: login.into(), answer })
    }

    fn input(&mut self, input: Input) -> Vec<Action> {
        let actions = self.session.handle(self.now, input);
        for a in &actions {
            match a {
                Action::Save(w) => self.store.write(w.clone()),
                // Private messages are the words of a player.
                Action::Chat { text, .. } if !warden::game::text::plain(text).starts_with("> [") => {
                    let line = warden::game::text::plain(text);
                    let end = line.trim_end().chars().last().unwrap();
                    assert!(".!?]".contains(end) || end.is_ascii_digit(), "no full stop: {line}");
                }
                _ => {}
            }
        }
        self.store.flush();
        for a in &actions {
            if let Action::ReadFacts(limits) = a {
                let facts = self.store.reader().unwrap().facts(self.now, limits);
                assert!(self.session.handle(self.now, Input::Facts(facts.into())).is_empty());
            }
        }
        actions
    }

    /// What is on disk now.
    fn reader(&self) -> store::Reader {
        self.store.flush();
        self.store.reader().unwrap()
    }

    fn chat(&mut self, login: &str, text: &str) -> Vec<Action> {
        self.input(Input::Chat { login: login.into(), text: text.into() })
    }

    fn drive(&mut self, login: &str, times: &[u32]) -> Vec<Action> {
        for (index, &time) in times.iter().enumerate() {
            self.input(Input::Checkpoint { login: login.into(), time, index });
        }
        self.input(Input::Finish { login: login.into(), time: *times.last().unwrap() })
    }

    fn pass_time(&mut self, seconds: i64) {
        for _ in 0..seconds {
            self.saved += driven(&self.tick());
        }
    }

    /// Tries again and again for this long.
    fn drive_for(&mut self, login: &str, seconds: i64) {
        self.input(Input::Finish { login: login.into(), time: 0 });
        self.wait(3);
        self.input(Input::Finish { login: login.into(), time: 0 });
        for _ in 0..seconds / 600 {
            self.wait(600);
            self.input(Input::Finish { login: login.into(), time: 0 });
        }
    }

    /// The game server changes the map and starts the race.
    fn arrive(&mut self, n: u32) -> Vec<Action> {
        let mut out = self.input(Input::MapBegan(map(n)));
        out.extend(self.input(Input::Racing(true)));
        out
    }

    fn wait(&mut self, seconds: i64) -> Vec<Action> {
        self.now += seconds;
        self.input(Input::Tick)
    }
}

fn calls(actions: &[Action]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Call(c) => {
                Some(format!("{} {}", c.method, c.params.first().map_or("", |p| p.str())).trim().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// Chat lines, without colours, with their recipient.
fn chat(actions: &[Action]) -> Vec<(String, String)> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Chat { to, text } => Some((to.clone().unwrap_or_default(), warden::game::text::plain(text))),
            _ => None,
        })
        .collect()
}

fn said(actions: &[Action], words: &str) -> bool {
    chat(actions).iter().any(|(_, t)| t.contains(words))
}

fn window(actions: &[Action]) -> &warden::ui::Window {
    actions
        .iter()
        .rev()
        .find_map(|a| match a {
            Action::Show { view: View::Window(w), .. } => Some(w),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no window in {actions:?}"))
}

fn button(actions: &[Action], label: &str) -> i64 {
    let shown = window(actions);
    let cells = shown.rows.iter().flatten().filter(|c| c.text.contains(label)).find_map(|c| c.action);
    cells
        .or_else(|| shown.tabs().find(|t| t.text == label).map(|t| t.action))
        .unwrap_or_else(|| panic!("no button {label}"))
}

#[test]
fn a_first_record_is_saved_and_announced_once() {
    let mut g = Game::with(&["ann"]);
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(chat(&out), [("".into(), ">> ann finished in 30.00: 1. Local Record!".into())]);
    let saved = g.store.reader().unwrap().records("uid1");
    assert_eq!((saved[0].time, saved[0].checkpoints.clone()), (30_000, vec![10_000, 20_000, 30_000]));

    assert!(chat(&g.drive("ann", &[10_000, 20_000, 31_000])).is_empty(), "a slower run says nothing");
    g.now += 60;
    let out = g.drive("ann", &[11_000, 21_000, 30_000]);
    assert_eq!(chat(&out), [("".into(), ">> ann equaled his/her 1. Local Record!  Time: 30.00".into())]);
    let equal = g.store.reader().unwrap().records("uid1");
    assert_eq!((equal[0].set_at, &equal[0].checkpoints), (saved[0].set_at, &saved[0].checkpoints), "not replaced");
    let out = g.drive("ann", &[9_000, 19_000, 28_765]);
    assert!(said(&out, "finished in 28.76 (-1.23): 1. Local"), "{:?}", chat(&out));
}

#[test]
fn one_message_covers_all_rankings() {
    let mut g = Game::with(&["ann"]);
    let remote = |login: &str, time| Record {
        login: login.into(),
        nickname: login.into(),
        time,
        set_at: 0,
        checkpoints: vec![],
    };
    let load = |remote, records| Input::RemoteRecords {
        remote,
        uid: "uid1".into(),
        result: Ok(Some(RemoteRecords { records, stars: Some(4), part: None })),
    };
    g.input(load(Remote::Rpg, vec![remote("x", 20_000), remote("ann", 35_000)]));
    g.input(load(Remote::Dedimania, vec![remote("ann", 25_000)]));
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(chat(&out).len(), 1);
    // The personal best is the Dedimania one, so no gain is claimed.
    assert!(said(&out, "ann finished in 30.00: 1. Local, 2. RPG"), "{:?}", chat(&out));
    assert!(out.contains(&Action::SendReplay { uid: "uid1".into(), login: "ann".into(), time: 30_000 }));
    assert!(!out.iter().any(|a| matches!(a, Action::Save(Write::Deliver { .. }))), "slower than on Dedimania");

    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(chat(&out).len(), 1);
    assert!(said(&out, "ann equaled his/her 1. Local, 2. RPG Record!  Time: 30.00"), "{:?}", chat(&out));
    assert!(!out.iter().any(|a| matches!(a, Action::SendReplay { .. })), "nothing new to send");
}

/// The replay of this run is ready to be sent, as the program does it.
fn waits_for_the_site(g: &Game, login: &str, time: u32) {
    let payload = format!(r#"{{"file":"a.Replay.Gbx","uid":"uid1","login":"{login}","time":{time}}}"#);
    let (server, service, subject) = ("test".into(), "tmrpg".into(), format!("uid1/{login}"));
    g.store.write(Write::Deliver { server, service, subject, payload, at: g.now });
    g.store.flush();
}

#[test]
fn an_old_list_of_the_site_does_not_undo_a_new_time() {
    let old = || vec![record("x", &[9_000, 18_000, 27_000]), record("ann", &[11_000, 22_000, 33_000])];
    let ranks = |out: &[Action]| -> Vec<(String, u32)> {
        let board = out.iter().rev().find_map(|a| match a {
            Action::Save(Write::RpgRanks { records, .. }) => Some(records.clone()),
            _ => None,
        });
        board.unwrap().into_iter().map(|(login, _)| login).zip(1..).collect()
    };
    let first = |login: &str, other: &str| vec![(login.to_owned(), 1), (other.to_owned(), 2)];

    let mut g = Game::with(&["ann"]);
    assert_eq!(ranks(&g.remote(Remote::Rpg, old())), first("x", "ann"));
    assert!(said(&g.drive("ann", &[8_000, 16_000, 24_000]), "1. RPG"));
    waits_for_the_site(&g, "ann", 24_000);

    // Relaunched before the replay left, then before the site shows it.
    for sent in [false, true] {
        if sent {
            g.input(Input::RpgReplaySent { uid: "uid1".into(), login: "ann".into(), time: 24_000 });
            let waiting = g.reader().deliveries("test", "tmrpg", g.now);
            g.store.write(Write::Delivered { id: waiting[0].id });
        }
        g.now += 600;
        g.relaunch(settings());
        let out = g.start(&["ann"]);
        assert_eq!(out.iter().filter(|a| matches!(a, Action::LoadRemote { remote: Remote::Rpg, .. })).count(), 1);
        assert_eq!(ranks(&g.remote(Remote::Rpg, old())), first("ann", "x"), "sent: {sent}");
        let rows = window(&g.chat("ann", "/rpgrecs")).rows.clone();
        assert!(rows[0].iter().any(|c| c.text.contains("24.00")), "{rows:?}");
        // Better than what the site says, but no record.
        let out = g.drive("ann", &[8_000, 16_000, 25_000]);
        assert!(!out.iter().any(|a| matches!(a, Action::SendReplay { .. })) && chat(&out).is_empty());
    }

    // The same when the track comes back.
    g.arrive(2);
    g.arrive(1);
    assert_eq!(ranks(&g.remote(Remote::Rpg, old())), first("ann", "x"));
    // The site has better since.
    let new = vec![record("x", &[9_000, 18_000, 23_000]), record("ann", &[8_000, 16_000, 24_000])];
    g.arrive(2);
    g.arrive(1);
    assert_eq!(ranks(&g.remote(Remote::Rpg, new)), first("x", "ann"));
    // A list still without it long after is right: the site did not want it.
    g.now += 8 * 24 * 3600;
    g.relaunch(settings());
    g.start(&["ann"]);
    assert_eq!(ranks(&g.remote(Remote::Rpg, old())), first("x", "ann"));
}

#[test]
fn only_times_on_their_way_are_added_to_the_list_of_the_site() {
    let old = || vec![record("x", &[9_000, 18_000, 27_000])];
    let mut g = Game::with(&["ann", "bob", "cid"]);
    // While the site is still asked.
    g.drive("ann", &[8_000, 16_000, 24_000]);
    g.remote(Remote::Rpg, old());
    let rows = window(&g.chat("ann", "/rpgrecs")).rows.clone();
    assert!(rows[0].iter().any(|c| c.text.contains("24.00")), "{rows:?}");

    // Bob drives while nothing is sent, and the replay of Cid is refused for good.
    g.relaunch(Settings { send_rpg: false, ..settings() });
    g.start(&["ann", "bob", "cid"]);
    g.drive("bob", &[8_000, 16_000, 23_000]);
    g.drive("cid", &[8_000, 16_000, 22_000]);
    waits_for_the_site(&g, "cid", 22_000);
    let id = g.reader().deliveries("test", "tmrpg", g.now)[0].id;
    g.store.write(Write::DeliveryFailed { id, error: "no".into(), not_before: g.now, give_up: true });
    waits_for_the_site(&g, "ann", 24_000);
    g.relaunch(settings());
    g.start(&["ann", "bob", "cid"]);
    g.remote(Remote::Rpg, old());
    let rows = window(&g.chat("ann", "/rpgrecs")).rows.clone();
    assert_eq!(rows.len(), 2, "{rows:?}");
}

#[test]
fn dedimania_keeps_the_times_that_wait_for_the_end_of_the_track() {
    // Full, so that a slow time has no place.
    let old = || (1..=30).map(|n| record(&format!("p{n}"), &[9_000, 18_000, 30_000 + n])).collect::<Vec<_>>();
    let mut g = Game::with(&["ann", "bob"]);
    g.remote(Remote::Dedimania, old());
    assert!(said(&g.drive("ann", &[8_000, 16_000, 24_000]), "1. Dedimania"));
    g.relaunch(settings());
    g.start(&["ann", "bob"]);
    // Before the answer: it waits as well, but is too slow.
    g.drive("bob", &[10_000, 20_000, 40_000]);
    g.remote(Remote::Dedimania, old());
    let rows = window(&g.chat("ann", "/dedirecs")).rows.clone();
    assert!(rows[0].iter().any(|c| c.text.contains("24.00")), "{rows:?}");
    assert!(!rows.iter().flatten().any(|c| c.text.contains("40.00")), "{rows:?}");
    // Only the best time leaves, with its own checkpoints.
    let of_ann = |g: &Game| -> Vec<String> {
        let waiting = g.reader().deliveries("test", "dedimania", g.now).into_iter().map(|d| d.payload);
        waiting.filter(|p| p.contains(r#""login":"ann""#)).collect()
    };
    let best = of_ann(&g);
    assert!(best.len() == 1 && best[0].contains("[8000,16000,24000]"), "{best:?}");
    let out = g.drive("ann", &[8_000, 16_000, 25_000]);
    assert!(!out.iter().any(|a| matches!(a, Action::Save(Write::Deliver { .. }))) && chat(&out).is_empty());
    let slower = |g: &Game| {
        let (server, service, subject) = ("test".into(), "dedimania".into(), "uid1/ann".into());
        let payload = best[0].replace("24000", "25000");
        g.store.write(Write::Deliver { server, service, subject, payload, at: g.now });
    };
    slower(&g);
    assert_eq!(of_ann(&g), best);
    // Unless an admin deleted it.
    g.store.write(Write::DeleteRecord { uid: "uid1".into(), login: "ann".into() });
    slower(&g);
    assert!(of_ann(&g)[0].contains("25000"));
}

#[test]
fn times_wait_on_disk_for_dedimania() {
    let mut g = Game::with(&["ann"]);
    g.drive("ann", &[10_000, 20_000, 30_000]);
    g.drive("ann", &[10_000, 20_000, 29_000]);
    let waiting = g.store.reader().unwrap().deliveries("test", "dedimania", START);
    assert_eq!(waiting.len(), 1, "only the best time waits");
    assert!(waiting[0].payload.contains("29000"));
}

#[test]
fn a_run_survives_a_restart_of_warden() {
    let mut g = Game::with(&["ann"]);
    g.input(Input::Checkpoint { login: "ann".into(), time: 10_000, index: 0 });
    g.input(Input::Checkpoint { login: "ann".into(), time: 20_000, index: 1 });

    g.session = Session::new(settings(), g.store.reader().unwrap());
    let out = g.start(&["ann"]);
    assert!(chat(&out).is_empty(), "nobody is announced again");
    g.input(Input::Checkpoint { login: "ann".into(), time: 30_000, index: 2 });
    let out = g.input(Input::Finish { login: "ann".into(), time: 30_000 });
    assert!(out.contains(&Action::ReadRanking), "the game server confirms the checkpoints");
    let time = ServerTime {
        login: "ann".into(),
        nickname: "ann".into(),
        time: 30_000,
        checkpoints: vec![10_000, 20_000, 30_000],
    };
    assert!(said(&g.input(Input::Ranking(vec![time.clone()])), "1. Local"));
    assert!(chat(&g.input(Input::Ranking(vec![time]))).is_empty());
    assert_eq!(g.store.reader().unwrap().records("uid1").len(), 1);
}

#[test]
fn times_driven_while_warden_was_away_are_kept() {
    let mut g = Game::new(settings());
    let entry = |login: &str, checkpoints: Vec<u32>| ServerTime {
        login: login.into(),
        nickname: login.into(),
        time: 30_000,
        checkpoints,
    };
    let out = g.input(Input::Started {
        map: map(1),
        maps: vec![map(1)],
        players: vec![person("ann")],
        ranking: vec![entry("ann", vec![1, 2, 30_000]), entry("bad", vec![1, 30_000])],
    });
    assert!(chat(&out).is_empty());
    let saved = g.store.reader().unwrap().records("uid1");
    assert_eq!(saved.iter().map(|r| r.login.as_str()).collect::<Vec<_>>(), ["ann"]);
}

#[test]
fn a_deleted_record_does_not_come_back() {
    let mut g = Game::with(&["ann", "boss"]);
    g.drive("ann", &[10_000, 20_000, 30_000]);
    assert!(said(&g.chat("ann", "/admin delrec 1"), "required admin rights"));
    let ask = g.chat("boss", "/admin delrec 1");
    assert_eq!(g.store.reader().unwrap().records("uid1").len(), 1, "it asks first");
    g.input(Input::Answer { login: "boss".into(), answer: button(&ask, "Delete") });
    assert!(g.store.reader().unwrap().records("uid1").is_empty());
    let old = ServerTime {
        login: "ann".into(),
        nickname: "ann".into(),
        time: 30_000,
        checkpoints: vec![10_000, 20_000, 30_000],
    };
    g.input(Input::Ranking(vec![old]));
    assert!(g.store.reader().unwrap().records("uid1").is_empty());
}

#[test]
fn the_map_never_changes_by_itself() {
    let mut g = Game::with(&["ann"]);
    // The game server refuses to leave a map it is still loading.
    assert!(calls(&g.input(Input::MapBegan(map(2)))).is_empty());
    let out = g.input(Input::Racing(true));
    assert_eq!(calls(&out), ["ChooseNextChallenge Challenges/1.Challenge.Gbx", "NextChallenge"]);
    assert!(calls(&g.arrive(1)).is_empty());
    // The game server insists: do not fight it forever.
    assert!(calls(&g.arrive(3)).is_empty());
}

#[test]
fn an_empty_server_starts_its_map_again_before_the_game_leaves_it() {
    const RACE: i64 = 4 * 3600 - 600;
    let mut g = Game::with(&[]);
    g.input(Input::Racing(true));
    assert!(calls(&g.wait(RACE - 1)).is_empty());
    assert_eq!(calls(&g.wait(1)), ["ChallengeRestart"]);
    assert!(calls(&g.wait(1)).is_empty());
    assert!(calls(&g.arrive(1)).is_empty());
    // Warden was relaunched during the race: the game server went on counting.
    g.now += 3600;
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.start(&[]);
    assert!(calls(&g.wait(RACE - 3601)).is_empty());
    assert_eq!(calls(&g.wait(1)), ["ChallengeRestart"]);
    // Refused: later, not every second.
    assert!((0..299).all(|_| calls(&g.wait(1)).is_empty()));
    assert_eq!(calls(&g.wait(1)), ["ChallengeRestart"]);
    g.arrive(1);
    // Never under the wheels of somebody.
    g.input(Input::Joined(person("ann")));
    assert!(calls(&g.wait(RACE)).iter().all(|c| c != "ChallengeRestart"));
    // Those who only watch lose no run, and keep the track.
    assert!(calls(&g.input(changed("ann", true))).is_empty());
    assert!(calls(&g.wait(1)).contains(&"ChallengeRestart".into()));

    let mut g = Game::new(Settings { hold_map: false, ..settings() });
    g.start(&[]);
    assert!(calls(&g.wait(RACE)).is_empty());
}

#[test]
fn queued_maps_come_first() {
    let mut g = Game::with(&["ann", "bob"]);
    assert!(said(&g.chat("ann", "/juke 1"), "This is the current track"));
    assert!(said(&g.chat("ann", "/juke 3"), "Map 3 was added to the jukebox by ann"));
    assert!(said(&g.chat("bob", "/juke 3"), "already been added"));
    assert!(said(&g.chat("bob", "/drop uid3"), "required admin rights"));
    // The queue survives a restart.
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.start(&["ann", "bob", "boss"]);
    let out = g.chat("boss", "/next");
    assert_eq!(calls(&out), ["ChooseNextChallenge Challenges/3.Challenge.Gbx", "NextChallenge"]);
    assert!(calls(&g.arrive(3)).is_empty());
    assert!(said(&g.chat("ann", "/juke"), "No tracks in the jukebox"));
    // Back to where we were.
    let out = g.chat("boss", "/admin previous");
    assert_eq!(calls(&out), ["ChooseNextChallenge Challenges/1.Challenge.Gbx", "NextChallenge"]);
    g.input(Input::MapBegan(map(1)));
    assert!(said(&g.chat("boss", "/admin previous"), "No previous challenge"));
}

#[test]
fn the_next_map_is_the_one_that_will_be_played() {
    let asks = |out: &[Action]| out.iter().any(|a| matches!(a, Action::ReadNextMap { login } if login == "ann"));
    let next = |g: &mut Game| chat(&g.chat("ann", "/nextmap"));
    let told = |n: u32| vec![("ann".to_owned(), format!("> The next track will be Map {n}."))];

    let mut g = Game::with(&["ann", "bob", "boss"]);
    // Only the game server knows the order of its list.
    let out = g.chat("ann", "/nextmap");
    assert!(asks(&out) && chat(&out).is_empty());
    let answer = |result| Input::NextMap { login: "ann".into(), result };
    assert_eq!(chat(&g.input(answer(Ok(map(2))))), told(2));
    assert!(said(&g.input(answer(Err("gone".into()))), "The next track is not known!"));

    // The jukebox comes first, also when it was filled during the question.
    g.chat("bob", "/juke 3");
    assert_eq!(next(&mut g), told(3));
    assert_eq!(chat(&g.input(answer(Ok(map(2))))), told(3));
    g.chat("bob", "/juke 2");
    assert_eq!(next(&mut g), told(3));
    g.chat("bob", "/drop uid3");
    assert_eq!(next(&mut g), told(2));
    g.chat("boss", "/replay");
    assert_eq!(next(&mut g), told(1));
    g.chat("boss", "/drop uid1");

    // A restart leaves the jukebox as it is.
    g.input(Input::Racing(true));
    g.chat("boss", "/restart");
    g.input(Input::MapEnded);
    assert_eq!(next(&mut g), told(1));
    g.arrive(1);
    assert_eq!(next(&mut g), told(2));

    // Too late for the jukebox.
    g.chat("boss", "/next");
    g.input(Input::MapEnded);
    g.chat("bob", "/drop uid2");
    g.chat("bob", "/juke 3");
    assert_eq!(next(&mut g), told(2));
    g.input(Input::MapBegan(map(2)));
    assert_eq!(next(&mut g), told(3));
    // Asked while the track is loading: it leaves as soon as it is there.
    g.chat("boss", "/admin previous");
    assert_eq!(next(&mut g), told(1));
    g.input(Input::Racing(true));
    assert_eq!(next(&mut g), told(1));
    g.arrive(1);
    assert_eq!(next(&mut g), told(3));

    // A vote passed without anything in the jukebox.
    g.chat("bob", "/drop uid3");
    g.chat("boss", "/next");
    g.input(Input::MapEnded);
    g.chat("bob", "/juke 3");
    assert!(asks(&g.chat("ann", "/nextmap")));
}

#[test]
fn a_map_is_queued_with_one_click() {
    let mut g = Game::with(&["ann"]);
    let list = g.chat("ann", "/list nofin map 2");
    assert_eq!(window(&list).rows.len(), 1);
    let click = button(&list, "Map 2");
    assert!(said(&g.input(Input::Answer { login: "ann".into(), answer: click }), "Map 2 was added to the jukebox"));
    // The same number means nothing once another window is open.
    g.chat("ann", "/help");
    assert!(g.input(Input::Answer { login: "ann".into(), answer: click }).is_empty());
}

#[test]
fn skipping_takes_more_than_half_of_the_drivers() {
    let mut g = Game::with(&["ann", "bob", "cat"]);
    let shown = |out: &[Action]| -> Vec<(String, usize, i64, Option<bool>)> {
        let panel = |a: &Action| match a {
            Action::Show { to, view: View::Vote(v), .. } => Some((to.clone(), v.yes, v.left, v.own)),
            _ => None,
        };
        out.iter().filter_map(panel).collect()
    };
    let out = g.chat("ann", "/skip");
    assert!(calls(&out).is_empty());
    let expected = [("ann".into(), 1, 60, Some(true)), ("bob".into(), 1, 60, None), ("cat".into(), 1, 60, None)];
    assert_eq!(shown(&out), expected, "also for the one who asks");
    let out = g.input(Input::Answer { login: "bob".into(), answer: action::VOTE_NO });
    assert_eq!(shown(&out)[1], ("bob".into(), 1, 60, Some(false)), "stays with the choice");
    assert_eq!(shown(&g.wait(12))[0].2, 50);
    // They may change their mind.
    let out = g.input(Input::Answer { login: "bob".into(), answer: action::VOTE_YES });
    assert_eq!(calls(&out), ["NextChallenge"]);
    for login in ["ann", "bob", "cat"] {
        assert!(out.contains(&Action::Hide { to: login.into(), slot: Slot::Vote }));
    }

    g.input(Input::MapBegan(map(2)));
    g.chat("ann", "/skip");
    let out = g.wait(60);
    assert!(said(&out, "Vote Failed"));
    assert!(out.contains(&Action::Hide { to: "ann".into(), slot: Slot::Vote }));
    assert!(said(&g.chat("ann", "/skip"), "Next vote available in 60 seconds"));
}

#[test]
fn spectators_do_not_block_a_vote() {
    let mut g = Game::with(&["ann", "bob"]);
    g.input(Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching: None });
    assert!(said(&g.chat("bob", "/skip"), "Spectators not allowed"));
    assert_eq!(calls(&g.chat("ann", "/skip")), ["NextChallenge"]);
}

#[test]
fn nobody_is_sent_to_the_spectators_for_doing_nothing() {
    let mut g = Game::with(&["idle"]);
    g.input(Input::Finish { login: "idle".into(), time: 0 });
    assert!((0..200).all(|_| forced(&g.wait(60), "idle").is_empty()));
}

/// The place of strangers only frees those it holds itself.
#[test]
fn a_player_who_is_away_is_not_freed_by_the_friends_around_them() {
    let mut g = private_server();
    g.input(Input::Joined(person("friend")));
    g.input(Input::Joined(person("stranger")));
    assert_eq!(forced(&g.chat("stranger", "/afk"), "stranger"), [1]);
    assert!(forced(&g.wait(60), "stranger").is_empty());
    g.input(changed("stranger", true));
    assert_eq!(forced(&g.wait(1), "stranger"), [0]);
}

#[test]
fn nobody_stays_locked_among_the_spectators() {
    let mut g = Game::with(&["ann", "bob"]);
    assert_eq!(forced(&g.chat("ann", "/afk"), "ann"), [1]);
    // The game server never does anything.
    assert!(forced(&g.wait(5 * 60 - 1), "ann").is_empty());
    assert_eq!(forced(&g.wait(1), "ann"), [0]);
    assert!(forced(&g.wait(20 * 60), "ann").is_empty());
    // Warden was relaunched in between.
    let locked = PlayerInfo { spectator: true, locked: true, ..person("ann") };
    g.input(Input::Started { map: map(1), maps: vec![map(1)], players: vec![locked, person("bob")], ranking: vec![] });
    let out = g.wait(1);
    assert_eq!((forced(&out, "ann"), forced(&out, "bob")), (vec![0], vec![]));
}

#[test]
fn a_player_who_is_away_watches_until_they_come_back() {
    let mut g = Game::with(&["ann", "bob"]);
    g.input(Input::Checkpoint { login: "ann".into(), time: 1_000, index: 0 });
    let out = g.chat("ann", "/afk");
    let line = out.iter().find_map(|a| match a {
        Action::Chat { to: None, text } => Some(text.clone()),
        _ => None,
    });
    assert!(line.unwrap().ends_with("$iAway From Keyboard!"));
    assert_eq!(calls(&out), ["ForceSpectator ann"]);
    assert!(calls(&g.wait(10)).is_empty(), "the game server did not do it yet");
    g.input(changed("ann", true));
    assert_eq!(forced(&g.wait(1), "ann"), [0]);
    // Somebody who watches already stays where they are.
    g.input(Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching: None });
    let out = g.chat("bob", "/afk");
    assert!(said(&out, "[bob] Away From Keyboard!") && calls(&out).is_empty(), "{:?}", chat(&out));
}

#[test]
fn only_the_one_who_joins_reads_the_message_for_them() {
    let words = "Ideas? $l[https://example.org]Discord$l.";
    let set = Settings { join_message: words.into(), ..settings() };
    let told = |out: &[Action]| -> Vec<Option<String>> {
        let to = |a: &Action| match a {
            Action::Chat { to, text } if text.ends_with(words) => Some(to.clone()),
            _ => None,
        };
        out.iter().filter_map(to).collect()
    };
    let mut g = Game::new(set);
    // Not those who were there when Warden was relaunched.
    assert!(told(&g.start(&["ann"])).is_empty());
    assert_eq!(told(&g.input(Input::Joined(person("bob")))), [Some("bob".to_owned())]);
    assert!(told(&Game::with(&[]).input(Input::Joined(person("bob")))).is_empty());
}

#[test]
fn arrivals_show_the_rank() {
    let mut g = Game::with(&[]);
    let out = g.input(Input::Joined(person("boss")));
    assert!(said(&out, "MasterAdmin: boss joined  Zone: France  Ladder: 42"), "{:?}", chat(&out));
    assert!(said(&g.input(Input::Joined(person("ann"))), "New Player: ann"));
    g.chat("boss", "/admin friend ann");
    g.now += 3 * 3600;
    assert!(said(&g.input(Input::Left { login: "ann".into() }), "ann left after 3h 00min"));
    assert!(said(&g.input(Input::Joined(person("ann"))), "Friend: ann joined"));
}

fn members_only() -> Settings {
    let join_servers = vec![("Other".into(), "other_login".into())];
    Settings { members_only: true, join_servers, ..settings() }
}

fn private_server() -> Game {
    let mut g = Game::new(members_only());
    g.store.write(Write::Rank { login: "friend".into(), rank: Rank::Friend, by: "boss".into(), at: 0 });
    g.store.flush();
    g.relaunch(members_only());
    g.start(&[]);
    g
}

/// What the game server is told about playing or watching: 1 forces to watch, 0 frees.
fn forced(actions: &[Action], login: &str) -> Vec<i64> {
    let calls = actions.iter().filter_map(|a| match a {
        Action::Call(c) if c.method == "ForceSpectator" && c.params[0].str() == login => Some(c.params[1].int()),
        _ => None,
    });
    calls.collect()
}

fn waits(actions: &[Action]) -> Option<&View> {
    actions.iter().find_map(|a| match a {
        Action::Show { view: view @ View::Door(_), .. } => Some(view),
        _ => None,
    })
}

fn changed(login: &str, spectator: bool) -> Input {
    Input::Changed { login: login.into(), nickname: String::new(), spectator, watching: None }
}

#[test]
fn dedimania_hears_who_plays_here() {
    let told = |actions: &[Action]| -> Vec<String> {
        let news = actions.iter().filter_map(|a| if let Action::TellDedimania(news) = a { Some(news) } else { None });
        let word = |p: &Presence| match p {
            Presence::Arrived(p) => format!("+{}", p.login),
            Presence::Left(login) => format!("-{login}"),
        };
        news.flatten().map(word).collect()
    };
    let left = |login: &str| Input::Left { login: login.into() };
    let mut g = Game::new(Settings { tell_dedimania: true, ..settings() });
    assert_eq!(told(&g.start(&["ann", "bob"])), ["+ann", "+bob"]);
    assert_eq!(told(&g.input(Input::Joined(person("cid")))), ["+cid"]);
    assert_eq!(told(&g.input(left("ann"))), ["-ann"]);
    assert!(told(&g.arrive(2)).is_empty(), "only when they come and leave");
    // The connection came back.
    assert_eq!(told(&g.start(&["bob", "cid", "dan"])), ["+dan"]);
    let lan = "eve_192.168.0.2_2350";
    assert!(told(&g.input(Input::Joined(person(lan)))).is_empty(), "no account");
    assert!(told(&g.input(left(lan))).is_empty());

    // A stranger who waits is not told, and a server may tell nothing.
    let mut g = Game::new(Settings { tell_dedimania: true, ..members_only() });
    g.start(&[]);
    assert!(told(&g.input(Input::Joined(person("ann")))).is_empty());
    assert!(told(&g.input(left("ann"))).is_empty());
    assert!(told(&Game::new(settings()).start(&["ann"])).is_empty());
}

#[test]
fn strangers_wait_for_a_member() {
    let mut g = private_server();
    let out = g.input(Input::Joined(person("stranger")));
    assert_eq!(calls(&out), ["ForceSpectator stranger"], "not sent away");
    assert_eq!(forced(&out, "stranger"), [1]);
    assert!(chat(&out).is_empty());
    let shown = waits(&out).expect("a window");
    for name in ["classic", "veil", "smoke", "midnight", "parchment", "compact"] {
        let page = warden::ui::theme(name).draw(shown);
        let tag = page.split('<').find(|tag| tag.contains("manialink=\"tmtp://#join=other_login\"")).unwrap();
        // The form that was seen to work in the game.
        assert!(
            tag.starts_with("label ") && tag.contains("focusareacolor2") && !tag.contains("style="),
            "{name}: {tag}"
        );
        assert!(!page.contains(" action="), "{name}: only links");
    }

    let out = g.input(Input::Joined(person("friend")));
    assert!(calls(&out).is_empty() && said(&out, "Friend: friend joined"));
    let out = g.tick();
    assert_eq!(forced(&out, "stranger"), [0], "may play");
    assert!(out.contains(&Action::Hide { to: "stranger".into(), slot: Slot::Window }));
    assert!(said(&out, "stranger joined"));
    // Once in, they stay in, even without a member.
    g.input(Input::Left { login: "friend".into() });
    assert!(forced(&g.tick(), "stranger").is_empty());
    assert!(forced(&g.input(changed("stranger", false)), "stranger").is_empty());
    assert_eq!(forced(&g.input(Input::Joined(person("late"))), "late"), [1]);
}

#[test]
fn nothing_lets_a_waiting_stranger_play() {
    let mut g = private_server();
    g.input(Input::Joined(person("stranger")));
    // The button of the game, or anything else that made them a player.
    g.input(changed("stranger", true));
    (0..2).for_each(|_| drop(g.tick()));
    assert_eq!(forced(&g.input(changed("stranger", false)), "stranger"), [1]);
    g.input(changed("stranger", true));
    g.input(Input::Left { login: "stranger".into() });
    // The game server refused: asked again, without end, and nobody is sent away.
    g.input(Input::Joined(person("stranger")));
    let again: Vec<i64> = (0..6).flat_map(|_| forced(&g.tick(), "stranger")).collect();
    assert_eq!(again, [1, 1, 1]);
    for _ in 0..600 {
        assert!(!calls(&g.tick()).iter().any(|c| c.starts_with("Kick")));
    }
    g.input(Input::Left { login: "stranger".into() });
    g.input(Input::Joined(person("stranger")));
    g.input(changed("stranger", true));
    // The chat, with and without commands, and every button.
    for line in ["/afk", "/play", "/w", "/c 1", "/admin next", "/extend", "/yes", "++", "hello"] {
        let out = g.chat("stranger", line);
        assert!(out.is_empty(), "{line}");
    }
    for answer in 0..3000 {
        let out = g.click("stranger", answer);
        assert!(out.is_empty(), "button {answer}");
    }
    for _ in 0..600 {
        assert!(forced(&g.tick(), "stranger").is_empty());
    }
    assert_eq!(forced(&g.input(Input::MapBegan(map(2))), "stranger"), [1]);
    // Whoever still finds a way is put back each time, but not in a fast loop.
    for _ in 0..20 {
        (0..2).for_each(|_| drop(g.tick()));
        assert_eq!(calls(&g.input(changed("stranger", false))), ["ForceSpectator stranger"]);
        assert!(calls(&g.input(changed("stranger", true))).is_empty());
        assert!(calls(&g.input(changed("stranger", false))).is_empty());
        g.input(changed("stranger", true));
    }
    // Leaving and coming back.
    g.input(Input::Left { login: "stranger".into() });
    assert_eq!(forced(&g.input(Input::Joined(person("stranger"))), "stranger"), [1]);
}

#[test]
fn an_old_release_does_not_free_a_waiting_stranger() {
    let mut g = private_server();
    g.input(Input::Joined(person("friend")));
    g.input(Input::Joined(person("stranger")));
    // Would be freed at the next second.
    assert_eq!(forced(&g.chat("stranger", "/afk"), "stranger"), [1]);
    g.input(changed("stranger", true));
    for login in ["stranger", "friend"] {
        g.input(Input::Left { login: login.into() });
    }
    g.input(Input::Joined(person("stranger")));
    assert!(!forced(&g.tick(), "stranger").contains(&0));
}

#[test]
fn a_waiting_stranger_counts_for_nothing() {
    let mut g = private_server();
    g.input(Input::Joined(person("stranger")));
    // The track starts again before the four hours, as if nobody was there.
    let mut calls_made = Vec::new();
    for _ in 0..240 {
        g.now += 60;
        calls_made.extend(calls(&g.input(Input::Tick)));
    }
    assert!(
        calls_made.iter().any(|c| c.starts_with("RestartChallenge")
            || c.starts_with("ChallengeRestart")
            || c.starts_with("NextChallenge")),
        "{calls_made:?}"
    );
    assert!(chat(&g.input(Input::Left { login: "stranger".into() })).is_empty());
}

#[test]
fn a_stranger_still_waits_after_a_relaunch() {
    let mut g = private_server();
    g.input(Input::Joined(person("stranger")));
    g.store.flush();
    g.relaunch(members_only());
    let out = g.start(&["stranger"]);
    assert_eq!(forced(&out, "stranger"), [1]);
    assert!(waits(&out).is_some());
    // A member is there when Warden comes back.
    g.store.flush();
    g.relaunch(members_only());
    g.start(&["stranger", "friend"]);
    assert_eq!(forced(&g.tick(), "stranger"), [0]);
    // Those who were let in still are.
    g.store.flush();
    g.relaunch(members_only());
    assert!(forced(&g.start(&["stranger"]), "stranger").is_empty());
}

#[test]
fn rights_follow_ranks() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    assert!(said(&g.chat("ann", "/admin kick bob"), "required admin rights"));
    g.chat("boss", "/admin mod ann");
    assert!(said(&g.chat("ann", "/admin mod bob"), "required admin rights"));
    assert!(said(&g.chat("ann", "/admin kick boss"), "is a MasterAdmin"));
    for line in
        ["/admin friend bob", "/friend bob", "/unfriend bob", "/mod bob", "/unmod ann", "/help run admin mod bob"]
    {
        assert!(said(&g.chat("ann", line), "required admin rights"), "only the master admin changes ranks: {line}");
    }
    for line in ["/players", "/ranks"] {
        let list = g.chat("ann", line);
        let words = ["friend", "Unfriend", "mod", "Remove"];
        let buttons = window(&list).rows.iter().flatten().filter(|c| c.action.is_some());
        assert!(!buttons.into_iter().any(|c| words.iter().any(|w| c.text.contains(w))), "{line}");
    }
    for line in ["/restart", "/res", "/admin restart", "/admin res", "/help run admin restart"] {
        let out = g.chat("ann", line);
        assert!(calls(&out).is_empty() && said(&out, "required admin rights"), "{line}");
    }
    assert!(!texts(&g.chat("ann", "/admin help")).iter().any(|r| r.contains("/restart")));
    g.chat("boss", "/admin friend bob");
    assert_eq!(calls(&g.chat("bob", "/next")), ["NextChallenge"]);
    assert!(said(&g.chat("bob", "/admin replay"), "required admin rights"));
    assert_eq!(calls(&g.chat("ann", "/admin kick bob being rude")), ["Kick bob"]);
    let help = g.chat("ann", "/admin help");
    let shown = |w: &str| window(&help).rows.iter().any(|r| r[0].text.contains(w));
    assert!(shown("/ban") && !shown("/delrec"));
}

#[test]
fn a_moderator_undoes_nothing_of_a_higher_rank() {
    let mut g = Game::with(&["ann", "bob", "carl", "eve", "boss"]);
    for line in ["/mod ann", "/mod carl", "/mute ann", "/mute bob", "/ban zoe forever"] {
        g.chat("boss", line);
    }
    assert!(said(&g.chat("ann", "/unmute ann"), "You are muted!"), "nobody lifts their own mute");
    assert!(said(&g.chat("ann", "/unmute bob"), "Only a MasterAdmin can undo this!"));
    assert!(said(&g.chat("ann", "/unban zoe"), "Only a MasterAdmin can undo this!"));
    assert!(said(&g.chat("ann", "/ban zoe 1"), "Only a MasterAdmin can undo this!"), "nor shorten a ban");
    g.store.flush();
    let mutes = g.store.reader().unwrap().mutes();
    assert_eq!(mutes, [("ann".into(), "boss".into()), ("bob".into(), "boss".into())], "known after a relaunch");
    let bans = g.chat("ann", "/bans");
    assert!(!texts(&bans).iter().any(|r| r.contains("Unban")));
    g.chat("ann", "/mute eve");
    assert!(said(&g.chat("carl", "/unmute eve"), "un-mutes eve"), "moderators are equal");
    let list = g.chat("carl", "/players");
    for row in &window(&list).rows {
        let buttons = row.iter().filter(|c| c.action.is_some()).count();
        let expected = match row[1].text.as_str() {
            "eve" => 4,
            "bob" => 3,
            _ => 0,
        };
        assert_eq!(buttons, expected, "only what would work on {}", row[1].text);
    }
    assert!(said(&g.chat("boss", "/unmute ann"), "un-mutes ann"));
    assert!(said(&g.chat("boss", "/unban zoe"), "un-bans zoe"));
}

#[test]
fn replay_waits_for_the_next_change() {
    let mut g = Game::with(&["ann", "boss"]);
    g.chat("ann", "/juke 3");
    g.chat("boss", "/mod ann");
    let out = g.chat("ann", "/replay");
    assert!(calls(&out).is_empty() && said(&out, "queues challenge for replay"));
    assert!(said(&g.chat("ann", "/replay"), "already getting replayed"));
    assert_eq!(calls(&g.chat("boss", "/next")), ["ChooseNextChallenge Challenges/1.Challenge.Gbx", "NextChallenge"]);
    g.input(Input::MapBegan(map(1)));
    g.input(Input::Racing(true));
    assert_eq!(
        calls(&g.chat("boss", "/next")),
        ["ChooseNextChallenge Challenges/3.Challenge.Gbx", "NextChallenge"],
        "only once more"
    );
}

/// Clicks through windows, from the one these actions show.
fn clicks(g: &mut Game, login: &str, mut out: Vec<Action>, labels: &[&str]) -> Vec<Action> {
    for label in labels {
        out = g.input(Input::Answer { login: login.into(), answer: button(&out, label) });
    }
    out
}

#[test]
fn a_button_opens_the_choices_of_warden() {
    let mut g = Game::with(&["ann"]);
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::WARDEN });
    assert_eq!(window(&out).title, "Warden");
}

#[test]
fn commands_run_from_the_menu() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    let home = g.chat("ann", "/help");
    assert!(!window(&home).rows.iter().any(|r| r[0].text.starts_with("Admin")), "only what this rank may do");
    let out = clicks(&mut g, "ann", home, &["Tracks", "/juke", "Map 2"]);
    assert!(said(&out, "Map 2 was added to the jukebox"));
    assert_eq!(window(&out).title, "Tracks", "back to the list");
    // The window of the menu leads back.
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::MENU });
    clicks(&mut g, "ann", out, &["Records"]);
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::BACK });
    assert_eq!(window(&out).title, "Commands");

    let out = g.chat("boss", "/help");
    let sure = clicks(&mut g, "boss", out, &["Admin: players", "/ban", "bob", "1 day", "No reason"]);
    assert!(calls(&sure).is_empty(), "asks before");
    assert!(window(&sure).rows[0][0].text.contains("bob$z: 1 day"));
    assert_eq!(calls(&clicks(&mut g, "boss", sure, &["Yes"])), ["Kick bob"]);
    assert!(said(&g.chat("ann", "/help do admin kick bob"), "required admin rights"));
    assert!(said(&g.chat("ann", "/help run admin kick bob"), "required admin rights"));
}

#[test]
fn a_click_on_a_record_compares_with_it() {
    let mut g = Game::with(&["ann", "bob"]);
    let times = |t: u32| [9_000, 19_000, t];
    let records = || ["x", "y", "z"].iter().zip([28_000, 29_000, 30_000]).map(|(l, t)| remote_record(l, t, &times(t)));
    let out = g.input(loaded(Remote::Dedimania, records().collect()));
    let panel = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Records(p), .. } if to == "ann" && p.panel == Panel::Rpg => {
                Some(p.list.rows.clone())
            }
            _ => None,
        })
    };
    let marked = |out: &[Action]| {
        let rows = panel(out).unwrap();
        rows.iter().filter(|r| r.compared).map(|r| r.rank.unwrap()).collect::<Vec<_>>()
    };
    let y = panel(&out).unwrap()[1].action.unwrap();
    let click = |g: &mut Game, answer| g.input(Input::Answer { login: "ann".into(), answer });
    let out = click(&mut g, y);
    assert!(said(&out, "Comparing with Dedi 2: y"));
    assert_eq!(marked(&out), [2]);
    let out = click(&mut g, y);
    assert!(said(&out, "Comparison off."));
    assert!(marked(&out).is_empty());

    // Somebody passed in between: the button still means the same player.
    let mut more: Vec<_> = records().collect();
    more.insert(0, remote_record("w", 27_000, &times(27_000)));
    g.input(loaded(Remote::Dedimania, more));
    assert!(said(&click(&mut g, y), "Comparing with Dedi 3: y"));
    // The line of the player: their own time, once there is one.
    let own = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Records(p), .. } if to == "ann" && p.panel == Panel::Local => {
                p.list.rows.iter().find(|r| r.own).map(|r| r.action)
            }
            _ => None,
        })
    };
    let out = g.drive("ann", &[10_000, 20_000, 31_000]);
    let mine = own(&out).unwrap().unwrap();
    assert!(said(&click(&mut g, mine), ": ann 31.00"));
    assert!(said(&click(&mut g, mine), "Comparison off."));
    // In the whole list too.
    let list = g.chat("ann", "/dedirecs");
    let line = button(&list, "z");
    assert!(said(&click(&mut g, line), "Comparing with Dedi 4: z"));
    // Buttons of the map before mean nothing.
    g.arrive(2);
    assert!(click(&mut g, y).is_empty());
}

#[test]
fn a_click_on_an_own_record_takes_that_one_and_no_other() {
    let begins = || {
        let mut g = Game::new(Settings { rpg_replays: true, tmx_replays: false, ..settings() });
        g.start(&["ann", "bob"]);
        g.drive("ann", &[10_000, 20_000, 31_000]);
        g.input(loaded(Remote::Rpg, vec![remote_record("x", 27_000, &[]), remote_record("ann", 28_000, &[])]));
        g.input(loaded(Remote::Dedimania, vec![remote_record("ann", 30_000, &[9_500, 19_500, 30_000])]));
        g
    };
    let marked =
        |g: &mut Game, list: &str| window(&g.chat("ann", list)).rows.iter().any(|r| r[0].text.starts_with("$ff0"));
    let click = |g: &mut Game, list: &str| {
        let out = g.chat("ann", list);
        let line = button(&out, "ann");
        g.input(Input::Answer { login: "ann".into(), answer: line })
    };
    let answer =
        |result| Input::RpgReplay { uid: "uid1".into(), login: "ann".into(), time: 28_000, result: Ok(result) };

    // Its checkpoints are read, although others of the player are known.
    let mut g = begins();
    let out = click(&mut g, "/rpgrecs");
    assert!(said(&out, "Getting RPG 2 checkpoint times"));
    assert!(!said(&out, "Comparing with"));
    let line = compared(&out, "ann").unwrap();
    assert_eq!((line.reference.as_str(), line.comparison), ("RPG 2", Comparison::Loading));
    let asks = |a: &Action| matches!(a, Action::ReadRpgReplay { login, time: 28_000, .. } if login == "ann");
    g.wait(1);
    let out = g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    assert!(out.into_iter().chain(g.wait(5)).any(|a| asks(&a)));
    let out = g.input(answer(Some((Upload::Tmrpg, vec![9_000, 19_000, 28_000], vec![]))));
    assert!(said(&out, "Comparing with RPG 2: ann 28.00"));

    // Nobody has them: said, and nothing else takes its place.
    let mut g = begins();
    click(&mut g, "/rpgrecs");
    g.wait(1);
    g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    g.wait(5);
    let out = g.input(answer(None));
    assert_eq!(chat(&out), [("ann".into(), "> No checkpoint times for RPG 2.".into())]);
    assert_eq!(compared(&out, "ann").unwrap().reference, "RPG 2");

    // The other lists too, with the line that is marked. A second click ends it.
    for (list, label) in [("/recs", "Local 1: ann 31.00"), ("/dedirecs", "Dedi 1: ann 30.00")] {
        g.chat("ann", "/c off");
        assert!(said(&click(&mut g, list), &format!("Comparing with {label}")));
        assert!(marked(&mut g, list));
        assert!(!marked(&mut g, "/rpgrecs"));
        assert!(said(&click(&mut g, list), "Comparison off."));
    }
    // From the best time of all lists, a click on another one is no second click.
    assert!(said(&g.chat("ann", "/c me"), "Comparing with Dedi 1"));
    assert!(said(&click(&mut g, "/recs"), "Comparing with Local 1"));
    assert!(said(&g.chat("ann", "/c me dedi"), "Comparing with Dedi 1"));

    // It stays the player's own when its rank changes.
    let more = [("y", 29_000), ("ann", 30_000)].map(|(l, t)| remote_record(l, t, &[9_500, 19_500, t]));
    g.input(loaded(Remote::Dedimania, more.into()));
    let out = g.input(Input::Checkpoint { login: "ann".into(), time: 10_000, index: 0 });
    assert_eq!(compared(&out, "ann").unwrap().reference, "Dedi 2");
    assert!(said(&g.chat("bob", "/c me dedi"), "You have no Dedi record on this track!"));
}

#[test]
fn the_players_who_are_there_are_marked_in_the_records() {
    let mut g = Game::with(&["ann", "bob"]);
    let times = |t: u32| [9_000, 19_000, t];
    let mut records: Vec<_> =
        ["ann", "x", "bob"].iter().zip([28_000, 29_000, 30_000]).map(|(l, t)| remote_record(l, t, &times(t))).collect();
    records.extend((0..30).map(|i| remote_record(&format!("n{i}"), 31_000 + i, &times(31_000 + i))));
    records[20].login = "eve".into();
    g.input(loaded(Remote::Dedimania, records.clone()));
    g.input(loaded(Remote::Rpg, records));
    // Not one's own line, which has its colour.
    for command in ["/dedirecs", "/rpgrecs"] {
        assert_eq!(window(&g.chat("ann", command)).marked, [2]);
        assert_eq!(window(&g.chat("bob", command)).marked, [0]);
    }
    g.input(Input::Joined(person("eve")));
    let first = window(&g.chat("ann", "/rpgrecs")).clone();
    assert_eq!(first.marked, [2]);
    let next = g.input(Input::Answer { login: "ann".into(), answer: action::NEXT_PAGE });
    let next = window(&next);
    assert_eq!(next.marked, [20 - first.rows.len()]);
    assert_eq!(next.rows[next.marked[0]][2].text, "eve");
    g.drive("bob", &[10_000, 20_000, 31_000]);
    assert_eq!(window(&g.chat("ann", "/recs")).marked, [0]);
}

/// The window on the screen after these actions, when it changed.
fn window_after(actions: &[Action], login: &str) -> Option<Option<warden::ui::Window>> {
    actions.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::Window(w), .. } if to == login => Some(Some(w.clone())),
        Action::Hide { to, slot: Slot::Window } if to == login => Some(None),
        _ => None,
    })
}

#[test]
fn no_command_of_the_menu_is_a_dead_end() {
    let fresh = || {
        let mut g = Game::with(&["ann", "bob", "boss"]);
        g.drive("ann", &[10_000, 20_000, 30_000]);
        for line in ["/admin friend ann", "/admin mod bob", "/admin mute ann", "/admin ban zoe 1", "/juke 2"] {
            g.chat("boss", line);
        }
        g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[9_000, 19_000, 28_000])]));
        g.input(loaded(Remote::Dedimania, vec![remote_record("x", 28_000, &[9_000, 19_000, 28_000])]));
        g.chat("boss", "hello");
        g
    };
    let click = |g: &mut Game, answer| g.input(Input::Answer { login: "boss".into(), answer });
    let home = window(&fresh().chat("boss", "/help")).clone();
    assert!(!home.back, "typed in the chat");
    let mut seen = 0;
    for group in &home.rows {
        let rows = window(&fresh().chat("boss", &format!("/help in {}", group[0].text))).rows.len();
        for n in 0..rows {
            let mut g = fresh();
            let out = g.chat("boss", "/help");
            let list = window(&clicks(&mut g, "boss", out, &[&group[0].text])).clone();
            assert!(list.back);
            let name = &list.rows[n][0].text;
            // Takes the first choice each time, until the command is run.
            let mut now = list.clone();
            let mut next = list.rows[n][0].action;
            for _ in 0..6 {
                let out = match next {
                    Some(action) => click(&mut g, action),
                    None => g.chat("boss", if now.title == "Remove a track" { "/ remove" } else { "/ 5" }),
                };
                match window_after(&out, "boss") {
                    Some(shown) => now = shown.unwrap_or_else(|| panic!("{name} closes the menu")),
                    None => break,
                }
                if !now.title.starts_with('/') && !["Are you sure?", "Remove a track"].contains(&&*now.title) {
                    break;
                }
                let first = now.rows.iter().flatten().find_map(|c| c.action);
                next = first.filter(|_| now.title != "Remove a track");
            }
            if now.title != list.title && now.title != "Commands" {
                assert!(now.back, "{name}: no way back from {}", now.title);
                let out = click(&mut g, action::BACK);
                now = window_after(&out, "boss").unwrap().unwrap();
            }
            let expected = if name.contains("/help") { "Commands" } else { &list.title };
            assert_eq!(&now.title, expected, "{name}");
            seen += 1;
        }
    }
    assert!(seen > 40);
}

#[test]
fn windows_lead_back_to_the_one_before() {
    let mut g = Game::new(settings());
    let maps: Vec<_> = (1..=40).map(map).collect();
    g.input(Input::Started { map: map(1), maps, players: vec![person("ann")], ranking: vec![] });
    let click = |g: &mut Game, answer| g.input(Input::Answer { login: "ann".into(), answer });
    let out = g.chat("ann", "/help");
    let out = clicks(&mut g, "ann", out, &["Tracks", "/list", "All tracks"]);
    assert!(window(&out).back);
    // The same list, on the same page.
    click(&mut g, action::NEXT_PAGE);
    assert_eq!(window(&click(&mut g, action::BACK)).title, "Tracks");
    assert_eq!(window(&click(&mut g, action::BACK)).title, "Commands");
    let out = g.chat("ann", "/warden");
    assert!(!window(&out).back, "typed: nothing before it");
    let out = clicks(&mut g, "ann", out, &["Server tiles"]);
    assert!(!window(&out).back, "still the same window");
    click(&mut g, action::CLOSE);
    assert!(click(&mut g, action::BACK).is_empty());
}

#[test]
fn the_menu_takes_a_text_from_the_chat() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    let ask = |g: &mut Game| {
        let out = g.chat("ann", "/help pm");
        clicks(g, "ann", out, &["bob"])
    };
    ask(&mut g);
    // Words without a slash are for everybody, as ever.
    assert!(!said(&g.chat("ann", "hello all"), "hello all"));
    assert!(said(&g.chat("ann", "/ map is hard"), "map is hard"));
    assert!(said(&g.chat("ann", "/ too late"), "Unknown command"), "once only");
    // Another command replaces the question, and time ends it.
    ask(&mut g);
    g.chat("ann", "/map");
    assert!(said(&g.chat("ann", "/ hello"), "Unknown command"));
    ask(&mut g);
    assert!(g.wait(61).contains(&Action::Hide { to: "ann".into(), slot: Slot::Window }));
    assert!(said(&g.chat("ann", "/ hello"), "Unknown command"));

    let out = g.chat("boss", "/help do admin password");
    clicks(&mut g, "boss", out, &["Write it"]);
    assert_eq!(calls(&g.chat("boss", "/ secret")), ["SetServerPassword secret"]);
    // Words to look for in a long list of tracks.
    let out = g.chat("ann", "/help juke");
    clicks(&mut g, "ann", out, &["Search"]);
    let found = g.chat("ann", "/ map 3");
    assert_eq!(window(&found).rows.len(), 1);
    assert!(said(&clicks(&mut g, "ann", found, &["Map 3"]), "Map 3 was added to the jukebox"));
}

#[test]
fn bans_end_by_themselves() {
    let mut g = Game::with(&["ann", "boss"]);
    let choice = g.chat("boss", "/admin ban ann");
    assert!(calls(&choice).is_empty(), "the length is asked first");
    let out = g.input(Input::Answer { login: "boss".into(), answer: button(&choice, "1 hour") });
    assert_eq!(calls(&out), ["Kick ann"]);
    g.input(Input::Left { login: "ann".into() });
    assert_eq!(calls(&g.input(Input::Joined(person("ann")))), ["Kick ann"]);
    g.now += 3601;
    assert!(calls(&g.input(Input::Joined(person("ann")))).is_empty());
}

#[test]
fn other_sites_are_read_once_and_only_for_somebody() {
    let mut g = Game::new(settings());
    let loads = |a: &[Action]| a.iter().filter(|a| matches!(a, Action::LoadRemote { .. })).count();
    assert_eq!(loads(&g.start(&[])), 0);
    assert_eq!(loads(&g.input(Input::Joined(person("ann")))), 2);
    assert_eq!(loads(&g.input(Input::Joined(person("bob")))), 0);
}

#[test]
fn unknown_maps_need_a_confirmation() {
    let mut g = Game::with(&["boss"]);
    let out = g.chat("boss", "/admin add 123");
    assert!(out.contains(&Action::AddFromTmx { by: "boss".into(), id: 123, confirmed: false }));
    let result = Ok(TmxResult::NeedsConfirmation { name: "New".into() });
    let ask = g.input(Input::TmxMap { by: "boss".into(), id: 123, result });
    let out = g.input(Input::Answer { login: "boss".into(), answer: button(&ask, "Add") });
    assert!(out.contains(&Action::AddFromTmx { by: "boss".into(), id: 123, confirmed: true }));
    let out = g.input(Input::TmxMap { by: "boss".into(), id: 123, result: Ok(TmxResult::Added(map(9))) });
    assert_eq!(calls(&out), ["SaveMatchSettings MatchSettings/warden.txt"]);
    assert!(said(&out, "adds track: Map 9"));
}

#[test]
fn play_time_is_counted_per_map_and_mode() {
    let mut g = Game::with(&["ann"]);
    g.now += 100;
    g.input(Input::Changed { login: "ann".into(), nickname: "ann".into(), spectator: true, watching: None });
    g.now += 50;
    let out = g.input(Input::Left { login: "ann".into() });
    let time = out.iter().find_map(|a| match a {
        Action::Save(Write::PlayTime { spectating, seconds, .. }) => Some((*spectating, *seconds)),
        _ => None,
    });
    assert_eq!(time, Some((true, 50)));
}

/// What is saved for the time behind the wheel.
fn driven(actions: &[Action]) -> i64 {
    let seconds = |a: &Action| match a {
        Action::Save(Write::PlayTime { spectating: false, seconds, .. }) => Some(*seconds),
        _ => None,
    };
    actions.iter().filter_map(seconds).sum()
}

fn restart(login: &str) -> Input {
    Input::Finish { login: login.into(), time: 0 }
}

/// How long ann played: `play` begins when the game puts her at the start.
fn played(play: impl FnOnce(&mut Game)) -> i64 {
    let mut g = Game::with(&[]);
    g.input(Input::Joined(person("ann")));
    g.input(restart("ann"));
    play(&mut g);
    let last = driven(&g.input(Input::Left { login: "ann".into() }));
    g.saved + last
}

#[test]
fn standing_still_in_the_middle_of_a_run_counts() {
    let time = played(|g| {
        g.pass_time(60);
        g.pass("ann", 0, 60_000);
        // One hour without anything, and one more try at the same place.
        g.pass_time(3_600);
        g.pass("ann", 1, 3_660_000);
        g.pass_time(1_800);
    });
    assert_eq!(time, 60 + 3_600 + 1_800);
}

#[test]
fn a_player_at_the_start_without_a_sign_of_life_is_away() {
    assert_eq!(played(|g| g.pass_time(899)), 899);
    assert_eq!(played(|g| g.pass_time(7_200)), 900);
    // The time goes on with the first sign, and stops again later.
    let time = played(|g| {
        g.pass_time(7_200);
        g.input(restart("ann"));
        g.pass_time(7_200);
        g.pass("ann", 0, 7_200_000);
        g.pass_time(1_200);
    });
    assert_eq!(time, 900 + 900 + 1_200);
}

#[test]
fn every_sign_of_life_keeps_the_play_time_going() {
    let signs: [fn(&mut Game); 4] = [
        |g| drop(g.chat("ann", "hello")),
        |g| drop(g.chat("ann", "/list")),
        |g| drop(g.input(Input::Answer { login: "ann".into(), answer: action::MAP })),
        |g| drop(g.input(restart("ann"))),
    ];
    for sign in signs {
        let time = played(|g| {
            for _ in 0..6 {
                g.pass_time(800);
                sign(g);
            }
        });
        assert_eq!(time, 4_800);
    }
}

#[test]
fn after_a_finish_a_player_may_be_away() {
    let time = played(|g| {
        g.pass_time(30);
        g.drive("ann", &[9_000, 19_000, 30_000]);
        g.pass_time(3_600);
    });
    assert_eq!(time, 30 + 900);
}

/// The game puts everybody at the start of a new track, also who is away.
#[test]
fn a_new_track_is_no_sign_of_life() {
    let time = played(|g| {
        g.pass_time(3_600);
        g.saved += driven(&g.input(Input::MapEnded));
        g.arrive(2);
        g.pass_time(4);
        g.input(restart("ann"));
        g.pass_time(2);
        g.input(restart("ann"));
        g.pass_time(3_600);
    });
    assert_eq!(time, 900);
}

#[test]
fn panels_can_be_hidden_for_good() {
    let mut g = Game::with(&["ann"]);
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::TOGGLE_PANELS });
    assert!(out.contains(&Action::Hide { to: "ann".into(), slot: Slot::Records }));
    g.input(Input::Left { login: "ann".into() });
    let out = g.input(Input::Joined(person("ann")));
    assert!(!out.iter().any(|a| matches!(a, Action::Show { view: View::Records(_), .. })));
}

/// What a player has on the screen after all this, among `slots`.
fn seen(before: &mut Vec<Slot>, actions: &[Action], login: &str) -> Vec<Slot> {
    for action in actions {
        match action {
            Action::Show { to, view, .. } if to == login => {
                before.retain(|s| *s != view.slot());
                before.push(view.slot());
            }
            Action::Hide { to, slot } if to == login => before.retain(|s| s != slot),
            _ => {}
        }
    }
    before.clone()
}

/// Ann with her panels hidden while she drives, and what she sees.
fn clearing() -> (Game, Vec<Slot>) {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(3), ..map(1) };
    let players = vec![person("ann"), person("bob")];
    let started = g.input(Input::Started { map: long.clone(), maps: vec![long, map(2)], players, ranking: vec![] });
    g.now += 10;
    let mut screen = Vec::new();
    seen(&mut screen, &started, "ann");
    let out = g.chat("ann", "/w driving");
    assert!(said(&out, "hidden while you drive"), "{:?}", chat(&out));
    seen(&mut screen, &out, "ann");
    assert!(screen.contains(&Slot::Live) && screen.contains(&Slot::Map), "she does not drive yet");
    (g, screen)
}

impl Game {
    fn finish(&mut self, login: &str, time: u32) -> Vec<Action> {
        self.input(Input::Finish { login: login.into(), time })
    }
}

const CLEARED: [Slot; 5] = [Slot::Live, Slot::Map, Slot::Karma, Slot::Records, Slot::Menu];

#[test]
fn panels_leave_the_screen_at_the_first_checkpoint() {
    let (mut g, mut screen) = clearing();
    seen(&mut screen, &g.finish("ann", 0), "ann");
    // However long it takes, and after another restart too.
    seen(&mut screen, &g.wait(30), "ann");
    seen(&mut screen, &g.finish("ann", 0), "ann");
    let still = seen(&mut screen, &g.wait(30), "ann");
    assert!(CLEARED.iter().all(|s| still.contains(s)), "{still:?}");
    let out = g.pass("ann", 0, 60_000);
    assert!(!out.iter().any(|a| matches!(a, Action::Hide { to, .. } if to == "bob")), "only for her");
    let gone = seen(&mut screen, &out, "ann");
    assert!(CLEARED.iter().all(|s| !gone.contains(s)), "{gone:?}");
    assert!(![Slot::Counter, Slot::Compare].iter().any(|s| gone.contains(s)), "all means all: {gone:?}");
    assert!(gone.contains(&Slot::Keys), "F5 to F7 still work");
    // What changes meanwhile does not bring them back, and is there afterwards.
    let out = g.pass("bob", 0, 10_000);
    assert!(!seen(&mut screen, &out, "ann").contains(&Slot::Live));
    seen(&mut screen, &g.tick(), "ann");
    // Back at the start, all of it is there again.
    let out = g.finish("ann", 0);
    let live = out.iter().find_map(|a| match a {
        Action::Show { to, view: View::Live(live), .. } if to == "ann" => Some(live.clone()),
        _ => None,
    });
    assert_eq!(live.unwrap().rows[0].passed, 1);
    let back = seen(&mut screen, &out, "ann");
    assert!(CLEARED.iter().all(|s| back.contains(s)), "{back:?}");
}

#[test]
fn panels_come_back_when_the_player_stops() {
    use warden::ui::Edit;
    let (mut g, mut screen) = clearing();
    let there = |screen: &[Slot]| CLEARED.iter().filter(|s| screen.contains(s)).count();
    // The first checkpoint is enough, even without a restart.
    assert_eq!(there(&seen(&mut screen, &g.pass("ann", 0, 10_000), "ann")), 0);
    seen(&mut screen, &g.pass("ann", 1, 20_000), "ann");
    // The line itself does not count as driving on.
    seen(&mut screen, &g.pass("ann", 2, 30_000), "ann");
    assert_eq!(there(&seen(&mut screen, &g.finish("ann", 30_000), "ann")), CLEARED.len());
    seen(&mut screen, &g.pass("ann", 0, 10_000), "ann");
    let watch = |spectator| Input::Changed { login: "ann".into(), nickname: "ann".into(), spectator, watching: None };
    assert_eq!(there(&seen(&mut screen, &g.input(watch(true)), "ann")), CLEARED.len(), "spectators see all");
    // Back on the track, the game puts them at the start: they may not be ready.
    seen(&mut screen, &g.input(watch(false)), "ann");
    seen(&mut screen, &g.finish("ann", 0), "ann");
    assert_eq!(there(&seen(&mut screen, &g.wait(30), "ann")), CLEARED.len());
    // While the panels are arranged, all of them are there.
    assert_eq!(there(&seen(&mut screen, &g.pass("ann", 0, 10_000), "ann")), 0);
    assert_eq!(there(&seen(&mut screen, &g.chat("ann", "/w edit"), "ann")), CLEARED.len());
    assert_eq!(there(&seen(&mut screen, &g.click("ann", Edit::Done.action()), "ann")), 0);
    // The scoreboard still has its room, and the others are back.
    let ended = seen(&mut screen, &g.input(Input::MapEnded), "ann");
    assert!(ended.contains(&Slot::Live) && ended.contains(&Slot::Menu) && !ended.contains(&Slot::Records), "{ended:?}");
    assert_eq!(there(&seen(&mut screen, &g.arrive(2), "ann")), CLEARED.len());
}

#[test]
fn f7_shows_the_panels_until_the_next_start() {
    let (mut g, mut screen) = clearing();
    let f7 = |g: &mut Game| g.click("ann", action::TOGGLE_PANELS);
    seen(&mut screen, &g.pass("ann", 0, 10_000), "ann");
    assert!(seen(&mut screen, &f7(&mut g), "ann").contains(&Slot::Live));
    assert!(seen(&mut screen, &g.pass("ann", 1, 20_000), "ann").contains(&Slot::Live), "for the whole run");
    // Then it does what it always did.
    assert!(!seen(&mut screen, &f7(&mut g), "ann").contains(&Slot::Live));
    assert!(seen(&mut screen, &f7(&mut g), "ann").contains(&Slot::Live));
    seen(&mut screen, &g.finish("ann", 0), "ann");
    assert!(!seen(&mut screen, &g.pass("ann", 0, 10_000), "ann").contains(&Slot::Live), "the next run");
    // Asked for by its name, it is there too.
    assert!(seen(&mut screen, &g.chat("ann", "/cplive"), "ann").contains(&Slot::Live));
    // All were hidden before: F7 brings them back at once.
    seen(&mut screen, &g.finish("ann", 0), "ann");
    seen(&mut screen, &f7(&mut g), "ann");
    seen(&mut screen, &g.pass("ann", 0, 10_000), "ann");
    assert!(seen(&mut screen, &f7(&mut g), "ann").contains(&Slot::Live));
}

#[test]
fn each_panel_may_leave_the_screen_by_itself() {
    use warden::ui::Edit;
    let mut g = Game::with(&["ann"]);
    g.now += 10;
    let state = |out: &[Action], state: &str| {
        let row = texts(out).into_iter().find(|r| r.contains("Hide panels while driving")).unwrap();
        assert!(row.ends_with(state), "{row}");
    };
    let choose = |g: &mut Game, panel: Panel, own: Option<bool>| {
        g.chat("ann", "/w edit");
        g.click("ann", Edit::Pick(panel).action());
        g.click("ann", Edit::Clear(own).action());
        g.click("ann", Edit::Done.action())
    };
    let drive = |g: &mut Game| {
        let mut screen = vec![];
        seen(&mut screen, &g.chat("ann", "/w theme classic"), "ann");
        let gone = seen(&mut screen, &g.pass("ann", 0, 10_000), "ann");
        g.finish("ann", 0);
        [Slot::Counter, Slot::Live, Slot::Map].map(|slot| gone.contains(&slot))
    };
    state(&g.chat("ann", "/w"), "Off");
    assert_eq!(drive(&mut g), [true, true, true]);
    // One alone, then all but one: its own choice always wins.
    choose(&mut g, Panel::Live, Some(true));
    state(&g.chat("ann", "/w"), "Off$g, except 1");
    assert_eq!(drive(&mut g), [true, false, true]);
    choose(&mut g, Panel::Counter, Some(false));
    let window = g.chat("ann", "/w");
    state(&g.click("ann", button(&window, "Hide panels while driving")), "On$g, except 1");
    assert_eq!(drive(&mut g), [true, false, false]);
    // It is kept for the next visit.
    g.store.flush();
    g.input(Input::Left { login: "ann".into() });
    g.input(Input::Joined(person("ann")));
    state(&g.chat("ann", "/w"), "On$g, except 1");
    assert_eq!(drive(&mut g), [true, false, false]);
    // Without a choice of its own, it does as the others.
    choose(&mut g, Panel::Counter, None);
    state(&g.chat("ann", "/w"), "On");
    assert_eq!(drive(&mut g), [false, false, false]);
    // A reset forgets the choices of the panels, not the one for all.
    choose(&mut g, Panel::Counter, Some(false));
    g.chat("ann", "/w reset");
    g.click("ann", Edit::Done.action());
    state(&g.chat("ann", "/w"), "On");
    // The keys of a vote need its panel, and nobody drives while they watch.
    for panel in [Panel::Vote, Panel::Sectors] {
        choose(&mut g, panel, Some(false));
    }
    state(&g.chat("ann", "/w"), "On");
}

#[test]
fn a_click_in_the_list_goes_through_three_states() {
    use warden::ui::{Chat, Edit};
    let mut g = Game::with(&["ann"]);
    g.now += 10;
    // Whether it is there, and whether it leaves for the race.
    let state = |out: &[Action], panel: Panel| {
        let editor = out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Editor(editor), .. } => Some(editor.clone()),
            _ => None,
        });
        let editor = editor.unwrap();
        let hidden = editor.panels.iter().find(|(p, _)| *p == panel).unwrap().1.hidden;
        (!hidden, !hidden && editor.clearing.takes(panel), editor.clearing.own.contains_key(&panel))
    };
    let (shown, race, off) = ((true, false), (true, true), (false, false));
    g.chat("ann", "/w edit");
    let click = |g: &mut Game, panel: Panel| {
        let (there, clears, own) = state(&g.click("ann", Edit::Cycle(panel).action()), panel);
        ((there, clears), own)
    };
    // One with a place, and one of those that are on or off.
    for panel in [Panel::Map, Panel::Live] {
        assert_eq!(click(&mut g, panel), (race, true));
        assert_eq!(click(&mut g, panel).0, off);
        assert_eq!(click(&mut g, panel), (shown, false), "as all the others again");
    }
    // One that is off at first, and one that players never see while they drive.
    assert_eq!([(); 3].map(|()| click(&mut g, Panel::Tiles).0), [shown, race, off]);
    assert_eq!([(); 2].map(|()| click(&mut g, Panel::Sectors).0), [off, shown]);
    // The choice of one wins over the one for all.
    g.click("ann", Edit::ClearAll.action());
    assert_eq!(click(&mut g, Panel::Map).0, off, "it was hidden with all of them");
    assert_eq!(click(&mut g, Panel::Map), (shown, true));
    assert_eq!(click(&mut g, Panel::Map), (race, false));
    // The vote is always there.
    let vote = g.click("ann", Edit::Cycle(Panel::Vote).action());
    assert_eq!(state(&vote, Panel::Vote), (true, false, false));
    // The chat does the same.
    let mut now = Chat::Shown;
    for chat in [Chat::Driving, Chat::Hidden, Chat::Shown] {
        let out = g.click("ann", Edit::Chat(now.next()).action());
        now = out
            .iter()
            .rev()
            .find_map(|a| match a {
                Action::Show { view: View::Editor(editor), .. } => Some(editor.chat),
                _ => None,
            })
            .unwrap();
        assert_eq!(now, chat);
    }
}

#[test]
fn the_chat_leaves_the_screen_when_asked_for() {
    use warden::ui::{Chat, Edit};
    let mut g = Game::with(&["ann"]);
    g.now += 10;
    let chat = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Game { chat, .. }, .. } => Some(*chat),
            _ => None,
        })
    };
    // Not with the panels.
    g.chat("ann", "/w driving");
    assert_eq!(chat(&g.pass("ann", 0, 10_000)), Some(true));
    g.finish("ann", 0);
    let window = g.chat("ann", "/w");
    let out = g.click("ann", button(&window, "Hide chat while driving"));
    assert!(said(&out, "will hide while you drive"), "{:?}", self::chat(&out));
    assert_eq!(chat(&g.wait(30)), None, "not at the start");
    assert_eq!(chat(&g.pass("ann", 0, 10_000)), Some(false));
    assert_eq!(chat(&g.pass("ann", 1, 20_000)), None, "told once");
    // F7, a stop and `/w edit` bring it back.
    assert_eq!(chat(&g.click("ann", action::TOGGLE_PANELS)), Some(true));
    g.finish("ann", 0);
    assert_eq!(chat(&g.pass("ann", 0, 10_000)), Some(false));
    assert_eq!(chat(&g.finish("ann", 0)), Some(true));
    assert_eq!(chat(&g.pass("ann", 0, 10_000)), Some(false));
    assert_eq!(chat(&g.chat("ann", "/w edit")), Some(true));
    // The cross takes it away for good, and the same place gives it back.
    let button = |out: &[Action]| {
        let corner = out.iter().rev().find_map(|a| match a {
            Action::Show { view: view @ View::ChatCorner(_), .. } => Some(warden::ui::theme("classic").draw(view)),
            _ => None,
        });
        // The same cross as on CP Live, or what brings the chat back.
        let page = corner.unwrap();
        let (cross, back) = (page.contains("substyle=\"Close\""), page.contains("Show chat"));
        assert_ne!(cross, back);
        back
    };
    let out = g.click("ann", Edit::Chat(Chat::Hidden).action());
    assert_eq!((chat(&out), button(&out)), (Some(false), true));
    g.click("ann", Edit::Done.action());
    assert_eq!(chat(&g.finish("ann", 0)), Some(false), "even at the start");
    g.store.flush();
    g.input(Input::Left { login: "ann".into() });
    assert_eq!(chat(&g.input(Input::Joined(person("ann")))), Some(false));
    assert!(texts(&g.chat("ann", "/w")).iter().any(|row| row.contains("Always hidden")));
    let out = g.chat("ann", "/w edit");
    assert_eq!((chat(&out), button(&out)), (Some(false), true));
    let out = g.click("ann", Edit::Chat(Chat::Shown).action());
    assert_eq!((chat(&out), button(&out)), (Some(true), false));
    // A reset gives it back too, whatever was chosen.
    for choice in [Chat::Hidden, Chat::Driving] {
        g.finish("ann", 0);
        g.chat("ann", "/w edit");
        g.click("ann", Edit::Chat(choice).action());
        assert!(texts(&g.click("ann", Edit::ResetAll.action())).iter().any(|row| row.contains("Chat")), "{choice:?}");
        let out = g.chat("ann", "/w reset");
        let corner = |a: &Action| matches!(a, Action::Show { view: View::ChatCorner(Chat::Shown), .. });
        assert!(out.iter().any(corner), "{choice:?}");
        g.click("ann", Edit::Done.action());
        assert_ne!(chat(&g.pass("ann", 0, 10_000)), Some(false), "{choice:?}");
    }
    // It is one choice: hidden while they drive, it is no longer hidden for good.
    g.finish("ann", 0);
    g.click("ann", Edit::Chat(Chat::Hidden).action());
    assert_eq!(chat(&g.chat("ann", "/w chat")), Some(true));
    assert_eq!(chat(&g.pass("ann", 0, 10_000)), Some(false));
    // Both choices are in the window in the middle too.
    g.finish("ann", 0);
    g.chat("ann", "/w edit");
    g.click("ann", Edit::ClearChat.action());
    g.click("ann", Edit::ClearAll.action());
    g.click("ann", Edit::Done.action());
    let out = g.pass("ann", 0, 10_000);
    assert_eq!(chat(&out), None);
    assert!(!out.iter().any(|a| matches!(a, Action::Hide { slot: Slot::Map, .. })));
}

#[test]
fn the_cross_of_the_chat_is_there_without_the_editor() {
    use warden::ui::{Chat, Edit};
    // The cross above the button of the game, and whether the chat is there.
    #[derive(Debug, Default)]
    struct Seen {
        cross: Option<Chat>,
        chat: bool,
    }
    fn look(seen: &mut Seen, out: &[Action]) -> (Option<Chat>, bool) {
        for action in out {
            match action {
                Action::Show { to, view: View::ChatCorner(chat), .. } if to == "ann" => seen.cross = Some(*chat),
                Action::Hide { to, slot: Slot::ChatCorner } if to == "ann" => seen.cross = None,
                Action::Show { to, view: View::Game { chat, .. }, .. } if to == "ann" => seen.chat = *chat,
                _ => {}
            }
        }
        (seen.cross, seen.chat)
    }
    let shown = (Some(Chat::Shown), true);
    let (mut g, mut seen) = (Game::new(settings()), Seen::default());
    let players = vec![person("ann"), person("bob")];
    let started = g.input(Input::Started { map: map(1), maps: vec![map(1)], players, ranking: vec![] });
    g.now += 10;
    assert_eq!(look(&mut seen, &started), shown);
    // Hidden while they drive: only they are told, and the chat is still there.
    let warning = "The chat will hide while you drive.";
    let out = g.click("ann", Edit::Chat(Chat::Driving).action());
    assert_eq!(look(&mut seen, &out), (Some(Chat::Driving), true));
    let told: Vec<_> = chat(&out).into_iter().filter(|(_, text)| text.contains(warning)).map(|(to, _)| to).collect();
    assert_eq!(told, ["ann"]);
    assert!(!out.iter().any(|a| matches!(a, Action::Show { view: View::Editor(_), .. })), "the editor stays closed");
    // A late click does not go further, and says nothing more.
    let late = g.click("ann", Edit::Chat(Chat::Driving).action());
    assert_eq!((look(&mut seen, &late), said(&late, warning)), ((Some(Chat::Driving), true), false));
    // The cross stays in the race, without the chat.
    assert_eq!(look(&mut seen, &g.pass("ann", 0, 10_000)), (Some(Chat::Driving), false));
    assert_eq!(look(&mut seen, &g.finish("ann", 0)), (Some(Chat::Driving), true));
    // Then for good, and back.
    let out = g.click("ann", Edit::Chat(Chat::Hidden).action());
    assert_eq!((look(&mut seen, &out), said(&out, warning)), ((Some(Chat::Hidden), false), false));
    assert_eq!(look(&mut seen, &g.click("ann", Edit::Chat(Chat::Shown).action())), shown);
    assert_eq!(look(&mut seen, &g.pass("ann", 0, 10_000)), shown, "nothing is asked for any more");
    g.finish("ann", 0);
    // F7 takes the cross away, and so does the race with all the panels.
    assert_eq!(look(&mut seen, &g.click("ann", action::TOGGLE_PANELS)), (None, true));
    assert_eq!(look(&mut seen, &g.click("ann", action::TOGGLE_PANELS)), shown);
    g.chat("ann", "/w driving");
    assert_eq!(look(&mut seen, &g.pass("ann", 0, 10_000)), (None, true));
    assert_eq!(look(&mut seen, &g.finish("ann", 0)), shown);
}

#[test]
fn the_times_of_the_game_at_a_checkpoint_go_with_all_the_panels() {
    let times = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Game { times, .. }, .. } if to == "ann" => Some(*times),
            _ => None,
        })
    };
    let mut g = Game::with(&["ann"]);
    g.now += 10;
    // One panel or the chat is not all of them.
    g.chat("ann", "/w chat");
    assert_eq!(times(&g.pass("ann", 0, 10_000)), Some(true));
    g.finish("ann", 0);
    g.chat("ann", "/w driving");
    assert_eq!(times(&g.wait(30)), None);
    let out = g.pass("ann", 0, 10_000);
    assert_eq!(times(&out), Some(false));
    let page = out.iter().find_map(|a| match a {
        Action::Show { view: view @ View::Game { .. }, .. } => Some(warden::ui::theme("classic").draw(view)),
        _ => None,
    });
    assert!(page.unwrap().contains("<checkpoint_list visible=\"false\"/>"));
    assert_eq!(times(&g.click("ann", action::TOGGLE_PANELS)), Some(true), "F7");
    g.finish("ann", 0);
    assert_eq!(times(&g.pass("ann", 0, 10_000)), Some(false));
    assert_eq!(times(&g.finish("ann", 0)), Some(true));
}

/// The last comparison sent to a player.
fn compared(actions: &[Action], login: &str) -> Option<CompareLine> {
    actions.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::Compare(line), .. } if to == login => Some(line.clone()),
        _ => None,
    })
}

fn counter(actions: &[Action], login: &str) -> Option<Counter> {
    actions.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::Counter(c), .. } if to == login => Some(*c),
        _ => None,
    })
}

fn record(login: &str, times: &[u32]) -> Record {
    let time = *times.last().unwrap();
    Record { login: login.into(), nickname: login.into(), time, set_at: 0, checkpoints: times.to_vec() }
}

impl Game {
    fn remote(&mut self, remote: Remote, records: Vec<Record>) -> Vec<Action> {
        let result = Ok(Some(RemoteRecords { records, stars: None, part: None }));
        self.input(Input::RemoteRecords { remote, uid: "uid1".into(), result })
    }

    fn pass(&mut self, login: &str, index: usize, time: u32) -> Vec<Action> {
        self.input(Input::Checkpoint { login: login.into(), time, index })
    }

    /// The statistics are read in the background, now and then.
    fn reads_again(&mut self) {
        self.now += 600;
        self.tick();
    }

    /// The finish line is the last checkpoint.
    fn arrives(&mut self, login: &str, index: usize, time: u32) -> Vec<Action> {
        let mut out = self.pass(login, index, time);
        out.extend(self.input(Input::Finish { login: login.into(), time }));
        out
    }
}

#[test]
fn a_run_is_compared_with_the_record_just_ahead() {
    let mut g = Game::with(&["ann"]);
    g.remote(
        Remote::Dedimania,
        vec![
            record("x", &[9_000, 19_000, 29_000]),
            record("y", &[10_000, 20_000, 30_000]),
            record("ann", &[11_000, 21_000, 31_000]),
        ],
    );
    // tmrpg.com does not give checkpoint times: Dedimania has them.
    let mut far = record("z", &[28_000]);
    far.checkpoints.clear();
    let out = g.remote(Remote::Rpg, vec![far]);
    let line = compared(&out, "ann").unwrap();
    assert_eq!(&*line.reference, "Dedi 2");
    assert_eq!(line.comparison, Comparison::ToBeat(30_000));
    assert_eq!(counter(&out, "ann"), Some(Counter { passed: 0, total: Some(2), raised: false }));

    let line = compared(&g.pass("ann", 0, 9_500), "ann").unwrap();
    assert_eq!(line.comparison, Comparison::Gap(Gap { total: -500, section: -500 }));
    let line = compared(&g.pass("ann", 1, 20_100), "ann").unwrap();
    assert_eq!(line.comparison, Comparison::Gap(Gap { total: 100, section: 600 }));
    // The new record changes the ranks, not the line of the run that just ended.
    g.pass("ann", 2, 29_900);
    let out = g.input(Input::Finish { login: "ann".into(), time: 29_900 });
    let line = compared(&out, "ann").unwrap();
    assert_eq!(counter(&out, "ann"), Some(Counter { passed: 2, total: Some(2), raised: false }));
    assert_eq!(&*line.reference, "Dedi 2");
    assert_eq!(line.comparison, Comparison::Gap(Gap { total: -100, section: -200 }));
    assert!(!line.raised, "the lines never move while somebody drives");
    // Back at the start, the last gap stays until the first checkpoint, even if they start again.
    let ended = Comparison::Gap(Gap { total: -100, section: -200 });
    for _ in 0..2 {
        let out = g.input(Input::Finish { login: "ann".into(), time: 0 });
        let line = compared(&out, "ann").unwrap();
        assert_eq!((&*line.reference, line.comparison), ("Dedi 2", ended));
        assert_eq!(counter(&out, "ann").unwrap().passed, 0);
    }
    // The next record is another one.
    let line = compared(&g.pass("ann", 0, 9_100), "ann").unwrap();
    assert_eq!((&*line.reference, line.comparison), ("Dedi 1", Comparison::Gap(Gap { total: 100, section: 100 })));
    // Same thing for a run that does not end.
    let line = compared(&g.input(Input::Finish { login: "ann".into(), time: 0 }), "ann").unwrap();
    assert_eq!(line.comparison, Comparison::Gap(Gap { total: 100, section: 100 }));
    // Another choice or another track: nothing to keep.
    let line = compared(&g.chat("ann", "/c dedi 3"), "ann").unwrap();
    assert_eq!((&*line.reference, line.comparison), ("Dedi 3", Comparison::ToBeat(30_000)));
    g.pass("ann", 0, 9_100);
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    g.arrive(2);
    let line = compared(&g.remote(Remote::Dedimania, vec![record("x", &[9_000, 19_000, 29_000])]), "ann");
    assert!(line.is_none_or(|l| !matches!(l.comparison, Comparison::Gap(_))));
}

#[test]
fn the_choice_is_kept_and_ztrack_still_works() {
    let mut g = Game::with(&["ann"]);
    g.remote(Remote::Rpg, vec![Record { checkpoints: vec![], ..record("z", &[28_000]) }]);
    g.remote(Remote::Dedimania, vec![record("x", &[9_000, 19_000, 29_000])]);
    assert!(said(&g.chat("ann", "/ztrack dedi 1"), "Comparing with Dedi 1"));
    // Never replaced in silence.
    let out = g.chat("ann", "/c rpg 1");
    assert_eq!(compared(&out, "ann").unwrap().comparison, Comparison::Loading);
    assert!(said(&out, "Getting RPG 1 checkpoint times"));
    assert!(said(&g.chat("ann", "/c rpg 7"), "No record RPG 7"));
    // Nothing is sent without a comparison, only the counter stays.
    assert!(g.chat("ann", "/compare off").contains(&Action::Hide { to: "ann".into(), slot: Slot::Compare }));
    g.input(Input::Left { login: "ann".into() });
    let out = g.input(Input::Joined(person("ann")));
    assert_eq!(compared(&out, "ann"), None);
    assert!(counter(&out, "ann").is_some());
}

#[test]
fn spectators_see_the_run_they_watch() {
    let mut g = Game::with(&["ann", "bob"]);
    let ann = person("ann").id;
    g.remote(Remote::Dedimania, vec![record("x", &[9_000, 19_000, 29_000])]);
    g.pass("ann", 0, 9_100);
    let watch = |watching| Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching };
    let line = compared(&g.input(watch(Some(ann))), "bob").unwrap();
    assert_eq!(line.comparison, Comparison::Gap(Gap { total: 100, section: 100 }));
    assert!(line.raised);
    let out = g.pass("ann", 1, 19_000);
    assert_eq!(counter(&out, "bob").unwrap().passed, 2);
    assert!(!counter(&out, "ann").unwrap().raised);
    let out = g.input(watch(None));
    assert!(out.contains(&Action::Hide { to: "bob".into(), slot: Slot::Compare }));
}

#[test]
fn the_window_compares_every_checkpoint() {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(40), ..map(1) };
    g.input(Input::Started { map: long, maps: vec![], players: vec![person("ann")], ranking: vec![] });
    let times: Vec<u32> = (1..=40).map(|i| i * 1_000).collect();
    g.remote(Remote::Dedimania, vec![record("x", &times)]);
    for i in 0..30 {
        g.pass("ann", i, (i as u32 + 1) * 1_000 + 50);
    }
    let out = g.chat("ann", "/c");
    let w = window(&out);
    assert_eq!((w.page, w.pages, w.rows.len()), (1, 2, 13), "opens where the player is");
    assert_eq!(
        w.rows[0][..4].iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
        ["27", "27.05", "$f76+0.05", "$6bf0.00"]
    );
    assert_eq!(w.rows[0][4].text, "F");
    // Another choice, one click away, without closing the window.
    let off = w.tabs().find(|t| t.text == "Off").unwrap().action;
    let out = g.input(Input::Answer { login: "ann".into(), answer: off });
    assert!(window(&out).tabs().any(|t| t.text == "Off" && t.selected));
    let out = g.chat("ann", "/dedirecs");
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&out, "x") });
    assert!(said(&out, "Comparing with Dedi 1"));
}

/// The heading of the times, and what stands beside each checkpoint in the window of `/compare`.
fn compare_rows(out: &[Action]) -> (String, Vec<String>) {
    let w = window(out);
    assert!(w.title.starts_with("Compare"), "{}", w.title);
    let halves = [0, 4].into_iter().flat_map(|from| w.rows.iter().filter_map(move |r| r.get(from..from + 4)));
    let row = |cells: &[warden::ui::Cell]| cells.iter().map(|c| text::plain(&c.text)).collect::<Vec<_>>().join(" ");
    (w.heading[1].clone(), halves.map(row).filter(|r| !r.trim().is_empty()).collect())
}

#[test]
fn the_window_keeps_the_last_run_until_the_first_checkpoint() {
    let mut g = Game::with(&["ann", "bob"]);
    g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000]), record("y", &[10_000, 20_000, 30_000])]);
    g.chat("ann", "/c 1");
    let shown = |g: &mut Game| compare_rows(&g.chat("ann", "/c"));
    g.drive("ann", &[10_000, 19_500, 31_000]);
    let finished = ["1 10.00 +1.00 +1.00", "2 19.50 +0.50 -0.50", "F 31.00 +2.00 +1.50"].map(String::from);
    assert_eq!(shown(&mut g), ("Current".into(), finished.to_vec()));
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    assert_eq!(shown(&mut g), ("Last run".into(), finished.to_vec()));
    // Against any other record, chosen in the lists, and back to the window.
    let out = g.chat("ann", "/c");
    let names: Vec<_> = window(&out).tabs().map(|t| t.text.as_str()).collect();
    assert_eq!(names, ["Next", "PB", "RPG 1", "Off", "Others", "Sector gap: Off"]);
    let out = clicks(&mut g, "ann", out, &["Others", "RPG", "y"]);
    assert_eq!(window(&out).title, "Compare: RPG 2 y$z 30.00");
    assert_eq!(compare_rows(&out).1[0], "1 10.00 0.00 0.00");
    // Once more on the same record: it stays.
    let out = clicks(&mut g, "ann", out, &["Others", "RPG", "y"]);
    assert_eq!(window(&out).title, "Compare: RPG 2 y$z 30.00");
    clicks(&mut g, "ann", out, &["RPG 1"]);
    // Another run, given up after its second checkpoint, takes its place.
    g.pass("ann", 0, 9_500);
    assert_eq!(shown(&mut g).0, "Current");
    g.pass("ann", 1, 20_000);
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    let failed = ["1 9.50 +0.50 +0.50", "2 20.00 +1.00 +0.50", "F --  "].map(String::from);
    assert_eq!(shown(&mut g), ("Last run".into(), failed.to_vec()));
    // Also after watching somebody.
    for spectator in [true, false] {
        g.input(Input::Changed { login: "ann".into(), nickname: "ann".into(), spectator, watching: None });
        assert_eq!(shown(&mut g), ("Last run".into(), failed.to_vec()));
    }
    g.arrive(2);
    assert_eq!(shown(&mut g).0, "Current");
}

#[test]
fn the_gap_of_the_last_sector_is_only_for_who_asks_for_it() {
    let mut g = Game::with(&["ann", "bob"]);
    g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000])]);
    for who in ["ann", "bob"] {
        g.chat(who, "/c 1");
        assert!(!compared(&g.pass(who, 0, 10_000), who).unwrap().with_section);
    }
    let out = g.chat("ann", "/c");
    let out = clicks(&mut g, "ann", out, &["Sector gap: Off"]);
    // At once, with the window that has the button.
    assert!(compared(&out, "ann").unwrap().with_section);
    let button = window(&out).tabs().last().unwrap();
    assert_eq!((&*button.text, button.selected), ("Sector gap: On", true));
    let line = compared(&g.pass("ann", 1, 19_500), "ann").unwrap();
    assert_eq!((line.comparison, line.with_section), (Comparison::Gap(Gap { total: 500, section: -500 }), true));
    assert!(!compared(&g.pass("bob", 1, 19_500), "bob").unwrap().with_section);
    // Kept for the next visit, on all servers.
    g.store.flush();
    g.input(Input::Left { login: "ann".into() });
    g.input(Input::Joined(person("ann")));
    assert!(compared(&g.pass("ann", 0, 10_000), "ann").unwrap().with_section);
    let out = g.chat("ann", "/c sector off");
    assert!(said(&out, "Sector gap is off.") && !compared(&out, "ann").unwrap().with_section);
}

#[test]
fn a_rank_alone_means_rpg_as_soon_as_it_has_checkpoint_times() {
    let mut g = Game::new(Settings { tmx_replays: false, ..settings() });
    g.start(&["ann"]);
    let dedi = vec![record("x", &[9_000, 19_000, 29_000]), record("y", &[10_000, 20_000, 30_000])];
    g.remote(Remote::Dedimania, dedi.clone());
    let without = Record { checkpoints: vec![], ..record("z", &[28_000]) };
    g.remote(Remote::Rpg, vec![without]);
    assert!(said(&g.chat("ann", "/c 1"), "Getting RPG 1"));
    g.wait(1);
    g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    for command in ["/c 1", "/ztrack 1", "/compare 1"] {
        let out = g.chat("ann", command);
        assert!(said(&out, "Comparing with Dedi 1"));
        assert_eq!(compared(&out, "ann").unwrap().reference, "Dedi 1");
    }
    assert_eq!(compared(&g.chat("ann", "/c 2"), "ann").unwrap().reference, "Dedi 2");
    assert!(said(&g.chat("ann", "/c 9"), "No record RPG 9"));
    g.chat("ann", "/c 1");
    // The same choice, once tmrpg.com gives the times.
    let out = g.remote(Remote::Rpg, vec![record("z", &[8_000, 18_000, 28_000])]);
    let line = compared(&out, "ann").unwrap();
    assert_eq!((&*line.reference, line.comparison), ("RPG 1", Comparison::ToBeat(28_000)));
}

#[test]
fn a_change_asked_too_early_waits_for_the_race() {
    let mut g = Game::with(&["boss"]);
    g.chat("boss", "/next");
    g.input(Input::MapBegan(map(2)));
    assert!(calls(&g.chat("boss", "/next")).is_empty());
    assert_eq!(calls(&g.input(Input::Racing(true))), ["NextChallenge"]);
    assert!(calls(&g.input(Input::Racing(true))).is_empty(), "only once");
    // Never stuck, even if the game server forgets to tell.
    g.input(Input::MapBegan(map(3)));
    g.chat("boss", "/admin restart");
    assert!(calls(&g.wait(29)).is_empty());
    assert_eq!(calls(&g.wait(1)), ["ChallengeRestart"]);
}

fn remote_record(login: &str, time: u32, checkpoints: &[u32]) -> Record {
    Record { login: login.into(), nickname: login.into(), time, set_at: 0, checkpoints: checkpoints.into() }
}

fn loaded(remote: Remote, records: Vec<Record>) -> Input {
    Input::RemoteRecords {
        remote,
        uid: "uid1".into(),
        result: Ok(Some(RemoteRecords { records, stars: None, part: None })),
    }
}

fn on(id: i64, time: u32) -> TmxReplay {
    TmxReplay { id, time, driver: format!("driver{id}") }
}

fn on_tmx(replays: Vec<TmxReplay>) -> TmxMap {
    TmxMap { track: Some(TmxTrack { id: 5, awards: 12, released: Some(18_803) }), replays, older: vec![] }
}

/// What Warden asks TMX.
fn asked_tmx(actions: &[Action]) -> Vec<Action> {
    let tmx = |a: &&Action| matches!(a, Action::ListReplays { .. } | Action::ReadReplay { .. });
    actions.iter().filter(tmx).cloned().collect()
}

#[test]
fn an_rpg_record_takes_the_checkpoints_of_the_same_run_on_dedimania() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])]));
    let dedimania = [("x", 28_000), ("z", 28_500), ("y", 29_010)];
    let dedimania = dedimania.map(|(login, time)| remote_record(login, time, &[9_000, 19_000, time]));
    g.input(loaded(Remote::Dedimania, dedimania.into()));
    assert_eq!(compared(&g.chat("ann", "/c 1"), "ann").unwrap().reference, "RPG 1");
    // Not the same time: another run.
    g.chat("ann", "/c 2");
    g.wait(1);
    let out = g.input(Input::Replays { uid: "uid1".into(), result: Ok(TmxMap::default()) });
    assert!(chat(&out).is_empty());
    let out = g.wait(3);
    assert!(said(&out, "Comparing with Dedi 2"), "once TMX has no replay either");
    assert_eq!(compared(&out, "ann").unwrap().reference, "Dedi 2");
    assert!(said(&g.chat("ann", "/c rpg 1"), "Comparing with RPG 1"));
}

#[test]
fn tmx_is_asked_only_for_the_record_somebody_compares_with() {
    let mut g = Game::with(&["ann"]);
    let records = || vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])];
    g.input(loaded(Remote::Rpg, records()));
    assert!(asked_tmx(&g.wait(1)).is_empty(), "Dedimania comes first");
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(said(&g.chat("ann", "/c 1"), "Getting RPG 1 checkpoint times"));
    assert_eq!(asked_tmx(&g.wait(1)), [Action::ListReplays { uid: "uid1".into() }]);
    assert!(asked_tmx(&g.wait(1)).is_empty(), "one question at a time");
    let list = [(7, 28_000), (8, 28_500), (9, 28_000)].map(|(id, time)| on(id, time));
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list.into())) });
    assert!(asked_tmx(&g.wait(1)).is_empty(), "never two questions in a row");
    let read = Action::ReadReplay { uid: "uid1".into(), login: "x".into(), time: 28_000, ids: vec![7, 9], gates: None };
    assert_eq!(asked_tmx(&g.wait(3)), [read]);
    let times = Ok(vec![run("x", &[9_000, 19_000, 28_000])]);
    let out = g.input(Input::ReplayTimes { uid: "uid1".into(), login: "x".into(), time: 28_000, result: times });
    let line = compared(&out, "ann").unwrap();
    assert_eq!((line.reference.as_str(), line.comparison), ("RPG 1", Comparison::ToBeat(28_000)));

    assert_eq!(chat(&out), [("ann".into(), "> Comparing with RPG 1: x 28.00".into())]);

    // The list says that the second one has no replay: no need to ask.
    g.chat("ann", "/c 2");
    assert!(asked_tmx(&g.wait(5)).is_empty());
    assert!(said(&g.chat("ann", "/c 2"), "No checkpoint times for RPG 2"));

    // Back on this map, everything is known already.
    g.arrive(2);
    g.arrive(1);
    g.input(loaded(Remote::Rpg, records()));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(said(&g.chat("ann", "/c 1"), "Comparing with RPG 1: x 28.00"));
    assert!(asked_tmx(&g.wait(60)).is_empty());
}

#[test]
fn the_replay_of_tmrpg_comes_before_those_of_tmx() {
    let mut g = Game::new(Settings { rpg_replays: true, ..settings() });
    g.start(&["ann"]);
    let asked = |out: &[Action]| -> Vec<(String, u32)> {
        let one = |a: &Action| match a {
            Action::ReadRpgReplay { login, time, .. } => Some((login.clone(), *time)),
            _ => None,
        };
        out.iter().filter_map(one).collect()
    };
    let answer = |login: &str, time, result| Input::RpgReplay { uid: "uid1".into(), login: login.into(), time, result };
    g.chat("ann", "/c off");
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![]));
    g.wait(1);
    g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    // The best time of TMX is read for everybody.
    g.wait(1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
    assert!(asked(&g.wait(20)).is_empty(), "nobody compares");
    assert!(said(&g.chat("ann", "/c 1"), "Getting RPG 1 checkpoint times"));
    assert_eq!(asked(&g.wait(1)), [("x".into(), 28_000)]);
    assert!(asked(&g.wait(5)).is_empty(), "one question at a time");
    let out = g.input(answer("x", 28_000, Ok(Some((Upload::Tmrpg, vec![9_000, 19_000, 28_000], vec![])))));
    assert!(said(&out, "Comparing with RPG 1: x 28.00"));
    g.store.flush();
    assert_eq!(g.store.reader().unwrap().site_replays("uid1"), [("x".to_owned(), 28_000)]);
    assert!(asked(&g.wait(20)).is_empty());
    // Without a replay there, the search goes on as before.
    g.chat("ann", "/c 2");
    assert_eq!(asked(&g.wait(1)), [("y".into(), 29_000)]);
    assert!(chat(&g.input(answer("y", 29_000, Ok(None)))).is_empty(), "TMX may have it");
    let out = g.wait(5);
    assert!(asked(&out).is_empty() && said(&out, "No checkpoint times for RPG 2"));
}

#[test]
fn the_best_time_of_tmx_is_read_once_per_map() {
    let mut g = Game::with(&["ann"]);
    let best = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Times(p), .. } => Some(p.tmx),
            _ => None,
        })
    };
    g.input(loaded(Remote::Rpg, vec![]));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1);
    let list = [28_500, 28_000].map(|time| on(1, time));
    let out = g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list.into())) });
    assert_eq!(best(&out), Some(Some(28_000)));
    assert!(asked_tmx(&g.wait(60)).is_empty());
    // Known at once when the map comes back, and read again after an hour.
    g.arrive(2);
    assert_eq!(best(&g.arrive(1)), Some(Some(28_000)));
    g.input(loaded(Remote::Rpg, vec![]));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(asked_tmx(&g.wait(5)).is_empty());
    g.now += 3600;
    g.arrive(2);
    g.arrive(1);
    g.input(loaded(Remote::Rpg, vec![]));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert_eq!(asked_tmx(&g.wait(5)).len(), 1);
    // Nobody to see it.
    let mut g = Game::with(&[]);
    assert!(asked_tmx(&g.wait(60)).is_empty());
}

fn run(login: &str, checkpoints: &[u32]) -> TmxRun {
    TmxRun { id: 0, login: login.into(), checkpoints: checkpoints.into(), gates: vec![] }
}

/// What `/c 1` ends with when the only replay in this time is of `driver`.
fn compared_with_replay_of(driver: &str, others: &[(&str, u32)], replays: &[u32]) -> String {
    let mut g = Game::with(&["ann"]);
    let mut records = vec![remote_record("hugo", 28_000, &[])];
    records.extend(others.iter().map(|&(login, time)| remote_record(login, time, &[])));
    g.chat("ann", "/c off");
    g.input(loaded(Remote::Dedimania, vec![remote_record("straw", 29_000, &[9_500, 19_500, 29_000])]));
    assert!(said(&g.chat("ann", "/c 1"), "Getting RPG records"));
    let out = g.input(loaded(Remote::Rpg, records));
    assert!(chat(&out).is_empty(), "TMX is not asked yet");
    assert_eq!(compared(&out, "ann").unwrap().reference, "RPG 1", "not Dedi 1 before the end of the search");
    g.wait(1);
    let list = replays.iter().enumerate().map(|(i, &time)| on(i as i64, time)).collect();
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list)) });
    assert!(said(&g.chat("ann", "/c 1"), "Getting RPG 1 checkpoint times"));
    assert_eq!(asked_tmx(&g.wait(3)).len(), 1);
    let result = Ok(vec![run(driver, &[9_000, 19_000, 28_000])]);
    let out = g.input(Input::ReplayTimes { uid: "uid1".into(), login: "hugo".into(), time: 28_000, result });
    let end = chat(&out);
    assert!(end.len() == 1 || end[0].1 == "> No checkpoint times for RPG 1.");
    compared(&out, "ann").unwrap().reference.clone()
}

#[test]
fn a_replay_driven_with_another_account_counts_when_nobody_else_can_be_meant() {
    let one = [28_000, 29_150];
    assert_eq!(compared_with_replay_of("Hugo", &[], &one), "RPG 1");
    assert_eq!(compared_with_replay_of("hugo2", &[], &one), "RPG 1");
    assert_eq!(compared_with_replay_of("hugo2", &[("straw", 28_000)], &one), "Dedi 1", "two records in this time");
    assert_eq!(compared_with_replay_of("hugo2", &[], &[28_000, 28_000]), "Dedi 1", "two replays in this time");
    assert_eq!(compared_with_replay_of("straw", &[("straw", 29_000)], &one), "Dedi 1", "a player of his own");
}

#[test]
fn others_see_who_voted_what() {
    let mut g = Game::with(&["ann", "bob"]);
    let told = |out: &[Action]| chat(out).into_iter().filter(|(_, m)| m.contains("thinks")).collect::<Vec<_>>();
    let out = g.chat("ann", "/+++");
    assert_eq!(told(&out), [("bob".into(), "> ann thinks this Track is fantastic!".into())]);
    assert!(told(&g.chat("ann", "/+++")).is_empty(), "the same vote");
    assert_eq!(told(&g.chat("ann", "/-")), [("bob".into(), "> ann thinks this Track is bad!".into())]);
    assert_eq!(told(&g.chat("ann", "+++")).len(), 1, "every change counts");
}

#[test]
fn private_things_stay_out_of_the_log() {
    #[derive(Clone, Default)]
    struct Memory(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Memory {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (memory, all) = (Memory::default(), tracing::Level::TRACE);
    let out = memory.clone();
    let log = tracing_subscriber::fmt().with_max_level(all).with_writer(move || out.clone()).finish();
    // For all the tests at once: what the others write does no harm here.
    tracing::subscriber::set_global_default(log).unwrap();
    let mut g = Game::with(&["boss", "ann", "bob"]);
    for (login, text) in [
        ("ann", "s3cret in the chat"),
        ("ann", "/pm bob s3cret"),
        ("ann", "/pn bob s3cret"),
        ("boss", "/admin password s3cret"),
        ("boss", "/admin specpassword s3cret"),
        ("boss", "/admin pasword s3cret"),
        ("ann", "/admin password s3cret"),
        ("ann", "/c dedi 7"),
    ] {
        let input = Input::Chat { login: login.into(), text: text.into() };
        tracing::debug!("{}", input.describe());
        g.input(input);
    }
    let log = String::from_utf8(memory.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("ann: /c dedi 7"));
    let leaks: Vec<&str> = log.lines().filter(|l| l.contains("s3cret")).collect();
    assert!(leaks.is_empty(), "{leaks:?}");
}

#[test]
fn the_chat_log_holds_only_the_public_chat() {
    let mut g = Game::with(&["boss", "ann", "bob"]);
    assert!(said(&g.chat("ann", "/chatlog"), "No chat history found!"));
    let long = "word ".repeat(30);
    for text in ["$f00hello", "/pm bob secret", " /admin help", "+++", long.trim()] {
        g.chat("ann", text);
    }
    let out = g.chat("boss", "/admin mute bob");
    assert!(chat(&out).iter().any(|(to, text)| to == "bob" && text.contains("You are muted!")));
    assert!(said(&g.chat("bob", "let me talk"), "You are muted!"));
    let rows = window(&g.chat("ann", "/chatlog")).rows.clone();
    let texts: Vec<&str> = rows.iter().map(|r| r[2].text.as_str()).collect();
    assert_eq!(texts[0], "hello");
    assert_eq!(texts[1..].join(" "), long.trim());
    assert_eq!((rows[0][1].text.as_str(), rows[2][1].text.as_str()), ("$0F0ann", ""));
    assert_eq!(rows[0][0].text.len(), 8);
    for i in 0..200 {
        g.chat("ann", &i.to_string());
    }
    let last = window(&g.chat("bob", "/chatlog")).rows.last().unwrap()[2].text.clone();
    assert_eq!(last, "199", "opens on the latest lines");
}

#[test]
fn tmx_is_left_alone_after_a_failure() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1);
    g.input(Input::Replays { uid: "uid1".into(), result: Err("TMX answered 503".into()) });
    assert!(asked_tmx(&g.wait(599)).is_empty());
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1);
}

#[test]
fn a_service_that_gets_no_times_is_not_said_to_have_them() {
    let mut g = Game::new(Settings { send_dedimania: false, ..settings() });
    g.start(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![]));
    g.input(loaded(Remote::Dedimania, vec![remote_record("x", 40_000, &[])]));
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(chat(&out), [("".into(), ">> ann finished in 30.00: 1. Local, 1. RPG Record!".into())]);
    assert!(!out.iter().any(|a| matches!(a, Action::Save(Write::Deliver { .. }))));
}

/// Whether a new local record is announced for RPG, and whether its replay is kept to be sent.
fn rpg_outcome(answer: Result<Option<RemoteRecords>, String>) -> (bool, bool) {
    let mut g = Game::with(&["ann"]);
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result: answer });
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert!(said(&out, "1. Local"));
    (said(&out, "RPG"), out.iter().any(|a| matches!(a, Action::SendReplay { .. })))
}

#[test]
fn an_unknown_map_is_not_an_empty_one() {
    let empty = RemoteRecords { records: vec![], stars: Some(3), part: None };
    assert_eq!(rpg_outcome(Ok(None)), (false, false), "unknown there");
    assert_eq!(rpg_outcome(Ok(Some(empty))), (true, true), "known, without records");
    // The replay waits on disk; the map is checked again before it leaves.
    assert_eq!(rpg_outcome(Err("timeout".into())), (false, true), "the site does not answer");
}

fn karma(actions: &[Action], login: &str) -> Option<KarmaPanel> {
    actions.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::Karma(k), .. } if to == login => Some(*k),
        _ => None,
    })
}

#[test]
fn players_rate_a_map_they_have_finished() {
    let mut g = Game::new(Settings { vote_needs_finish: true, ..settings() });
    g.store.write(Write::Map(map(1)));
    g.store.write(Write::Rating { uid: "uid1".into(), login: "old".into(), value: -1 });
    g.store.flush();
    let out = g.start(&["ann", "bob"]);
    let panel = KarmaPanel { karma: Some(40), votes: 1, global: None, own: None, locked: true };
    assert_eq!(karma(&out, "ann"), Some(panel), "earlier votes count");
    assert!(said(&g.chat("ann", "/+++"), "You need to finish this track"));

    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(karma(&out, "ann"), Some(KarmaPanel { locked: false, ..panel }));
    // The first button is the best vote.
    let out = g.input(Input::Answer { login: "ann".into(), answer: *action::KARMA_VOTES.start() });
    assert_eq!(chat(&out)[0], ("ann".into(), "> Vote successful for Track Map 1!".into()));
    assert_eq!(
        karma(&out, "bob"),
        Some(KarmaPanel { karma: Some(70), votes: 2, global: None, own: None, locked: true })
    );
    assert!(said(&g.chat("ann", "+++"), "already voted"), "without a slash too");
    let out = g.chat("ann", "/--");
    assert!(said(&out, "Vote changed for Track Map 1!"));
    assert_eq!(
        karma(&out, "ann"),
        Some(KarmaPanel { karma: Some(30), votes: 2, global: None, own: Some(-2), locked: false })
    );
    assert!(said(&g.chat("bob", "/karma"), "Karma of Map 1 is 30"));
    assert_eq!(window(&g.chat("bob", "/karma totals")).rows.len(), 6);
    assert_eq!(texts(&g.chat("bob", "/karma details")), ["Unknown player|bad|-", "$0F0ann|poor|--"]);
    assert_eq!(texts(&g.chat("bob", "/karma details 2")), ["No votes yet."]);
    assert!(chat(&g.chat("ann", "+++ nice")).is_empty(), "a sentence is not a vote");
    // Without the setting, anybody can vote.
    let mut free = Game::new(settings());
    let out = free.start(&["ann"]);
    assert!(!karma(&out, "ann").unwrap().locked);
    assert!(said(&free.chat("ann", "/+++"), "Vote successful"));

    g.arrive(2);
    let out = g.arrive(1);
    assert_eq!(karma(&out, "ann").unwrap().own, Some(-2), "kept in the database");
}

#[test]
fn everybody_sees_who_voted_what() {
    let mut g = Game::new(Settings { share_karma: true, ..settings() });
    g.store.write(Write::Map(map(1)));
    for i in 0..16 {
        let login = format!("login{i}");
        let nickname = format!("Voter {i:02}");
        g.store.write(Write::Player { login: login.clone(), nickname, zone: String::new(), at: START });
        g.store.write(Write::Rating { uid: "uid1".into(), login, value: 2 });
    }
    g.store.write(Write::Rating { uid: "uid1".into(), login: "neverseen".into(), value: 3 });
    g.store.flush();
    g.start(&["ann"]);
    g.chat("ann", "/-");
    // Ann has no rank. The panel and the command open the same list.
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::KARMA });
    let first = texts(&out);
    assert_eq!(first, texts(&g.chat("ann", "/karma details")));
    assert_eq!((first.len(), &*first[0], &*first[1]), (15, "Unknown player|fantastic|+++", "Voter 00|beautiful|++"));
    assert_eq!(window(&out).heading[0], "Player");
    let next = texts(&g.input(Input::Answer { login: "ann".into(), answer: action::NEXT_PAGE }));
    assert_eq!(next.last().unwrap(), "$0F0ann|$0f3bad|$0f3-", "their own in green");
    let shown = [first, next].concat();
    assert_eq!(shown.len(), 18);
    assert!(shown.iter().all(|line| !line.contains("login") && !line.contains("neverseen")), "{shown:?}");

    // The service counts votes of other servers, without saying whose they are.
    let global = |votes| GlobalKarma { karma: 81, votes, ..Default::default() };
    g.input(Input::GlobalKarma { uid: "uid1".into(), result: Ok(global(41)) });
    assert_eq!(window(&g.chat("ann", "/karma details")).heading[0], "Player (41 votes on all servers)");
    assert_eq!(window(&g.chat("ann", "/karma details 2")).heading[0], "Player", "only known for the current track");
    g.input(Input::GlobalKarma { uid: "uid1".into(), result: Ok(global(18)) });
    assert_eq!(window(&g.chat("ann", "/karma details")).heading[0], "Player", "all of them are in the list");
}

#[test]
fn a_new_player_is_compared_with_a_record_that_has_times() {
    let mut g = Game::with(&["ann"]);
    let without = |login: &str, time| Record { checkpoints: vec![], ..record(login, &[time]) };
    let records = vec![record("x", &[9_000, 19_000, 29_000]), without("y", 30_000), without("z", 31_000)];
    let out = g.remote(Remote::Dedimania, records);
    let line = compared(&out, "ann").unwrap();
    assert_eq!((&*line.reference, line.comparison), ("Dedi 1", Comparison::ToBeat(29_000)));
    assert!(chat(&out).is_empty(), "no message on each map");
    // A choice is never replaced.
    assert_eq!(compared(&g.chat("ann", "/c dedi 3"), "ann").unwrap().comparison, Comparison::Unavailable);
}

#[test]
fn only_the_first_thirty_live_times_go_to_dedimania() {
    let deliveries = |g: &Game| g.store.reader().unwrap().deliveries("test", "dedimania", START).len();
    let full = |n: u32| (1..=n).map(|i| record(&format!("p{i}"), &[9_000, 19_000, 25_000 + i])).collect::<Vec<_>>();
    let mut g = Game::with(&["ann"]);
    g.remote(Remote::Dedimania, full(30));
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    assert!(!said(&out, "Dedimania"), "31st: {:?}", chat(&out));
    assert_eq!(deliveries(&g), 0);
    let out = g.drive("ann", &[9_000, 19_000, 25_005]);
    assert!(said(&out, "1. Local, 6. Dedimania Record!"), "{:?}", chat(&out));
    assert_eq!(deliveries(&g), 1);
    let out = g.drive("ann", &[9_000, 19_000, 25_005]);
    assert!(said(&out, "equaled his/her 1. Local, 6. Dedimania Record!"), "{:?}", chat(&out));

    // Found in the ranking of the game server when Warden starts.
    let mut g = Game::new(settings());
    let best = ServerTime {
        login: "ann".into(),
        nickname: "ann".into(),
        time: 30_000,
        checkpoints: vec![10_000, 20_000, 30_000],
    };
    g.input(Input::Started { map: map(1), maps: vec![], players: vec![person("ann")], ranking: vec![best] });
    assert_eq!(g.store.reader().unwrap().records("uid1").len(), 1);
    assert_eq!(deliveries(&g), 0);
}

#[test]
fn ratings_are_shared_only_when_configured() {
    let waiting = |g: &Game| g.store.reader().unwrap().deliveries("test", "karma", START + 9_999);
    let asked = |out: &[Action]| out.iter().filter(|a| matches!(a, Action::LoadKarma { .. })).count();
    let mut g = Game::with(&["ann"]);
    g.drive("ann", &[10_000, 20_000, 30_000]);
    assert!(said(&g.chat("ann", "+++"), "Vote successful"));
    assert_eq!((waiting(&g).len(), asked(&g.wait(1))), (0, 0), "nothing leaves the server");

    let mut g = Game::new(Settings { share_karma: true, ..settings() });
    let out = g.start(&["ann", "bob"]);
    assert_eq!(karma(&out, "ann").unwrap().global, Some(GlobalScore::Loading));
    assert_eq!((asked(&g.wait(1)), asked(&g.wait(1))), (1, 0));
    let out = g.input(Input::GlobalKarma { uid: "uid1".into(), result: Err("down".into()) });
    assert_eq!(karma(&out, "ann").unwrap().global, Some(GlobalScore::Unavailable));
    assert_eq!((asked(&g.wait(60)), asked(&g.wait(600))), (0, 1), "not asked in a loop");
    let global = GlobalKarma { karma: 81, votes: 12, players: [("bob".to_owned(), -1)].into(), ..Default::default() };
    let out = g.input(Input::GlobalKarma { uid: "uid1".into(), result: Ok(global) });
    let panel = karma(&out, "bob").unwrap();
    assert_eq!(panel.global, Some(GlobalScore::Known { karma: 81, votes: 12 }));
    assert_eq!((panel.own, panel.locked), (Some(-1), false), "voted on another server");
    assert!(said(&g.chat("ann", "/karma"), "Karma of Map 1 is 81"));

    // The last vote replaces the one that waits.
    g.chat("bob", "/++");
    g.chat("bob", "/+++");
    g.chat("bob", "/+++");
    let votes = waiting(&g);
    assert_eq!(votes.len(), 1);
    assert!(votes[0].payload.contains(r#""login":"bob","vote":3"#), "{}", votes[0].payload);
    g.input(Input::VoteSent { uid: "uid1".into() });
    assert_eq!(asked(&g.wait(1)), 1, "read again with the vote");
}

#[test]
fn the_boxes_of_the_game_make_room_for_the_panels() {
    let boxes = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Game { map_box, .. }, .. } => Some(*map_box),
            _ => None,
        })
    };
    let mut g = Game::new(settings());
    assert_eq!(boxes(&g.start(&["ann"])), Some(false));
    let f7 = Input::Answer { login: "ann".into(), answer: action::TOGGLE_PANELS };
    assert_eq!(boxes(&g.input(f7.clone())), Some(true));
    assert_eq!(boxes(&g.input(f7)), Some(false));
}

#[test]
fn a_player_without_a_record_comes_last_in_the_panel() {
    let mut g = Game::with(&["ann"]);
    let records = (1..=20).map(|i| remote_record(&format!("p{i}"), 20_000 + i, &[])).collect();
    let out = g.input(loaded(Remote::Rpg, records));
    let panel = out.iter().rev().find_map(|a| match a {
        Action::Show { view: View::Records(p), .. } if p.panel == Panel::Rpg => Some(p.clone()),
        _ => None,
    });
    let rows = panel.unwrap().list.rows;
    let ranks: Vec<_> = rows.iter().map(|r| r.rank).collect();
    assert_eq!((ranks.len(), ranks[3], ranks[7], ranks[8], ranks[9]), (10, Some(4), Some(8), Some(20), None));
    assert_eq!((rows[9].own, rows[9].time), (true, None));
}

#[test]
fn everybody_sees_where_the_others_are() {
    let mut g = Game::with(&["ann", "bob", "cat"]);
    let live = |out: &[Action], login: &str| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Live(l), .. } if to == login => Some(l.clone()),
            _ => None,
        })
    };
    let names = |l: &Live| l.rows.iter().map(|r| warden::game::text::plain(&r.name)).collect::<Vec<_>>();
    let pass = |g: &mut Game, login: &str, index, time| {
        g.now += 1;
        g.input(Input::Checkpoint { login: login.into(), time, index })
    };
    pass(&mut g, "bob", 0, 10_000);
    pass(&mut g, "cat", 0, 9_000);
    let out = pass(&mut g, "bob", 1, 20_000);
    let l = live(&out, "ann").unwrap();
    assert_eq!((l.total, names(&l)), (Some(2), vec!["bob".to_owned(), "cat".into(), "ann".into()]));
    assert_eq!((l.rows[0].passed, l.rows[0].time, l.rows[2].time), (2, Some(20_000), None));
    // Several events in the same second make one update.
    g.input(Input::Checkpoint { login: "cat".into(), time: 19_000, index: 1 });
    assert_eq!(names(&live(&g.wait(1), "ann").unwrap())[0], "cat");
    assert!(live(&g.wait(1), "ann").is_none(), "nothing new");

    // Closed for good, for this player only.
    let click = |g: &mut Game, answer| g.input(Input::Answer { login: "ann".into(), answer });
    let out = click(&mut g, action::LIVE);
    assert!(out.contains(&Action::Hide { to: "ann".into(), slot: Slot::Live }) && live(&out, "ann").is_none());
    assert!(said(&out, "Checkpoints Live is off: /w live."));
    let out = pass(&mut g, "bob", 2, 30_000);
    assert!(live(&out, "ann").is_none() && live(&out, "cat").is_some());
    let late = click(&mut g, action::LIVE);
    assert!(live(&late, "ann").is_none() && !said(&late, "is off"), "a late click does nothing");
    assert!(live(&g.chat("ann", "/w live"), "ann").is_some());
    // Only a spectator can choose whom to watch.
    let watch = action::WATCH.start() + person("bob").id;
    assert!(calls(&click(&mut g, watch)).is_empty());
    let sees = Input::Changed { login: "ann".into(), nickname: String::new(), spectator: true, watching: None };
    g.input(sees);
    assert_eq!(calls(&click(&mut g, watch)), ["ForceSpectatorTarget ann"]);
}

#[test]
fn numbers_of_the_server_follow_who_is_there() {
    let mut g = Game::with(&["ann"]);
    let tiles = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Tiles(t), .. } => Some(t.clone()),
            _ => None,
        })
    };
    let sees =
        |out: &[Action], slot: Slot| out.iter().any(|a| matches!(a, Action::Show { view, .. } if view.slot() == slot));
    let details = ServerDetails { name: "Mine".into(), max_players: 40, max_spectators: 16, ..Default::default() };
    let out = g.input(Input::Server(details));
    assert!(!sees(&out, Slot::ServerName), "off until the player asks");
    assert!(sees(&g.chat("ann", "/w server"), Slot::ServerName));
    let out = g.chat("ann", "/w tiles");
    assert!(out.iter().any(|a| matches!(a, Action::Show { view: View::ServerName(n), .. } if n == "Mine")));
    let expected = Tiles { visitors: 1, tracks: 3, players: (1, 40), spectators: (0, 16) };
    assert_eq!(tiles(&out), Some(expected.clone()));
    let out = g.input(Input::Joined(person("bob")));
    assert_eq!(tiles(&out), Some(Tiles { visitors: 2, players: (2, 40), ..expected }));
    // One clock for each minute or beat, not for each second.
    let clocks = (0..60).filter(|_| g.wait(1).iter().any(|a| matches!(a, Action::Show { view: View::Clock(_), .. })));
    assert!(clocks.count() <= 2);
    // Kept for the next visit, and taken away the same way.
    g.input(Input::Left { login: "ann".into() });
    assert!(sees(&g.input(Input::Joined(person("ann"))), Slot::Tiles));
    let out = g.chat("ann", "/w tiles");
    assert!(out.contains(&Action::Hide { to: "ann".into(), slot: Slot::Clock }));
    assert!(!sees(&g.input(Input::Joined(person("cat"))), Slot::Tiles));
}

fn texts(out: &[Action]) -> Vec<String> {
    window(out).rows.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("|")).collect()
}

#[test]
fn the_window_of_the_map_tells_the_story_of_the_player_there() {
    let mut g = Game::new(Settings { hold_map: false, ..settings() });
    g.start(&["ann", "bob"]);
    g.input(Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching: None });
    g.input(loaded(Remote::Rpg, vec![remote_record("hugo", 28_000, &[]), remote_record("ann", 30_000, &[])]));
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
    g.drive("ann", &[9_000, 19_000, 30_000]);
    g.drive_for("ann", 7200);
    let out = g.chat("ann", "/map");
    let rows = texts(&out);
    for row in [
        "Released|25/06/2021",
        "TMX awards|12",
        "Total driving|2h 00min",
        "Total spectating|2h 00min",
        "Your RPG rank|2",
        "Gap to RPG 1|+2.00",
        "Your finishes|1",
        "You drove|2h 00min",
        "You spectated|0min",
    ] {
        assert!(rows.contains(&row.to_owned()), "{row} in {rows:?}");
    }
    let pages: Vec<_> = window(&out).rows.last().unwrap().iter().map(|c| c.url.as_deref()).collect();
    assert_eq!(pages, [Some("http://tmnf.exchange/trackshow/5"), Some("http://tmrpg.com/maps?game=tmnf&map=5")]);
    assert!(!rows.iter().any(|r| r.contains("Remove")));
    // Kept for the next time, except the time since then.
    g.input(Input::MapEnded);
    g.arrive(2);
    g.now += 3 * 86_400;
    g.arrive(1);
    let rows = texts(&g.chat("bob", "/map"));
    assert!(rows.contains(&"Last played|3 days ago".into()), "{rows:?}");
    assert!(rows.contains(&"You spectated|2h 00min".into()), "{rows:?}");
    assert!(rows.contains(&"TMX awards|12".into()));
    assert!(rows.contains(&"Released|25/06/2021".into()));
}

#[test]
fn the_window_of_the_map_never_makes_up_a_release_date() {
    let released = |g: &mut Game| texts(&g.chat("ann", "/map")).iter().any(|r| r.starts_with("Released"));
    let mut g = Game::with(&["ann"]);
    assert!(!released(&mut g), "TMX was not asked yet");
    let track = Some(TmxTrack { id: 5, awards: 12, released: None });
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(TmxMap { track, ..on_tmx(vec![]) }) });
    assert!(!released(&mut g), "TMX does not tell");
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(TmxMap::default()) });
    assert!(!released(&mut g), "TMX does not have it");
}

#[test]
fn a_map_unknown_to_tmrpg_has_no_link_to_it() {
    let mut g = Game::with(&["boss"]);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
    // Three buttons take two rows.
    let rows = texts(&g.chat("boss", "/map"));
    assert_eq!(rows[rows.len() - 2..], ["TMX page|tmrpg.com page", "Remove this track|"]);
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result: Ok(None) });
    let rows = texts(&g.chat("boss", "/map"));
    assert_eq!(rows.last().unwrap(), "TMX page|Remove this track");
}

#[test]
fn a_map_can_be_removed_from_the_list_by_admins() {
    let mut g = Game::with(&["ann", "boss"]);
    for n in 2..=3 {
        g.store.write(Write::MapOnRpg { uid: map(n).uid, known: false });
    }
    g.store.flush();
    assert!(!texts(&g.chat("ann", "/l")).iter().any(|r| r.contains("Remove")));
    let list = g.chat("boss", "/l finished");
    assert_eq!(texts(&list), ["No tracks found!"]);
    let list = g.chat("boss", "/l nofin");
    let button = window(&list).rows[1].last().unwrap().action.unwrap();
    let ask = g.input(Input::Answer { login: "boss".into(), answer: button });
    assert!(calls(&ask).is_empty());
    let out = clicks(&mut g, "boss", ask, &["Remove"]);
    assert_eq!(calls(&out)[0], "RemoveChallenge Challenges/2.Challenge.Gbx");
    assert_eq!(window(&out).title, "Tracks: 2", "back to the same list");
    // The next ones move up, in the open window too.
    assert!(texts(&out)[1].starts_with("2|$F00Map 3"));
    assert!(texts(&g.chat("ann", "/l map 3"))[0].starts_with("2|"), "the same with a filter");
    assert!(said(&g.chat("ann", "/j 2"), "Map 3 was added"));
    assert!(said(&g.chat("ann", "/j 9"), "Track not found"));
    assert!(said(&g.chat("ann", "/remove 2"), "required admin rights"));
    assert!(texts(&g.chat("boss", "/remove 2"))[0].contains("Map 3"), "asks with the name");
}

#[test]
fn the_tracks_can_be_shuffled_by_admins() {
    let mut g = Game::with(&["ann", "mod", "boss"]);
    g.chat("boss", "/mod mod");
    let list = |maps: Vec<MapInfo>| Input::MapList(maps);
    let shuffled = |out: &[Action]| -> Option<Vec<String>> {
        out.iter().find_map(|a| match a {
            Action::Call(c) if c.method == "ChooseNextChallengeList" => {
                Some(c.params[0].items().iter().map(|f| f.str().to_owned()).collect())
            }
            _ => None,
        })
    };
    assert!(said(&g.chat("ann", "/shuffle confirm"), "required admin rights"));

    // Nobody would see the difference with the only other track.
    g.input(list(vec![map(1), map(2)]));
    assert!(said(&g.chat("mod", "/shuffle"), "not enough tracks"));

    let all = |order: &[u32]| order.iter().map(|&n| map(n)).collect::<Vec<_>>();
    let numbers: Vec<u32> = (1..=40).collect();
    g.input(list(all(&numbers)));
    g.chat("ann", "/juke 7");
    let numbered = texts(&g.chat("ann", "/list"));
    let ask = g.chat("mod", "/shuffle");
    assert!(calls(&ask).is_empty());
    assert!(texts(&ask)[0].contains("Shuffle the 40 tracks"));
    let out = clicks(&mut g, "mod", ask, &["Shuffle"]);
    assert_eq!(calls(&out), ["ChooseNextChallengeList", "SaveMatchSettings MatchSettings/warden.txt"]);
    assert!(said(&out, "Moderator mod shuffles the tracks!"));
    assert!(out.contains(&Action::ReadMapList));

    // All of them but the one being played, each of them once.
    let first = shuffled(&out).unwrap();
    let in_order: Vec<String> = numbers[1..].iter().map(|&n| map(n).file).collect();
    let mut sorted = first.clone();
    sorted.sort_by_key(|file| in_order.iter().position(|f| f == file));
    assert_eq!(sorted, in_order);
    assert_ne!(first, in_order);

    // The numbers of the list and the jukebox stay as they were.
    let mut moved = vec![map(1)];
    moved.extend(first.iter().map(|file| map(numbers[1 + in_order.iter().position(|f| f == file).unwrap()])));
    g.input(list(moved));
    assert_eq!(texts(&g.chat("ann", "/list")), numbered);
    assert!(said(&g.chat("ann", "/nextmap"), "The next track will be Map 7."));

    // Another time, another order.
    g.tick();
    assert_ne!(shuffled(&g.chat("mod", "/shufflemaps confirm")).unwrap(), first);

    // The track that comes next is already chosen, and stays the next one.
    assert!(calls(&g.chat("boss", "/next")).contains(&"NextChallenge".into()));
    for step in [Input::MapEnded, Input::MapBegan(map(7))] {
        let out = g.chat("mod", "/shuffle confirm");
        assert!(calls(&out).is_empty() && said(&out, "The track is changing, try again in a moment!"));
        g.input(step);
    }
    assert!(calls(&g.chat("mod", "/shuffle confirm")).is_empty());
    g.input(Input::Racing(true));
    assert!(!shuffled(&g.chat("mod", "/shuffle confirm")).unwrap().contains(&map(7).file));
}

#[test]
fn the_other_looks_of_the_gap_are_gone() {
    use warden::ui::{Edit, Place};
    let mut g = Game::with(&["bob"]);
    g.drive("bob", &[10_000, 20_000, 30_000]);
    assert!(said(&g.chat("bob", "/gap"), "Unknown command"));
    assert!(said(&g.chat("bob", "/w gap"), "Use /w"));
    // Ann had another look, moved and larger. Its place means nothing now.
    let keep = |g: &Game, name: &str, value: &str| {
        g.store.write(Write::Preference { login: "ann".into(), name: name.into(), value: value.into() });
    };
    keep(&g, "gap", "ribbon");
    keep(&g, "place compared time", "-100 -300 120 100 10 1 0");
    keep(&g, "compare", "local 1");
    g.store.flush();
    let place = |out: &[Action]| {
        let compared = |a: &Action| match a {
            Action::Show { to, place, view: View::Compare(_), .. } if to == "ann" => Some(*place),
            _ => None,
        };
        out.iter().rev().find_map(compared)
    };
    let out = g.input(Input::Joined(person("ann")));
    let usual = Panel::Compare.usual();
    assert_eq!(place(&out), Some(Place { scale: 120, ..usual }));
    assert!(counter(&out, "ann").is_some());
    // Once moved again, it stays there.
    g.click("ann", Edit::Open.action());
    g.click("ann", Edit::Pick(Panel::Compare).action());
    let moved = place(&g.click("ann", Edit::Drop(0).action())).unwrap();
    assert!(moved.moved);
    g.store.flush();
    g.input(Input::Left { login: "ann".into() });
    assert_eq!(place(&g.input(Input::Joined(person("ann")))), Some(moved));
}

/// Where the last page of this panel went on the screen of ann.
fn place_of(out: &[Action], slot: Slot) -> Option<warden::ui::Place> {
    out.iter().rev().find_map(|a| match a {
        Action::Show { to, place, view, .. } if to == "ann" && view.slot() == slot => Some(*place),
        _ => None,
    })
}

#[test]
fn panels_that_were_one_are_arranged_apart() {
    use warden::ui::Edit;
    let mut g = Game::with(&["ann", "bob"]);
    let visit = |g: &mut Game| {
        g.store.flush();
        g.input(Input::Left { login: "ann".into() });
        g.input(Input::Joined(person("ann")))
    };
    // With something to compare with.
    g.drive("bob", &[10_000, 20_000, 30_000]);
    g.chat("ann", "/c local 1");
    // The other one stays where it is, at the next visit too.
    for (panel, slot, other) in
        [(Panel::Times, Slot::Times, Slot::Secrecs), (Panel::Counter, Slot::Counter, Slot::Compare)]
    {
        g.click("ann", Edit::Open.action());
        g.click("ann", Edit::Pick(panel).action());
        let out = g.click("ann", Edit::Drop(0).action());
        let (moved, usual) = (place_of(&out, slot).unwrap(), place_of(&out, other).unwrap());
        assert!(moved.moved && !usual.moved, "{panel:?}");
        g.click("ann", Edit::Done.action());
        let out = visit(&mut g);
        assert_eq!((place_of(&out, slot), place_of(&out, other)), (Some(moved), Some(usual)));
    }
    g.click("ann", Edit::Open.action());
    let out = g.click("ann", Edit::Toggle(Panel::Secrecs).action());
    assert!(place_of(&out, Slot::Secrecs).is_none() && place_of(&out, Slot::Times).is_some());

    // Those who moved or hid both until 0.36 keep them there.
    let mut g = Game::with(&["bob"]);
    for (together, up) in [("-200 100 100 100 10 1 0", Some(100)), ("0 0 100 100 10 0 1", None)] {
        let name = "place best times".into();
        g.store.write(Write::Preference { login: "ann".into(), name, value: together.into() });
        let out = visit(&mut g);
        assert_eq!([Slot::Times, Slot::Secrecs].map(|slot| place_of(&out, slot).map(|p| p.up)), [up; 2]);
    }
    // The buttons were narrower until 0.38: those put at the right stay whole.
    let mut g = Game::with(&["bob"]);
    for (saved, right) in [(986, 937), (300, 300)] {
        let value = format!("{saved} -100 100 100 10 1 0");
        g.store.write(Write::Preference { login: "ann".into(), name: "place buttons".into(), value });
        assert_eq!(place_of(&visit(&mut g), Slot::Menu).map(|p| (p.right, p.up)), Some((right, -100)));
    }
    // Then one alone is moved, whichever it is: the other one stays.
    let smaller = "-200 100 60 100 10 1 0";
    for (saved, look, panel, other) in [
        ("place best times", "classic", Panel::Secrecs, Slot::Times),
        ("place best times", "classic", Panel::Times, Slot::Secrecs),
        ("place checkpoint", "ribbon", Panel::Compare, Slot::Counter),
        ("place checkpoint", "ribbon", Panel::Counter, Slot::Compare),
    ] {
        let mut g = Game::with(&["bob"]);
        g.drive("bob", &[10_000, 20_000, 30_000]);
        for (name, value) in [(saved, smaller), ("gap", look), ("compare", "local 1")] {
            g.store.write(Write::Preference { login: "ann".into(), name: name.into(), value: value.into() });
        }
        let before = place_of(&visit(&mut g), other);
        g.click("ann", Edit::Open.action());
        g.click("ann", Edit::Pick(panel).action());
        g.click("ann", Edit::Drop(0).action());
        g.click("ann", Edit::Done.action());
        assert!(before.is_some());
        assert_eq!(place_of(&visit(&mut g), other), before, "{panel:?}");
    }
}

#[test]
fn a_list_is_sorted_by_rank() {
    let mut g = Game::with(&["bob"]);
    let ranks = |n: u32, logins: &[&str]| Write::RpgRanks {
        uid: map(n).uid,
        records: logins.iter().map(|l| ((*l).to_owned(), 0)).collect(),
        part: None,
    };
    // Bob is second here, third on map 2, and nobody asked about map 3.
    let records = vec![remote_record("x", 1, &[]), remote_record("bob", 2, &[])];
    let result = Ok(Some(RemoteRecords { records, stars: None, part: None }));
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result });
    g.store.write(ranks(2, &["x", "y", "bob"]));
    g.store.flush();
    let rows = |out: &[Action]| {
        texts(out).iter().map(|r| format!("{}{}", &r[..1], &r[r.rfind('|').unwrap()..])).collect::<Vec<_>>()
    };
    let list = g.chat("bob", "/list");
    let worst = clicks(&mut g, "bob", list, &["Sort", "Worst RPG rank first"]);
    assert_eq!(rows(&worst), ["2|3", "1|2", "3|Not loaded"]);
    assert_eq!(rows(&g.chat("bob", "/list worst")), rows(&worst));
    assert_eq!(rows(&g.chat("bob", "/list best")), ["1|2", "2|3", "3|Not loaded"]);
    // Read without a record of the player: before those not read.
    g.store.write(ranks(3, &["x"]));
    g.store.write(ranks(2, &[]));
    g.store.flush();
    assert_eq!(rows(&g.chat("bob", "/list worst")), ["1|2", "3|--", "2|Not loaded"]);
    g.drive("bob", &[9_000, 19_000, 30_000]);
    assert_eq!(rows(&g.chat("bob", "/list by:worstlocal")), ["1|1", "2|--", "3|--"]);
}

#[test]
fn a_list_is_filtered_and_sorted_with_clicks() {
    let mut g = Game::new(settings());
    let long = MapInfo { author_time: Some(20 * 60_000), author: "Eve".into(), ..map(2) };
    let unknown = MapInfo { author_time: None, ..map(3) };
    let out = g.input(Input::Started {
        map: map(1),
        maps: vec![map(1), long, unknown],
        players: vec![person("ann")],
        ranking: vec![],
    });
    assert!(out.contains(&Action::ReadMaps { files: vec![map(3).file] }));
    g.input(Input::Maps(vec![MapInfo { author_time: Some(3 * 60_000), ..map(3) }]));
    let names = |out: &[Action]| window(out).rows.iter().map(|r| r[1].text.clone()).collect::<Vec<_>>();
    let list = g.chat("ann", "/list");
    let sorted = clicks(&mut g, "ann", list, &["Sort", "Longest first"]);
    assert_eq!(names(&sorted), ["$F00Map 2", "$F00Map 3", "$F00Map 1"]);
    assert!(!window(&sorted).back, "still the same list");
    let one = clicks(&mut g, "ann", sorted.clone(), &["Filter", "15 to 30 min"]);
    assert_eq!(names(&one), ["$F00Map 2"]);
    let all = clicks(&mut g, "ann", one, &["Clear all", "Filter", "author (2)"]);
    assert_eq!(names(&all), ["$F00Map 1", "$F00Map 3"]);
    clicks(&mut g, "ann", all, &["Search"]);
    let found = g.chat("ann", "/ map 3");
    assert_eq!(names(&found), ["$F00Map 3"]);
    let chosen =
        |out: &[Action]| window(out).bars[1].iter().flat_map(|g| &g.tabs).map(|t| t.text.clone()).collect::<Vec<_>>();
    assert_eq!(chosen(&found), ["$ff0By author  $f44x", "$ff0\"map 3\"  $f44x", "Clear all"]);

    // The shortest maps never played, then without one of the two.
    g.input(Input::Changed { login: "ann".into(), nickname: "ann".into(), spectator: true, watching: None });
    let records = vec![remote_record("x", 1, &[]), remote_record("ann", 2, &[])];
    let result = Ok(Some(RemoteRecords { records, stars: Some(4), part: None }));
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result });
    g.drive("ann", &[9_000, 19_000, 30_000]);
    let out = clicks(&mut g, "ann", found, &["Clear all", "Filter", "Never played", "Sort", "Shortest first"]);
    assert_eq!(names(&out), ["$F00Map 3", "$F00Map 2"]);
    let taken = window(&out).bars[1][0].tabs[0].action;
    let out = g.input(Input::Answer { login: "ann".into(), answer: taken });
    assert_eq!(
        texts(&out),
        ["1|$F00Map 1|author|4|2", "3|$F00Map 3|author|--|Not loaded", "2|$F00Map 2|Eve|--|Not loaded"]
    );
    // The author of a map gives all the others.
    let out = clicks(&mut g, "ann", out, &["Eve"]);
    assert_eq!(names(&out), ["$F00Map 2"]);
    // The rank stays known on another map.
    g.arrive(2);
    assert!(texts(&g.chat("ann", "/l"))[0].ends_with("|2"));
}

#[test]
fn admin_commands_work_without_the_word_admin() {
    let mut g = Game::with(&["ann", "boss"]);
    let out = g.chat("boss", "/kick ann");
    assert_eq!(calls(&out), ["Kick ann"]);
    assert!(said(&g.chat("ann", "/kick boss"), "required admin rights"));
    assert!(g.chat("boss", "/add 685681").contains(&Action::AddFromTmx {
        by: "boss".into(),
        id: 685_681,
        confirmed: false
    }));
    assert!(g.chat("boss", "/w relaunch").contains(&Action::Restart));
    assert!(!g.chat("ann", "/w relaunch").contains(&Action::Restart));
}

#[test]
fn a_shorter_name_is_told_once() {
    let mut g = Game::with(&["ann", "boss"]);
    assert!(said(&g.chat("ann", "/juke"), "Shortcut for /juke: /j."));
    assert!(said(&g.chat("ann", "/juke"), "Turn off shortcut reminders: /w reminders."), "every time");
    let list = g.chat("ann", "/w shortcuts");
    let lines = texts(&list);
    assert_eq!(lines[0], "Shortcut reminders|$0f0On");
    assert!(lines.contains(&"/secrecs|/s".into()) && !lines.iter().any(|l| l.contains("/admin")), "{lines:?}");
    let click = Input::Answer { login: "ann".into(), answer: button(&list, "Shortcut reminders") };
    assert_eq!(texts(&g.input(click))[0], "Shortcut reminders|Off");
    let all: String = texts(&g.chat("boss", "/w shortcuts")).join(" ");
    assert!(!all.contains("Off"), "{all}");
    assert!(!said(&g.chat("ann", "/juke"), "Shortcut"));
    // Kept for the next visit.
    g.input(Input::Left { login: "ann".into() });
    g.input(Input::Joined(person("ann")));
    assert!(!said(&g.chat("ann", "/juke"), "Shortcut"));
    assert!(!said(&g.chat("ann", "/l"), "Shortcut"));
    assert!(said(&g.chat("boss", "/admin bans"), "Shortcut for /admin bans: /bans."));
    assert!(!said(&g.chat("ann", "/admin mute boss"), "Shortcut"));
    assert!(said(&g.chat("boss", "/admin relaunch"), "Shortcut for /admin relaunch: /w relaunch."));
}

#[test]
fn a_private_message_is_answered() {
    let mut g = Game::with(&["ann", "bob"]);
    assert!(said(&g.chat("bob", "/r hi"), "Nobody sent you"));
    g.chat("ann", "/pm bob hello");
    let out = g.chat("bob", "/r hi there");
    assert!(chat(&out).iter().any(|(to, text)| to == "ann" && text.contains("hi there")), "{:?}", chat(&out));
}

#[test]
fn friends_and_moderators_are_made_from_the_list_of_players() {
    let mut g = Game::with(&["ann", "boss"]);
    let list = g.chat("boss", "/players");
    let out = clicks(&mut g, "boss", list, &["Add friend"]);
    assert!(said(&out, "adds Friend ann"));
    let out = clicks(&mut g, "boss", out, &["Unfriend"]);
    assert!(texts(&out).iter().any(|r| r.contains("Add friend")));
    let sure = clicks(&mut g, "boss", out, &["Add mod"]);
    assert!(!said(&sure, "Moderator"));
    assert!(texts(&sure).iter().any(|r| r.contains("Add moderator") && r.contains("ann")), "{:?}", texts(&sure));
    let out = clicks(&mut g, "boss", sure, &["Yes"]);
    assert!(said(&out, "adds Moderator ann"));
    assert!(texts(&out).iter().any(|r| r.contains("Moderator") && r.contains("Remove mod")), "back to a fresh list");
    let out = clicks(&mut g, "boss", out, &["Remove mod", "Yes"]);
    assert!(said(&out, "removes Moderator ann"));
    assert!(texts(&out).iter().any(|r| r.contains("ann") && r.contains("Add mod")));
    g.chat("boss", "/mod ann");
    let list = g.chat("boss", "/ranks");
    let out = clicks(&mut g, "boss", list, &["Remove", "Yes"]);
    assert!(said(&out, "removes Moderator ann"));
}

#[test]
fn a_run_is_compared_with_a_replay_of_tmx() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![]));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(said(&g.chat("ann", "/c tmx 1"), "Getting TMX records"));
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(8, 29_000), on(7, 28_000)])) });
    let read = Action::ReadReplay { uid: "uid1".into(), login: "#7".into(), time: 28_000, ids: vec![7], gates: None };
    assert_eq!(asked_tmx(&g.wait(5)), [read]);
    let result = Ok(vec![run("somebody", &[9_000, 19_000, 28_000])]);
    let out = g.input(Input::ReplayTimes { uid: "uid1".into(), login: "#7".into(), time: 28_000, result });
    assert!(said(&out, "Comparing with TMX 1: driver7 28.00"), "{:?}", chat(&out));
    assert!(said(&g.chat("ann", "/c tmx 3"), "No record TMX 3"));
}

#[test]
fn the_master_admin_chooses_the_buttons_of_admins() {
    let bar = |out: &[Action], login: &str| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Admin(buttons), .. } if to == login => {
                Some(buttons.iter().map(|b| (b.icon, b.action)).collect::<Vec<_>>())
            }
            _ => None,
        })
    };
    let mut g = Game::new(settings());
    let out = g.start(&["ann", "boss"]);
    assert_eq!(bar(&out, "boss").unwrap().len(), 6);
    assert_eq!(bar(&out, "ann"), None);
    assert!(said(&g.chat("ann", "/buttons"), "required admin rights"));

    let list = g.chat("boss", "/buttons");
    clicks(&mut g, "boss", list, &["Remove", "Add"]);
    let players = g.click("boss", action::NEXT_PAGE);
    let out = clicks(&mut g, "boss", players, &["/kick"]);
    assert_eq!(window(&out).title, "Admin buttons");
    let shown = bar(&out, "boss").unwrap();
    assert_eq!((shown.len(), shown[5]), (6, (("Icons64x64_1", "ClipRewind"), action::ADMIN_BUTTONS)));
    // It asks whom to kick.
    let ask = g.input(Input::Answer { login: "boss".into(), answer: action::ADMIN_BUTTONS });
    let sure = clicks(&mut g, "boss", ask, &["ann", "No reason"]);
    assert_eq!(calls(&clicks(&mut g, "boss", sure, &["Yes"])), ["Kick ann"]);

    // A command written by hand, seen by friends too.
    g.chat("boss", "/friend ann");
    let list = g.chat("boss", "/buttons");
    let out = clicks(&mut g, "boss", list, &["/kick", "Write it..."]);
    assert!(out.iter().any(|a| matches!(a, Action::Show { .. })));
    assert!(said(&g.chat("boss", "/ dance"), "Unknown command"));
    let out = g.chat("boss", "/buttons command 0 next");
    let out = g.chat("boss", "/buttons rank 0").into_iter().chain(out).collect::<Vec<_>>();
    assert_eq!(bar(&out, "ann"), None, "master admins only");
    let out = g.chat("boss", "/buttons rank 0");
    assert_eq!(bar(&out, "ann").unwrap(), [(("Icons64x64_1", "ClipRewind"), action::ADMIN_BUTTONS)]);
    let restarted = g.start(&["ann"]);
    assert_eq!(bar(&restarted, "ann").unwrap().len(), 1, "kept");
}

#[test]
fn a_button_for_friends_says_when_they_cannot_use_it() {
    let mut g = Game::with(&["ann", "boss"]);
    g.chat("boss", "/friend ann");
    let shown =
        |out: &[Action]| out.iter().any(|a| matches!(a, Action::Show { to, view: View::Admin(_), .. } if to == "ann"));
    g.chat("boss", "/buttons rank 0");
    let out = g.chat("boss", "/buttons rank 0");
    assert!(said(&out, "Friends can't use /previous."));
    assert!(!shown(&out));
    assert!(said(&g.chat("ann", "/previous"), "required admin rights"));

    // Also for a button chosen before.
    let out = g.chat("boss", "/buttons");
    assert!(said(&out, "Friends can't use /previous."));
    let out = clicks(&mut g, "boss", out, &["Allow"]);
    assert!(said(&out, "Friends can now use /previous."));
    assert!(shown(&out));
    assert!(!said(&g.chat("ann", "/previous"), "required admin rights"));
    assert!(said(&g.chat("ann", "/replay"), "required admin rights"), "only this one");

    // It goes away with the button, and never covers kicks.
    g.chat("boss", "/buttons remove 0");
    assert!(said(&g.chat("ann", "/previous"), "required admin rights"));
    g.chat("boss", "/buttons add kick");
    g.chat("boss", "/buttons rank 0");
    let out = g.chat("boss", "/buttons rank 0");
    assert!(said(&out, "Friends can't use /kick."));
    assert!(!window(&out).rows.iter().flatten().any(|c| c.text == "Allow"));
}

#[test]
fn the_records_of_tmx_open_from_their_time_and_stay_known() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![]));
    g.input(loaded(Remote::Dedimania, vec![]));
    let press = |g: &mut Game, answer| g.input(Input::Answer { login: "ann".into(), answer });
    assert!(said(&press(&mut g, action::TMX_RECORDS), "TMX records are loading"));
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(8, 29_000), on(7, 28_000)])) });
    let out = press(&mut g, action::TMX_RECORDS);
    assert_eq!(texts(&out), ["1.|driver7|28.00", "2.|driver8|29.00"]);
    let out = clicks(&mut g, "ann", out, &["driver8"]);
    assert_eq!(&*compared(&out, "ann").unwrap().reference, "TMX 2");

    // Back on the map within the hour, nothing is asked again.
    g.arrive(2);
    g.arrive(1);
    assert_eq!(texts(&g.chat("ann", "/tmxrecs")).len(), 2);
    assert!(said(&press(&mut g, action::OWN_BEST), "No record to compare with"));
}

#[test]
fn runs_driven_in_rounds_give_their_checkpoints_and_nothing_else() {
    let mut g = Game::new(settings());
    g.start(&["ann"]);
    g.input(Input::Racing(true));
    let asked = |actions: &[Action]| actions.contains(&Action::LoadRounds(map(1)));
    let records = || vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])];
    g.input(loaded(Remote::Rpg, records()));
    assert!(!asked(&g.wait(1)), "Time Attack comes first");
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(asked(&g.wait(1)));
    assert!(!asked(&g.wait(30)), "once per map");

    let run = |login: &str, time| remote_record(login, time, &[9_000, 19_000, time]);
    let rounds = vec![run("z", 27_000), run("x", 28_000), run("y", 29_010)];
    let out = g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(rounds) });
    let kept = |a: &Action| matches!(a, Action::Save(Write::ReplayTimes { login, .. }) if login == "x");
    assert_eq!(out.iter().filter(|a| matches!(a, Action::Save(Write::ReplayTimes { .. }))).count(), 1);
    assert!(out.iter().any(kept), "only the very run of the RPG record");
    assert!(!out.iter().any(|a| matches!(a, Action::Save(Write::Deliver { .. }))), "nothing is sent");
    assert!(said(&g.chat("ann", "/c 1"), "Comparing with RPG 1: x 28.00"));
    assert!(said(&g.chat("ann", "/c dedi 1"), "No record"), "not a record of Time Attack");

    // Kept for the next time.
    g.arrive(2);
    g.arrive(1);
    g.input(loaded(Remote::Rpg, records()));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(!asked(&g.wait(5)));
    assert!(said(&g.chat("ann", "/c 1"), "Comparing with RPG 1: x 28.00"));
}

#[test]
fn a_failed_read_in_rounds_is_done_again_with_the_map() {
    let mut g = Game::new(settings());
    g.start(&["ann"]);
    g.input(Input::Racing(true));
    let asks = |g: &mut Game| {
        g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[])]));
        g.input(loaded(Remote::Dedimania, vec![]));
        let asked = g.wait(1).iter().any(|a| matches!(a, Action::LoadRounds(_)));
        g.input(Input::RoundsRecords { uid: "uid1".into(), result: Err("down".into()) });
        asked && !g.wait(5).iter().any(|a| matches!(a, Action::LoadRounds(_)))
    };
    assert!(asks(&mut g));
    g.arrive(2);
    g.arrive(1);
    assert!(asks(&mut g));
}

#[test]
fn a_record_is_never_said_to_lack_times_before_every_place_was_read() {
    let started = || {
        let mut g = Game::new(settings());
        g.start(&["ann"]);
        g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])]));
        g
    };
    let rounds = |uid: &str, result| Input::RoundsRecords { uid: uid.into(), result };
    let mut g = started();
    // TMX had nothing for it the last time.
    g.store.write(Write::ReplayTimes {
        uid: "uid1".into(),
        login: "x".into(),
        time: 28_000,
        checkpoints: vec![],
        gates: vec![],
        at: g.now,
    });
    g.arrive(2);
    // Still loading on the game server: no reason to wait for the race.
    g.input(Input::MapBegan(map(1)));
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])]));
    let recs = g.chat("ann", "/rpgrecs");
    let click = Input::Answer { login: "ann".into(), answer: button(&recs, "x") };
    let out = g.input(click);
    assert!(said(&out, "Getting RPG 1 checkpoint times..."), "Dedimania was not read");
    assert_eq!(compared(&out, "ann").unwrap().comparison, Comparison::Loading);
    // Clicking again does not end the comparison.
    let recs = g.chat("ann", "/rpgrecs");
    assert!(said(&g.input(Input::Answer { login: "ann".into(), answer: button(&recs, "x") }), "Getting RPG 1"));
    assert_eq!(chat(&g.input(loaded(Remote::Dedimania, vec![]))), []);
    assert!(g.wait(1).contains(&Action::LoadRounds(map(1))));
    assert!(chat(&g.input(rounds("uid2", Ok(vec![])))).is_empty(), "another map");
    let out = g.input(rounds("uid1", Ok(vec![remote_record("x", 28_000, &[9_000, 19_000, 28_000])])));
    assert_eq!(chat(&out), [("ann".into(), "> Comparing with RPG 1: x 28.00".into())]);
    assert_eq!(compared(&out, "ann").unwrap().comparison, Comparison::ToBeat(28_000));

    // Nowhere: said once everything was read, also after a failure.
    let mut g = Game::new(Settings { tmx_replays: false, ..settings() });
    g.start(&["ann"]);
    g.input(Input::Racing(true));
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(said(&g.chat("ann", "/c rpg 1"), "Getting RPG 1"));
    g.wait(1);
    let out = g.input(rounds("uid1", Err("down".into())));
    assert!(said(&out, "No checkpoint times for RPG 1"));
    assert_eq!(compared(&out, "ann").unwrap().comparison, Comparison::Unavailable);

    // No answer at all.
    let mut g = started();
    assert!(said(&g.chat("ann", "/c dedi 1"), "Getting Dedimania records"));
    assert!(said(&g.chat("ann", "/c rpg 2"), "Getting RPG 2"));
    assert!(chat(&g.wait(29)).is_empty());
    assert!(said(&g.wait(1), "not available yet"));
    assert!(chat(&g.wait(60)).is_empty(), "only once");
    // Nobody waits for the map before.
    g.chat("ann", "/c rpg 2");
    g.arrive(2);
    assert!(!said(&g.wait(40), "not available yet"));
}

#[test]
fn everybody_starts_a_vote_with_skip_and_ranks_go_on_with_next() {
    let mut g = Game::with(&["ann", "bob", "boss", "cat"]);
    g.input(Input::Changed { login: "cat".into(), nickname: "cat".into(), spectator: true, watching: None });
    let out = g.chat("boss", "/skip");
    assert!(calls(&out).is_empty());
    for (login, own, may_vote) in [("boss", Some(true), true), ("ann", None, true), ("cat", None, false)] {
        let panel = VotePanel { extends: false, yes: 1, needed: 2, left: 60, own, may_vote };
        let shown =
            |a: &Action| matches!(a, Action::Show { to, view: View::Vote(v), .. } if to == login && *v == panel);
        assert!(out.iter().any(shown), "{login} sees 1/2");
    }
    assert!(said(&g.chat("ann", "/next"), "required admin rights"));
    assert_eq!(calls(&g.chat("boss", "/next")), ["NextChallenge"]);
}

#[test]
fn a_record_that_stands_for_another_is_announced() {
    let mut g = Game::new(Settings { tmx_replays: false, ..settings() });
    g.start(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![remote_record("ann", 28_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![remote_record("ann", 28_300, &[9_000, 19_000, 28_300])]));
    // Uploaded by hand on the site: nobody else knows this run.
    let out = g.chat("ann", "/c me");
    assert!(said(&out, "Getting RPG 1 checkpoint times"));
    g.wait(1);
    let out = g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    assert_eq!(
        chat(&out).into_iter().map(|(_, m)| m).collect::<Vec<_>>(),
        ["> No checkpoint times for RPG 1.", "> Comparing with Dedi 1: ann 28.30"]
    );
    assert_eq!(compared(&out, "ann").unwrap().reference, "Dedi 1");
}

#[test]
fn replays_in_the_time_of_an_rpg_record_are_read_ahead_without_hurry() {
    let mut g = Game::with(&["ann"]);
    g.chat("ann", "/c off");
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[]), remote_record("y", 29_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![]));
    g.wait(1);
    let list = [(7, 28_000), (8, 28_500), (9, 29_000)].map(|(id, time)| on(id, time));
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list.into())) });
    let read = |login: &str, time, id| Action::ReadReplay {
        uid: "uid1".into(),
        login: login.into(),
        time,
        ids: vec![id],
        gates: None,
    };
    let found = |login: &str, time| Input::ReplayTimes {
        uid: "uid1".into(),
        login: login.into(),
        time,
        result: Ok(vec![run(login, &[9_000, 19_000, time])]),
    };
    assert_eq!(asked_tmx(&g.wait(3)), [read("x", 28_000, 7)]);
    assert!(chat(&g.input(found("x", 28_000))).is_empty());
    assert!(asked_tmx(&g.wait(9)).is_empty(), "without hurry");
    assert_eq!(asked_tmx(&g.wait(1)), [read("y", 29_000, 9)]);
    g.input(found("y", 29_000));
    assert!(asked_tmx(&g.wait(60)).is_empty(), "nothing left");
    assert!(said(&g.chat("ann", "/c 1"), "Comparing with RPG 1"));
}

#[test]
fn the_logs_show_what_happened_and_nothing_private() {
    let mut g = Game::new(Settings { activity_days: 30, ..settings() });
    g.start(&["boss", "ann", "bob"]);
    for (login, line) in [
        ("ann", "/pm bob s3cret"),
        ("ann", "/pm nobody s3cret"),
        ("ann", "/pn bob s3cret"),
        ("ann", "s3cret"),
        ("boss", "/admin password s3cret"),
        ("ann", "/kick bob"),
        ("ann", "/juke 3"),
        ("ann", "/skip"),
        ("boss", "/+++"),
    ] {
        g.chat(login, line);
    }
    g.input(Input::Answer { login: "bob".into(), answer: action::VOTE_YES });
    g.input(Input::MapBegan(map(3)));
    g.input(Input::Left { login: "bob".into() });
    // A button does the same as the words.
    g.input(Input::Answer { login: "ann".into(), answer: action::RPG_RECORDS });
    assert!(said(&g.chat("ann", "/logs"), "required admin rights"));

    let rows = |out: &[Action]| -> Vec<String> {
        let row = |r: &Vec<warden::ui::Cell>| {
            r[1..].iter().map(|c| warden::game::text::plain(&c.text)).collect::<Vec<_>>().join("|")
        };
        window(out).rows.iter().filter(|r| r.len() == 3).map(row).collect()
    };
    let out = g.chat("boss", "/logs");
    assert_eq!(
        rows(&out),
        [
            "ann|/logs - Not allowed",
            "ann|/rpgrecs",
            "bob|Left after 0min",
            "|Map 3 started (vote of ann, chosen by ann)",
            "|Vote to skip passed, 2/2",
            "bob|Voted Yes",
            "boss|/+++",
            "ann|/skip",
            "ann|/juke 3",
            "ann|/kick bob - Not allowed",
            "boss|/admin password ***",
            "ann|/pn - Refused",
            "ann|/pm - Refused",
            "ann|/pm bob",
        ]
    );
    assert!(window(&out).title.starts_with("Logs: since "));
    // Several filters at once, all with clicks.
    let tab = |g: &mut Game, out: &[Action], name: &str| {
        let w = window(out);
        let answer = w.tabs().find(|t| t.text.contains(name)).unwrap().action;
        g.input(Input::Answer { login: "boss".into(), answer })
    };
    let votes = tab(&mut g, &out, "Votes");
    assert_eq!(rows(&votes).len(), 4);
    let both = tab(&mut g, &votes, "Admin");
    assert_eq!(rows(&both).len(), 8, "with /logs itself");
    let ann = g.input(Input::Answer { login: "boss".into(), answer: button(&both, "ann") });
    assert_eq!(rows(&ann).len(), 3);
    let failed = tab(&mut g, &ann, "Failed");
    assert_eq!(rows(&failed).len(), 2);
    assert_eq!(rows(&tab(&mut g, &failed, "Clear all")).len(), 14, "one page");
    assert_eq!(rows(&g.chat("boss", "/logs kick")).len(), 1);
    assert_eq!(rows(&g.chat("boss", "/logs type:command")).len(), 12);

    // Old ones go away.
    g.store.write(Write::ForgetActivity { before: g.now + 1 });
    g.store.flush();
    assert_eq!(texts(&g.chat("boss", "/logs")).len(), 1);
}

#[test]
fn settings_do_what_they_say_and_open_nothing() {
    let mut g = Game::with(&["ann"]);
    let opens = |out: &[Action]| out.iter().any(|a| matches!(a, Action::Show { view: View::Window(_), .. }));
    let live = |out: &[Action]| out.iter().any(|a| matches!(a, Action::Show { view: View::Live(_), .. }));
    for line in ["/w live", "/w live", "/w tiles", "/w reminders"] {
        assert!(!opens(&g.chat("ann", line)), "{line}");
    }
    let menu = g.chat("ann", "/w");
    let click = |g: &mut Game, answer| g.input(Input::Answer { login: "ann".into(), answer });
    let f7 = button(&menu, "Show/hide panels (F7)");
    let out = click(&mut g, f7);
    assert!(!opens(&out) && out.contains(&Action::Hide { to: "ann".into(), slot: Slot::Records }));
    let out = click(&mut g, f7);
    assert!(!opens(&out) && live(&out), "shown until the player takes it away");
    // In the window, the button shows the new state.
    assert!(texts(&click(&mut g, button(&menu, "Checkpoints Live"))).contains(&"Checkpoints Live|Off".to_owned()));
    g.input(Input::Left { login: "ann".into() });
    assert!(!live(&g.input(Input::Joined(person("ann")))), "their choice is kept");
    assert!(live(&g.input(Input::Joined(person("bob")))));
}

#[test]
fn cplive_shows_checkpoints_live_whatever_hid_it() {
    let mut g = Game::with(&["ann"]);
    let open = |out: &[Action]| out.iter().any(|a| matches!(a, Action::Show { view: View::Live(_), .. }));
    let gone = Action::Hide { to: "ann".into(), slot: Slot::Live };
    let off = g.chat("ann", "/cplive");
    assert!(off.contains(&gone) && !open(&off));
    assert!(open(&g.chat("ann", "/cplive")));
    // Closed with its cross.
    assert!(!open(&g.input(Input::Answer { login: "ann".into(), answer: action::LIVE })));
    assert!(open(&g.chat("ann", "/cplive")));
    // Hidden with all the others.
    g.chat("ann", "/w f7");
    assert!(open(&g.chat("ann", "/cplive")));
    // All of it at once.
    g.chat("ann", "/cplive");
    g.input(Input::Answer { login: "ann".into(), answer: action::LIVE });
    g.chat("ann", "/w f7");
    assert!(open(&g.chat("ann", "/cplive")));
    // The choice is kept.
    g.input(Input::Answer { login: "ann".into(), answer: action::LIVE });
    g.input(Input::Left { login: "ann".into() });
    assert!(!open(&g.input(Input::Joined(person("ann")))));
}

#[test]
fn checkpoints_live_reduced_before_0_36_is_off_until_asked_for() {
    let mut g = Game::with(&[]);
    let open = |out: &[Action]| out.iter().any(|a| matches!(a, Action::Show { view: View::Live(_), .. }));
    for (name, value) in [("panel live", "on"), ("live", "closed")] {
        g.store.write(Write::Preference { login: "ann".into(), name: name.into(), value: value.into() });
    }
    g.store.flush();
    let back = |g: &mut Game| {
        g.input(Input::Left { login: "ann".into() });
        g.input(Input::Joined(person("ann")))
    };
    assert!(!open(&back(&mut g)));
    assert!(!open(&back(&mut g)));
    assert!(open(&g.chat("ann", "/w live")));
    assert!(open(&back(&mut g)), "only once");
}

#[test]
fn the_help_shows_every_command_that_buttons_offer() {
    let mut g = Game::with(&["ann", "boss", "mod", "pal"]);
    g.chat("boss", "/mod mod");
    g.chat("boss", "/friend pal");
    // The whole list, page after page.
    let names = |g: &mut Game, login: &str, mut out: Vec<Action>| -> Vec<String> {
        let mut names = Vec::new();
        loop {
            let w = window(&out);
            names.extend(w.rows.iter().map(|r| warden::game::text::plain(&r[0].text)));
            if w.page + 1 == w.pages {
                return names;
            }
            out = g.input(Input::Answer { login: login.into(), answer: action::NEXT_PAGE });
        }
    };
    let mut lists = Vec::new();
    for login in ["ann", "pal", "mod", "boss"] {
        let home = g.chat(login, "/help");
        let all = window(&home).tabs().find(|t| t.text == "All commands").unwrap().action;
        let out = g.input(Input::Answer { login: login.into(), answer: all });
        let list = names(&mut g, login, out);
        lists.push(list.iter().map(|n| n.split(['[', '<']).next().unwrap().trim().to_owned()).collect::<Vec<_>>());
    }
    let has = |i: usize, name: &str| lists[i].iter().any(|n| n == name);
    for (name, from) in [("/skip", 0), ("/next", 1), ("/replay", 2), ("/kick", 2), ("/logs", 3), ("/restart", 3)] {
        for i in 0..4 {
            assert_eq!(has(i, name), i >= from, "{name} for {i}");
        }
    }
    let out = g.chat("boss", "/buttons add");
    let mut offered = names(&mut g, "boss", out);
    assert_eq!(offered.remove(0), "Write it...");
    assert_eq!(offered, lists[3]);
}

#[test]
fn a_change_asked_before_a_relaunch_is_not_undone() {
    let mut g = Game::with(&["boss"]);
    g.chat("boss", "/next");
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.now += 10;
    g.start(&["boss"]);
    assert!(calls(&g.arrive(2)).is_empty());
    // Only that one.
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.input(Input::Started {
        map: map(2),
        maps: vec![map(1), map(2), map(3)],
        players: vec![person("boss")],
        ranking: vec![],
    });
    assert_eq!(calls(&g.arrive(3)), ["ChooseNextChallenge Challenges/2.Challenge.Gbx", "NextChallenge"]);
}

#[test]
fn the_title_of_the_records_leads_to_the_page_of_the_map() {
    let mut g = Game::new(settings());
    let named = MapInfo { name: "$f00[Rpg] a]b $$5".into(), ..map(1) };
    g.input(Input::Started { map: named, maps: vec![], players: vec![person("ann")], ranking: vec![] });
    let rpg = RemoteRecords { records: vec![remote_record("hugo", 28_000, &[])], stars: Some(1), part: None };
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result: Ok(Some(rpg)) });
    let out = g.chat("ann", "/rpgrecs");
    assert_eq!(window(&out).title, "RPG Records on [Rpg] a]b $$5 (1)");
    // Without the button before its replay is known.
    assert!(window(&out).rows[0].last().unwrap().url.is_none());
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(1, 28_000)])) });
    let out = g.chat("ann", "/rpgrecs");
    let replay = window(&out).rows[0].last().unwrap().url.clone().unwrap();
    let file = "https%3A%2F%2Freplays.tmrpg.com%2Fuid1%2Fhugo_28000";
    assert_eq!(
        replay,
        format!("http://tmviewer.achepta.com/?replay={file}_tmx.Replay.Gbx&replay={file}_tmrpg.Replay.Gbx")
    );
    // Version 0.18 took some of them for sent by Warden.
    g.input(Input::RpgReplaySent { uid: "uid1".into(), login: "hugo".into(), time: 28_000 });
    let page = "http://tmrpg.com/maps?game=tmnf&map=5";
    let out = g.chat("ann", "/rpgrecs");
    assert_eq!(window(&out).rows[0].last().unwrap().url.as_ref(), Some(&replay));
    assert_eq!(window(&out).title, format!("RPG Records on $l[{page}][Rpg] a]b $$5$l (1)"));
    let out = g.chat("ann", "/tmxrecs");
    assert_eq!(window(&out).title, "TMX Records on $l[http://tmnf.exchange/trackshow/5][Rpg] a]b $$5$l");
    g.drive("ann", &[9_000, 19_000, 30_000]);
    assert!(window(&g.chat("ann", "/recs")).title.contains(page));
    // Each part of the site has its own tracks, whatever the server is for.
    let mini = RemoteRecords { records: vec![], stars: Some(1), part: Some(Ranking::Mini) };
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result: Ok(Some(mini)) });
    assert!(window(&g.chat("ann", "/recs")).title.contains("$l[http://tmrpg.com/maps?game=tmnf-mini&map=5]"));
    // No link to a page that does not exist.
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result: Ok(None) });
    assert_eq!(window(&g.chat("ann", "/recs")).title, "Local Records on [Rpg] a]b $$5");
}

#[test]
fn the_dashboard_gets_the_page_of_the_map() {
    let kept = |g: &Game| g.store.reader().unwrap().setting("test", "track page").unwrap_or_default();
    let rpg = |uid: &str, part| {
        let found = RemoteRecords { records: vec![], stars: None, part: Some(part) };
        Input::RemoteRecords { remote: Remote::Rpg, uid: uid.into(), result: Ok(Some(found)) }
    };
    let on_rpg = || Settings { ranking: Some(Ranking::Rpg), ..settings() };
    let mut g = Game::new(on_rpg());
    let maps = vec![map(1), map(2)];
    let started = |players| Input::Started { map: map(1), maps: maps.clone(), players, ranking: vec![] };
    g.input(started(vec![person("ann")]));
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
    assert_eq!(kept(&g), "", "nobody said yet that it is on the site");
    g.input(rpg("uid1", Ranking::Mini));
    assert_eq!(kept(&g), "uid1 http://tmrpg.com/maps?game=tmnf-mini&map=5");
    // Relaunched with nobody there: the site is not asked, and its answer stays.
    g.session = Session::new(on_rpg(), g.store.reader().unwrap());
    g.input(started(vec![]));
    assert_eq!(kept(&g), "uid1 http://tmrpg.com/maps?game=tmnf-mini&map=5");
    // Another map has no page before it is known, and never the one of the last.
    g.arrive(2);
    assert_eq!(kept(&g), "");
    // Back with nobody there: it is known to be on the site.
    g.arrive(1);
    assert_eq!(kept(&g), "uid1 http://tmrpg.com/maps?game=tmnf&map=5");
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid1".into(), result: Ok(None) });
    assert_eq!(kept(&g), "");
}

#[test]
fn the_time_of_a_record_opens_all_its_checkpoints() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(
        Remote::Rpg,
        vec![
            remote_record("x", 28_000, &[8_000, 18_000, 28_000]),
            remote_record("y", 29_000, &[]),
            remote_record("z", 30_000, &[9_000, 20_000, 30_000]),
        ],
    ));
    let list = g.chat("ann", "/rpgrecs");
    assert!(window(&list).rows[1][3].action.is_none(), "nothing to show");
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&list, "28.00") });
    let w = window(&out);
    assert_eq!((&*w.title, w.back), ("Checkpoints: RPG 1 x$z 28.00", true));
    assert_eq!(
        texts(&out),
        ["1|8.00|8.00||||||", "2|18.00|10.00||||||", "F|28.00|10.00||||||"].map(|r| format!("{r}|"))
    );
    // The next one with times, then against the own best time.
    g.drive("ann", &[9_100, 19_000, 30_500]);
    let list = g.chat("ann", "/rpgrecs");
    g.input(Input::Answer { login: "ann".into(), answer: button(&list, "28.00") });
    g.chat("ann", "/c off");
    let out = g.chat("ann", "/cptms rpg 1");
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&out, "RPG 3") });
    assert_eq!(window(&out).heading[3], "You 30.50");
    assert!(texts(&out)[1].starts_with("2|20.00|11.00|$6bf-1.00|$6bf-1.10|"), "{:?}", texts(&out));
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&out, "Compare") });
    assert!(said(&out, "Comparing with RPG 3"));
    assert!(said(&g.chat("ann", "/cptms rpg 2"), "No checkpoint times for RPG 2."));
    assert!(said(&g.chat("ann", "/cptms rpg 9"), "No such record"));
    assert!(window(&g.chat("ann", "/cptms me")).title.contains("RPG 4"));
}

#[test]
fn section_records_show_who_was_the_fastest_where() {
    let mut g = Game::with(&["ann", "bob"]);
    assert!(said(&g.chat("ann", "/secrecs"), "No sector records"));
    g.drive("ann", &[9_000, 20_000, 30_000]);
    g.drive("bob", &[10_000, 19_000, 31_000]);
    let out = g.chat("ann", "/secrecs");
    let rows = [
        "1|$0F0ann|$ffc9.00|9.00|",
        "2|$0F0bob|9.00|11.00|$f76+2.00",
        "F|$0F0ann|$ffc10.00|10.00|",
        "|Ideal time|28.00|30.00|$f76+2.00",
    ];
    assert_eq!(texts(&out), rows);
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&out, "bob") });
    assert_eq!((&*window(&out).title, window(&out).back), ("Sector 2", true));
    assert_eq!(texts(&out)[1], "$ffc2.|$0F0ann|$ffcann|$ffc11.00|$f76+2.00|Hide");
    // The arrow leads back to the list, however many sections were read.
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&out, "Sector F") });
    assert_eq!((&*window(&out).title, window(&out).back), ("Sector F", true));
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::BACK });
    let w = window(&out);
    assert!(w.title.starts_with("Sector Records"));
    // The whole line of a section is one button.
    let actions: Vec<_> = w.rows[1].iter().map(|c| c.action).collect();
    assert!(actions[0].is_some() && actions.iter().all(|a| *a == actions[0]));
    assert_ne!(w.rows[0][0].action, w.rows[1][0].action);
    assert_eq!(warden::ui::theme("classic").draw(&View::Window(w.clone())).matches("NavButton").count(), 4);
    assert_eq!(window(&g.chat("ann", "/secrecs f")).title, "Sector F");
}

#[test]
fn best_cps_show_how_soon_each_player_got_there() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    assert!(said(&g.chat("ann", "/best-cps"), "No checkpoint times on this track!"));
    g.drive("ann", &[9_000, 20_000, 30_000]);
    // The run that fails counts, and nobody reads anything about it.
    g.now += 100;
    let mut out = g.pass("bob", 0, 9_500);
    out.extend(g.pass("bob", 1, 18_000));
    // Also while it goes on.
    assert!(texts(&g.chat("ann", "/bcp"))[1].starts_with("2|$0F0bob|18.00"));
    out.extend(g.input(Input::Finish { login: "bob".into(), time: 0 }));
    // Only the warning about the sector itself.
    assert!(chat(&out).iter().all(|(_, t)| t.contains(" in sector 2 beats all")), "{:?}", chat(&out));
    g.drive("bob", &[10_000, 21_000, 31_000]);
    g.chat("ann", "/c off");

    let rows = ["1|$0F0ann|$ffc9.00|9.00|", "2|$0F0bob|18.00|20.00|$f76+2.00", "F|$0F0ann|$ffc30.00|30.00|"];
    for command in ["/best-cps", "/bcp", "/BEST-CPS", "/BCP"] {
        assert_eq!(texts(&g.chat("ann", command)), rows);
    }
    let out = g.click("ann", action::BEST_CPS);
    assert_eq!(texts(&out), rows);
    let answer = button(&out, "bob");
    let out = g.click("ann", answer);
    assert_eq!((&*window(&out).title, window(&out).back), ("Best CPs: CP 2", true));
    assert_eq!(texts(&out), ["1.|$0F0bob|bob|18.00||", "$ffc2.|$0F0ann|$ffcann|$ffc20.00|$f76+2.00|Hide"]);
    let answer = button(&out, "Finish");
    assert_eq!(window(&g.click("ann", answer)).title, "Best CPs: Finish");
    for wrong in ["/bcp 9", "/bcp 0", "/bcp x", "/bcp route"] {
        assert!(chat(&g.chat("ann", wrong)).iter().any(|(_, t)| t.contains("Use /best-cps") || t.contains("No such")));
    }

    // Nobody hides the times of others, but for a moderator.
    g.chat("ann", "/bcp hide 2 bob 8500");
    assert_eq!(texts(&g.chat("ann", "/bcp")), rows);
    let out = g.chat("boss", "/bcp 2");
    let answer = button(&out, "Remove");
    let out = g.click("boss", answer);
    assert!(texts(&out)[1].starts_with("2.|$0F0bob|bob|21.00|"), "{:?}", texts(&out));
    assert!(said(&g.chat("ann", "/bcp hidden"), "No hidden"));
    g.relaunch(settings());
    g.start(&["ann", "bob", "boss"]);
    let out = g.chat("boss", "/bcp hidden");
    assert_eq!(texts(&out), ["2|$0F0bob|bob|18.00|Removed|Restore"]);
    let answer = button(&out, "Restore");
    g.click("boss", answer);
    assert_eq!(texts(&g.chat("ann", "/bcp")), rows);
    // Their own ones come back the same way.
    let out = g.chat("bob", "/bcp 2");
    let answer = button(&out, "Hide");
    g.click("bob", answer);
    assert!(texts(&g.chat("ann", "/bcp"))[1].starts_with("2|$0F0ann|$ffc20.00"));
    let out = g.chat("bob", "/bcp hidden");
    let answer = button(&out, "Restore");
    g.click("bob", answer);
    assert_eq!(texts(&g.chat("ann", "/bcp")), rows);

    // They start again with the secrecs, and come back with them.
    g.now += 100;
    g.chat("boss", "/secrecs reset yes");
    assert!(said(&g.chat("ann", "/bcp"), "No checkpoint times on this track!"));
    g.chat("boss", "/secrecs reset undo");
    assert_eq!(texts(&g.chat("ann", "/bcp")), rows);
}

#[test]
fn best_cps_of_another_route_are_read_when_nobody_drives() {
    let mut g = Game::with(&["ann", "bob"]);
    g.input(three_gates(1));
    let ways: [(&str, &[u16]); 2] = [("ann", &[1, 2, FINISH]), ("bob", &[2, 1, FINISH])];
    for (login, times) in [("ann", [10_000, 20_000, 30_000]), ("bob", [9_000, 12_000, 31_000])] {
        drive_and_read(&mut g, login, &times, &ways);
    }
    g.chat("ann", "/c off");
    let shown = |g: &mut Game, route: u32| {
        texts(&g.chat("ann", &format!("/bcp route {route}"))).iter().map(|l| text::plain(l)).collect::<Vec<_>>()
    };
    assert_eq!(shown(&mut g, 1), ["1|ann|10.00|10.00|", "2|ann|20.00|20.00|", "F|ann|30.00|30.00|"]);
    let second = shown(&mut g, 2);
    assert_eq!(second, ["1|bob|9.00|--|", "2|bob|12.00|--|", "F|bob|31.00|--|"]);
    assert!(said(&g.chat("ann", "/bcp route 3"), "No such route on this track!"));

    // Slower than both in each sector, but earlier than before for this player: that is not worth a
    // pause of those who drive.
    g.now += 100;
    drive_and_read(&mut g, "ann", &[11_000, 23_000, 35_000], &[("ann", &[2, 1, FINISH])]);
    g.now += 100;
    for (index, time) in [(0, 10_500), (1, 22_000)] {
        assert!(asked_paths(&g.pass("ann", index, time)).is_none());
    }
    assert!(asked_paths(&g.input(Input::Finish { login: "ann".into(), time: 0 })).is_none());
    let own = |g: &mut Game| shown(g, 2)[1].split('|').nth(3).unwrap().to_owned();
    assert_eq!(own(&mut g), "23.00");
    let out = g.input(Input::MapEnded);
    g.input(paths_of(&out, 1, &[("ann", &[2, 1, FINISH])]));
    assert_eq!(own(&mut g), "22.00");
    // Nothing is left to read.
    assert!(asked_paths(&g.input(Input::MapEnded)).is_none());
}

#[test]
fn best_cps_stand_beside_the_record_to_compare_with() {
    let mut g = Game::with(&["ann", "bob"]);
    g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000]), remote_record("y", 30_000, &[])]);
    g.drive("bob", &[9_500, 20_500, 32_000]);
    g.now += 100;
    g.pass("ann", 0, 8_800);
    g.pass("ann", 1, 21_000);
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    g.chat("ann", "/c rpg 1");
    let out = g.chat("ann", "/bcp");
    assert_eq!(window(&out).heading, ["CP", "Player", "Best", "You", "Gap", "RPG 1", "Gap"]);
    let rows = [
        "1|$0F0ann|$ffc8.80|8.80||9.00|$6bf-0.20",
        "2|$0F0bob|20.50|21.00|$f76+0.50|19.00|$f76+2.00",
        "F|$0F0bob|32.00|--||29.00|",
    ];
    assert_eq!(texts(&out), rows);
    // Each player has their own choice.
    g.chat("bob", "/c local 1");
    assert_eq!(window(&g.chat("bob", "/bcp")).heading[5], "Local 1");
    assert_eq!(texts(&g.chat("ann", "/bcp")), rows);
    // As before without a record, or when its checkpoint times are not known.
    for command in ["/c off", "/c rpg 2"] {
        g.chat("ann", command);
        let out = g.chat("ann", "/bcp");
        assert_eq!(window(&out).heading, ["CP", "Player", "Best", "You", "Gap"]);
        assert_eq!(texts(&out)[1], "2|$0F0bob|20.50|21.00|$f76+0.50");
    }
}

#[test]
fn best_cps_leave_the_record_where_it_took_another_route() {
    let mut g = Game::new(settings());
    let longer = MapInfo { checkpoints: Some(4), ..map(1) };
    let players = vec![person("ann"), person("bob")];
    g.input(Input::Started { map: longer, maps: vec![], players, ranking: vec![] });
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    g.input(Input::Gates { uid: map(1).uid, gates: Ok([1, 2, 3, FINISH].map(gate).to_vec()) });
    let ways: [(&str, &[u16]); 2] = [("ann", &[1, 2, 3, FINISH]), ("bob", &[1, 3, 2, FINISH])];
    for (login, times) in [("ann", [10_000, 20_000, 30_000, 40_000]), ("bob", [9_000, 16_000, 29_000, 41_000])] {
        drive_and_read(&mut g, login, &times, &ways);
    }
    let theirs = |g: &mut Game, route: u32| -> Vec<String> {
        let out = g.chat("ann", &format!("/bcp route {route}"));
        texts(&out).iter().map(|l| text::plain(l).split('|').skip(5).collect::<Vec<_>>().join(" ")).collect()
    };
    g.chat("ann", "/c local 2");
    assert_eq!(theirs(&mut g, 1), ["9.00 +1.00", "-- ", "-- ", "-- "]);
    assert_eq!(theirs(&mut g, 2), ["9.00 +1.00", "16.00 ", "29.00 ", "41.00 "]);
    g.chat("ann", "/c me");
    assert_eq!(theirs(&mut g, 1), ["10.00 0.00", "20.00 0.00", "30.00 0.00", "40.00 0.00"]);
}

#[test]
fn the_button_of_the_best_cps_goes_with_the_one_of_the_secrecs() {
    use warden::ui::Edit;
    let visit = |g: &mut Game| {
        g.store.flush();
        g.input(Input::Left { login: "ann".into() });
        g.input(Input::Joined(person("ann")))
    };
    let mut g = Game::with(&["bob"]);
    let usual = place_of(&visit(&mut g), Slot::BestCps);
    assert_eq!(usual.map(|p| (p.right, p.up)), Some((0, 0)));
    // Those who hid the other one do not get this one.
    for (saved, there) in [("0 0 100 100 10 0 1", false), ("-200 100 100 100 10 1 0", true)] {
        let name = "place secrecs".into();
        g.store.write(Write::Preference { login: "ann".into(), name, value: saved.into() });
        let place = place_of(&visit(&mut g), Slot::BestCps);
        assert_eq!(place.map(|p| (p.right, p.up)), there.then_some((-200, 100)));
    }
    // From then on, each has its own place.
    g.click("ann", Edit::Open.action());
    g.click("ann", Edit::Pick(Panel::Secrecs).action());
    g.click("ann", Edit::Drop(0).action());
    g.click("ann", Edit::Done.action());
    let out = visit(&mut g);
    assert_eq!(place_of(&out, Slot::BestCps).map(|p| (p.right, p.up)), Some((-200, 100)));
    assert_ne!(place_of(&out, Slot::Secrecs).map(|p| (p.right, p.up)), Some((-200, 100)));
    // It leaves the screen with the others.
    let gone = |out: &[Action]| {
        out.iter().any(|a| matches!(a, Action::Hide { to, slot } if to == "ann" && *slot == Slot::BestCps))
    };
    g.chat("ann", "/w driving");
    assert!(gone(&g.pass("ann", 0, 10_000)));
    assert!(place_of(&g.input(Input::Finish { login: "ann".into(), time: 0 }), Slot::BestCps).is_some());
    assert!(gone(&g.click("ann", action::TOGGLE_PANELS)));
}

#[test]
fn a_track_is_queued_by_a_part_of_its_name() {
    let mut g = Game::new(settings());
    let named = |n, name: &str| MapInfo { name: name.into(), ..map(n) };
    let maps = vec![
        map(1),
        named(2, "$f00Éx$0f0altαtion."),
        named(3, "$iHanging gardens"),
        named(4, "Gardens"),
        named(5, "Gardens of 2099"),
    ];
    g.input(Input::Started { map: map(1), maps, players: vec![person("ann")], ranking: vec![] });
    assert!(said(&g.chat("ann", "/juke exa"), "Éxaltαtion. was added to the jukebox by ann"));
    assert!(said(&g.chat("ann", "/j EXALT"), "already been added"));
    assert!(said(&g.chat("ann", "/j gardens"), "Gardens was added"), "the exact name wins");
    assert!(said(&g.chat("ann", "/j 2099"), "Gardens of 2099 was added"), "no track has this number");
    assert!(said(&g.chat("ann", "/j nothing"), "Track not found!"));
    // Several: the list, where a click is enough.
    let out = g.chat("ann", "/j garden");
    assert_eq!((window(&out).rows.len(), chat(&out).len()), (3, 0));
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&out, "Hanging") });
    assert!(said(&out, "Hanging gardens was added"));
    assert_eq!(window(&g.chat("ann", "/j author")).rows.len(), 5);
}

#[test]
fn runs_that_do_not_finish_are_kept_once() {
    let mut g = Game::with(&["ann"]);
    let pass = |g: &mut Game, times: &[u32]| {
        for (index, &time) in times.iter().enumerate() {
            g.input(Input::Checkpoint { login: "ann".into(), time, index });
        }
    };
    let kept = |out: Vec<Action>| {
        let attempt = |a: &Action| match a {
            Action::Save(Write::Attempt { uid, checkpoints, .. }) => Some((uid.clone(), checkpoints.clone())),
            _ => None,
        };
        out.iter().filter_map(attempt).collect::<Vec<_>>()
    };
    let spectate =
        |spectator| Input::Changed { login: "ann".into(), nickname: "ann".into(), spectator, watching: None };
    pass(&mut g, &[9_000, 19_000]);
    let gone = kept(g.input(Input::Finish { login: "ann".into(), time: 0 }));
    assert_eq!(gone, [("uid1".to_owned(), vec![9_000, 19_000])]);
    assert!(kept(g.input(Input::Finish { login: "ann".into(), time: 0 })).is_empty());
    // Whole runs are saved elsewhere.
    assert!(kept(g.drive("ann", &[9_000, 19_000, 30_000])).is_empty());
    assert!(kept(g.input(Input::MapEnded)).is_empty());
    g.arrive(2);
    // Another run, the scoreboard, the spectators or the way out end it as well.
    pass(&mut g, &[8_000]);
    let next = kept(g.input(Input::Checkpoint { login: "ann".into(), time: 8_500, index: 0 }));
    assert_eq!(next, [("uid2".to_owned(), vec![8_000])]);
    assert_eq!(kept(g.input(spectate(true))), [("uid2".to_owned(), vec![8_500])]);
    g.input(spectate(false));
    pass(&mut g, &[8_100]);
    assert_eq!(kept(g.input(Input::MapEnded)).len(), 1);
    assert!(kept(g.arrive(3)).is_empty());
    pass(&mut g, &[8_200]);
    assert_eq!(kept(g.input(Input::Left { login: "ann".into() })), [("uid3".to_owned(), vec![8_200])]);
    // One that may mix two runs is not worth keeping.
    g.start(&["ann"]);
    g.input(Input::Checkpoint { login: "ann".into(), time: 9_000, index: 1 });
    assert!(kept(g.input(Input::Finish { login: "ann".into(), time: 0 })).is_empty());
}

#[test]
fn a_replay_of_somebody_else_is_not_read_twice() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Dedimania, vec![]));
    g.input(loaded(Remote::Rpg, vec![remote_record("nil", 30_000, &[]), remote_record("jer", 30_000, &[])]));
    g.wait(1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(7, 30_000), on(8, 30_000)])) });
    let mut read = Vec::new();
    for _ in 0..60 {
        for a in g.wait(1) {
            let Action::ReadReplay { uid, login, time, ids, .. } = a else { continue };
            read.push((login.clone(), ids));
            let id = if login == "nil" { 7 } else { 8 };
            let found = TmxRun { id, login: login.clone(), checkpoints: vec![9_000, 19_000, 30_000], gates: vec![] };
            g.input(Input::ReplayTimes { uid, login, time, result: Ok(vec![found]) });
        }
    }
    assert_eq!(read, [("jer".to_owned(), vec![7, 8]), ("nil".to_owned(), vec![7])]);
}

#[test]
fn the_numbers_of_the_maps_stay() {
    let mut g = Game::with(&["ann"]);
    let numbers = |g: &mut Game| texts(&g.chat("ann", "/list")).iter().map(|r| r[..11].to_owned()).collect::<Vec<_>>();
    assert_eq!(numbers(&mut g), ["1|$F00Map 1", "2|$F00Map 2", "3|$F00Map 3"]);
    // Choosing map 3 moves it in the list of the game server.
    g.input(Input::MapList(vec![map(1), map(3), map(2)]));
    assert_eq!(numbers(&mut g), ["1|$F00Map 1", "2|$F00Map 2", "3|$F00Map 3"]);
    g.input(Input::MapList(vec![map(4), map(3), map(1)]));
    assert_eq!(numbers(&mut g), ["1|$F00Map 1", "2|$F00Map 3", "3|$F00Map 4"]);
    // After a relaunch too.
    g.session = Session::new(settings(), g.store.reader().unwrap());
    let players = vec![person("ann")];
    g.input(Input::Started { map: map(1), maps: vec![map(3), map(4), map(1)], players, ranking: vec![] });
    assert_eq!(numbers(&mut g), ["1|$F00Map 1", "2|$F00Map 3", "3|$F00Map 4"]);
}

#[test]
fn all_records_show_all_their_checkpoints_in_one_table() {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(24), ..map(1) };
    g.input(Input::Started { map: long, maps: vec![], players: vec![person("ann")], ranking: vec![] });
    assert!(said(&g.chat("ann", "/cptms"), "Checkpoint times are loading..."));
    let run = |step: u32| (1..=24).map(|i| i * step).collect::<Vec<u32>>();
    let mut records: Vec<_> =
        (0..20).map(|n| remote_record(&format!("p{n}"), 24 * (1_000 + n), &run(1_000 + n))).collect();
    records[1].checkpoints.clear();
    g.input(loaded(Remote::Dedimania, records));
    assert!(said(&g.chat("ann", "/cptms local"), "No checkpoint times for the Local records."));
    // Without a name, the records that have some.
    assert!(window(&g.chat("ann", "/cptms")).title.starts_with("Dedi Checkpoint Times"));
    g.drive("ann", &run(1_500));
    assert!(window(&g.chat("ann", "/cptms")).title.starts_with("Local Checkpoint Times"));
    let click = |g: &mut Game, out: &[Action], label: &str| {
        let answer = button(out, label);
        g.input(Input::Answer { login: "ann".into(), answer })
    };
    let out = g.chat("ann", "/dedicptms");
    let w = window(&out);
    assert_eq!((w.page, w.pages, w.rows.len()), (1, 2, 15), "opens where the player is, with their own row below");
    assert_eq!(w.heading[3..], ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]);
    assert_eq!(
        texts(&out)[6],
        "$ffc21.|$0F0ann|$ffc36.00|$ffc1.50|$ffc3.00|$ffc4.50|$ffc6.00|$ffc7.50|$ffc9.00|$ffc10.50|$ffc12.00|$ffc13.50|$ffc15.00"
    );
    assert!(w.rows[7..14].iter().all(Vec::is_empty));
    assert_eq!(w.rows[14][0].text, "$ffc21.", "always at the same place");
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::FIRST_PAGE });
    assert!(texts(&out)[0].starts_with("1.|p0|24.00|$0f31.00|$0f32.00|"), "{:?}", texts(&out)[0]);
    assert_eq!(texts(&out)[1], "2.|p1|24.02|--");
    // Other checkpoints and other views keep the page.
    let last = window(&out).pager.clone().unwrap();
    assert_eq!((&*last.text, last.actions[0]), ("CP 1-10 / 24", None));
    let out = g.input(Input::Answer { login: "ann".into(), answer: last.actions[3].unwrap() });
    let w = window(&out);
    assert_eq!((w.page, w.heading[3..].join(" ")), (0, "21 22 23 F".into()));
    let out = click(&mut g, &out, "Sectors");
    assert_eq!(texts(&out)[2], "3.|p2|24.04|1.00|1.00|1.00|1.00");
    let out = click(&mut g, &out, "Gaps");
    assert_eq!(texts(&out)[0], "1.|p0|24.00|21.00|22.00|23.00|24.00");
    assert!(texts(&out)[14].ends_with("|$f76+10.50|$f76+11.00|$f76+11.50|$f76+12.00"), "{}", texts(&out)[14]);
    // One record alone, and back to the same place.
    let out = click(&mut g, &out, "24.04");
    assert!(window(&out).title.starts_with("Checkpoints: Dedi 3 p2"));
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::BACK });
    assert_eq!((window(&out).page, window(&out).heading[3].as_str()), (0, "21"));
    let out = click(&mut g, &out, "Local");
    assert_eq!(window(&out).title, "Local Checkpoint Times on Map 1");
    assert_eq!(window(&out).heading[3], "21");
    assert!(window(&g.chat("ann", "/sectms")).tabs().any(|t| t.text == "Sectors" && t.selected));
}

#[test]
fn section_times_of_another_route_are_hidden_until_a_moderator_decides() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    let good = |n: u32| remote_record(&format!("p{n}"), 30_000 + 300 * n, &[9_000 + n, 19_000 + n, 30_000 + 300 * n]);
    g.drive("ann", &[9_100, 19_300, 31_500]);
    for (index, time) in [(0, 9_500), (1, 12_000)] {
        g.input(Input::Checkpoint { login: "bob".into(), time, index });
    }
    g.input(Input::Finish { login: "bob".into(), time: 0 });
    let second = |g: &mut Game, login| texts(&g.chat(login, "/secrecs"))[1].clone();
    assert!(second(&mut g, "ann").starts_with("2|$0F0bob|2.50"), "nothing to compare with yet");
    g.input(loaded(Remote::Rpg, (0..5).map(good).collect()));
    assert!(second(&mut g, "ann").starts_with("2|$0F0ann|$ffc10.20"));
    // What was read before gets the new runs too.
    g.drive("bob", &[9_200, 19_300, 31_500]);
    assert!(second(&mut g, "ann").starts_with("2|$0F0bob|10.10"));
    let out = g.chat("ann", "/secrecs 2");
    assert!(window(&out).tabs().all(|t| !t.text.starts_with("Hidden")));
    assert!(!texts(&out).iter().any(|r| r.contains("Remove")));
    assert!(said(&g.chat("ann", "/secrecs hidden"), "No hidden"));
    assert!(said(&g.chat("ann", "/admin delsec 2"), "You don't have"));
    // Restored, removed again: always the same window with new contents.
    let click = |g: &mut Game, out: &[Action], label: &str| {
        let answer = button(out, label);
        g.input(Input::Answer { login: "boss".into(), answer })
    };
    let out = g.chat("boss", "/secrecs");
    let out = click(&mut g, &out, "Hidden (1)");
    assert_eq!(texts(&out), ["2|$0F0bob|bob|2.50|Too fast|Restore"]);
    let out = click(&mut g, &out, "Restore");
    assert!(texts(&out)[0].starts_with("1.|$0F0bob|bob|2.50"), "{:?}", texts(&out));
    let out = click(&mut g, &out, "Remove");
    assert!(texts(&out)[0].starts_with("1.|$0F0bob|bob|10.10"), "{:?}", texts(&out));
    let out = click(&mut g, &out, "Hidden (1)");
    assert_eq!(texts(&out), ["2|$0F0bob|bob|2.50|Removed|Restore"]);
    // Also after a relaunch.
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.start(&["ann", "boss"]);
    g.input(loaded(Remote::Rpg, (0..5).map(good).collect()));
    assert!(second(&mut g, "ann").starts_with("2|$0F0bob|10.10"));
    g.chat("boss", "/admin delsec 2");
    assert!(second(&mut g, "ann").starts_with("2|$0F0ann|$ffc10.20"));
    assert!(said(&g.chat("boss", "/admin delsec 9"), "sector number"));
    let out = g.input(Input::Answer { login: "ann".into(), answer: action::SECTIONS });
    assert!(window(&out).title.starts_with("Sector Records"));
}

#[test]
fn players_are_told_of_a_section_that_is_too_fast_and_may_hide_it() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    // Nothing to compare with, then only a slow run.
    assert!(!said(&g.pass("bob", 0, 2_000), "in sector 1"));
    g.input(Input::Finish { login: "bob".into(), time: 0 });
    g.input(loaded(Remote::Rpg, vec![remote_record("p1", 30_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![remote_record("p2", 40_000, &[10_000, 20_000, 40_000])]));
    assert!(!said(&g.pass("bob", 0, 2_000), "in sector 1"));
    g.input(Input::Finish { login: "bob".into(), time: 0 });
    g.input(loaded(Remote::Dedimania, vec![remote_record("p2", 30_500, &[10_000, 20_000, 30_500])]));
    // Never finished: also when it is only a little faster. Said once, to them alone.
    assert!(!said(&g.pass("bob", 0, 9_800), "in sector 1"));
    let out = g.pass("bob", 1, 18_800);
    let words = "9.00 in sector 2 beats all known times. You probably missed a checkpoint.";
    assert!(chat(&out).iter().any(|(to, t)| t.contains(words) && to == "bob"));
    g.input(Input::Finish { login: "bob".into(), time: 0 });
    g.pass("bob", 0, 9_800);
    assert!(!said(&g.pass("bob", 1, 18_800), "in sector 2"));
    // The finish line is where the run ends, whatever came before.
    assert!(!said(&g.arrives("bob", 2, 20_000), "in sector 3"));
    // Whoever finished before may be good.
    g.drive("ann", &[10_100, 20_300, 31_500]);
    g.pass("ann", 0, 9_000);
    let words = "3.00 in sector 2 is unusually fast. If you missed a checkpoint, hide it with /secrecs 2.";
    assert!(said(&g.pass("ann", 1, 12_000), words));
    g.input(Input::Finish { login: "ann".into(), time: 0 });

    // Their own times, and nobody else's.
    let out = g.chat("ann", "/secrecs 2");
    assert_eq!(texts(&out).iter().filter(|r| r.ends_with("|Hide")).count(), 1);
    let answer = button(&out, "Hide");
    let out = g.click("ann", answer);
    assert!(!texts(&out)[0].contains("3.00"), "{:?}", texts(&out));
    // Others do not see what is hidden, moderators do.
    assert!(window(&g.chat("bob", "/secrecs 2")).tabs().all(|t| !t.text.starts_with("Hidden")));
    assert!(said(&g.chat("bob", "/secrecs hidden"), "No hidden"));
    assert_eq!(texts(&g.chat("boss", "/secrecs hidden")), ["2|$0F0ann|ann|3.00|Hidden|Restore"]);
    // Whatever they write.
    let owner = |g: &mut Game| texts(&g.chat("boss", "/secrecs"))[0].clone();
    let before = owner(&mut g);
    for space in [" ", "\u{a0}", "\t", "\u{2003}"] {
        for (section, time) in [("1", 9_000), ("2", 10_200), ("3", 11_200)] {
            for line in [format!("hide {section} ann {time} remove 1"), format!("hide {section} ann")] {
                g.chat("bob", &format!("/secrecs {}", line.replace(' ', space)));
                g.chat("bob", &format!("/secrecs hide {}", line[5..].replace(' ', space)));
            }
        }
    }
    assert_eq!(owner(&mut g), before);
    assert_eq!(texts(&g.chat("boss", "/secrecs hidden")).len(), 1);
    g.relaunch(settings());
    g.start(&["ann", "bob", "boss"]);
    let out = g.chat("ann", "/secrecs hidden");
    let answer = button(&out, "Restore");
    let out = g.click("ann", answer);
    assert!(texts(&out)[0].contains("3.00"), "{:?}", texts(&out));
    // What a moderator removed stays away.
    g.chat("boss", "/admin delsec 2 ann");
    assert!(said(&g.chat("ann", "/secrecs hidden"), "No hidden"));
    g.chat("ann", "/secrecs restore 2 3000");
    assert!(!texts(&g.chat("bob", "/secrecs 2"))[0].contains("3.00"));
}

#[test]
fn the_player_who_beats_a_section_is_told_and_those_who_watch() {
    let mut g = Game::with(&["ann", "bob", "cat", "dan", "eve"]);
    let told = |out: &[Action]| chat(out).into_iter().filter(|(_, t)| t.contains("New secrec")).collect::<Vec<_>>();
    // Nothing to beat yet.
    for (i, time) in [9_000, 19_000, 29_000].into_iter().enumerate() {
        assert_eq!(told(&g.pass("ann", i, time)), []);
    }
    g.input(Input::Finish { login: "ann".into(), time: 29_000 });
    assert_eq!(told(&g.pass("bob", 0, 9_000)), []);
    let out = told(&g.pass("bob", 1, 18_880));
    assert_eq!(out, [("bob".to_owned(), "> New secrec in sector 2: 9.88 (-0.12).".to_owned())]);
    // The run of the other goes on, and its time is the one to beat.
    g.pass("ann", 0, 9_100);
    assert_eq!(told(&g.pass("ann", 1, 19_000)), []);
    let out = told(&g.arrives("ann", 2, 28_900));
    assert!(matches!(&out[..], [(to, t)] if to == "ann" && t.ends_with("sector F: 9.90 (-0.10).")), "{out:?}");
    // Whoever watches them reads it too, and nobody else.
    let id = person("ann").id;
    for (login, watching) in [("cat", Some(id)), ("dan", None), ("eve", Some(person("bob").id))] {
        g.input(Input::Changed { login: login.into(), nickname: login.into(), spectator: true, watching });
    }
    let to: Vec<_> = told(&g.pass("ann", 0, 8_950)).into_iter().map(|(to, _)| to).collect();
    assert_eq!(to, ["ann", "cat"]);
    // Their own time too, and only one message when it is too fast.
    let out = told(&g.pass("ann", 0, 8_900));
    assert!(out[0].1.ends_with("sector 1: 8.90 (-0.05)."));
    let out = g.pass("ann", 1, 12_000);
    assert!(said(&out, "unusually fast"));
    assert_eq!(told(&out), []);
}

#[test]
fn the_master_admin_starts_the_sections_of_a_track_again() {
    let mut g = Game::with(&["ann", "mod", "boss"]);
    g.chat("boss", "/mod mod");
    g.input(three_gates(1));
    let order: [u16; 3] = [1, 2, FINISH];
    let out = g.drive("ann", &[9_000, 19_000, 29_000]);
    g.input(paths_of(&out, 1, &[("ann", &order)]));
    let tabs = |out: &[Action]| window(out).tabs().map(|t| t.text.clone()).collect::<Vec<_>>();
    for login in ["ann", "mod"] {
        assert!(!tabs(&g.chat(login, "/secrecs")).contains(&"Reset".into()));
        for step in ["reset", "reset yes", "reset undo"] {
            assert!(said(&g.chat(login, &format!("/secrecs {step}")), "required admin rights"));
        }
    }
    g.now += 100;
    let out = g.chat("boss", "/secrecs");
    let ask = g.click("boss", window(&out).tabs().find(|t| t.text == "Reset").unwrap().action);
    assert_eq!(texts(&ask)[0], "Reset all sector records of this track?");
    let answer = button(&ask, "Reset");
    let out = g.click("boss", answer);
    assert!(said(&out, "Sector records were reset."));
    assert_eq!(
        (texts(&out), tabs(&out)),
        (vec!["No sector records since the reset.".into()], vec!["Undo reset".into(), "Sector messages: On".into()])
    );
    assert!(said(&g.chat("ann", "/secrecs"), "No sector records on this track!"));

    // A run that began before does not count. The route is still known.
    g.pass("ann", 0, 9_500);
    g.now += 10;
    g.chat("boss", "/secrecs reset yes");
    g.now += 20;
    g.pass("ann", 1, 19_500);
    let out = g.arrives("ann", 2, 29_500);
    g.input(paths_of(&out, 1, &[("ann", &order)]));
    assert!(said(&g.chat("ann", "/secrecs"), "No sector records on this track!"));
    assert_eq!(g.reader().drives("uid1").routes.len(), 1);

    // Slower times count again, with their route. The records stay.
    g.now += 100;
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    g.input(paths_of(&out, 1, &[("ann", &order)]));
    let first = |g: &mut Game| texts(&g.chat("ann", "/secrecs"))[0].clone();
    assert!(first(&mut g).contains("10.00"));
    assert!(texts(&g.chat("ann", "/recs"))[0].contains("29.00"));
    // Also after a relaunch, and all of it comes back.
    g.relaunch(settings());
    g.start(&["ann", "boss"]);
    assert!(first(&mut g).contains("10.00"));
    assert!(said(&g.chat("boss", "/secrecs reset undo"), "Sector records are back."));
    assert!(first(&mut g).contains("9.00"));
    g.store.flush();
    let drives = g.store.reader().unwrap().drives("uid1");
    assert_eq!(drives.routes.iter().map(|r| r.time).collect::<Vec<_>>(), [Some(29_000)]);
}

#[test]
fn a_section_is_only_compared_with_the_same_one_on_the_same_route() {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(5), ..map(1) };
    let players = vec![person("ann"), person("bob")];
    g.input(Input::Started { map: long, maps: vec![], players, ranking: vec![] });
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    g.input(Input::Gates { uid: map(1).uid, gates: Ok([1, 2, 3, 4, FINISH].map(gate).to_vec()) });
    let told = |out: &[Action]| {
        let news = |(to, t): (String, String)| Some(format!("{to} {}", t.split_once("New secrec in sector ")?.1));
        chat(out).into_iter().filter_map(news).collect::<Vec<_>>()
    };
    // Somebody went another way, so short times are nothing new.
    let times = [9_700, 14_700, 19_700, 24_700, 74_000];
    g.input(loaded(Remote::Dedimania, vec![remote_record("p1", 74_000, &times)]));
    let first: [u16; 5] = [1, 2, 3, 4, FINISH];
    let second: [u16; 5] = [1, 3, 4, 2, FINISH];
    let out = g.drive("ann", &[10_000, 30_000, 45_000, 55_000, 75_000]);
    assert_eq!(told(&out), [""; 0]);
    g.input(paths_of(&out, 1, &[("ann", &first)]));

    // The same way: at once.
    g.now += 60;
    let out = g.pass("ann", 0, 9_900);
    assert_eq!(told(&out), ["ann 1: 9.90 (-0.10)."]);
    // Told already, so not again when the way is read.
    assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &first)]))), [""; 0]);

    // Another way: 5 seconds instead of 20 is not the same section.
    g.now += 60;
    g.pass("ann", 0, 10_100);
    g.now += 5;
    let out = g.pass("ann", 1, 15_100);
    assert_eq!(told(&out), [""; 0]);
    assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &second)]))), [""; 0]);
    // From the third to the fourth checkpoint in 9.80, where the first route takes 10 seconds: they
    // come there from somewhere else, so it is another section, and nobody has to ask.
    g.now += 40;
    for (i, time) in [(2, 24_900), (3, 29_900)] {
        let out = g.pass("ann", i, time);
        assert!(told(&out).is_empty() && asked_paths(&out).is_none());
    }
    // The finish makes it a route, with nothing to beat.
    let out = g.arrives("ann", 4, 80_000);
    assert_eq!(told(&out), [""; 0]);
    assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &second)]))), [""; 0]);

    // Much faster on the known way: told as soon as that is sure.
    g.now += 60;
    g.pass("bob", 0, 10_500);
    g.pass("bob", 1, 30_500);
    let out = g.pass("bob", 2, 35_600);
    assert_eq!(told(&out), [""; 0]);
    assert_eq!(told(&g.input(paths_of(&out, 1, &[("bob", &first)]))), ["bob 3: 5.10 (-9.90)."]);

    // Too fast to be true: that is said, and the best time once it is sure.
    g.now += 60;
    let out = g.pass("bob", 3, 39_600);
    assert!(said(&out, "4.00 in sector 4 beats all known times"));
    assert_eq!(told(&out), [""; 0]);
    assert_eq!(told(&g.input(paths_of(&out, 1, &[("bob", &first)]))), ["bob 4: 4.00 (-6.00)."]);
}

#[test]
fn a_section_where_known_routes_part_is_told_once_the_way_is_read() {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(5), ..map(1) };
    let players = vec![person("ann"), person("bob"), person("boss")];
    g.input(Input::Started { map: long, maps: vec![], players, ranking: vec![] });
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    g.input(Input::Gates { uid: map(1).uid, gates: Ok([1, 2, 3, 4, FINISH].map(gate).to_vec()) });
    let first: [u16; 5] = [1, 2, 3, 4, FINISH];
    let second: [u16; 5] = [1, 3, 4, 2, FINISH];
    g.now += 100;
    let out = g.drive("ann", &[10_000, 20_000, 30_000, 40_000, 50_000]);
    g.input(paths_of(&out, 1, &[("ann", &first)]));
    g.now += 100;
    g.pass("ann", 0, 10_000);
    let out = g.pass("ann", 1, 19_500);
    g.input(paths_of(&out, 1, &[("ann", &second)]));
    g.now += 40;
    g.pass("ann", 2, 31_000);
    g.pass("ann", 3, 42_000);
    let out = g.arrives("ann", 4, 53_000);
    g.input(paths_of(&out, 1, &[("ann", &second)]));
    // Both have their times here: it depends on the way.
    g.now += 60;
    g.pass("ann", 0, 10_100);
    let out = g.pass("ann", 1, 19_400);
    assert!(!said(&out, "New secrec"));
    let answer = paths_of(&out, 1, &[("ann", &second)]);
    assert!(said(&g.input(answer), "New secrec in sector 2: 9.30 (-0.20)."));
    // Now their route is known, and this time only has to be the best there.
    assert!(said(&g.pass("ann", 2, 30_400), "New secrec in sector 3: 11.00 (-0.50)."));

    // After a reset, only the first route has times.
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    g.now += 100;
    g.chat("boss", "/secrecs reset yes");
    g.now += 100;
    drive_and_read(&mut g, "ann", &[10_000, 20_000, 30_000, 40_000, 50_000], &[("ann", &first)]);

    // The second one: 9.40 to another checkpoint does not beat these 10 seconds.
    g.now += 60;
    let out = g.pass("ann", 0, 9_900);
    assert!(said(&out, "New secrec in sector 1: 9.90 (-0.10)."));
    g.input(paths_of(&out, 1, &[("ann", &second)]));
    g.now += 40;
    let out = g.pass("ann", 1, 19_300);
    assert!(!said(&out, "New secrec"));
    assert!(!said(&g.input(paths_of(&out, 1, &[("ann", &second)])), "New secrec"));

    // The first one: told as soon as that is sure, and at once from then on.
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    g.now += 60;
    g.pass("bob", 0, 10_100);
    let out = g.pass("bob", 1, 19_450);
    assert!(!said(&out, "New secrec"));
    let answer = paths_of(&out, 1, &[("ann", &second), ("bob", &first)]);
    assert!(said(&g.input(answer), "New secrec in sector 2: 9.35 (-0.65)."));
    let out = g.pass("bob", 2, 29_200);
    assert!(said(&out, "New secrec in sector 3: 9.75 (-0.25)."));

    // From now on, reading takes too long. What is the best on one of the two routes is not told.
    g.now += 40;
    let out = if asked_paths(&out).is_some() { out } else { g.tick() };
    let answer = paths_of(&out, 1, &[("ann", &second), ("bob", &first)]);
    let Input::Paths { uid, paths, ended, places, .. } = answer else { panic!() };
    g.input(Input::Paths { uid, paths, ended, took: 641, places, full: vec![] });
    g.now += 60;
    g.pass("ann", 0, 10_100);
    assert!(!said(&g.pass("ann", 1, 19_470), "New secrec"));
    // The best on all routes is.
    g.chat("boss", "/secrecs reset undo");
    g.now += 60;
    g.pass("ann", 0, 10_100);
    let out = g.pass("ann", 1, 19_100);
    assert!(asked_paths(&out).is_none());
    assert!(said(&out, "New secrec in sector 2: 9.00 (-0.30)."));
}

#[test]
fn a_doubtful_section_is_not_told_when_the_way_takes_too_long_to_read() {
    let first: [u16; 3] = [1, 2, FINISH];
    // How long the first answer took, and whether another one is asked for.
    for (took, asks) in [(15, true), (641, false)] {
        let mut g = Game::with(&["ann"]);
        g.input(three_gates(1));
        // Short times are nothing new, so nobody is warned.
        g.input(loaded(Remote::Dedimania, vec![remote_record("p1", 39_000, &[9_000, 14_000, 39_000])]));
        let out = g.drive("ann", &[10_000, 30_000, 40_000]);
        let Input::Paths { uid, paths, ended, places, .. } = paths_of(&out, 1, &[("ann", &first)]) else { panic!() };
        g.input(Input::Paths { uid, paths, ended, took, places, full: vec![] });
        g.now += 60;
        g.pass("ann", 0, 10_100);
        let out = g.pass("ann", 1, 15_100);
        assert!(!said(&out, "New secrec"), "{took}");
        assert_eq!(asked_paths(&out).is_some(), asks, "{took}");
        // A little faster is still told at once.
        g.input(Input::Finish { login: "ann".into(), time: 0 });
        assert!(said(&g.pass("ann", 0, 9_900), "New secrec in sector 1: 9.90 (-0.10)."), "{took}");
    }
}

#[test]
fn a_player_whose_way_is_no_longer_kept_is_not_asked_about() {
    let first: [u16; 3] = [1, 2, FINISH];
    let mut g = Game::with(&["ann", "bob"]);
    g.input(three_gates(1));
    g.input(loaded(Remote::Dedimania, vec![remote_record("p1", 39_000, &[9_000, 14_000, 39_000])]));
    let out = g.drive("ann", &[10_000, 30_000, 40_000]);
    let Input::Paths { uid, paths, ended, places, .. } = paths_of(&out, 1, &[("ann", &first)]) else { panic!() };
    g.input(Input::Paths { uid, paths, ended, took: 15, places, full: vec!["ann".into()] });
    g.now += 60;
    // Nothing would tell where ann is. A time that may be another section is not told.
    g.pass("ann", 0, 10_100);
    let out = g.pass("ann", 1, 15_100);
    assert!(asked_paths(&out).is_none() && !said(&out, "New secrec"));
    assert!(asked_paths(&g.arrives("ann", 2, 45_000)).is_none());
    // Those who came later are still seen, without the runs of ann.
    g.pass("bob", 0, 10_100);
    let (paths, _) = asked_paths(&g.pass("bob", 1, 15_000)).unwrap();
    assert_eq!(paths.iter().map(|p| &*p.login).collect::<Vec<_>>(), ["bob"]);
    // Until the next track.
    g.input(Input::MapEnded);
    g.arrive(2);
    g.input(three_gates(2));
    assert!(asked_paths(&g.drive("ann", &[10_000, 20_000, 30_000])).is_some());
}

/// A track of five checkpoints, whose record is on TMX with its route.
fn with_a_record_on_tmx(settings: Settings, gates: &[u16]) -> Game {
    with_a_run_on_tmx(settings, gates, vec![10_000, 20_000, 40_000, 45_000, 60_000, 80_000])
}

/// The same with a record in these times.
fn with_a_run_on_tmx(settings: Settings, gates: &[u16], checkpoints: Vec<u32>) -> Game {
    let mut g = Game::new(settings);
    let (count, best) = (checkpoints.len() as u32, *checkpoints.last().unwrap());
    let long = MapInfo { checkpoints: Some(count), ..map(1) };
    g.input(Input::Started { map: long, maps: vec![], players: vec![person("ann"), person("bob")], ranking: vec![] });
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    g.input(Input::Gates { uid: map(1).uid, gates: Ok((1..count as u16).chain([FINISH]).map(gate).collect()) });
    g.input(loaded(Remote::Rpg, vec![]));
    // Both finished here before, long ago and slowly.
    let slow = ["ann", "bob"].map(|login| remote_record(login, 900_000, &[]));
    g.input(loaded(Remote::Dedimania, slow.to_vec()));
    g.wait(1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(8, best + 10_000), on(7, best)])) });
    let asked = asked_tmx(&g.wait(5));
    let [Action::ReadReplay { uid, login, time, ids, gates: Some(_) }] = &asked[..] else { panic!("{asked:?}") };
    assert_eq!((login.as_str(), &ids[..], *time), ("#7", &[7][..], best));
    let found = TmxRun { id: 7, login: "zed".into(), checkpoints, gates: gates.to_vec() };
    g.input(Input::ReplayTimes { uid: uid.clone(), login: login.clone(), time: best, result: Ok(vec![found]) });
    g.now += 200;
    g
}

const LEFT: &str = "You left the route of the world record.";

#[test]
fn players_are_told_once_on_a_track_that_they_left_the_route_of_the_record() {
    let record: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let other: [u16; 6] = [1, 2, 4, 5, 3, FINISH];
    let mut g = with_a_record_on_tmx(settings(), &record);
    // On the route, slower everywhere, and nobody has to be asked.
    for (i, time) in [12_000, 24_000, 48_000, 54_000, 72_000].into_iter().enumerate() {
        assert!(asked_paths(&g.pass("ann", i, time)).is_none());
    }
    g.input(Input::Finish { login: "ann".into(), time: 0 });

    // The third section takes 6 seconds instead of 20: something is different.
    let told =
        |out: &[Action]| chat(out).into_iter().filter(|(_, t)| t.contains(LEFT)).map(|(to, _)| to).collect::<Vec<_>>();
    let run = [10_500, 21_000, 27_000, 57_000, 63_000, 85_000];
    let leaves = |g: &mut Game| {
        g.now += 60;
        g.pass("ann", 0, run[0]);
        g.pass("ann", 1, run[1]);
        let out = g.pass("ann", 2, run[2]);
        // One checkpoint is no proof, two are.
        assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &other)]))), [""; 0]);
        g.now += 30;
        let out = g.pass("ann", 3, run[3]);
        told(&g.input(paths_of(&out, 1, &[("ann", &other)])))
    };
    assert_eq!(leaves(&mut g), ["ann"]);
    // Nothing more in this run, though the finish is looked at.
    g.now += 60;
    assert!(asked_paths(&g.pass("ann", 4, run[4])).is_none());
    let out = g.arrives("ann", 5, run[5]);
    assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &other)]))), [""; 0]);
    // Not again on this track, wherever that is.
    g.now += 60;
    for way in [[1, 2, 4, 5], [1, 3, 2, 5]] {
        assert_eq!(told(&leave_the_record(&mut g, "ann", &way)), [""; 0]);
    }

    // It may only be known after the finish. Not for the holder of a new record.
    for (last, to) in [(86_000, vec!["bob"]), (79_000, vec![])] {
        let mut g = with_a_record_on_tmx(settings(), &record);
        g.pass("bob", 0, run[0]);
        g.pass("bob", 1, run[1]);
        let out = g.pass("bob", 2, run[2]);
        assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &other), ("bob", &other)]))), [""; 0]);
        g.pass("bob", 3, run[3]);
        g.pass("bob", 4, run[4]);
        assert!(asked_paths(&g.arrives("bob", 5, last)).is_none(), "too early for another question");
        let out = g.wait(31);
        assert_eq!(told(&g.input(paths_of(&out, 1, &[("ann", &other), ("bob", &other)]))), to, "{last}");
    }
}

/// Leaves the route of the record after the second checkpoint, and gives up. What is said then.
fn leave_the_record(g: &mut Game, login: &str, way: &[u16]) -> Vec<Action> {
    let mut all = vec![];
    for (i, time) in [10_500, 21_000, 27_000, 57_000].into_iter().enumerate() {
        g.now += 40;
        let out = g.pass(login, i, time);
        if asked_paths(&out).is_some() {
            all.extend(g.input(paths_of(&out, 1, &[("ann", way), ("bob", way)])));
        }
        all.extend(out);
    }
    all.extend(g.input(Input::Finish { login: login.into(), time: 0 }));
    let out = g.wait(31);
    if asked_paths(&out).is_some() {
        all.extend(g.input(paths_of(&out, 1, &[("ann", way), ("bob", way)])));
    }
    all
}

#[test]
fn who_was_told_that_they_left_the_route_is_not_told_again_after_a_restart() {
    let record = [1, 2, 3, 4, 5, FINISH];
    let way = [1, 2, 4, 5];
    let long = |n| MapInfo { checkpoints: Some(6), ..map(n) };
    let begins = |g: &mut Game, n: u32| {
        let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
        g.input(Input::Gates { uid: map(n).uid, gates: Ok([1, 2, 3, 4, 5, FINISH].map(gate).to_vec()) });
        let best = remote_record("zed", 80_000, &[10_000, 20_000, 40_000, 45_000, 60_000, 80_000]);
        let slow = ["ann", "bob"].map(|login| remote_record(login, 900_000, &[]));
        for (remote, records) in [(Remote::Rpg, vec![]), (Remote::Dedimania, [vec![best], slow.to_vec()].concat())] {
            let result = Ok(Some(RemoteRecords { records, stars: None, part: None }));
            g.input(Input::RemoteRecords { remote, uid: map(n).uid, result });
        }
        g.now += 200;
    };
    let plays = |g: &mut Game, n: u32| {
        g.input(Input::MapEnded);
        g.input(Input::MapBegan(long(n)));
        g.input(Input::Racing(true));
        begins(g, n);
    };
    let left = |g: &mut Game, login: &str| said(&leave_the_record(g, login, &way), LEFT);
    let mut g = with_a_record_on_tmx(settings(), &record);
    assert!(left(&mut g, "ann"));
    plays(&mut g, 1);
    assert!(!left(&mut g, "ann"));
    assert!(left(&mut g, "bob"));
    // Nor when Warden is relaunched.
    g.input(Input::Stopping);
    g.relaunch(settings());
    let players = vec![person("ann"), person("bob")];
    g.input(Input::Started { map: long(1), maps: vec![], players, ranking: vec![] });
    begins(&mut g, 1);
    assert!(!left(&mut g, "ann") && !left(&mut g, "bob"));
    // After another track, it is news.
    plays(&mut g, 2);
    plays(&mut g, 1);
    assert!(left(&mut g, "ann"));
}

#[test]
fn players_may_turn_the_messages_about_sectors_off() {
    let record = [1, 2, 3, 4, 5, FINISH];
    let way = [1, 2, 4, 5];
    let mut g = with_a_record_on_tmx(settings(), &record);
    let out = g.drive("bob", &[11_000, 22_000, 43_000, 49_000, 65_000, 88_000]);
    g.input(paths_of(&out, 1, &[("bob", &record)]));
    g.wait(31);
    let out = g.chat("ann", "/secrecs");
    let out = clicks(&mut g, "ann", out, &["Sector messages: On"]);
    // The window shows it at once.
    assert!(window(&out).tabs().any(|t| t.text == "Sector messages: Off" && !t.selected));
    // Neither those of their own runs, nor of the ones they watch.
    let out = leave_the_record(&mut g, "ann", &way);
    assert!(!said(&out, LEFT) && !said(&out, "New secrec"));
    let id = person("bob").id;
    g.input(Input::Changed { login: "ann".into(), nickname: "ann".into(), spectator: true, watching: Some(id) });
    let to = |out: &[Action]| -> Vec<String> {
        chat(out).into_iter().filter(|(_, text)| text.contains("New secrec")).map(|(to, _)| to.to_owned()).collect()
    };
    let out = g.pass("bob", 0, 10_200);
    assert_eq!(to(&out), ["bob"]);
    g.input(paths_of(&out, 1, &[("ann", &way), ("bob", &way)]));
    // Kept for the next visit.
    g.store.flush();
    g.input(Input::Left { login: "ann".into() });
    g.input(Input::Joined(person("ann")));
    assert!(!said(&leave_the_record(&mut g, "ann", &way), LEFT));
    assert!(said(&g.chat("ann", "/s messages on"), "Sector messages are on."));
    assert!(said(&leave_the_record(&mut g, "ann", &way), LEFT));
}

const LOST: &str = "You may have missed a checkpoint: you left the route of the world record.";

/// Drives at the pace of the record, 40 seconds between two checkpoints, and gives up. After how many
/// checkpoints they were asked about and told.
fn discover(g: &mut Game, login: &str, way: &[u16]) -> (Vec<usize>, Vec<usize>) {
    let (mut asked, mut told) = (vec![], vec![]);
    let mut say = |out: &[Action], n: usize| {
        assert!(!said(out, LEFT));
        told.extend(chat(out).iter().filter(|(to, text)| to == login && text.contains(LOST)).map(|_| n));
    };
    for (i, time) in [10_000, 20_000, 40_000, 45_000, 60_000].into_iter().enumerate() {
        g.now += 40;
        let out = g.pass(login, i, time);
        say(&out, i + 1);
        if asked_paths(&out).is_some() {
            asked.push(i + 1);
            say(&g.input(paths_of(&out, 1, &[(login, way)])), i + 1);
        }
    }
    g.input(Input::Finish { login: login.into(), time: 0 });
    g.wait(31);
    (asked, told)
}

#[test]
fn who_discovers_a_track_is_told_once_that_they_may_be_lost() {
    let mut g = with_a_record_on_tmx(settings(), &[1, 2, 3, 4, 5, FINISH]);
    g.input(Input::Joined(person("cat")));
    // Though nothing in their times looks odd. One checkpoint alone cannot tell anything.
    assert_eq!(discover(&mut g, "cat", &[1, 2, 3, 4, 5]), (vec![2, 3, 4, 5], vec![]));
    assert_eq!(discover(&mut g, "cat", &[1, 2, 4, 5, 3]), (vec![2, 3, 4], vec![4]));
    // Then it may be what they want, and nobody has to be asked.
    assert_eq!(discover(&mut g, "cat", &[1, 2, 4, 5, 3]), (vec![], vec![]));
    assert_eq!(discover(&mut g, "cat", &[1, 3, 4, 5, 2]), (vec![], vec![]));
    // Those who finished here before are only asked about when their times are odd.
    assert_eq!(discover(&mut g, "ann", &[1, 2, 4, 5, 3]), (vec![], vec![]));
}

#[test]
fn who_discovers_a_track_is_not_lost_on_a_route_somebody_finished() {
    let mut g = with_a_record_on_tmx(settings(), &[1, 2, 3, 4, 5, FINISH]);
    g.input(Input::Joined(person("cat")));
    g.store.write(Write::Route { uid: "uid1".into(), gates: vec![1, 3, 4, 5, 2, FINISH], time: 95_000 });
    g.store.flush();
    g.wait(400);
    assert_eq!(discover(&mut g, "cat", &[1, 3, 4, 5, 2]).1, [0; 0]);
    // They may still leave that one.
    assert_eq!(discover(&mut g, "cat", &[1, 3, 5, 2, 4]).1, [4]);

    // Nor on the one of a replay, which nobody took here.
    let mut g = with_a_record_on_tmx(settings(), &[1, 2, 3, 4, 5, FINISH]);
    g.input(Input::Joined(person("cat")));
    let checkpoints = vec![10_000, 25_000, 40_000, 55_000, 70_000, 90_000];
    let replay = TmxRun { id: 8, login: "yan".into(), checkpoints, gates: vec![1, 3, 4, 5, 2, FINISH] };
    let result = Ok(vec![replay]);
    g.input(Input::ReplayTimes { uid: "uid1".into(), login: "#8".into(), time: 90_000, result });
    assert_eq!(discover(&mut g, "cat", &[1, 3, 4, 5, 2]).1, [0; 0]);
    assert_eq!(discover(&mut g, "cat", &[1, 3, 5, 2, 4]).1, [4]);
}

#[test]
fn a_track_to_discover_is_read_every_5_seconds_at_most_and_never_without_warnings() {
    let mut g = with_a_record_on_tmx(settings(), &[1, 2, 3, 4, 5, FINISH]);
    g.input(Input::Joined(person("cat")));
    g.pass("cat", 0, 10_000);
    let out = g.pass("cat", 1, 20_000);
    g.input(paths_of(&out, 1, &[("cat", &[1, 2])]));
    g.now += 2;
    assert!(asked_paths(&g.pass("cat", 2, 40_000)).is_none());
    assert!(asked_paths(&g.wait(2)).is_none());
    assert!(asked_paths(&g.wait(1)).is_some());

    let mut quiet = settings();
    quiet.section_limits.warn = 0;
    let mut g = with_a_record_on_tmx(quiet, &[1, 2, 3, 4, 5, FINISH]);
    g.input(Input::Joined(person("cat")));
    assert_eq!(discover(&mut g, "cat", &[1, 2, 4, 5, 3]), (vec![], vec![]));
}

#[test]
fn the_longer_an_answer_stops_the_game_the_later_the_next_one_is_asked_for() {
    let route = [1, 2, 3, 4, 5, FINISH];
    // How long the answer took, and the seconds until the next one, whether somebody finished or not.
    for (took, rest) in [(15, 5), (50, 5), (100, 17), (300, 67)] {
        for finishes in [true, false] {
            let mut g = with_a_record_on_tmx(settings(), &route);
            g.input(Input::Joined(person("cat")));
            g.pass("cat", 0, 10_000);
            let out = g.pass("cat", 1, 20_000);
            let answer = |out: &[Action]| {
                let mut answer = paths_of(out, 1, &[("ann", &route), ("cat", &[1, 2, 4, 5])]);
                if let Input::Paths { took: ms, .. } = &mut answer {
                    *ms = took;
                }
                answer
            };
            g.input(answer(&out));
            assert!(asked_paths(&g.pass("cat", 2, 40_000)).is_none());
            assert!(asked_paths(&g.pass("cat", 3, 45_000)).is_none());
            if finishes {
                assert!(asked_paths(&g.drive("ann", &[11_000, 21_000, 41_000, 46_000, 61_000, 81_000])).is_none());
            }
            assert!(asked_paths(&g.wait(rest - 1)).is_none(), "{took} {finishes}");
            let out = g.wait(1);
            assert!(asked_paths(&out).is_some(), "{took} {finishes}");
            // It is still news then.
            assert!(said(&g.input(answer(&out)), LOST), "{took} {finishes}");
        }
    }
}

#[test]
fn where_routes_part_a_first_time_is_read_at_once_early_on_a_track() {
    for (took, asks) in [(15, true), (120, false)] {
        let mut g = Game::with(&["ann", "bob"]);
        g.input(three_gates(1));
        for gates in [vec![1, 2, FINISH], vec![2, 1, FINISH]] {
            g.store.write(Write::Route { uid: "uid1".into(), gates, time: 90_000 });
        }
        g.store.flush();
        g.wait(400);
        let out = g.pass("ann", 0, 10_000);
        assert!(asked_paths(&out).is_some());
        let Input::Paths { uid, paths, ended, places, full, .. } = paths_of(&out, 1, &[("ann", &[1, 2])]) else {
            panic!()
        };
        g.input(Input::Paths { uid, paths, ended, took, places, full });
        // Ann has a time in the first section now, and nobody in the next ones.
        g.wait(60);
        assert!(asked_paths(&g.pass("bob", 0, 12_000)).is_none());
        assert_eq!(asked_paths(&g.pass("bob", 1, 24_000)).is_some(), asks, "{took}");
    }
}

#[test]
fn a_finish_may_stop_the_game_longer_than_a_run_that_goes_on() {
    let route = [1, 2, 3, 4, 5, FINISH];
    for (took, at_finish) in [(400, true), (600, false)] {
        let mut g = with_a_record_on_tmx(settings(), &route);
        g.input(Input::Joined(person("cat")));
        g.pass("cat", 0, 10_000);
        let out = g.pass("cat", 1, 20_000);
        let mut answer = paths_of(&out, 1, &[("ann", &route), ("cat", &[1, 2, 4, 5])]);
        if let Input::Paths { took: ms, .. } = &mut answer {
            *ms = took;
        }
        g.input(answer);
        g.pass("cat", 2, 40_000);
        assert!(asked_paths(&g.wait(300)).is_none(), "{took}");
        // The run alone would be enough, but the game server does not give it.
        let out = g.drive("ann", &[11_000, 21_000, 41_000, 46_000, 61_000, 81_000]);
        assert!(asked_paths(&out).is_none());
        g.input(run_of(&out, Err("no".into())));
        assert_eq!(asked_paths(&g.wait(300)).is_some(), at_finish, "{took}");
    }
}

/// A run that finished, when it is asked for alone.
fn asked_run(out: &[Action]) -> Option<Path> {
    out.iter().find_map(|a| match a {
        Action::ReadRun { path, .. } => Some(path.clone()),
        _ => None,
    })
}

/// The answer.
fn run_of(out: &[Action], places: Result<Vec<u16>, String>) -> Input {
    Input::Run { uid: "uid1".into(), path: asked_run(out).expect("nothing was asked"), took: 15, places }
}

/// Two routes are known, and reading all the ways took too long.
fn after_a_long_answer() -> Game {
    let mut g = Game::with(&["ann", "bob"]);
    g.input(three_gates(1));
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    g.input(paths_of(&out, 1, &[("ann", &[1, 2, FINISH])]));
    g.now += 60;
    g.pass("bob", 0, 11_000);
    let out = g.pass("bob", 1, 19_000);
    g.input(paths_of(&out, 1, &[("bob", &[2, 1, FINISH])]));
    g.now += 12;
    let out = g.arrives("bob", 2, 31_000);
    let Input::Paths { uid, paths, ended, places, .. } = paths_of(&out, 1, &[("bob", &[2, 1, FINISH])]) else {
        panic!()
    };
    g.input(Input::Paths { uid, paths, ended, took: 641, places, full: vec![] });
    g.now += 400;
    g
}

#[test]
fn a_run_that_finished_is_read_alone_when_all_of_them_take_too_long() {
    let mut g = after_a_long_answer();
    g.pass("ann", 0, 9_990);
    // The best on one of the two routes only.
    let out = g.pass("ann", 1, 19_600);
    assert!(asked_paths(&out).is_none() && !said(&out, "New secrec"));
    let out = g.arrives("ann", 2, 29_800);
    assert!(asked_paths(&out).is_none() && !said(&out, "New secrec in sector 2"));
    let path = asked_run(&out).unwrap();
    assert_eq!((&*path.login, &path.checkpoints[..], path.finished), ("ann", &[9_990, 19_600, 29_800][..], true));
    let out = g.input(run_of(&out, Ok(vec![1, 2, FINISH])));
    assert!(said(&out, "New secrec in sector 2: 9.61 (-0.39)."), "{:?}", chat(&out));
    // The game server only gives the best run of a player, and it was read.
    g.now += 60;
    assert!(asked_run(&g.drive("ann", &[9_995, 19_900, 29_900])).is_none());
    assert!(asked_run(&g.wait(60)).is_none());
    // Two at once: one after the other. A new route is told.
    let out = g.drive("ann", &[9_980, 19_500, 29_700]);
    assert!(asked_run(&g.drive("bob", &[10_900, 18_900, 28_000])).is_none());
    g.input(run_of(&out, Ok(vec![1, 2, FINISH])));
    assert!(asked_run(&g.wait(4)).is_none());
    let out = g.wait(1);
    assert_eq!(asked_run(&out).unwrap().login, "bob");
    assert!(asked_run(&g.input(run_of(&out, Ok(vec![2, 1, FINISH])))).is_none());
    // What was not read waits for the end of the track.
    g.drive("ann", &[9_970, 19_400, 29_600]);
    let (paths, ended) = asked_paths(&g.input(Input::MapEnded)).unwrap();
    let times: Vec<_> = paths.iter().map(|p| p.checkpoints[2]).collect();
    assert_eq!((times, ended), (vec![29_900, 29_600], 2));
}

#[test]
fn runs_are_not_read_alone_when_that_is_long_or_fails() {
    let run = |g: &mut Game, i: u32| {
        g.now += 60;
        g.drive("ann", &[9_900 - i, 19_500 - i, 29_500 - i])
    };
    // As long as all of them may be read, that is done instead.
    let mut g = Game::with(&["ann"]);
    g.input(three_gates(1));
    assert!(asked_run(&run(&mut g, 0)).is_none());

    let mut g = after_a_long_answer();
    let out = run(&mut g, 0);
    let Input::Run { uid, path, places, .. } = run_of(&out, Ok(vec![1, 2, FINISH])) else { panic!() };
    g.input(Input::Run { uid, path, took: 301, places });
    assert!(asked_run(&run(&mut g, 1)).is_none());

    let mut g = after_a_long_answer();
    for i in 0..3 {
        let out = run(&mut g, i);
        g.input(run_of(&out, Err("no".into())));
    }
    assert!(asked_run(&run(&mut g, 3)).is_none());
}

#[test]
fn nobody_asks_where_players_are_when_that_takes_too_long() {
    let mut patient = settings();
    (patient.section_limits.pause, patient.section_limits.pause_at_finish) = (0, 0);
    let mut g = with_a_record_on_tmx(patient, &[1, 2, 3, 4, 5, FINISH]);
    for (i, time) in [10_500, 21_000, 27_000, 57_000].into_iter().enumerate() {
        assert!(asked_paths(&g.pass("ann", i, time)).is_none());
    }
}

#[test]
fn a_replay_that_does_not_come_is_not_asked_for_again_on_this_track() {
    let replay_of_record = |out: &[Action]| {
        let of_record = |a: &Action| matches!(a, Action::ReadReplay { login, .. } if login == "#7");
        asked_tmx(out).iter().any(of_record)
    };
    let mut g = Game::with(&["ann"]);
    let begins = |g: &mut Game| {
        g.input(three_gates(1));
        g.input(loaded(Remote::Rpg, vec![]));
        g.input(loaded(Remote::Dedimania, vec![]));
        // The list is known already when the track comes back.
        let at_once = replay_of_record(&g.wait(1));
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(7, 80_000)])) });
        at_once || replay_of_record(&g.wait(5))
    };
    assert!(begins(&mut g));
    let failed = Err("no answer".into());
    g.input(Input::ReplayTimes { uid: "uid1".into(), login: "#7".into(), time: 80_000, result: failed });
    for _ in 0..5 {
        assert!(!replay_of_record(&g.wait(700)));
    }
    g.store.flush();
    assert_eq!(g.store.reader().unwrap().record_route("uid1", 0), None, "it may still tell");
    // The next time this track is on, once more.
    g.arrive(2);
    g.arrive(1);
    assert!(begins(&mut g));
}

#[test]
fn a_replay_asked_for_its_times_alone_says_nothing_of_the_route() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![]));
    g.wait(1);
    g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    g.wait(1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(7, 28_000)])) });
    assert!(matches!(&asked_tmx(&g.wait(20))[..], [Action::ReadReplay { login, gates: None, .. }] if login == "x"));
    // The checkpoints of the track are only known now.
    g.input(three_gates(1));
    let result = Ok(vec![run("x", &[9_000, 19_000, 28_000])]);
    g.input(Input::ReplayTimes { uid: "uid1".into(), login: "x".into(), time: 28_000, result });
    let asked = asked_tmx(&g.wait(20));
    assert!(matches!(&asked[..], [Action::ReadReplay { login, gates: Some(_), .. }] if login == "#7"), "{asked:?}");
}

#[test]
fn the_best_time_of_this_server_alone_is_no_world_record() {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(5), ..map(1) };
    g.input(Input::Started { map: long, maps: vec![], players: vec![person("ann"), person("bob")], ranking: vec![] });
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    g.input(Input::Gates { uid: map(1).uid, gates: Ok([1, 2, 3, 4, FINISH].map(gate).to_vec()) });
    let out = g.drive("ann", &[10_000, 30_000, 40_000, 50_000, 60_000]);
    g.input(paths_of(&out, 1, &[("ann", &[1, 2, 3, 4, FINISH])]));
    g.now += 200;
    // Another way, with better times.
    let other: [u16; 5] = [3, 4, 1, 2, FINISH];
    let left = |g: &mut Game, first| {
        g.now += 60;
        let out = g.pass("bob", 0, first);
        g.input(paths_of(&out, 1, &[("bob", &other)]));
        g.now += 30;
        let out = g.pass("bob", 1, first + 3_000);
        asked_paths(&out).is_some() && said(&g.input(paths_of(&out, 1, &[("bob", &other)])), LEFT)
    };
    assert!(!left(&mut g, 9_000));
    // Better than all times known elsewhere, it is one.
    let best = remote_record("p1", 65_000, &[10_000, 32_000, 45_000, 55_000, 65_000]);
    g.input(loaded(Remote::Dedimania, vec![best, remote_record("bob", 900_000, &[])]));
    assert!(left(&mut g, 8_000));
}

#[test]
fn the_route_of_the_record_is_read_once() {
    // Also when the replay does not tell it.
    for route in [&[1, 2, 3, 4, 5, FINISH][..], &[]] {
        let mut g = with_a_record_on_tmx(settings(), route);
        assert_eq!(replays_asked(&g.wait(600)), ["#8"]);
        g.store.flush();
        assert_eq!(g.store.reader().unwrap().record_route("uid1", 0), Some((80_000, route.to_vec())));
        g.arrive(2);
        g.arrive(1);
        g.input(loaded(Remote::Rpg, vec![]));
        g.input(loaded(Remote::Dedimania, vec![]));
        assert!(asked_tmx(&g.wait(60)).is_empty());
    }
}

/// Which replays of TMX are asked for, with their route.
fn replays_asked(out: &[Action]) -> Vec<String> {
    let one = |a: Action| match a {
        Action::ReadReplay { login, gates, .. } => Some(if gates.is_some() { login } else { login + " times" }),
        _ => None,
    };
    asked_tmx(out).into_iter().filter_map(one).collect()
}

/// The answer to one of these questions.
fn replay_of(login: &str, checkpoints: &[u32], gates: &[u16]) -> Input {
    let id = login[1..].parse().unwrap();
    let found = TmxRun { id, login: format!("p{id}"), checkpoints: checkpoints.into(), gates: gates.into() };
    let time = *checkpoints.last().unwrap();
    Input::ReplayTimes { uid: "uid1".into(), login: login.into(), time, result: Ok(vec![found]) }
}

#[test]
fn the_replays_of_tmx_are_read_little_by_little() {
    let mut g = Game::with(&["ann"]);
    let list =
        || Input::Replays { uid: "uid1".into(), result: Ok(on_tmx((7..11).map(|i| on(i, time_of(i))).collect())) };
    fn time_of(id: i64) -> u32 {
        id as u32 * 10_000
    }
    let begins = |g: &mut Game| {
        g.input(loaded(Remote::Rpg, vec![]));
        g.input(loaded(Remote::Dedimania, vec![]));
        let known = replays_asked(&g.wait(5));
        g.input(list());
        known
    };
    assert_eq!(begins(&mut g), [""; 0]);
    assert_eq!(replays_asked(&g.wait(600)), [""; 0], "the checkpoints of the track are not known");
    g.input(three_gates(1));
    let times = |id| [1_000, 2_000, time_of(id)];
    // The record first, then one now and then.
    assert_eq!(replays_asked(&g.wait(1)), ["#7"]);
    g.input(replay_of("#7", &times(7), &[1, 2, FINISH]));
    assert_eq!(replays_asked(&g.wait(4)), ["#8"]);
    // This one does not tell its route: once is enough.
    g.input(replay_of("#8", &times(8), &[]));
    assert_eq!(replays_asked(&g.wait(295)), [""; 0]);
    assert_eq!(replays_asked(&g.wait(5)), ["#9"]);
    // Nobody is here.
    g.input(Input::Left { login: "ann".into() });
    g.input(replay_of("#9", &times(9), &[2, 1, FINISH]));
    assert_eq!(replays_asked(&g.wait(600)), [""; 0]);
    g.input(Input::Joined(person("ann")));
    // The next time this track is on, only those left. TMX does not send this one.
    g.store.flush();
    g.arrive(2);
    g.arrive(1);
    g.input(three_gates(1));
    assert_eq!(begins(&mut g), ["#10"]);
    let (uid, login) = ("uid1".into(), "#10".into());
    g.input(Input::ReplayTimes { uid, login, time: time_of(10), result: Ok(vec![]) });
    g.store.flush();
    g.now += 30 * 24 * 3600;
    g.arrive(2);
    g.arrive(1);
    g.input(three_gates(1));
    assert_eq!(begins(&mut g), [""; 0]);
    assert_eq!(replays_asked(&g.wait(600)), [""; 0]);
}

#[test]
fn tmx_is_not_asked_for_replays_after_a_refusal_nor_too_often() {
    let begins = |write: &dyn Fn(&Game)| {
        let mut g = Game::with(&["ann"]);
        write(&g);
        g.store.flush();
        g.input(three_gates(1));
        g.input(loaded(Remote::Rpg, vec![]));
        g.input(loaded(Remote::Dedimania, vec![]));
        g
    };
    let listed = |g: &mut Game| {
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(7, 80_000), on(8, 90_000)])) })
    };
    let mut g = begins(&|g| g.store.write(Write::TmxRest { until: g.now + 1_000 }));
    assert!(asked_tmx(&g.wait(900)).is_empty(), "not even the list");
    // What a player asks for still is.
    g.chat("ann", "/c tmx 1");
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1);
    listed(&mut g);
    assert_eq!(replays_asked(&g.wait(5)), ["#7"]);

    // Enough on other tracks, one hour ago. The record is read all the same.
    let mut g = begins(&|g| {
        for id in 0..100 {
            let (site, uid, login) = (ReplaySite::Tmx, "uid2".into(), format!("#{id}"));
            g.store.write(Write::ReplayAsked { site, uid, login, time: 9_000, at: g.now - 3_600 });
        }
    });
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1, "the list");
    listed(&mut g);
    assert_eq!(replays_asked(&g.wait(5)), ["#7"]);
    g.input(replay_of("#7", &[1_000, 2_000, 80_000], &[1, 2, FINISH]));
    assert_eq!(replays_asked(&g.wait(22 * 3_600)), [""; 0]);
    assert_eq!(replays_asked(&g.wait(2 * 3_600)), ["#8"]);
}

#[test]
fn a_replay_read_before_routes_were_kept_is_read_once_more() {
    let mut g = Game::with(&["ann"]);
    let runs = [("#8", [9_000, 19_000, 28_500]), ("#9", [8_000, 18_000, 29_000])];
    for (login, checkpoints) in runs {
        let (uid, login, checkpoints) = ("uid1".into(), login.into(), checkpoints.to_vec());
        g.store.write(Write::ReplayTimes { uid, login, time: checkpoints[2], checkpoints, gates: vec![], at: g.now });
    }
    let begins = |g: &mut Game| {
        g.store.flush();
        g.arrive(2);
        g.arrive(1);
        g.input(three_gates(1));
        let records = [remote_record("p7", 28_000, &[9_500, 19_500, 28_000])];
        let same = runs.iter().map(|(login, c)| remote_record(&login.replace('#', "p"), c[2], c));
        g.input(loaded(Remote::Rpg, records.into_iter().chain(same).collect()));
        g.input(loaded(Remote::Dedimania, vec![]));
        g.wait(5);
        let list = vec![on(7, 28_000), on(8, 28_500), on(9, 29_000)];
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list)) });
    };
    begins(&mut g);
    assert_eq!(replays_asked(&g.wait(5)), ["#7"]);
    g.input(replay_of("#7", &[9_500, 19_500, 28_000], &[1, 2, FINISH]));
    assert_eq!(replays_asked(&g.wait(300)), ["#8"]);
    g.input(replay_of("#8", &runs[0].1, &[2, 1, FINISH]));
    // TMX does not have it any more: what was read stays.
    assert_eq!(replays_asked(&g.wait(300)), ["#9"]);
    g.input(Input::ReplayTimes { uid: "uid1".into(), login: "#9".into(), time: 29_000, result: Ok(vec![]) });
    for _ in 0..2 {
        assert_eq!(replays_asked(&g.wait(600)), [""; 0]);
        let rows = ["p7 1: 9.50 19.50 28.00", "p8 2: 9.00 19.00 28.50", "p9 ?: 8.00 18.00 29.00"];
        assert_eq!(routes_in(&g.chat("ann", "/cptms")), rows);
        begins(&mut g);
    }
}

/// The RPG records whose replay is asked for, and whether only the file that was sent is.
fn rpg_replays_asked(out: &[Action]) -> Vec<String> {
    let one = |a: &Action| match a {
        Action::ReadRpgReplay { login, from: Some(Upload::Tmrpg), gates: Some(_), .. } => Some(login.clone()),
        Action::ReadRpgReplay { login, .. } => Some(format!("{login} anywhere")),
        _ => None,
    };
    out.iter().filter_map(one).collect()
}

#[test]
fn the_replays_of_tmrpg_are_read_little_by_little_when_the_site_agrees() {
    let begins = |g: &mut Game| {
        g.input(three_gates(1));
        // The second one is on TMX, and the times of the third one are known already.
        let records = vec![
            remote_record("a", 28_000, &[]),
            remote_record("p7", 29_000, &[]),
            remote_record("c", 30_000, &[10_000, 20_000, 30_000]),
            remote_record("d", 31_000, &[]),
        ];
        g.input(loaded(Remote::Rpg, records));
        g.input(loaded(Remote::Dedimania, vec![]));
        g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
        let mut out = g.wait(1);
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(7, 29_000)])) });
        g.chat("ann", "/c off");
        out.extend(g.wait(5));
        g.input(replay_of("#7", &[9_000, 19_000, 29_000], &[1, 2, FINISH]));
        rpg_replays_asked(&out)
    };
    let answer = |login: &str, time, result| Input::RpgReplay { uid: "uid1".into(), login: login.into(), time, result };
    let game = |fill_replays| {
        let mut g = Game::new(Settings { rpg_replays: true, fill_replays, ..settings() });
        g.start(&["ann"]);
        g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
        g
    };
    let mut g = game(false);
    begins(&mut g);
    assert!(rpg_replays_asked(&g.wait(900)).is_empty());

    let mut g = game(true);
    begins(&mut g);
    assert_eq!(rpg_replays_asked(&g.wait(5)), ["a"]);
    let out = g.input(answer("a", 28_000, Ok(Some((Upload::Tmrpg, vec![8_000, 18_000, 28_000], vec![2, 1, FINISH])))));
    assert!(chat(&out).is_empty());
    assert_eq!(rpg_replays_asked(&g.wait(290)), [""; 0]);
    assert_eq!(rpg_replays_asked(&g.wait(10)), ["c"]);
    // Neither what is not there nor what did not come is asked for again on this track.
    g.input(answer("c", 30_000, Ok(None)));
    assert_eq!(rpg_replays_asked(&g.wait(300)), ["d"]);
    g.input(answer("d", 31_000, Err("no answer".into())));
    let known = |g: &mut Game| routes_in(&g.chat("ann", "/rpgcptms"))[0].clone();
    assert_eq!(known(&mut g), "a 1: 8.00 18.00 28.00");
    assert!(rpg_replays_asked(&g.wait(900)).is_empty());
    // Nor after a relaunch, but the site may answer the next day.
    let again = |g: &mut Game| {
        g.store.flush();
        g.arrive(2);
        g.arrive(1);
        let mut asked = begins(g);
        asked.extend(rpg_replays_asked(&g.wait(900)));
        asked
    };
    assert!(again(&mut g).is_empty());
    assert_eq!(known(&mut g), "a 1: 8.00 18.00 28.00");
    g.now += 24 * 3_600;
    g.store.write(Write::SiteRest { until: g.now + 7_200 });
    assert!(again(&mut g).is_empty(), "after a refusal");
    g.now += 7_200;
    for id in 0..30 {
        let (site, uid, login) = (ReplaySite::Tmrpg, "uid2".into(), format!("p{id}"));
        g.store.write(Write::ReplayAsked { site, uid, login, time: 9_000, at: g.now });
    }
    assert!(again(&mut g).is_empty(), "enough for today");
    g.now += 24 * 3_600;
    assert_eq!(again(&mut g), ["d"]);
}

#[test]
fn a_record_from_dedimania_has_no_replay_on_tmrpg() {
    let mut g = Game::new(Settings { rpg_replays: true, fill_replays: true, ..settings() });
    g.start(&["ann"]);
    g.input(three_gates(1));
    g.chat("ann", "/c off");
    g.store.write(Write::SiteReplay { uid: "uid1".into(), login: "sent".into(), time: 31_000 });
    g.store.flush();
    g.arrive(2);
    g.arrive(1);
    g.input(three_gates(1));
    let all = [("both", 28_000), ("rpg", 29_000), ("faster", 30_000), ("sent", 31_000)];
    g.input(loaded(Remote::Rpg, all.map(|(login, time)| remote_record(login, time, &[])).into()));
    // One is faster on tmrpg.com than on Dedimania, and one was sent there by Warden.
    let times = |login, time: u32| remote_record(login, time, &[]);
    let dedi = vec![times("both", 28_000), times("sent", 31_000), times("faster", 32_000)];
    g.input(loaded(Remote::Dedimania, dedi));
    g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
    g.wait(1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
    let mut asked = Vec::new();
    let mut ask = |g: &mut Game, seconds| {
        for _ in 0..seconds {
            for login in rpg_replays_asked(&g.wait(1)) {
                let time = all.iter().find(|r| r.0 == login).unwrap().1;
                asked.push(login.clone());
                g.input(Input::RpgReplay { uid: "uid1".into(), login, time, result: Ok(None) });
            }
        }
        asked.clone()
    };
    assert_eq!(ask(&mut g, 1_000), ["rpg", "faster", "sent"]);
    // Nor when somebody compares with it.
    g.chat("ann", "/c 1");
    assert_eq!(ask(&mut g, 20).len(), 3);
}

#[test]
fn tmrpg_is_left_alone_when_it_has_none_of_the_replays() {
    let mut g = Game::new(Settings { rpg_replays: true, fill_replays: true, ..settings() });
    g.start(&["ann"]);
    g.input(three_gates(1));
    g.chat("ann", "/c off");
    let record = |i: u32| remote_record(&format!("p{i}"), 28_000 + i, &[8_000, 18_000, 28_000 + i]);
    g.input(loaded(Remote::Rpg, (0..9).map(record).collect()));
    g.input(loaded(Remote::Dedimania, vec![]));
    g.wait(1);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
    let ask = |g: &mut Game, seconds| {
        let mut asked = Vec::new();
        for _ in 0..seconds {
            for a in g.wait(1) {
                if let Action::ReadRpgReplay { uid, login, time, .. } = a {
                    asked.push(login.clone());
                    g.input(Input::RpgReplay { uid, login, time, result: Ok(None) });
                    g.store.flush();
                }
            }
        }
        asked
    };
    assert_eq!(ask(&mut g, 23 * 3_600), ["p0", "p1", "p2", "p3", "p4"]);
    assert_eq!(ask(&mut g, 3 * 3_600), ["p5", "p6", "p7", "p8"]);
}

#[test]
fn comparing_does_not_leave_tmrpg_alone_for_longer() {
    let settings = || Settings { rpg_replays: true, fill_replays: true, ..settings() };
    let mut g = Game::new(settings());
    let miss = |g: &mut Game, from: u32| {
        for i in from..from + 5 {
            let (site, uid, login) = (ReplaySite::Tmrpg, "uid2", format!("p{i}"));
            g.store.write(Write::ReplayAsked { site, uid: uid.into(), login: login.clone(), time: 9_000, at: g.now });
            g.store.write(Write::ReplayAnswered { site, uid: uid.into(), login, time: 9_000, found: false });
        }
        g.store.flush();
    };
    // Warden is relaunched each time, so that it only knows what it kept.
    let asks = |g: &mut Game| {
        g.relaunch(settings());
        g.start(&["ann"]);
        g.input(three_gates(1));
        g.input(loaded(Remote::Rpg, vec![remote_record("a", 28_000, &[8_000, 18_000, 28_000])]));
        g.input(loaded(Remote::Dedimania, vec![]));
        let mut out = g.wait(1);
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
        out.extend(g.wait(10));
        let asked = !rpg_replays_asked(&out).is_empty();
        g.store.flush();
        asked
    };
    g.start(&["ann"]);
    miss(&mut g, 0);
    let until = g.now + 24 * 3_600;
    assert!(!asks(&mut g));
    g.now = until - 3_600;
    miss(&mut g, 5);
    assert!(!asks(&mut g));
    g.now = until - 60;
    assert!(!asks(&mut g));
    // Those of the pause do not begin another one.
    g.now = until;
    assert!(asks(&mut g));
}

#[test]
fn the_replays_of_those_who_are_here_are_read_first() {
    let mut g = Game::new(Settings { rpg_replays: true, fill_replays: true, ..settings() });
    g.start(&["ann", "bob"]);
    g.input(three_gates(1));
    g.chat("ann", "/c off");
    g.chat("bob", "/c off");
    let record = |login, time: u32| remote_record(login, time, &[8_000, 18_000, time]);
    let records = [("x", 28_000), ("y", 29_000), ("z", 30_000), ("ann", 31_000), ("bob", 32_000)];
    g.input(loaded(Remote::Rpg, records.map(|(login, time)| record(login, time)).into()));
    g.input(loaded(Remote::Dedimania, vec![]));
    g.wait(1);
    // Ann has another name on TMX, and Bob is only on tmrpg.com.
    let list = vec![on(7, 27_000), on(8, 28_000), on(9, 31_000)];
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list)) });
    let (mut tmx, mut rpg) = (Vec::new(), Vec::new());
    for _ in 0..1_000 {
        let out = g.wait(1);
        rpg.extend(rpg_replays_asked(&out));
        for login in rpg_replays_asked(&out) {
            let time = records.iter().find(|r| r.0 == login).unwrap().1;
            g.input(Input::RpgReplay { uid: "uid1".into(), login, time, result: Ok(None) });
        }
        for login in replays_asked(&out) {
            let time = [27_000, 28_000, 31_000][login[1..].parse::<usize>().unwrap() - 7];
            g.input(replay_of(&login, &[8_000, 18_000, time], &[1, 2, FINISH]));
            tmx.push(login);
        }
    }
    assert_eq!(tmx, ["#7", "#9", "#8"], "the record, then Ann");
    assert_eq!(rpg, ["bob", "y", "z"]);
}

#[test]
fn an_older_replay_of_tmx_counts_when_its_time_is_known_on_this_track() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Dedimania, vec![]));
    assert!(asked_tmx(&g.wait(5)).is_empty(), "the records of tmrpg.com come first");
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[])]));
    assert_eq!(asked_tmx(&g.wait(1)).len(), 1);
    let list = TmxMap { older: vec![on(8, 28_000), on(9, 26_000)], ..on_tmx(vec![on(7, 29_000)]) };
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(list) });
    g.store.flush();
    let reader = g.store.reader().unwrap();
    let ids: Vec<i64> = reader.tmx_replays("uid1").iter().map(|r| r.id).collect();
    assert_eq!((ids, reader.tmx("uid1").unwrap().1), (vec![8, 7], Some(28_000)));
}

#[test]
fn a_run_that_is_on_both_sites_is_read_once() {
    let begins = |settings, records: Vec<Record>, list: Vec<TmxReplay>| {
        let mut g = Game::new(settings);
        g.start(&["ann"]);
        g.input(three_gates(1));
        g.input(loaded(Remote::Rpg, records));
        g.input(loaded(Remote::Dedimania, vec![]));
        g.wait(1);
        g.input(Input::RoundsRecords { uid: "uid1".into(), result: Ok(vec![]) });
        (g, Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(list)) })
    };
    let best = || remote_record("w", 27_000, &[7_000, 17_000, 27_000]);
    let list = |same| vec![on(7, 27_000), on(8, 28_000), on(9, same)];
    // Read on tmrpg.com for whoever compares with it, before TMX gives its list.
    for (same, then) in [(29_000, vec!["#9"]), (28_000, vec!["#8", "#9"])] {
        let settings = Settings { rpg_replays: true, ..settings() };
        let (mut g, listed) = begins(settings, vec![best(), remote_record("x", 28_000, &[])], list(same));
        g.chat("ann", "/c rpg 2");
        g.input(listed);
        assert_eq!(rpg_replays_asked(&g.wait(5)).len(), 1);
        let found = Ok(Some((Upload::Tmx, vec![8_000, 18_000, 28_000], vec![2, 1, FINISH])));
        g.input(Input::RpgReplay { uid: "uid1".into(), login: "x".into(), time: 28_000, result: found });
        g.chat("ann", "/c off");
        let mut asked = Vec::new();
        for _ in 0..1_000 {
            for login in replays_asked(&g.wait(1)) {
                let time = if login == "#7" {
                    27_000
                } else if login == "#8" {
                    28_000
                } else {
                    same
                };
                g.input(replay_of(&login, &[time - 20_000, time - 10_000, time], &[1, 2, FINISH]));
                asked.push(login);
            }
        }
        assert_eq!(asked[0], "#7", "the record");
        assert_eq!(asked[1..], then, "when two have the same time, nobody knows whose it is");
    }
    // Read on TMX, where the player has another account.
    let (mut g, listed) = begins(settings(), vec![best(), remote_record("x", 28_000, &[])], list(29_000));
    g.chat("ann", "/c tmx 2");
    g.wait(1);
    g.input(listed);
    let asked = replays_asked(&g.wait(5));
    assert_eq!(asked[0], "#8");
    let out = g.input(replay_of("#8", &[8_000, 18_000, 28_000], &[2, 1, FINISH]));
    let of_x = |a: &Action| matches!(a, Action::Save(Write::ReplayTimes { login, gates, .. }) if login == "x" && gates[0] == 2);
    assert!(out.iter().any(of_x));
    assert!(!replays_asked(&g.wait(600)).contains(&"x".to_owned()));
}

#[test]
fn the_servers_take_turns_to_read_replays() {
    let first = Settings { ..settings() };
    let second = Settings { key: "other".into(), ..first.clone() };
    let begins = |settings| {
        let mut g = Game::new(settings);
        g.start(&["ann"]);
        g.input(three_gates(1));
        g.input(loaded(Remote::Rpg, vec![]));
        g.input(loaded(Remote::Dedimania, vec![]));
        g.wait(1);
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![on(7, 80_000), on(8, 90_000)])) });
        assert_eq!(replays_asked(&g.wait(5)), ["#7"], "the record");
        g.input(replay_of("#7", &[1_000, 2_000, 80_000], &[1, 2, FINISH]));
        g
    };
    let (mut one, mut other) = (begins(first), begins(second));
    assert_eq!(replays_asked(&one.wait(10)), ["#8"]);
    assert_eq!(replays_asked(&other.wait(10)), [""; 0]);
    assert_eq!(replays_asked(&other.wait(300)), ["#8"]);
}

#[test]
fn a_replay_of_tmrpg_tells_the_route_of_the_record_a_player_compares_with() {
    let asked = |out: &[Action]| {
        let one = |a: &Action| match a {
            Action::ReadRpgReplay { login, gates: Some(_), .. } => Some(login.clone()),
            _ => None,
        };
        out.iter().filter_map(one).collect::<Vec<_>>()
    };
    let begins = |g: &mut Game| {
        g.input(three_gates(1));
        let records = [("x", 28_000), ("y", 29_000), ("z", 30_000)];
        let record = |(login, time)| remote_record(login, time, &[time - 20_000, time - 10_000, time]);
        g.input(loaded(Remote::Rpg, records.map(record).into()));
        g.input(loaded(Remote::Dedimania, vec![]));
        let mut out = g.wait(5);
        g.input(Input::Replays { uid: "uid1".into(), result: Ok(on_tmx(vec![])) });
        g.chat("ann", "/c rpg 2");
        out.extend(g.wait(60));
        out
    };
    let mut g = Game::new(Settings { rpg_replays: true, ..settings() });
    g.start(&["ann"]);
    begins(&mut g);
    let route = |gates: &[u16]| Write::Route { uid: "uid1".into(), gates: gates.into(), time: 40_000 };
    g.store.write(route(&[2, 1, FINISH]));
    g.store.flush();
    g.now += 3_600;
    g.arrive(2);
    g.arrive(1);
    assert!(asked(&begins(&mut g)).is_empty(), "only one route is known");
    g.store.write(route(&[1, 2, FINISH]));
    g.store.flush();
    g.now += 3_600;
    g.arrive(2);
    g.arrive(1);
    // Its times are known already: nobody waits, and the others are left alone.
    assert_eq!(asked(&begins(&mut g)), ["y"]);
    assert!(chat(&g.wait(60)).is_empty());
    let run = (Upload::Tmrpg, vec![9_000, 19_000, 29_000], vec![1, 2, FINISH]);
    let answer = |login: &str, time, result| Input::RpgReplay { uid: "uid1".into(), login: login.into(), time, result };
    g.input(answer("y", 29_000, Ok(Some(run))));
    let rows =
        |z: &str| ["x ?: 8.00 18.00 28.00".into(), "y 2: 9.00 19.00 29.00".into(), format!("z {z}: 10.00 20.00 30.00")];
    assert_eq!(routes_in(&g.chat("ann", "/rpgcptms")), rows("?"));
    // The site does not have this one: it is not asked for again.
    g.chat("ann", "/c rpg 3");
    assert_eq!(asked(&g.wait(60)), ["z"]);
    g.input(answer("z", 30_000, Ok(None)));
    for _ in 0..2 {
        assert!(asked(&g.wait(60)).is_empty());
        assert_eq!(routes_in(&g.chat("ann", "/rpgcptms")), rows("?"));
        g.store.flush();
        g.arrive(2);
        g.arrive(1);
        assert!(asked(&begins(&mut g)).is_empty());
        g.chat("ann", "/c rpg 3");
    }
}

/// Two checkpoints and the finish line.
fn three_gates(n: u32) -> Input {
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    Input::Gates { uid: map(n).uid, gates: Ok(vec![gate(1), gate(2), gate(FINISH)]) }
}

/// What Warden wants to know of the ways of the cars, if anything.
fn asked_paths(out: &[Action]) -> Option<(Vec<Path>, usize)> {
    out.iter().find_map(|a| match a {
        Action::ReadPaths { paths, ended, .. } => Some((paths.clone(), *ended)),
        _ => None,
    })
}

/// The answer: the checkpoints each player drove through.
fn paths_of(out: &[Action], n: u32, ways: &[(&str, &[u16])]) -> Input {
    let (paths, ended) = asked_paths(out).expect("nothing was asked");
    let way = |p: &Path| {
        let way = ways.iter().find(|(login, _)| *login == p.login).unwrap_or_else(|| panic!("{} was asked", p.login)).1;
        way[..p.checkpoints.len()].to_vec()
    };
    let places = Ok(paths.iter().map(way).collect());
    Input::Paths { uid: map(n).uid, paths, ended, took: 15, places, full: vec![] }
}

#[test]
fn sections_go_with_the_order_of_the_checkpoints() {
    let mut g = Game::with(&["ann", "bob", "boss"]);
    g.input(three_gates(1));
    let shown = |g: &mut Game, command: &str| {
        let out = g.chat("ann", command);
        let line = |l: String| text::plain(&l.split('|').skip(1).take(2).collect::<Vec<_>>().join(" "));
        texts(&out).into_iter().take(3).map(line).collect::<Vec<_>>()
    };
    let tabs = |g: &mut Game, command: &str| {
        let out = g.chat("ann", command);
        window(&out).tabs().filter(|t| t.text.starts_with("Route")).count()
    };
    let first: [u16; 3] = [1, 2, FINISH];
    let second: [u16; 3] = [2, 1, FINISH];

    // Without any route, only a finished run is worth a question.
    assert!(asked_paths(&g.pass("ann", 0, 10_000)).is_none());
    assert!(asked_paths(&g.pass("ann", 1, 20_000)).is_none());
    let out = g.arrives("ann", 2, 30_000);
    assert_eq!(asked_paths(&out).unwrap().1, 1);
    g.input(paths_of(&out, 1, &[("ann", &first)]));
    assert_eq!(shown(&mut g, "/secrecs"), ["ann 10.00", "ann 10.00", "ann 10.00"]);
    assert_eq!(tabs(&mut g, "/secrecs"), 0);

    // A slower time is no news. A better one is, and is there at once.
    assert!(asked_paths(&g.pass("bob", 0, 10_500)).is_none());
    g.input(Input::Finish { login: "bob".into(), time: 0 });
    g.now += 30;
    let out = g.pass("bob", 0, 9_000);
    assert_eq!(shown(&mut g, "/secrecs")[0], "bob 9.00");
    // Until it shows that it was another checkpoint.
    let answer = paths_of(&out, 1, &[("bob", &second)]);
    assert!(asked_paths(&g.input(answer)).is_none());
    assert_eq!(shown(&mut g, "/secrecs"), ["ann 10.00", "ann 10.00", "ann 10.00"]);
    assert_eq!(tabs(&mut g, "/secrecs"), 0, "this route has no finish yet");

    // Not at once after another question.
    assert!(asked_paths(&g.pass("bob", 1, 11_000)).is_none());
    assert!(asked_paths(&g.arrives("bob", 2, 31_000)).is_none());
    assert!(asked_paths(&g.tick()).is_none());
    g.now += 30;
    let out = g.tick();
    g.input(paths_of(&out, 1, &[("bob", &second)]));
    assert_eq!(tabs(&mut g, "/secrecs"), 2);
    assert_eq!(shown(&mut g, "/secrecs"), ["ann 10.00", "ann 10.00", "ann 10.00"]);
    assert_eq!(shown(&mut g, "/secrecs route 2"), ["bob 9.00", "bob 2.00", "bob 20.00"]);
    assert!(said(&g.chat("ann", "/secrecs route 3"), "No such route on this track!"));

    // Moderators still have the last word, on each route.
    let out = g.chat("boss", "/secrecs route 2 2");
    let answer = button(&out, "Remove");
    let out = g.click("boss", answer);
    assert_eq!(window(&out).title, "Sector 2 (Route 2)");
    assert_eq!(shown(&mut g, "/secrecs route 2"), ["bob 9.00", "bob 20.00"]);
    let out = g.chat("boss", "/secrecs route 2 hidden");
    let answer = button(&out, "Restore");
    g.click("boss", answer);
    assert_eq!(shown(&mut g, "/secrecs route 2")[1], "bob 2.00");

    // All of it is there after a relaunch.
    g.relaunch(settings());
    g.start(&["ann"]);
    assert_eq!(shown(&mut g, "/secrecs route 2"), ["bob 9.00", "bob 2.00", "bob 20.00"]);
}

#[test]
fn a_new_route_is_told_with_its_number_in_secrecs() {
    let mut g = Game::with(&["ann", "bob", "cat", "boss"]);
    g.input(three_gates(1));
    let (first, second): ([u16; 3], [u16; 3]) = ([1, 2, FINISH], [2, 1, FINISH]);
    let watching = Some(person("bob").id);
    g.input(Input::Changed { login: "cat".into(), nickname: "cat".into(), spectator: true, watching });
    let ways: [(&str, &[u16]); 2] = [("ann", &first), ("bob", &second)];
    let news = |out: &[Action]| {
        let news = |(to, t): (String, String)| t.contains("New route").then(|| format!("{to} {t}"));
        chat(out).into_iter().filter_map(news).collect::<Vec<_>>()
    };
    let run = |g: &mut Game, login: &str, times: [u32; 3]| {
        g.now += 100;
        for (i, time) in times[..2].iter().enumerate() {
            let out = g.pass(login, i, *time);
            if asked_paths(&out).is_some() {
                assert_eq!(news(&g.input(paths_of(&out, 1, &ways))), [""; 0], "not finished yet");
                g.now += 30;
            }
        }
        let out = g.arrives(login, 2, times[2]);
        if asked_paths(&out).is_some() { news(&g.input(paths_of(&out, 1, &ways))) } else { vec![] }
    };
    // The only way there is.
    assert_eq!(run(&mut g, "ann", [10_000, 20_000, 30_000]), [""; 0]);
    // The slower one is the second, for the player and whoever watches them.
    let told = |words: &str| ["bob", "cat"].map(|to| format!("{to} > New route found{words} in /secrecs."));
    assert_eq!(run(&mut g, "bob", [9_000, 12_000, 31_000]), told(": Route 2"));
    assert!(window(&g.chat("ann", "/secrecs route 2")).title.contains("Sector Records"));
    // Only once, even in a better time.
    assert_eq!(run(&mut g, "bob", [8_900, 11_000, 29_000]), [""; 0]);

    // Nor after a reset: the routes are still there.
    g.now += 100;
    g.chat("boss", "/secrecs reset yes");
    assert_eq!(run(&mut g, "ann", [10_000, 20_000, 30_000]), [""; 0]);
    assert_eq!(run(&mut g, "bob", [9_000, 12_000, 28_000]), [""; 0]);

    // Faster than the others, when the route of the record is not known: it is the first.
    let mut g = Game::with(&["ann", "bob", "cat"]);
    g.input(three_gates(1));
    g.input(Input::Changed { login: "cat".into(), nickname: "cat".into(), spectator: true, watching });
    assert_eq!(run(&mut g, "ann", [10_000, 20_000, 30_000]), [""; 0]);
    assert_eq!(run(&mut g, "bob", [9_000, 12_000, 28_000]), told(", the fastest: Route 1"));
    assert_eq!(g.reader().drives("uid1").routes[0].gates, second);
}

#[test]
fn best_sections_are_told_in_the_order_they_were_driven() {
    let first: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let second: [u16; 6] = [1, 3, 2, 4, 5, FINISH];
    // The replay of the record does not tell its route.
    let mut g = with_a_record_on_tmx(settings(), &[]);
    let ways: [(&str, &[u16]); 2] = [("ann", &first), ("bob", &second)];
    drive_and_read(&mut g, "ann", &[11_000, 16_000, 22_000, 27_000, 32_000, 90_000], &ways);
    drive_and_read(&mut g, "bob", &[11_000, 16_000, 22_000, 27_000, 32_000, 91_000], &ways);
    let told = |out: &[Action]| {
        let news = |(_, t): (String, String)| Some(t.split_once("New secrec in ")?.1.to_owned());
        chat(out).into_iter().filter_map(news).collect::<Vec<_>>()
    };
    g.now += 100;
    let out = g.pass("ann", 0, 10_900);
    assert_eq!(told(&out), ["sector 1: 10.90 (-0.10)."]);
    // The next answer waits for 30 seconds after this one.
    let Input::Paths { uid, paths, ended, places, full, .. } = paths_of(&out, 1, &ways) else { panic!() };
    g.input(Input::Paths { uid, paths, ended, took: 150, places, full });
    // Which way they went after the first checkpoint is not known yet. Both routes have the fifth
    // section, but it waits for the second.
    g.now += 5;
    assert_eq!(told(&g.pass("ann", 1, 15_800)), [""; 0]);
    g.now += 6;
    g.pass("ann", 2, 22_000);
    g.now += 5;
    g.pass("ann", 3, 27_200);
    g.now += 5;
    let out = g.pass("ann", 4, 32_000);
    assert!(told(&out).is_empty() && asked_paths(&out).is_none());
    g.now += 9;
    let out = g.tick();
    let out = g.input(paths_of(&out, 1, &ways));
    assert_eq!(told(&out), ["sector 2: 4.90 (-0.10).", "sector 5: 4.80 (-0.20)."]);
}

#[test]
fn a_section_like_the_one_of_the_record_is_told_at_once() {
    let route: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let mut g = with_a_record_on_tmx(settings(), &route);
    // A slow first run: 10 seconds where the record needs 5.
    drive_and_read(&mut g, "ann", &[11_000, 22_000, 43_000, 53_000, 68_000, 90_000], &[("ann", &route)]);
    g.now += 100;
    g.pass("bob", 0, 11_500);
    g.pass("bob", 1, 23_000);
    g.pass("bob", 2, 44_500);
    assert!(said(&g.pass("bob", 3, 49_600), "New secrec in sector 4: 5.10 (-4.90)."));
}

#[test]
fn a_section_unlike_the_one_of_the_record_waits_until_the_way_is_read() {
    let route: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let unknown: [u16; 6] = [1, 2, 3, 5, 4, FINISH];
    // The way they really take, how long the readings take, and what is told at once and then.
    let late = "New secrec in sector 4: 8.00 (-2.00).";
    for (way, took, at_once, then) in [(route, 15, false, true), (unknown, 15, false, false), (route, 641, true, false)]
    {
        let mut g = with_a_record_on_tmx(settings(), &route);
        // A slow first run: 10 seconds where the record needs 5.
        drive_and_read(&mut g, "ann", &[11_000, 22_000, 43_000, 53_000, 68_000, 90_000], &[("ann", &route)]);
        g.now += 100;
        let out = g.pass("ann", 0, 10_900);
        let Input::Paths { uid, paths, ended, places, .. } = paths_of(&out, 1, &[("ann", &route)]) else { panic!() };
        g.input(Input::Paths { uid, paths, ended, took, places, full: vec![] });
        g.input(Input::Finish { login: "ann".into(), time: 0 });
        g.now += 100;
        for (i, time) in [11_500, 23_000, 44_500].into_iter().enumerate() {
            g.pass("bob", i, time);
        }
        let out = g.pass("bob", 3, 52_500);
        assert_eq!(said(&out, late), at_once);
        assert_eq!(asked_paths(&out).is_some(), took == 15);
        if took == 15 {
            assert_eq!(said(&g.input(paths_of(&out, 1, &[("ann", &route), ("bob", &way)])), late), then);
        }
    }
}

/// A long track where the second route takes three checkpoints at its end, the first one after five.
#[test]
fn each_route_has_its_own_best_sections_once_they_part() {
    let first: [u16; 19] = [9, 1, 2, 7, 6, 17, 16, 18, 8, 10, 11, 15, 12, 3, 14, 4, 5, 13, FINISH];
    let second: [u16; 19] = [9, 1, 2, 7, 6, 8, 10, 11, 15, 12, 3, 14, 4, 5, 13, 17, 16, 18, FINISH];
    let sums = |sections: [u32; 19]| {
        let sum = |all: &mut u32, tenths: u32| {
            *all += tenths * 100;
            Some(*all)
        };
        sections.into_iter().scan(0, sum).collect::<Vec<u32>>()
    };
    let record = sums([86, 74, 53, 62, 27, 99, 38, 90, 22, 100, 88, 130, 18, 66, 12, 93, 79, 141, 54]);
    let on_first = sums([96, 79, 51, 63, 29, 101, 38, 92, 25, 101, 90, 142, 19, 74, 12, 98, 80, 144, 303]);
    let on_second = sums([89, 77, 54, 70, 28, 130, 71, 89, 132, 38, 73, 11, 93, 77, 147, 105, 39, 103, 26]);
    let ways: [(&str, &[u16]); 2] = [("ann", &first), ("bob", &second)];
    // What is told, and how often the game is asked where they are.
    let drive = |g: &mut Game, login: &str, times: &[u32]| {
        let (mut told, mut asked, mut before) = (vec![], 0, 0);
        g.now += 200;
        for (i, &time) in times.iter().enumerate() {
            let mut out = vec![];
            for _ in before / 1000..time / 1000 {
                out.extend(g.tick());
            }
            before = time;
            out.extend(if i + 1 < times.len() { g.pass(login, i, time) } else { g.arrives(login, i, time) });
            while asked_paths(&out).is_some() {
                asked += 1;
                let answer = paths_of(&out, 1, &ways);
                let rest = out.into_iter().filter(|a| !matches!(a, Action::ReadPaths { .. }));
                out = rest.chain(g.input(answer)).collect();
            }
            let news = |(_, t): (String, String)| Some(t.split_once("New secrec in sector ")?.1.to_owned());
            told.extend(chat(&out).into_iter().filter_map(news));
        }
        (told, asked)
    };
    let known = |login: &str, times: &[u32]| {
        let mut g = with_a_run_on_tmx(settings(), &first, record.clone());
        drive(&mut g, login, times);
        g
    };
    // Their eighth section goes elsewhere than the one of the first route, in about the same time.
    let (told, asked) = drive(&mut known("ann", &on_first), "bob", &on_second);
    let right = ["1: 8.90 (-0.70).", "2: 7.70 (-0.20).", "5: 2.80 (-0.10)."];
    assert_eq!((&told[..], asked), (&right.map(String::from)[..], 5));
    // The other way round, both are known: the one of the record always is.
    let mut g = known("bob", &on_second);
    let (told, asked) = drive(&mut g, "ann", &on_first);
    let right = ["3: 5.10 (-0.30).", "4: 6.30 (-0.70)."];
    assert_eq!((&told[..], asked), (&right.map(String::from)[..], 4));

    // Everywhere a tenth faster than before on this route: each section is told, in their order.
    let second_route = texts(&g.chat("ann", "/secrecs route 2"))[5..].to_vec();
    let faster: Vec<u32> = on_first.iter().zip(1..).map(|(time, n)| time - n * 100).collect();
    let (told, _) = drive(&mut g, "ann", &faster);
    // The last one was slow for the pace of this run: it was told with the next answer.
    assert_eq!(told.last().unwrap(), "F: 30.20 (-0.10).");
    let numbers: Vec<&str> = told.iter().map(|t| t.split(':').next().unwrap()).collect();
    assert_eq!(numbers.join(" "), "3 4 6 7 8 9 10 11 12 13 14 15 16 17 18 F");
    assert!(told.iter().all(|t| t.ends_with("(-0.10).")), "{told:?}");
    assert_eq!(texts(&g.chat("ann", "/secrecs route 2"))[5..], second_route);
}

/// Three checkpoints more than `three_gates`, and two routes that part after the first.
fn with_two_routes(settings: Settings) -> Game {
    let mut g = Game::new(settings);
    let long = MapInfo { checkpoints: Some(5), ..map(1) };
    let players = ["ann", "bob", "cat"].map(person).to_vec();
    g.input(Input::Started { map: long, maps: vec![], players, ranking: vec![] });
    let gate = |id| Gate { id, place: [0; 3], turned: false, heights: [0.0, 1.0] };
    g.input(Input::Gates { uid: map(1).uid, gates: Ok([1, 2, 3, 4, FINISH].map(gate).to_vec()) });
    drive_and_read(&mut g, "ann", &[10_000, 30_000, 45_000, 55_000, 75_000], &TWO_ROUTES);
    drive_and_read(&mut g, "bob", &[9_900, 40_000, 50_000, 70_000, 90_000], &TWO_ROUTES);
    assert_eq!(g.reader().drives("uid1").routes.len(), 2);
    g
}

const TWO_ROUTES: [(&str, &[u16]); 3] =
    [("ann", &[1, 2, 3, 4, FINISH]), ("bob", &[1, 3, 4, 2, FINISH]), ("cat", &[2, 1, 3, 4, FINISH])];

#[test]
fn a_time_nobody_knows_the_route_of_only_counts_where_all_routes_are_alike() {
    let mut g = with_two_routes(settings());
    let (uid, full) = (map(1).uid, vec!["cat".to_owned()]);
    g.input(Input::Paths { uid, paths: vec![], ended: 0, took: 15, places: Ok(vec![]), full });
    let before =
        |g: &mut Game| ["1", "2"].map(|r| texts(&g.chat("ann", &format!("/secrecs route {r}")))[1..4].to_vec());
    let known = before(&mut g);
    // Five seconds where one route takes twenty and the other one thirty.
    g.now += 100;
    g.drive("cat", &[9_000, 14_000, 20_000, 26_000, 80_000]);
    assert_eq!(before(&mut g), known);
    for route in ["1", "2"] {
        assert!(texts(&g.chat("ann", &format!("/secrecs route {route}")))[0].contains("cat|9.00"));
    }
}

#[test]
fn the_holders_of_sections_are_counted_on_all_routes() {
    let g = with_two_routes(settings());
    let facts = g.reader().facts(g.now, &settings().section_limits);
    let count = |login: &str| {
        let holds = |(_, who): &&(usize, usize)| facts.people[*who].login == login;
        facts.sections.iter().filter(holds).count()
    };
    // The first section is the same on both, and bob was faster there.
    assert_eq!((count("ann"), count("bob")), (4, 5));
}

#[test]
fn a_route_keeps_its_number_whoever_drives_it_faster() {
    let mut g = with_two_routes(settings());
    let numbers = |g: &mut Game| {
        let routes = g.reader().drives("uid1").routes;
        routes.iter().map(|r| format!("{:?} {}", &r.gates[..3], r.time.unwrap())).collect::<Vec<_>>()
    };
    let out = drive_and_read(&mut g, "cat", &[9_800, 40_000, 50_000, 70_000, 95_000], &TWO_ROUTES);
    assert!(said(&out, "New route found: Route 3 in /secrecs."));
    // Faster than the second one, then than all of them: only the first one may change.
    let finish = |g: &Game, time| {
        g.store.write(Write::Route { uid: "uid1".into(), gates: TWO_ROUTES[2].1.to_vec(), time });
        g.store.flush();
    };
    finish(&g, 85_000);
    assert_eq!(numbers(&mut g), ["[1, 2, 3] 75000", "[1, 3, 4] 90000", "[2, 1, 3] 85000"]);
    finish(&g, 70_000);
    assert_eq!(numbers(&mut g), ["[2, 1, 3] 70000", "[1, 2, 3] 75000", "[1, 3, 4] 90000"]);
}

#[test]
fn before_anybody_finishes_the_route_of_the_record_tells_sections_apart() {
    let mut g = with_a_record_on_tmx(settings(), &[1, 2, 3, 4, 5, FINISH]);
    // Somewhere else after the second checkpoint, and never at the finish.
    let ways: [(&str, &[u16]); 2] = [("ann", &[1, 2, 4, 5, 3, FINISH]), ("bob", &[1, 2, 3, 4, 5, FINISH])];
    let gives_up = |g: &mut Game, login: &str, times: &[u32]| {
        let mut all = vec![];
        for (i, time) in times.iter().enumerate() {
            g.now += 40;
            let out = g.pass(login, i, *time);
            if asked_paths(&out).is_some() {
                all.extend(g.input(paths_of(&out, 1, &ways)));
            }
            all.extend(out);
        }
        g.input(Input::Finish { login: login.into(), time: 0 });
        all
    };
    assert!(said(&gives_up(&mut g, "ann", &[11_000, 21_000, 25_000, 40_000]), LEFT));
    // Five seconds are no best time against the fifteen of another section.
    let out = gives_up(&mut g, "bob", &[10_900, 20_800, 40_800, 45_700]);
    assert_eq!(chat(&out).iter().filter(|(_, t)| t.contains("New secrec")).count(), 2);
    assert!(said(&out, "New secrec in sector 1") && said(&out, "New secrec in sector 2"));
    let out = g.chat("ann", "/secrecs");
    assert!(texts(&out)[2].contains("bob|20.00"), "{:?}", texts(&out));
}

#[test]
fn the_route_of_the_record_is_read_even_without_warnings() {
    let mut quiet = settings();
    quiet.section_limits.warn = 0;
    // It asks for the replay, and panics when nobody reads it.
    let mut g = with_a_record_on_tmx(quiet, &[1, 2, 3, 4, 5, FINISH]);
    let ways: [(&str, &[u16]); 1] = [("ann", &[1, 2, 4, 5, 3, FINISH])];
    let out = drive_and_read(&mut g, "ann", &[11_000, 21_000, 25_000, 40_000, 55_000, 90_000], &ways);
    assert!(said(&out, "New route found: Route 2 in /secrecs.") && !said(&out, LEFT));
}

/// A whole run, each question about the ways answered at once. All that came of it.
fn drive_and_read(g: &mut Game, login: &str, times: &[u32], ways: &[(&str, &[u16])]) -> Vec<Action> {
    g.now += 100;
    let mut all = vec![];
    for (i, time) in times.iter().enumerate() {
        g.now += 40;
        let mut out = if i + 1 < times.len() { g.pass(login, i, *time) } else { g.arrives(login, i, *time) };
        while asked_paths(&out).is_some() {
            let answer = paths_of(&out, 1, ways);
            all.append(&mut out);
            out = g.input(answer);
            g.now += 40;
            out.extend(g.tick());
        }
        all.append(&mut out);
    }
    all
}

#[test]
fn the_route_of_the_record_is_always_the_first() {
    let record: [u16; 6] = [1, 2, 4, 5, 3, FINISH];
    let other: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let mut g = with_a_record_on_tmx(settings(), &record);
    let selected = |out: &[Action]| {
        let tabs: Vec<_> = window(out).tabs().filter(|t| t.text.starts_with("Route")).collect();
        (tabs.len(), tabs.iter().position(|t| t.selected))
    };
    let numbers =
        |out: &[Action]| texts(out).iter().filter_map(|l| l.split('|').next()?.parse().ok()).collect::<Vec<u32>>();
    // Nobody finished on it here, and still another one is the second.
    let ways: [(&str, &[u16]); 2] = [("ann", &other), ("bob", &record)];
    let out = drive_and_read(&mut g, "ann", &[11_000, 22_000, 43_000, 53_000, 64_000, 90_000], &ways);
    assert!(said(&out, "New route found: Route 2 in /secrecs."));
    // `/secrecs` opens where all times are. The first one has those from before they part.
    assert_eq!(selected(&g.chat("ann", "/secrecs")), (2, Some(1)));
    assert_eq!(numbers(&g.chat("ann", "/secrecs")), [1, 2, 3, 4, 5]);
    let out = g.chat("ann", "/secrecs route 1");
    assert_eq!((selected(&out), numbers(&out)), ((2, Some(0)), vec![1, 2]));

    // On the route of the record: from the fourth checkpoint to the fifth, both have their own time.
    let out = drive_and_read(&mut g, "bob", &[11_500, 22_600, 32_000, 42_500, 60_000, 95_000], &ways);
    assert!(!said(&out, "New secrec"));
    assert!(!said(&out, "New route"), "it was there already");
    // Slower than the other one, and still the first.
    assert_eq!(selected(&g.chat("ann", "/secrecs")), (2, Some(0)));
    let out = g.chat("ann", "/secrecs 4");
    assert_eq!(window(&out).title, "Sector 4 (Route 1)");
    assert_eq!(numbers(&g.chat("ann", "/secrecs route 2")), [1, 2, 3, 4, 5]);

    // A new record on the other one: that is the first now.
    let third = |g: &mut Game| texts(&g.chat("ann", "/secrecs route 1"))[2].clone();
    assert!(third(&mut g).contains("9.40"), "from 2 to 4, by bob");
    drive_and_read(&mut g, "ann", &[10_900, 21_900, 41_900, 51_900, 61_900, 79_000], &ways);
    assert!(third(&mut g).contains("20.00"), "from 2 to 3, by ann");
}

#[test]
fn the_route_of_the_record_may_have_no_time_at_all() {
    let mut g = with_a_record_on_tmx(settings(), &[5, 4, 3, 2, 1, FINISH]);
    let ways: [(&str, &[u16]); 1] = [("ann", &[1, 2, 3, 4, 5, FINISH])];
    drive_and_read(&mut g, "ann", &[11_000, 22_000, 43_000, 53_000, 64_000, 90_000], &ways);
    assert!(texts(&g.chat("ann", "/secrecs"))[0].contains("11.00"));
    assert_eq!(texts(&g.chat("ann", "/secrecs route 1")), ["No sector records on this route yet."]);

    // Known in part only, it is not in the list: the first run here is the only route.
    let mut g = with_a_record_on_tmx(settings(), &[5, 4, warden::game::route::UNKNOWN, 2, 1, FINISH]);
    let out = drive_and_read(&mut g, "ann", &[11_000, 22_000, 43_000, 53_000, 64_000, 90_000], &ways);
    assert!(!said(&out, "New route"));
    assert!(texts(&g.chat("ann", "/secrecs route 1"))[0].contains("11.00"));
}

/// The buttons for the routes above a table of checkpoint times, the chosen one between brackets.
fn route_tabs(out: &[Action]) -> String {
    let name = |t: &warden::ui::Tab| if t.selected { format!("[{}]", t.text) } else { t.text.clone() };
    let tabs = window(out).tabs().filter(|t| t.text.contains("Route")).map(name);
    tabs.collect::<Vec<_>>().join(" ")
}

/// What a table of checkpoint times tells of each record: its player, its route and the rest.
fn routes_in(out: &[Action]) -> Vec<String> {
    assert_eq!(window(out).heading[..4], ["", "Player", "Time", "Route"]);
    let short = |l: String| {
        let cells: Vec<_> = l.split('|').map(text::plain).collect();
        format!("{} {}: {}", cells[1], cells[3], cells[4..].join(" "))
    };
    texts(out).into_iter().map(short).collect()
}

#[test]
fn records_are_only_compared_with_those_on_the_same_route() {
    let record: [u16; 6] = [1, 2, 4, 5, 3, FINISH];
    let other: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let mut g = with_a_record_on_tmx(settings(), &record);
    // Only one route is known: all is as it always was, also for those whose way nobody knows.
    let of_ann = [11_000, 22_000, 43_000, 53_000, 64_000, 90_000];
    let unknown = remote_record("p1", 91_000, &[11_500, 22_500, 43_500, 53_500, 64_500, 91_000]);
    g.input(loaded(Remote::Dedimania, vec![remote_record("ann", 90_000, &of_ann), unknown]));
    let out = g.chat("ann", "/cptms dedi gaps");
    assert_eq!(window(&out).heading[..4], ["", "Player", "Time", "1"]);
    assert_eq!(route_tabs(&out), "");
    assert!(said(&g.chat("ann", "/cptms dedi route 2"), "No such route on this track!"));
    assert!(text::plain(&texts(&out)[1]).ends_with("|+0.50|+0.50|+0.50|+0.50|+0.50|+1.00"), "{:?}", texts(&out));

    let ways: [(&str, &[u16]); 2] = [("ann", &other), ("bob", &record)];
    drive_and_read(&mut g, "ann", &of_ann, &ways);
    drive_and_read(&mut g, "bob", &[11_500, 22_600, 32_000, 42_500, 60_000, 88_000], &ways);
    let own = "ann 2: 11.00 22.00 43.00 53.00 1:04.00 1:30.00";
    // Each is the first on its route, with the numbers of `/secrecs`.
    let local = ["bob 1: 11.50 22.60 32.00 42.50 1:00.00 1:28.00", own];
    assert_eq!(routes_in(&g.chat("ann", "/cptms local gaps"))[..2], local);
    // The same runs on Dedimania are on the same routes. Nobody guesses for the other one.
    assert_eq!(routes_in(&g.chat("ann", "/cptms dedi gaps"))[..3], [local[0], own, "p1 ?: --"]);
    let times = routes_in(&g.chat("ann", "/cptms dedi times"));
    assert_eq!(times[2], "p1 ?: 11.50 22.50 43.50 53.50 1:04.50 1:31.00", "its times are known");

    // Or one route alone, with the places of the whole list and its own best times.
    let out = g.chat("ann", "/cptms dedi");
    assert_eq!(route_tabs(&out), "[All Routes] Route 1 Route 2");
    let answer = button(&out, "Route 2");
    let out = g.input(Input::Answer { login: "ann".into(), answer });
    assert_eq!(route_tabs(&out), "All Routes Route 1 [Route 2]");
    assert_eq!(window(&out).heading[..4], ["", "Player", "Time", "1"]);
    let rows = texts(&out);
    assert!(rows[0].contains("2.|") && rows[0].ends_with("|$0f31:30.00"), "{rows:?}");
    assert!(rows[1..].iter().all(|r| r.is_empty() || *r == rows[0]), "{rows:?}");
    // The other views stay on this route, and it may be empty elsewhere.
    let answer = button(&out, "Gaps");
    let out = g.input(Input::Answer { login: "ann".into(), answer });
    assert_eq!(route_tabs(&out), "All Routes Route 1 [Route 2]");
    let out = g.chat("ann", "/cptms tmx route 2");
    assert_eq!(
        (route_tabs(&out).as_str(), &*texts(&out)[0]),
        ("All Routes Route 1 [Route 2]", "No records on this route.")
    );

    // Without a time worth a question, the way of a run is read at the end of the track. Then this
    // one is behind the other.
    drive_and_read(&mut g, "ann", &[11_600, 22_800, 32_300, 42_900, 60_500, 89_000], &[("ann", &record)]);
    assert_eq!(routes_in(&g.chat("ann", "/cptms local gaps"))[1], "ann ?: --");
    let out = g.input(Input::MapEnded);
    g.input(paths_of(&out, 1, &[("ann", &record)]));
    let gaps = routes_in(&g.chat("ann", "/cptms local gaps"));
    assert_eq!(gaps[1], "ann 1: +0.10 +0.20 +0.30 +0.40 +0.50 +1.00");
}

#[test]
fn a_record_on_another_route_is_compared_as_any_other() {
    let record: [u16; 6] = [1, 2, 4, 5, 3, FINISH];
    let other: [u16; 6] = [1, 2, 3, 4, 5, FINISH];
    let mut g = with_a_record_on_tmx(settings(), &record);
    let ways: [(&str, &[u16]); 2] = [("ann", &other), ("bob", &record)];
    drive_and_read(&mut g, "ann", &[11_000, 22_000, 43_000, 53_000, 64_000, 90_000], &ways);
    drive_and_read(&mut g, "bob", &[11_500, 22_600, 32_000, 42_500, 60_000, 88_000], &ways);
    g.chat("ann", "/c local 1");
    let ended = [
        "1 11.00 -0.50 -0.50",
        "2 22.00 -0.60 -0.10",
        "3 43.00 +11.00 +11.60",
        "4 53.00 +10.50 -0.50",
        "5 1:04.00 +4.00 -6.50",
        "F 1:30.00 +2.00 -2.00",
    ];
    assert_eq!(compare_rows(&g.chat("ann", "/c")).1, ended);
    // While driving too, also for who watches.
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    let watching = Some(person("ann").id);
    g.input(Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching });
    g.chat("bob", "/c local 1");
    g.pass("ann", 0, 11_200);
    g.pass("ann", 1, 22_300);
    let out = g.pass("ann", 2, 43_300);
    for who in ["ann", "bob"] {
        assert_eq!(compared(&out, who).unwrap().comparison, Comparison::Gap(Gap { total: 11_300, section: 11_600 }));
    }
    let history = out.iter().find_map(|a| match a {
        Action::Show { to, view: View::Sectors(s), .. } if to == "bob" => s.rows[0].gap,
        _ => None,
    });
    assert_eq!(history, Some(Gap { total: 11_300, section: 11_600 }));
}

#[test]
fn the_table_leaves_out_what_the_rpg_records_have_already() {
    let mut g = Game::with(&["ann"]);
    let tabs = |out: &[Action]| {
        let tabs = window(out).tabs().map(|t| t.text.clone()).take_while(|t| t != "Times");
        tabs.collect::<Vec<_>>().join(" ")
    };
    g.input(loaded(Remote::Dedimania, vec![remote_record("x", 28_000, &[8_000, 18_000, 28_000])]));
    assert_eq!(tabs(&g.chat("ann", "/cptms")), "RPG Dedi Local TMX", "not read yet");
    g.input(loaded(Remote::Rpg, vec![]));
    assert_eq!(tabs(&g.chat("ann", "/cptms")), "RPG Dedi Local TMX", "nothing there");
    g.drive("ann", &[9_000, 19_000, 30_000]);
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 28_000, &[])]));
    assert_eq!(tabs(&g.chat("ann", "/cptms")), "RPG Local");
    // The same run is there with its checkpoints, and who asks for the others still gets them.
    assert!(texts(&g.chat("ann", "/rpgcptms"))[0].contains("8.00"));
    assert_eq!(tabs(&g.chat("ann", "/dedicptms")), "RPG Dedi Local");
}

#[test]
fn many_routes_only_have_their_number_above_the_table() {
    let mut g = with_a_record_on_tmx(settings(), &[1, 2, 3, 4, 5, FINISH]);
    // Seven routes: the one of the record, and those of the replays.
    let mut records = vec![remote_record("p0", 80_000, &[10_000, 20_000, 40_000, 45_000, 60_000, 80_000])];
    for n in 1..7u16 {
        let time = 80_000 + u32::from(n) * 1_000;
        let checkpoints: Vec<u32> = (1..=5).map(|i| i * 10_000 + u32::from(n)).chain([time]).collect();
        let mut gates = [1, 2, 3, 4, 5, FINISH];
        let (a, b) = [(0, 1), (0, 2), (0, 3), (0, 4), (1, 2), (1, 3)][usize::from(n) - 1];
        gates.swap(a, b);
        records.push(remote_record(&format!("p{n}"), time, &checkpoints));
        let (uid, login) = ("uid1".into(), format!("#{}", 20 + n));
        g.store.write(Write::ReplayTimes { uid, login, time, checkpoints, gates: gates.to_vec(), at: g.now });
    }
    g.store.flush();
    g.arrive(2);
    g.input(Input::MapBegan(MapInfo { checkpoints: Some(6), ..map(1) }));
    g.input(loaded(Remote::Dedimania, records));
    let tabs = |out: &[Action]| {
        let name = |t: &warden::ui::Tab| if t.selected { format!("[{}]", t.text) } else { t.text.clone() };
        window(out).tabs().map(name).skip_while(|t| !t.contains("All Routes")).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(tabs(&g.chat("ann", "/cptms dedi")), "[All Routes] 1 2 3 4 5");
    assert_eq!(tabs(&g.chat("ann", "/cptms dedi route 3")), "All Routes 1 2 [3] 4 5");
    // One without a button gets it once it is asked for.
    let out = g.chat("ann", "/cptms dedi route 7");
    assert_eq!(tabs(&out), "All Routes 1 2 3 4 [7]");
    assert!(texts(&out)[0].contains("p6"));
    assert!(said(&g.chat("ann", "/cptms dedi route 8"), "No such route on this track!"));
}

#[test]
fn the_replays_of_tmx_tell_their_routes_once() {
    let record: [u16; 6] = [1, 2, 4, 5, 3, FINISH];
    let mut g = with_a_record_on_tmx(settings(), &record);
    g.chat("ann", "/cptms tmx gaps");
    // The second one is read for the table. Nobody took its route here: its number comes after those of
    // `/secrecs`.
    let asked = (0..20).find_map(|_| asked_tmx(&g.wait(1)).pop());
    let Some(Action::ReadReplay { uid, login, time: 90_000, ids, .. }) = asked else { panic!("{asked:?}") };
    let checkpoints = vec![12_000, 23_000, 44_000, 55_000, 66_000, 90_000];
    let run = TmxRun { id: ids[0], login: "yan".into(), checkpoints, gates: vec![5, 4, 3, 2, 1, FINISH] };
    let out = g.input(Input::ReplayTimes { uid, login, time: 90_000, result: Ok(vec![run]) });
    let rows =
        ["driver7 1: 10.00 20.00 40.00 45.00 1:00.00 1:20.00", "driver8 2: 12.00 23.00 44.00 55.00 1:06.00 1:30.00"];
    assert_eq!(routes_in(&out), rows);
    // It is kept: no replay is read again.
    g.store.flush();
    g.arrive(2);
    g.input(Input::MapBegan(MapInfo { checkpoints: Some(6), ..map(1) }));
    assert_eq!(routes_in(&g.chat("ann", "/cptms tmx gaps")), rows);
    assert!(!asked_tmx(&g.wait(60)).iter().any(|a| matches!(a, Action::ReadReplay { .. })));
}

#[test]
fn the_route_of_a_record_read_before_routes_were_kept_is_known() {
    let mut g = Game::with(&["ann"]);
    let (first, second): ([u16; 3], [u16; 3]) = ([1, 2, FINISH], [2, 1, FINISH]);
    let write = |g: &Game, login: &str, checkpoints: &[u32]| {
        let (uid, login, checkpoints) = ("uid1".into(), login.into(), checkpoints.to_vec());
        g.store.write(Write::ReplayTimes { uid, login, time: 28_000, checkpoints, gates: vec![], at: g.now });
    };
    let shown = |g: &mut Game| {
        g.store.flush();
        g.arrive(2);
        g.arrive(1);
        g.input(three_gates(1));
        g.input(loaded(Remote::Dedimania, vec![remote_record("x", 28_000, &[9_000, 19_000, 28_000])]));
        let out = g.chat("ann", "/cptms dedi");
        routes_in(&out)[0].clone()
    };
    g.input(three_gates(1));
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    g.input(paths_of(&out, 1, &[("ann", &first)]));
    g.store.write(Write::RecordRoute { uid: "uid1".into(), time: 28_000, gates: second.to_vec(), at: g.now });
    write(&g, "#7", &[9_000, 19_000, 28_000]);
    assert_eq!(shown(&mut g), "x 1: 9.00 19.00 28.00");
    // Two runs in the same time: nobody knows whose route it is.
    write(&g, "y", &[8_000, 18_000, 28_000]);
    assert_eq!(shown(&mut g), "x ?: 9.00 19.00 28.00");
}

#[test]
fn a_slow_new_route_is_told_at_the_end_of_the_track() {
    let mut g = Game::with(&["ann", "bob"]);
    g.input(three_gates(1));
    let out = g.drive("ann", &[10_000, 20_000, 30_000]);
    g.input(paths_of(&out, 1, &[("ann", &[1, 2, FINISH])]));
    g.now += 100;
    // No time worth a question.
    assert!(asked_paths(&g.drive("bob", &[15_000, 35_000, 60_000])).is_none());
    let out = g.input(Input::MapEnded);
    let out = g.input(paths_of(&out, 1, &[("bob", &[2, 1, FINISH])]));
    assert!(said(&out, "New route found: Route 2 in /secrecs."));
}

#[test]
fn the_ways_are_read_at_the_end_of_the_track_when_it_takes_long() {
    let mut patient = settings();
    (patient.section_limits.pause, patient.section_limits.pause_at_finish) = (0, 0);
    let mut g = Game::with(&["ann"]);
    g.relaunch(patient);
    g.start(&["ann"]);
    g.input(three_gates(1));
    g.pass_time(5);
    g.pass("ann", 0, 10_000);
    g.pass_time(5);
    g.pass("ann", 1, 20_000);
    assert!(asked_paths(&g.arrives("ann", 2, 30_000)).is_none());
    let out = g.input(Input::MapEnded);
    // Even there, it has a limit.
    let mut hasty = settings();
    let limits = &mut hasty.section_limits;
    (limits.pause, limits.pause_at_finish, limits.pause_at_end) = (0, 0, 0);
    let mut other = Game::with(&[]);
    other.relaunch(hasty);
    other.start(&["ann"]);
    other.input(three_gates(1));
    other.drive("ann", &[10_000, 20_000, 30_000]);
    assert!(asked_paths(&other.input(Input::MapEnded)).is_none());
    // The answer comes on the next track, and still counts for this one.
    g.arrive(2);
    g.input(paths_of(&out, 1, &[("ann", &[2, 1, FINISH])]));
    assert_eq!(g.store.reader().unwrap().drives("uid1").routes.len(), 1);
    assert!(g.store.reader().unwrap().drives("uid2").routes.is_empty());
}

#[test]
fn what_was_driven_before_a_relaunch_counts() {
    // For so long, these players drive. Those who stay are there when Warden comes back. It knows what
    // the game server needs for each second, if it ever asked.
    let relaunched_after = |cost: &str, seconds: i64, players: &[&str], stay: &[&str]| {
        let mut g = Game::with(players);
        let (server, name) = (settings().key, "paths cost".to_owned());
        g.store.write(Write::Setting { server, name, value: cost.into() });
        g.input(Input::Racing(true));
        for _ in 0..seconds / 300 {
            for login in players {
                g.pass(login, 0, 10_000);
            }
            g.wait(300);
        }
        for login in players.iter().filter(|p| !stay.contains(p)) {
            g.input(Input::Left { login: (*login).into() });
        }
        g.input(Input::Stopping);
        g.relaunch(settings());
        g.now += 5;
        g.start(stay);
        g.input(three_gates(1));
        g
    };
    let relaunched = |seconds: i64, players: &[&str], stay: &[&str]| relaunched_after("0.0200", seconds, players, stay);
    let run = [10_000, 20_000, 30_000];

    // Too long a pause while they play, but not at the end.
    let mut g = relaunched(8_400, &["ann", "bob", "cid", "dan"], &["ann", "bob", "cid", "dan"]);
    assert!(asked_paths(&g.drive("ann", &run)).is_none());
    assert!(asked_paths(&g.wait(60)).is_none());
    assert!(asked_paths(&g.input(Input::MapEnded)).is_some());
    // The next track begins from nothing.
    g.arrive(2);
    g.input(three_gates(2));
    assert!(asked_paths(&g.drive("ann", &run)).is_some());

    // Those who left before drove too.
    let mut g = relaunched(8_400, &["ann", "bob", "cid", "dan"], &["ann"]);
    assert!(asked_paths(&g.drive("ann", &run)).is_none());

    // At the end, it may take seconds. Where the positions are detailed, the game server only keeps 36
    // minutes of each player. Only a server that would not answer in time is left alone.
    let all = ["ann", "bob", "cid", "dan"];
    for (cost, seconds, count, asks) in [
        ("0.0200", 10_000, 4, true),
        ("0.0200", 15_000, 4, true),
        ("0.2360", 15_000, 4, true),
        ("5.0000", 15_000, 4, false),
    ] {
        let mut g = relaunched_after(cost, seconds, &all[..count], &all[..count]);
        assert!(asked_paths(&g.drive("ann", &run)).is_none(), "{cost} {seconds}");
        assert_eq!(asked_paths(&g.input(Input::MapEnded)).is_some(), asks, "{cost} {seconds}");
    }

    // Not much was driven yet: nothing to wait for.
    let mut g = relaunched(600, &["ann", "bob"], &["ann", "bob"]);
    assert!(asked_paths(&g.drive("ann", &run)).is_some());

    // As seen on a real server, where the same time took ten times as long. Without anything known,
    // it may be one of those.
    for cost in ["0.2360", ""] {
        let mut g = relaunched_after(cost, 1_500, &["ann", "bob"], &["ann", "bob"]);
        assert!(asked_paths(&g.drive("ann", &run)).is_none(), "{cost}");
        assert!(asked_paths(&g.input(Input::MapEnded)).is_some(), "{cost}");
    }
}

#[test]
fn runs_whose_way_was_not_read_wait_for_it_when_warden_is_relaunched() {
    let relaunch = |g: &mut Game, took: u32| {
        let mut g_settings = settings();
        g_settings.section_limits.pause_at_finish = took;
        g.input(Input::Stopping);
        g.relaunch(g_settings);
        g.now += 5;
        g.start(&["bob"]);
        g.input(three_gates(1));
    };
    let mut g = Game::with(&["ann", "bob"]);
    g.input(Input::Racing(true));
    g.input(three_gates(1));
    let asked = |g: &mut Game| asked_paths(&g.wait(31)).map(|(p, _)| p);
    // Too early for a second question, and the first one is lost with Warden.
    g.wait(60);
    let out = g.drive("bob", &[10_000, 20_000, 30_000]);
    assert!(asked_paths(&out).is_some());
    assert!(asked_paths(&g.drive("ann", &[11_000, 21_000, 31_000])).is_none());
    // Those who left too.
    g.input(Input::Left { login: "ann".into() });
    relaunch(&mut g, 150);
    let out = g.wait(31);
    let (paths, ended) = asked_paths(&out).unwrap();
    let mut runs: Vec<_> = paths.iter().map(|p| (&*p.login, &p.checkpoints[..], p.finished)).collect();
    runs.sort_unstable();
    assert_eq!(runs, [("ann", &[11_000, 21_000, 31_000][..], true), ("bob", &[10_000, 20_000, 30_000], true)]);
    assert_eq!(ended, 2);
    g.input(paths_of(&out, 1, &[("ann", &[2, 1, FINISH]), ("bob", &[1, 2, FINISH])]));
    assert_eq!(g.reader().drives("uid1").routes.len(), 2);
    // Once is enough.
    relaunch(&mut g, 150);
    assert!(asked(&mut g).is_none());

    // Also when that only happens at the end of the track, but not on another one.
    for same in [true, false] {
        g.now += 60;
        relaunch(&mut g, 0);
        assert!(asked_paths(&g.drive("bob", &[10_000, 20_000, 40_000 + u32::from(same)])).is_none());
        relaunch(&mut g, 0);
        assert!(asked(&mut g).is_none());
        if !same {
            g.input(Input::Stopping);
            g.relaunch(settings());
            g.input(Input::Started { map: map(2), maps: vec![], players: vec![person("bob")], ranking: vec![] });
            g.input(three_gates(2));
            assert!(asked(&mut g).is_none());
        }
        let out = g.input(Input::MapEnded);
        assert_eq!(asked_paths(&out).is_some(), same);
        if same {
            g.input(paths_of(&out, 1, &[("bob", &[1, 2, FINISH])]));
            g.arrive(1);
            g.input(three_gates(1));
            g.wait(60);
        }
    }
}

#[test]
fn what_an_answer_took_is_remembered_on_the_next_track() {
    // Seconds driven on each track, and how long the answer takes there.
    for (took, asks) in [(60, true), (550, false)] {
        let mut g = Game::with(&["ann"]);
        g.input(Input::Racing(true));
        g.input(three_gates(1));
        let drives = |g: &mut Game, seconds: i64| {
            for _ in 0..seconds {
                g.now += 1;
                g.pass("ann", 0, 10_000);
                g.input(Input::Tick);
            }
            g.input(Input::Finish { login: "ann".into(), time: 0 });
        };
        drives(&mut g, 750);
        let out = g.drive("ann", &[10_000, 20_000, 30_000]);
        let Input::Paths { uid, paths, ended, places, full, .. } = paths_of(&out, 1, &[("ann", &[1, 2, FINISH])])
        else {
            panic!()
        };
        g.input(Input::Paths { uid, paths, ended, took, places, full });
        g.input(Input::MapEnded);
        g.arrive(2);
        g.input(three_gates(2));
        drives(&mut g, 1_200);
        assert_eq!(asked_paths(&g.drive("ann", &[10_000, 20_000, 30_000])).is_some(), asks, "{took}");
    }
}

#[test]
fn a_game_server_that_does_not_answer_is_left_alone() {
    let mut g = Game::with(&["ann"]);
    g.input(three_gates(1));
    let mut asked = 0;
    for _ in 0..6 {
        g.now += 30;
        let out = g.drive("ann", &[10_000, 20_000, 30_000]);
        let Some((paths, ended)) = asked_paths(&out) else { continue };
        asked += 1;
        g.input(Input::Paths { uid: "uid1".into(), paths, ended, took: 5, places: Err("no".into()), full: vec![] });
    }
    assert_eq!(asked, 3);
    // The file of this track cannot be read, or says something else than the game.
    for gates in [Err("no".into()), Ok(vec![])] {
        g.input(Input::MapEnded);
        g.arrive(2);
        g.input(Input::Gates { uid: "uid2".into(), gates });
        assert!(asked_paths(&g.drive("ann", &[10_000, 20_000, 30_000])).is_none());
        assert_eq!(texts(&g.chat("ann", "/secrecs")).len(), 4);
        g.input(Input::MapEnded);
        g.arrive(1);
    }
}

#[test]
fn statistics_show_who_plays_and_who_wins() {
    let mut g = Game::with(&["ann", "bob"]);
    g.drive("ann", &[9_000, 19_000, 30_000]);
    g.drive("bob", &[9_000, 19_000, 31_000]);
    g.input(Input::Changed { login: "bob".into(), nickname: "$0F0bob".into(), spectator: true, watching: None });
    g.drive_for("ann", 3_600);
    g.input(loaded(Remote::Rpg, vec![remote_record("bob", 31_000, &[]), remote_record("ann", 30_500, &[])]));
    let out = g.chat("ann", "/active");
    assert_eq!(window(&out).title, "Most Active Players");
    assert_eq!(
        texts(&out),
        ["$ffc1.|$0F0ann|$ffc1h 00min|$ffc1h 00min|$ffc0min|$ffc1", "2.|$0F0bob|1h 00min|0min|1h 00min|1"]
    );
    let local = ["$ffc1.|$0F0ann|$ffc1.0|$ffc1|$ffc0|$ffc0|$ffc1", "2.|$0F0bob|2.0|0|1|0|1"];
    assert_eq!(texts(&g.chat("ann", "/topsums local")), local);
    assert_eq!(texts(&g.chat("ann", "/toprecs local")), local);
    assert_eq!(texts(&g.chat("ann", "/topplayed")), ["1.|$F00Map 1|1h 00min|1h 00min|1"]);
    let lines = texts(&g.chat("ann", "/stats ann"));
    for line in ["Last online|Now", "Time driving|1h 00min", "Tracks finished|1", "Local 1st / 2nd / 3rd|1 / 0 / 0"] {
        assert!(lines.iter().any(|l| l.starts_with(line)), "{line} in {lines:?}");
    }
    assert_eq!(texts(&g.chat("ann", "/played BO")), ["1.|$F00Map 1|0min|1h 00min|0 min ago"]);
    assert!(said(&g.chat("ann", "/stats nobody"), "nobody"));
    g.reads_again();
    let out = g.chat("ann", "/topsums rpg");
    assert_eq!((texts(&out).len(), &*window(&out).title), (2, "Leaderboard: RPG (1 of 3 tracks)"));
}

#[test]
fn another_account_shows_the_records_of_the_main_one() {
    let mut g = Game::with(&["boss", "ann2", "bob"]);
    // The main account never came here: only tmrpg.com knows it.
    on_the_site(&mut g, 1, Ranking::Rpg, &[("ann", 29_000), ("x", 30_000), ("ann2", 31_000)]);
    on_the_site(&mut g, 2, Ranking::Rpg, &[("x", 30_000), ("ann", 40_000)]);
    let (login, nickname) = ("ann".to_owned(), "$00fAnn".to_owned());
    let players = vec![Ranked { login, nickname, points: 5_162, average: 1.5, finished: 2, medals: None }];
    g.store.write(Write::Ranking { game: Ranking::Rpg, players });
    let times = |last: u32| remote_record("ann", last, &[9_000, 19_000, last]);
    g.input(loaded(
        Remote::Rpg,
        vec![times(29_000), remote_record("x", 30_000, &[]), remote_record("ann2", 31_000, &[])],
    ));
    let best = |g: &mut Game| {
        let rows = texts(&g.chat("ann2", "/map"));
        rows.iter().find_map(|r| r.strip_prefix("Your best time|").map(str::to_owned)).unwrap()
    };
    assert_eq!(best(&mut g), "31.00");

    // Only for the master admin, and only accounts that exist.
    assert!(said(&g.chat("bob", "/link ann2 ann"), "admin rights"));
    assert!(said(&g.chat("boss", "/link ann2 nobody"), "nobody is not a valid player!"));
    assert!(said(&g.chat("boss", "/link ann2"), "Use /link"));
    assert!(said(&g.chat("boss", "/link bob BOB"), "already"));
    assert!(said(&g.chat("boss", "/link Ann2 ANN"), "ann2 is linked to ann."));
    assert_eq!(best(&mut g), "29.00");
    g.wait(10);
    g.reads_again();
    assert_eq!(best(&mut g), "29.00");
    let card = texts(&g.chat("ann2", "/stats ann2"));
    for line in ["Player|$00FAnn", "Login|ann, ann2", "Last online|Now", "Visits|1", "RPG records|2"] {
        assert!(card.iter().any(|l| l.starts_with(line)), "{line} in {card:?}");
    }
    assert_eq!(texts(&g.chat("bob", "/stats ann")), card, "either login leads to it");
    assert_eq!(texts(&g.chat("boss", "/accounts")), ["$00FAnn|ann|ann2|Unlink"]);

    // Its rank, bans and what is sent stay its own.
    g.chat("boss", "/friend ann");
    assert!(said(&g.chat("ann2", "/next"), "admin rights"));
    let sent = g.drive("ann2", &[9_000, 19_000, 28_000]);
    assert!(sent.iter().any(|a| matches!(a, Action::SendReplay { login, .. } if login == "ann2")));

    let out = g.chat("boss", "/accounts");
    let out = g.click("boss", button(&out, "Unlink"));
    assert!(said(&out, "ann2 is no longer linked to ann."));
    g.wait(10);
    assert_eq!(best(&mut g), "28.00");
    assert!(texts(&g.chat("bob", "/stats ann2")).iter().any(|l| l.starts_with("Login|ann2")));
    assert!(said(&g.chat("boss", "/unlink ann2"), "not linked"));
}

#[test]
fn a_player_has_one_line_in_the_local_records_whatever_the_account() {
    let mut g = Game::with(&["boss", "ann", "ann2", "bob"]);
    g.drive("ann", &[9_000, 19_000, 30_000]);
    g.drive("bob", &[9_000, 19_000, 31_000]);
    g.drive("ann2", &[9_000, 19_000, 32_000]);
    g.drive("bob", &[9_000, 19_000, 30_500]);
    let names = |g: &mut Game| -> Vec<String> {
        let rows = window(&g.chat("boss", "/recs")).rows.clone();
        rows.iter().map(|r| warden::game::text::plain(&r[2].text)).collect()
    };
    assert_eq!(names(&mut g), ["ann", "bob", "ann2"]);
    g.chat("boss", "/link ann2 ann");
    g.wait(10);
    assert_eq!(names(&mut g), ["ann", "bob"]);
    // A slower run is no record, and no new line. A better one takes the place of the other.
    assert!(!said(&g.drive("ann2", &[9_000, 19_000, 30_200]), "Local"));
    assert_eq!(names(&mut g), ["ann", "bob"]);
    let out = g.drive("ann2", &[9_000, 19_000, 29_000]);
    assert!(said(&out, "ann2 finished in 29.00 (-1.00): 1. Local"), "{:?}", chat(&out));
    assert_eq!(names(&mut g), ["ann2", "bob"]);
    let lines = ["1.|$0F0ann|1.0|1|0|0|1", "2.|$0F0bob|2.0|0|1|0|1"];
    assert_eq!(texts(&g.chat("boss", "/toprecs local")), lines);
    assert_eq!(texts(&g.chat("bob", "/list")).iter().filter(|r| r.contains("Map 1")).count(), 1);
    // The same once the track is played again, and nothing is lost without the link.
    g.arrive(2);
    g.arrive(1);
    assert_eq!(names(&mut g), ["ann2", "bob"]);
    g.chat("boss", "/unlink ann2");
    g.wait(10);
    assert_eq!(names(&mut g), ["ann2", "ann", "bob"]);
    // The statistics count both together.
    g.chat("boss", "/link ann2 ann");
    g.reads_again();
    let card = texts(&g.chat("bob", "/stats ann"));
    for line in ["Tracks finished|1", "Finishes|4", "Local records|1", "Local 1st / 2nd / 3rd|1 / 0 / 0"] {
        assert!(card.iter().any(|l| l.starts_with(line)), "{line} in {card:?}");
    }
    let active = texts(&g.chat("bob", "/active"));
    assert_eq!(active.iter().filter(|r| r.contains("ann")).count(), 1, "{active:?}");
}

#[test]
fn accounts_linked_to_an_account_follow_it() {
    let mut g = Game::with(&["boss", "ann", "ann2", "ann3"]);
    g.chat("boss", "/link ann3 ann2");
    g.chat("boss", "/link ann2 ann");
    // To another account is to its main one.
    assert!(said(&g.chat("boss", "/link ann ann3"), "ann is the main account already!"));
    let expected = [("ann2", "ann"), ("ann3", "ann")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let accounts = g.reader().accounts();
    assert_eq!(accounts, warden::game::accounts::Accounts::new(expected));
    // Another server takes them too, a few seconds later.
    g.store.write(Write::Account { login: "ann3".into(), main: None, by: "boss".into(), at: g.now });
    g.store.flush();
    g.wait(10);
    assert_eq!(texts(&g.chat("boss", "/accounts")).len(), 1);
}

#[test]
fn accounts_that_share_their_times_on_the_site_are_to_check() {
    let mut g = Game::with(&["boss", "ann"]);
    let board = |n: u32, all: &[(&str, Option<u32>)]| {
        let (uid, map) = (format!("s{n}"), MapInfo { uid: format!("s{n}"), ..map(1) });
        let records = all.iter().map(|(login, time)| ((*login).to_owned(), time.unwrap_or(0))).collect();
        [Write::Map(map), Write::RpgRanks { uid, records, part: None }]
    };
    for n in 1..=4 {
        let time = Some(30_000 + n);
        // The run of ann counts for tmxann too, except on the last track. Bob and cid are close twice.
        let twin = if n == 4 { Some(90_000) } else { time };
        let cid = if n < 3 { Some(40_000) } else { Some(41_000) };
        let all = [("x", Some(20_000)), ("ann", time), ("tmxann", twin), ("bob", Some(40_000)), ("cid", cid)];
        board(n, &all).into_iter().for_each(|w| g.store.write(w));
    }
    board(5, &[("ann", Some(1))]).into_iter().for_each(|w| g.store.write(w));
    g.reads_again();
    assert!(said(&g.chat("ann", "/accounts check"), "admin rights"));
    assert_eq!(texts(&g.chat("boss", "/accounts")), ["No linked accounts."]);
    let out = g.chat("boss", "/accounts check");
    assert_eq!(texts(&out), ["ann|$0F0ann|tmxann|tmxann|3 of 4|Link"]);
    // The list stays open, without the one just linked.
    let out = g.click("boss", button(&out, "Link"));
    assert!(said(&out, "tmxann is linked to ann."));
    assert_eq!(texts(&out), ["Nothing to check."]);
    // What the site shows does not change: both are on it.
    let records = vec![remote_record("ann", 30_000, &[]), remote_record("tmxann", 30_000, &[])];
    g.input(loaded(Remote::Rpg, records));
    assert_eq!(texts(&g.chat("ann", "/rpgrecs")).len(), 2);
}

#[test]
fn two_accounts_do_not_take_two_places_of_a_week() {
    let mut g = weekly(&["boss", "ann", "ann2", "bob"]);
    g.wait(60);
    g.chat("boss", "/thisweek 1");
    g.chat("boss", "/link ann2 ann");
    g.drive("ann2", &[10_000, 20_000, 28_000]);
    g.drive("ann", &[10_000, 20_000, 29_000]);
    g.drive("bob", &[10_000, 20_000, 30_000]);
    let rows = texts(&g.chat("ann", "/week"));
    assert!(rows.len() == 2 && rows[0].contains("ann2") && rows[1].contains("bob"), "{rows:?}");
    g.now += 4 * 86_400;
    assert!(said(&g.wait(60), "ann2 wins the Track of the Week"));
    g.input(Input::Left { login: "ann".into() });
    assert!(said(&g.input(Input::Joined(person("ann"))), "Weekly Winner"));
}

#[test]
fn every_page_of_the_statistics_leads_back_to_the_menu() {
    let mut g = Game::with(&["ann", "bob"]);
    // Nothing happened yet: only what is there is in the menu.
    let menu = g.chat("ann", "/stats");
    assert_eq!((window(&menu).title.as_str(), window(&menu).back), ("Statistics", false));
    assert!(!texts(&menu).join("|").contains("Give-ups"));

    g.drive("ann", &[9_000, 19_000, 32_000]);
    g.drive("bob", &[9_000, 19_000, 31_000]);
    g.drive("ann", &[9_000, 19_000, 30_000]);
    for _ in 0..5 {
        g.input(Input::Checkpoint { login: "bob".into(), time: 9_000, index: 0 });
        g.input(Input::Finish { login: "bob".into(), time: 0 });
    }
    g.chat("ann", "/++");
    g.wait(3_600);
    g.input(Input::MapEnded);
    g.arrive(2);
    g.drive_for("ann", 3_600);
    g.input(Input::MapEnded);
    g.arrive(1);
    let menu = g.chat("ann", "/stats");
    let pages: Vec<(String, i64)> =
        window(&menu).rows.iter().flatten().filter_map(|c| Some((c.text.clone(), c.action?))).collect();
    assert!(pages.len() > 35, "{} pages", pages.len());
    for (name, answer) in pages {
        // The menu closes and opens again, with new buttons.
        let menu = g.chat("ann", "/stats");
        let place = window(&menu).rows.iter().flatten().filter_map(|c| c.action).nth(answer as usize % 200 - 2);
        let out = g.input(Input::Answer { login: "ann".into(), answer: place.unwrap() });
        let w = window(&out);
        assert!(w.back && !w.rows.is_empty() && w.title != "Statistics", "{name}: {}", w.title);
        let out = g.input(Input::Answer { login: "ann".into(), answer: action::BACK });
        assert_eq!(window(&out).title, "Statistics", "{name}");
    }

    let page = |g: &mut Game, page: &str| texts(&g.chat("ann", &format!("/stats page:{page}")));
    assert_eq!(page(&mut g, "history").len(), 3);
    assert!(page(&mut g, "history")[0].ends_with("|$0F0ann|30.00|-1.00"));
    assert_eq!(page(&mut g, "stops"), ["1|5|100%|1"]);
    assert_eq!(page(&mut g, "success"), ["1.|$0F0bob|16%|1|5"]);
    assert_eq!(page(&mut g, "progress"), ["1.|$F00Map 1|2|32.00|30.00|-2.00"]);
    assert_eq!(page(&mut g, "records for:bob"), ["1.|$F00Map 1|2|31.00|+1.00|2 hours ago"]);
    assert_eq!(page(&mut g, "rivals"), ["1.|$0F0bob|1|1|0"]);
    assert_eq!(page(&mut g, "unfinished"), ["1.|$F00Map 2|1h 00min|0"]);
    assert_eq!(page(&mut g, "taken in:7"), ["$ffc1.|$0F0ann|$ffc2", "2.|$0F0bob|1"]);
    assert!(page(&mut g, "visits")[0].contains("2h 00min"));
}

#[test]
fn statistics_count_the_tracks_of_this_server_or_all() {
    let mut g = Game::with(&["ann"]);
    g.wait(3_600);
    g.arrive(2);
    g.drive("ann", &[9_000, 19_000, 32_000]);
    g.wait(7_200);
    g.arrive(1);
    // Map 2 is on another server only.
    g.input(Input::MapList(vec![map(1), map(3)]));
    g.wait(61);
    g.chat("ann", "/stats");
    let page = |g: &mut Game, line: &str| texts(&g.chat("ann", line));
    assert_eq!(page(&mut g, "/topplayed").len(), 1);
    assert!(said(&g.chat("ann", "/stats page:finishes"), "No statistics here yet"));
    assert!(page(&mut g, "/stats ann").iter().any(|l| l.starts_with("Tracks finished|0")));
    let active = page(&mut g, "/active");
    let menu = g.chat("ann", "/stats");
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&menu, "All servers") });
    assert_eq!(window(&out).title, "Statistics");
    assert_eq!(page(&mut g, "/topplayed").len(), 2);
    assert_eq!(page(&mut g, "/stats page:finishes"), ["$ffc1.|$0F0ann|$ffc1"]);
    assert!(page(&mut g, "/stats ann").iter().any(|l| l.starts_with("Tracks finished|1")));
    assert_ne!(page(&mut g, "/active"), active);
}

#[test]
fn statistics_count_the_visits_of_everybody() {
    let mut g = Game::with(&["ann"]);
    let other = |g: &mut Game, login: &str, at: i64| {
        let (server, login) = ("mini".into(), login.into());
        g.store.write(Write::Visit { server, login, joined_at: at, spectating: false, seconds: 60, at: at + 60 });
        g.store.flush();
    };
    let card = |g: &mut Game, who: &str| {
        let rows = texts(&g.chat("ann", &format!("/stats {who}")));
        let row = rows.iter().find_map(|r| r.strip_prefix("Visits|")).unwrap();
        row.split('|').next().unwrap().to_owned()
    };
    let active = |g: &mut Game| -> Vec<String> {
        let last = |row: &String| row.rsplit('|').next().unwrap().to_owned();
        texts(&g.chat("ann", "/active")).iter().map(last).collect()
    };
    // The one that begins counts at once, and is not counted again once saved.
    assert_eq!(card(&mut g, "ann"), "1");
    g.wait(400);
    assert_eq!((card(&mut g, "ann"), active(&mut g)), ("1".into(), vec!["$ffc1".into()]));
    // Bob comes twice, and goes.
    for _ in 0..2 {
        g.input(Input::Joined(person("bob")));
        g.wait(400);
        g.input(Input::Left { login: "bob".into() });
        g.wait(10);
    }
    assert_eq!((card(&mut g, "bob"), active(&mut g)), ("2".into(), vec!["$ffc1".into(), "2".into()]));
    // Warden is relaunched: ann never left.
    g.input(Input::Stopping);
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.now += 60;
    g.start(&["ann"]);
    assert_eq!(card(&mut g, "ann"), "1");
    g.wait(400);
    assert_eq!(card(&mut g, "ann"), "1");

    // The visits of another server only count with all of them.
    let day = g.now - 86_400;
    other(&mut g, "ann", day);
    g.reads_again();
    let totals = |g: &mut Game| {
        let rows = texts(&g.chat("ann", "/stats page:totals"));
        let row = rows.iter().find_map(|r| r.strip_prefix("Visits|")).unwrap();
        row.split("  (since ").next().unwrap().to_owned()
    };
    assert_eq!((card(&mut g, "ann"), totals(&mut g)), ("1".into(), "3".into()));
    g.chat("ann", "/stats all");
    assert_eq!((card(&mut g, "ann"), totals(&mut g)), ("2".into(), "4".into()));
    assert_eq!(active(&mut g), ["$ffc2", "2"]);
    // Somebody known from before Warden.
    g.store.write(Write::Player { login: "old".into(), nickname: "Old".into(), zone: String::new(), at: 1 });
    g.store.flush();
    assert_eq!(card(&mut g, "old"), "-");
    // Those of before were counted by another controller.
    g.store.flush();
    let dump = "CREATE TABLE `players` (
  `Id` int,
  `Login` text
);
INSERT INTO `players` VALUES (1,'ann'),(2,'old');
CREATE TABLE `players_extra` (
  `playerID` int,
  `visits` int
);
INSERT INTO `players_extra` VALUES (1,30),(2,8);
";
    let mut db = store::open(&g._dir.path().join("w.db")).unwrap();
    store::import::import_visits(&mut db, dump, "test").unwrap();
    g.reads_again();
    assert_eq!((card(&mut g, "ann"), card(&mut g, "old")), ("32".into(), "8".into()));
    assert_eq!(active(&mut g), ["$ffc32", "2"]);
    let rows = texts(&g.chat("ann", "/stats page:totals"));
    assert!(rows.iter().any(|r| r.starts_with("Visits|42  (4 since ")), "{rows:?}");
    g.chat("ann", "/stats here");
    assert_eq!((card(&mut g, "ann"), card(&mut g, "old")), ("31".into(), "8".into()));
}

#[test]
fn the_table_of_tmx_reads_its_replays() {
    let mut g = Game::with(&["ann"]);
    g.input(loaded(Remote::Rpg, vec![remote_record("hugo", 29_000, &[])]));
    g.input(loaded(Remote::Dedimania, vec![]));
    let list = on_tmx(vec![on(7, 28_000), on(8, 29_000), on(9, 30_000)]);
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(list) });
    // Nothing else has times: straight to them, while they come.
    let out = g.chat("ann", "/cptms");
    assert!(window(&out).title.starts_with("TMX Checkpoint Times"));
    assert_eq!(texts(&out), ["1.|driver7|28.00|...", "2.|driver8|29.00|...", "3.|driver9|30.00|..."]);
    let mut asked = Vec::new();
    let mut rows = Vec::new();
    for _ in 0..20 {
        for a in asked_tmx(&g.wait(1)) {
            let Action::ReadReplay { uid, login, time, ids, .. } = a else { continue };
            asked.push(login.clone());
            let who = if ids == [8] { "hugo" } else { "x" };
            let runs = if ids == [9] {
                vec![]
            } else {
                vec![TmxRun { id: ids[0], login: who.into(), checkpoints: vec![9_000, 19_000, time], gates: vec![] }]
            };
            rows = texts(&g.input(Input::ReplayTimes { uid, login, time, result: Ok(runs) }));
        }
    }
    assert_eq!(asked, ["hugo", "#7", "#9"], "one of them was compared with already");
    assert!(rows[0].ends_with("|$0f328.00") && rows[1].ends_with("|$0f319.00|29.00"), "{rows:?}");
    assert_eq!(rows[2], "3.|driver9|30.00|--");
    // The same replay is the RPG record of its driver.
    assert!(window(&g.chat("ann", "/cptms rpg 1")).title.contains("hugo"));
    // A closed window stays closed.
    assert!(!g.wait(10).iter().any(|a| matches!(a, Action::Show { view: View::Window(_), .. })));
}

#[test]
fn ranks_of_tracks_nobody_played_are_read_one_a_minute() {
    let mut g = Game::with(&["ann"]);
    let asked = |out: &[Action]| out.iter().filter(|a| matches!(a, Action::ReadRanks(_))).count();
    assert_eq!(asked(&g.wait(120)), 0, "only when it is wanted");
    let mut g = Game::new(Settings { fill_ranks: true, ..settings() });
    g.start(&[]);
    assert_eq!(asked(&g.wait(1)), 1);
    assert_eq!(asked(&g.wait(59)), 0);
    let found = |n: u32| Input::RemoteRecords {
        remote: Remote::Rpg,
        uid: format!("uid{n}"),
        result: Ok(Some(RemoteRecords {
            records: vec![remote_record("ann", 30_000, &[])],
            stars: Some(2),
            part: None,
        })),
    };
    g.input(found(3));
    assert_eq!(asked(&g.wait(1)), 1);
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: "uid2".into(), result: Err("busy".into()) });
    assert_eq!(asked(&g.wait(1799)), 0, "left alone after a failure");
    assert_eq!(asked(&g.wait(1)), 1);
    g.input(found(2));
    assert_eq!(asked(&g.wait(600)), 0, "each once");
    assert_eq!(g.store.reader().unwrap().rpg_ranks("ann").len(), 2);
}

#[test]
fn servers_may_share_the_choices_of_the_master_admin() {
    let bar = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Admin(buttons), .. } => Some(buttons.len()),
            _ => None,
        })
    };
    let mut g = Game::new(Settings { settings_shared: true, ..settings() });
    assert_eq!(bar(&g.start(&["boss"])), Some(6));
    let mini = Settings { key: "mini".into(), settings_from: Some("test".into()), settings_shared: true, ..settings() };
    let mini = Session::new(mini, g.store.reader().unwrap());
    let first = std::mem::replace(&mut g.session, mini);
    assert_eq!(bar(&g.start(&["boss"])), Some(6));
    // A change here is one there, and the other way round.
    assert_eq!(bar(&g.chat("boss", "/buttons remove 0")), Some(5));
    g.store.flush();
    let mini = std::mem::replace(&mut g.session, first);
    assert_eq!(bar(&g.wait(10)), Some(5));
    g.wait(10);
    g.chat("boss", "/buttons remove 1");
    g.store.flush();
    g.session = mini;
    assert_eq!(bar(&g.wait(10)), Some(4));
    assert_eq!(bar(&g.wait(10)), None, "nothing new");
}

#[test]
fn ranks_read_for_another_server_are_not_read_again() {
    let mut g = Game::new(Settings { fill_ranks: true, ..settings() });
    g.start(&[]);
    let asked = |out: Vec<Action>| -> Vec<String> {
        let uid = |a| if let Action::ReadRanks(map) = a { Some(map.uid) } else { None };
        out.into_iter().filter_map(uid).collect()
    };
    let first = asked(g.wait(1));
    let other = if first == ["uid2"] { "uid3" } else { "uid2" };
    g.store.write(Write::RpgRanks { uid: other.into(), records: vec![("ann".into(), 1)], part: None });
    g.store.flush();
    assert!(asked(g.wait(600)).is_empty());
}

#[test]
fn the_dashboard_finds_the_chat_and_who_is_here() {
    let mut g = Game::new(Settings { keep_chat: true, ..settings() });
    g.start(&["ann", "bob", "boss"]);
    g.chat("ann", " $f00hello ");
    g.chat("ann", "/pm bob secret");
    g.chat("ann", "/ secret");
    g.chat("boss", "/admin mute bob");
    g.chat("bob", "spam");
    let read = |g: &Game, sql: &str| -> Vec<String> {
        let db = rusqlite::Connection::open(g._dir.path().join("w.db")).unwrap();
        let mut rows = db.prepare(sql).unwrap();
        rows.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(read(&g, "SELECT login || ':' || text FROM chat"), ["ann:$f00hello"]);

    let live = |out: &[Action]| out.iter().any(|a| matches!(a, Action::Save(Write::Live { .. })));
    assert!(live(&g.wait(1)));
    assert!(!live(&g.wait(1)), "nothing new");
    g.input(Input::Changed { login: "bob".into(), nickname: "Bob".into(), spectator: true, watching: None });
    assert!(live(&g.wait(1)));
    let players = "SELECT login || ' ' || spectator FROM live_players ORDER BY login";
    assert_eq!(read(&g, players), ["ann 0", "bob 1", "boss 0"]);
    assert_eq!(read(&g, "SELECT map_uid || ' ' || connected FROM live_servers"), ["uid1 1"]);
    assert!(live(&g.wait(30)), "still there");
    g.store.write(Write::NotLive { server: "test".into(), at: g.now });
    g.store.flush();
    assert!(read(&g, players).is_empty());
    assert_eq!(read(&g, "SELECT map_uid || ' ' || connected FROM live_servers"), ["uid1 0"]);
}

#[test]
fn a_server_keeps_its_name_until_warden_has_met_it_again() {
    let g = Game::new(settings());
    for (name, shown) in [("", ""), ("Before", "Before"), ("", "Before"), ("Now", "Now")] {
        let live = store::Live { name: name.into(), ..Default::default() };
        g.store.write(Write::Live { server: "test".into(), live, at: g.now });
        g.store.flush();
        assert_eq!(g.store.reader().unwrap().server_names()["test"], shown);
    }
}

#[test]
fn a_visit_goes_on_when_warden_is_relaunched() {
    let mut g = Game::with(&["ann"]);
    g.wait(800);
    g.input(Input::Stopping);
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.now += 60;
    g.start(&["ann"]);
    g.wait(500);
    g.input(Input::Left { login: "ann".into() });
    let facts = g.store.reader().unwrap().facts(g.now, &settings().section_limits);
    let visits: Vec<_> = facts.visits.iter().map(|v| (v.left_at - v.joined_at, v.driving)).collect();
    assert_eq!(visits, [(1_360, 1_300)]);
}

#[test]
fn records_with_other_checkpoints_do_not_break_the_table() {
    let mut g = Game::new(settings());
    let unknown = MapInfo { checkpoints: None, ..map(1) };
    g.input(Input::Started { map: unknown, maps: vec![], players: vec![person("ann")], ranking: vec![] });
    g.input(loaded(
        Remote::Rpg,
        vec![remote_record("x", 28_000, &[8_000, 18_000, 28_000]), remote_record("y", 29_000, &[9_000, 29_000])],
    ));
    assert_eq!(texts(&g.chat("ann", "/rpgcptms"))[1].rsplit('|').next(), Some("--"));
    g.chat("ann", "/secrecs");
}

#[test]
fn removing_a_map_warns_when_it_is_on_tmrpg_and_loses_nothing() {
    let mut g = Game::with(&["ann", "mod", "boss"]);
    g.chat("boss", "/admin mod mod");
    g.arrive(2);
    g.input(Input::RemoteRecords {
        remote: Remote::Rpg,
        uid: "uid2".into(),
        result: Ok(Some(RemoteRecords { records: vec![], stars: Some(4), part: None })),
    });
    g.drive("ann", &[9_000, 19_000, 30_000]);
    g.chat("ann", "/++");
    g.input(Input::Checkpoint { login: "ann".into(), time: 8_000, index: 0 });
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    g.wait(600);
    g.arrive(1);
    let known = |g: &Game| {
        let db = g.store.reader().unwrap();
        (
            db.records("uid2"),
            db.ratings("uid2"),
            db.drives("uid2"),
            db.time_on_map("uid2"),
            db.player_on_map("uid2", "ann"),
        )
    };
    let before = known(&g);
    assert_eq!((before.0.len(), before.1.len(), before.2.runs.len()), (1, 1, 2));
    let ask = g.chat("mod", "/remove 2");
    assert!(calls(&ask).is_empty());
    assert_eq!(texts(&ask)[1], "$f44This track is on tmrpg.com!");
    let out = g.input(Input::Answer { login: "mod".into(), answer: button(&ask, "Remove") });
    assert_eq!(calls(&out)[0], "RemoveChallenge Challenges/2.Challenge.Gbx");
    assert_eq!(known(&g), before);
    // Another one is only asked about.
    assert!(texts(&g.chat("mod", "/remove 2")).iter().all(|r| !r.contains("tmrpg.com")));
    // Everything is there again with the map.
    g.input(Input::TmxMap { by: "mod".into(), id: 5, result: Ok(TmxResult::Added(map(2))) });
    assert_eq!(known(&g), before);
    g.arrive(2);
    assert!(texts(&g.chat("ann", "/recs"))[0].contains("30.00"));
}

#[test]
fn each_player_arranges_their_own_panels() {
    use warden::ui::{Edit, Editor, Place, Size, action};
    let mut g = Game::with(&["ann", "bob"]);
    let editor = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Editor(e), .. } if to == "ann" => Some(e.clone()),
            _ => None,
        })
    };
    let place = |e: &Editor, panel| e.panels.iter().find(|(p, _)| *p == panel).unwrap().1;
    let map_of = |out: &[Action], login: &str| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, place, view: View::Map(_), .. } if to == login => Some(*place),
            _ => None,
        })
    };
    let find = |wanted: Edit| action::EDIT.clone().find(|&n| Edit::read(n) == Some(wanted)).unwrap();
    // Nothing happens before the editor is open.
    assert!(g.click("ann", find(Edit::Pick(Panel::Map))).is_empty());
    let open = editor(&g.chat("ann", "/w edit")).unwrap();
    assert!(open.picked.is_none() && open.panels.iter().all(|(p, _)| *p != Panel::Admin));
    assert!(place(&open, Panel::Tiles).hidden, "off by default");
    assert_eq!(editor(&g.click("ann", find(Edit::Pick(Panel::Map)))).unwrap().picked, Some(Panel::Map));
    let out = g.click("ann", find(Edit::Drop(0)));
    let moved = map_of(&out, "ann").unwrap();
    assert!(moved.right < -1000 && map_of(&out, "bob").is_none());
    assert_eq!(place(&editor(&out).unwrap(), Panel::Map), moved);
    let larger = map_of(&g.click("ann", find(Edit::Resize(Size::All, 1))), "ann").unwrap();
    assert_eq!(larger.scale, 110);
    let out = g.click("ann", find(Edit::Toggle(Panel::Map)));
    assert!(editor(&out).unwrap().picked.is_none(), "back to the list");
    assert!(map_of(&out, "ann").is_none());
    assert!(out.iter().any(|a| matches!(a, Action::Hide { slot: Slot::Map, .. })));
    g.click("ann", find(Edit::Toggle(Panel::Map)));
    // One that is off by default is added the same way. The keys of a vote need its panel.
    let out = g.click("ann", find(Edit::Toggle(Panel::Tiles)));
    assert!(out.iter().any(|a| matches!(a, Action::Show { view: View::Tiles(_), .. })));
    assert!(!place(&editor(&out).unwrap(), Panel::Tiles).hidden);
    let out = g.click("ann", find(Edit::Toggle(Panel::Vote)));
    assert!(!place(&editor(&out).unwrap(), Panel::Vote).hidden);
    // The button next to the menu closes it, and opens it.
    g.click("ann", find(Edit::Open));
    assert!(editor(&g.click("ann", find(Edit::Open))).is_some());
    let out = g.click("ann", find(Edit::Done));
    assert!(out.iter().any(|a| matches!(a, Action::Hide { slot: Slot::Editor, .. })));
    // Kept for the next visit, and for this player only.
    g.store.flush();
    g.input(Input::Left { login: "ann".into() });
    assert_eq!(map_of(&g.input(Input::Joined(person("ann"))), "ann"), Some(larger));
    g.chat("ann", "/w edit");
    let asked = g.click("ann", find(Edit::ResetAll));
    assert!(texts(&asked)[1].contains("Current Track"), "{:?}", texts(&asked));
    // No goes back to the editor, and nothing changed.
    assert!(editor(&g.click("ann", button(&asked, "Cancel"))).is_some());
    let asked = g.click("ann", find(Edit::ResetAll));
    let out = g.click("ann", button(&asked, "Reset them"));
    assert_eq!(map_of(&out, "ann"), Some(Place::default()));
    assert!(said(&g.click("ann", find(Edit::ResetAll)), "No panel was changed!"));
}

#[test]
fn the_characters_the_game_shows_are_kept() {
    let mut g = Game::with(&["ann", "boss"]);
    assert!(said(&g.chat("ann", "/chars"), "required admin rights"));
    let menu = g.chat("boss", "/chars");
    let list = g.click("boss", button(&menu, "Symbols"));
    let star = button(&list, "★");
    let again = g.click("boss", star);
    button(&again, "$0f0★");
    g.store.flush();
    assert_eq!(g.store.reader().unwrap().setting("test", "characters").as_deref(), Some("★"));
    let off = button(&again, "$0f0★");
    let list = g.click("boss", off);
    assert!(!texts(&list).concat().contains("$0f0"));
    // A whole page, then the next one: it stays there.
    let next = g.input(Input::Answer { login: "boss".into(), answer: action::NEXT_PAGE });
    let marked = g.click("boss", button(&next, "All on this page"));
    assert_eq!(window(&marked).page, 1);
    assert!(texts(&marked).iter().all(|row| row.contains("$0f0")));
    let first = g.input(Input::Answer { login: "boss".into(), answer: action::PREVIOUS_PAGE });
    assert!(!texts(&first).concat().contains("$0f0"));
    // A family opens once one of its samples is known to work.
    let menu = g.chat("boss", "/chars");
    assert!(!texts(&menu).concat().contains("Hexagrams"));
    let list = g.click("boss", button(&menu, "New"));
    g.click("boss", button(&list, "䷀"));
    let menu = g.chat("boss", "/chars");
    let family = g.click("boss", button(&menu, "Hexagrams $0f01"));
    assert_eq!(texts(&family).len(), 6);
}

#[test]
fn the_comparison_follows_the_run() {
    let mut g = Game::new(settings());
    let long = MapInfo { checkpoints: Some(60), ..map(1) };
    let players = vec![person("ann"), person("bob")];
    g.input(Input::Started { map: long.clone(), maps: vec![long], players, ranking: vec![] });
    let times: Vec<u32> = (1..=60).map(|n| n * 10_000).collect();
    g.remote(Remote::Rpg, vec![record("x", &times)]);
    let id = person("ann").id;
    let watch = |watching| Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching };
    g.input(watch(Some(id)));
    let live = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Window(w), .. } if to == "bob" => Some(w.clone()),
            _ => None,
        })
    };
    let watched = |w: &warden::ui::Window, row: usize| w.rows[row][1].text.clone();
    // Not open: it does not open by itself.
    assert!(live(&g.pass("ann", 0, 9_000)).is_none());
    let opened = live(&g.chat("bob", "/c 1")).or_else(|| live(&g.chat("bob", "/compare"))).unwrap();
    assert_eq!((watched(&opened, 0).as_str(), watched(&opened, 1).as_str(), opened.page), ("9.00", "--", 0));
    let next = live(&g.pass("ann", 1, 19_000)).unwrap();
    assert_eq!(watched(&next, 1), "19.00");
    // The same buttons, that still work.
    let actions = |w: &warden::ui::Window| w.bars[0][0].tabs.iter().map(|t| t.action).collect::<Vec<_>>();
    assert_eq!(actions(&next), actions(&opened));
    // It turns to the page of the last checkpoint.
    let mut last = next;
    for n in 2..27 {
        last = live(&g.pass("ann", n, (n as u32 + 1) * 10_000 - 1_000)).unwrap();
    }
    assert_eq!((last.page, last.pages), (1, 3));
    // Unless the spectator turned to another one, until they are back.
    let turn = |answer| Input::Answer { login: "bob".into(), answer };
    g.input(turn(action::NEXT_PAGE));
    assert_eq!(live(&g.pass("ann", 27, 279_000)).unwrap().page, 2);
    g.input(turn(action::PREVIOUS_PAGE));
    assert_eq!(live(&g.pass("ann", 28, 289_000)).unwrap().page, 1);
    // Another run, from its start.
    assert_eq!(live(&g.input(Input::Finish { login: "ann".into(), time: 0 })).unwrap().page, 0);
    // Closed, it stays closed. Another window is left alone.
    g.input(turn(action::CLOSE));
    assert!(live(&g.pass("ann", 0, 9_000)).is_none());
    g.chat("bob", "/help");
    assert!(live(&g.pass("ann", 1, 19_000)).is_none());
}

#[test]
fn the_name_of_the_server_changes_by_itself() {
    let names = vec!["$F00one".to_owned(), "$0F0two".into()];
    let mut g = Game::new(Settings { names: names.clone(), name_minutes: 15, ..settings() });
    g.start(&["ann"]);
    g.now = g.now / 1_800 * 1_800 + 800;
    let named = |out: &[Action]| {
        out.iter().find_map(|a| match a {
            Action::Call(c) if c.method == "SetServerName" => Some(c.params[0].str().to_owned()),
            _ => None,
        })
    };
    assert_eq!(named(&g.tick()), None, "its name is not known yet");
    g.input(Input::Server(ServerDetails { name: "old".into(), ..Default::default() }));
    let out = g.tick();
    assert_eq!(named(&out), Some(names[0].clone()));
    assert!(!out.iter().any(|a| matches!(a, Action::Chat { .. })));
    assert_eq!(named(&g.tick()), None);
    g.now += 100;
    assert_eq!(named(&g.tick()), Some(names[1].clone()));
    let telling = Settings { names: names.clone(), name_minutes: 15, ..settings() };
    let mut told = Game::new(telling);
    told.start(&["ann", "boss"]);
    told.now = g.now;
    told.input(Input::Server(ServerDetails { name: "old".into(), ..Default::default() }));
    let out = told.tick();
    assert!(named(&out).is_some() && !out.iter().any(|a| matches!(a, Action::Chat { .. })));
    // Chosen in the game, for every server.
    assert!(said(&told.chat("ann", "/names 5"), "You don't have the required admin rights to do that!"));
    assert!(said(&told.chat("boss", "/w names"), "Server name changes: every 15 minutes."));
    assert!(said(&told.chat("boss", "/names 0"), "You must include a number of minutes from 1 to 1440, or off!"));
    let reply = from_dashboard(&mut told, "boss", "/w names 5").1.unwrap();
    assert_eq!(reply.text, ["Server name changes: every 5 minutes."]);
    let kept = (0..300).filter(|_| {
        told.now += 1;
        let out = told.tick();
        assert!(!out.iter().any(|a| matches!(a, Action::Chat { .. })));
        named(&out).is_some()
    });
    assert_eq!(kept.count(), 2, "at once, then after its minutes");
    told.store.flush();
    told.relaunch(Settings { names: names.clone(), name_minutes: 15, ..settings() });
    told.start(&["boss"]);
    assert!(said(&told.chat("boss", "/names"), "Server name changes: every 5 minutes."));
    told.chat("boss", "/w names off");
    told.input(Input::Server(ServerDetails { name: "old".into(), ..Default::default() }));
    told.now += 3600;
    assert_eq!(named(&told.tick()), None);
    let live = |out: &[Action]| {
        out.iter().find_map(|a| match a {
            Action::Save(Write::Live { live, .. }) => Some(live.name.clone()),
            _ => None,
        })
    };
    assert_eq!(live(&g.tick()), Some(names[1].clone()));
    // Outside the game, its name stays the same.
    g.relaunch(Settings { names: names.clone(), name_minutes: 15, plain_name: "One".into(), ..settings() });
    g.start(&["ann"]);
    g.input(Input::Server(ServerDetails { name: names[1].clone(), ..Default::default() }));
    assert_eq!(live(&g.tick()).as_deref(), Some("One"));
    // Warden comes back within the same turn.
    g.relaunch(Settings { names: names.clone(), name_minutes: 15, ..settings() });
    g.start(&["ann"]);
    g.input(Input::Server(ServerDetails { name: names[1].clone(), ..Default::default() }));
    assert_eq!(named(&g.tick()), None);
}

#[test]
fn the_guesses_only_need_an_agreement() {
    let mut g = Game::with(&["boss"]);
    // 你 is ticked already. 一 and 丁 would be there, 丂 perhaps, and U+3400 has no group.
    let file = g._dir.path().join("characters.json");
    std::fs::write(&file, r#"{"visible":"4E00-4E01,3400,4F60,AC00-AC80","unsure":"4E02"}"#).unwrap();
    g.relaunch(Settings { characters_file: Some(file), ..settings() });
    g.start(&["boss"]);
    g.chat("boss", "/chars ideograms 4f60");
    let setting = |g: &Game| {
        g.store.flush();
        g.store.reader().unwrap().setting("test", "characters").unwrap_or_default()
    };
    // The guess was on: this click says no. The next one says yes.
    assert_eq!(setting(&g), "");
    g.chat("boss", "/chars ideograms 4f60");
    assert_eq!(setting(&g), "你");
    let menu = g.chat("boss", "/chars");
    button(&menu, "Ideograms $0f01 $ff02");
    button(&menu, "Others $ff01");
    // The least sure one first. A guess is not kept before the agreement.
    let list = g.click("boss", button(&menu, "Guesses $ff0132"));
    assert!(texts(&list)[0].starts_with("$f80丂"), "{:?}", texts(&list)[0]);
    let out = g.click("boss", button(&list, "$f80丂"));
    let out = g.click("boss", button(&out, "$ff0一"));
    // They stay where they are.
    assert!(texts(&out)[0].starts_with("$0f0丂"), "{:?}", texts(&out)[0]);
    assert_eq!(setting(&g), "你丂");
    let out = g.click("boss", button(&out, "Page OK"));
    assert_eq!(texts(&out).concat().matches("$ff0").count(), 13);
    let good = setting(&g);
    assert!(good.contains('丁') && good.contains('㐀') && !good.contains('一'));
    assert_eq!(good.chars().count(), 2 + 118);
    let menu = g.click("boss", button(&out, "Everything OK"));
    assert_eq!(setting(&g).chars().count(), 133);
    assert!(!texts(&menu).concat().contains("Guesses"));
    button(&menu, "Ideograms $0f03");
    // The answers stay.
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.start(&["boss"]);
    button(&g.chat("boss", "/chars ideograms"), "一");
}

#[test]
fn every_character_goes_by_for_a_video() {
    let mut g = Game::with(&["ann", "boss"]);
    let film = |out: &[Action]| {
        out.iter().find_map(|a| match a {
            Action::Show { to, view: View::Film(f), .. } if to == "boss" => Some((f.page, f.paused)),
            _ => None,
        })
    };
    let chat = |out: &[Action]| {
        out.iter().find_map(|a| match a {
            Action::Show { to, view: View::Game { chat, .. }, .. } if to == "boss" => Some(*chat),
            _ => None,
        })
    };
    assert!(said(&g.chat("ann", "/chars film"), "required admin rights"));
    let menu = g.chat("boss", "/chars");
    let out = g.click("boss", button(&menu, "Film"));
    assert_eq!((film(&out), chat(&out)), (Some((0, true)), None), "the chat stays until they start");
    let press = |answer| Input::Answer { login: "boss".into(), answer };
    let out = g.input(press(action::FILM_PAUSE));
    assert_eq!((film(&out), chat(&out)), (Some((0, false)), Some(false)));
    let pages = |a: &Action| match a {
        Action::Show { view: View::Film(f), .. } => Some(f.pages),
        _ => None,
    };
    let last = out.iter().find_map(pages).unwrap();
    let tick = |g: &mut Game| {
        g.now += 1;
        film(&g.input(Input::Tick))
    };
    assert_eq!([tick(&mut g), tick(&mut g)], [Some((1, false)), Some((2, false))]);
    let out = g.input(press(action::FILM_PAUSE));
    assert_eq!((film(&out), chat(&out)), (Some((2, true)), Some(true)));
    assert_eq!([tick(&mut g), tick(&mut g), tick(&mut g)], [None; 3]);
    g.input(press(action::FILM_PAUSE));
    let out = g.input(press(action::FILM_STOP));
    assert_eq!(chat(&out), Some(true));
    assert!(out.iter().any(|a| matches!(a, Action::Hide { slot: Slot::Film, .. })));
    g.chat("boss", "/chars film");
    g.input(press(action::FILM_PAUSE));
    let out = g.input(press(action::TOGGLE_PANELS));
    assert_eq!(chat(&out), Some(true), "F7 is a way out");
    // Goes on from there, even after leaving.
    g.store.flush();
    assert_eq!(film(&g.chat("boss", "/chars film")), Some((2, true)));
    assert!(said(&g.chat("boss", "/chars film 9999"), "You must include a page from 1 to"));
    assert_eq!(film(&g.chat("boss", "/chars film 40")), Some((39, true)));
    g.input(Input::Left { login: "boss".into() });
    g.input(Input::Joined(person("boss")));
    g.store.flush();
    assert_eq!(film(&g.chat("boss", "/chars film")), Some((39, true)));
    g.chat("boss", &format!("/chars film {last}"));
    g.input(press(action::FILM_PAUSE));
    g.now += 1;
    assert!(said(&g.input(Input::Tick), "End of the film."));
    g.store.flush();
    assert_eq!(film(&g.chat("boss", "/chars film")), Some((0, true)));
}

#[test]
fn players_find_the_discord() {
    let mut g = Game::with(&["ann"]);
    assert!(said(&g.chat("ann", "/discord"), "This server has no Discord!"));
    assert!(!texts(&g.chat("ann", "/w")).concat().contains("Discord"));
    let mut g = Game::new(Settings { discord_invite: "https://discord.gg/abc".into(), ..settings() });
    g.start(&["ann"]);
    assert!(g.chat("ann", "/discord").iter().any(
        |a| matches!(a, Action::Chat { to: Some(to), text } if to == "ann" && text.contains("$l[https://discord.gg/abc]"))
    ));
    for command in ["/w", "/welcome"] {
        let out = g.chat("ann", command);
        let mut cells = window(&out).rows.iter().flatten();
        assert!(cells.any(|c| c.url.as_deref() == Some("http://discord.gg/abc")), "{command}");
    }
    let out = g.input(Input::Joined(person("bob")));
    let button =
        |a: &Action| matches!(a, Action::Show { view: View::Menu(Some(d)), .. } if d.url == "http://discord.gg/abc");
    assert!(out.iter().any(button));
}

#[test]
fn the_lists_on_the_screen_show_who_is_here() {
    let mut g = Game::with(&["ann"]);
    let records: Vec<_> = (0..30).map(|n| record(&format!("p{n}"), &[9_000, 19_000, 30_000 + n * 100])).collect();
    g.remote(Remote::Rpg, records);
    let list = |out: &[Action], login: &str| -> Vec<Vec<(usize, bool)>> {
        let rows = |a: &Action| match a {
            Action::Show { to, view: View::Records(p), .. } if to == login && p.panel == Panel::Rpg => {
                Some(p.list.rows.iter().filter_map(|r| Some((r.rank?, r.here))).collect())
            }
            _ => None,
        };
        out.iter().filter_map(rows).collect()
    };
    // Two come at once: the others see it once, a little later.
    let mut out = g.input(Input::Joined(person("p19")));
    out.extend(g.input(Input::Joined(person("p1"))));
    assert!(list(&out, "ann").is_empty());
    let out: Vec<_> = (0..5).flat_map(|_| g.tick()).collect();
    let shown = list(&out, "ann");
    assert_eq!(shown.len(), 1);
    let here: Vec<usize> = shown[0].iter().filter(|(_, here)| *here).map(|(rank, _)| *rank).collect();
    assert_eq!(here, [2, 20]);
    assert_eq!(shown[0].last(), Some(&(30, false)));
    assert!(list(&out, "p1")[0].contains(&(2, false)), "their own line has its own mark");
    g.input(Input::Left { login: "p19".into() });
    let out: Vec<_> = (0..5).flat_map(|_| g.tick()).collect();
    assert!(list(&out, "ann")[0].iter().all(|(rank, _)| *rank != 20));
}

#[test]
fn a_spectator_compares_the_driver_with_the_record_they_chose() {
    let mut g = Game::with(&["ann", "bob"]);
    g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000]), record("y", &[10_000, 20_000, 30_000])]);
    let id = person("ann").id;
    let watch = Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching: Some(id) };
    g.input(watch);
    g.chat("ann", "/c off");
    g.drive("ann", &[10_000, 20_000, 31_000]);
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    let own = window(&g.chat("ann", "/c")).clone();
    assert_eq!((own.heading[1].as_str(), own.rows[0][1].text.as_str()), ("Last run", "10.00"));
    let watched = window(&g.chat("bob", "/c")).clone();
    assert_eq!((watched.heading[1].as_str(), watched.rows[0][1].text.as_str()), ("Current", "--"));
    g.input(Input::Answer { login: "bob".into(), answer: action::CLOSE });
    g.pass("ann", 0, 10_000);
    let line = |out: &[Action]| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Compare(l), .. } if to == "bob" => Some(l.reference.clone()),
            _ => None,
        })
    };
    // The next record is the one of the driver, whatever they compare with. They have none: the last.
    assert_eq!(line(&g.chat("bob", "/c next")).as_deref(), Some("RPG 2"));
    g.chat("ann", "/c rpg 1");
    let out = g.chat("bob", "/c next");
    assert_eq!(line(&out).as_deref(), Some("RPG 2"));
    assert!(said(&out, "Comparing with RPG 2"));
    g.chat("ann", "/c off");
    assert_eq!(line(&g.chat("bob", "/c 1")).as_deref(), Some("RPG 1"));
    assert_eq!(line(&g.pass("ann", 1, 21_000)).as_deref(), Some("RPG 1"));
    // Still there once Warden was relaunched.
    g.store.flush();
    g.session = Session::new(settings(), g.store.reader().unwrap());
    let bob = PlayerInfo { spectator: true, watching: Some(id), ..person("bob") };
    g.input(Input::Started { map: map(1), maps: vec![map(1)], players: vec![person("ann"), bob], ranking: vec![] });
    let out = g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000])]);
    assert_eq!(line(&out).as_deref(), Some("RPG 1"));
    // The game server does not always say whom they watch.
    g.session = Session::new(settings(), g.store.reader().unwrap());
    let bob = PlayerInfo { spectator: true, ..person("bob") };
    g.input(Input::Started { map: map(1), maps: vec![map(1)], players: vec![bob, person("ann")], ranking: vec![] });
    let out = g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000])]);
    assert_eq!(line(&out).as_deref(), Some("RPG 1"));
}

#[test]
fn spectators_see_the_last_gaps_of_the_run() {
    let mut g = Game::with(&["ann", "bob"]);
    g.remote(Remote::Rpg, vec![record("x", &[9_000, 19_000, 29_000])]);
    let shown = |out: &[Action], who: &str| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { to, view: View::Sectors(s), .. } if to == who => Some(Some(s.clone())),
            Action::Hide { to, slot: Slot::Sectors } if to == who => Some(None),
            _ => None,
        })
    };
    let id = person("ann").id;
    let watch = Input::Changed { login: "bob".into(), nickname: "bob".into(), spectator: true, watching: Some(id) };
    let before = shown(&g.input(watch), "bob").flatten().unwrap();
    assert_eq!((before.driver.as_str(), before.rows.len()), ("$0F0ann", 0));
    g.pass("ann", 0, 10_000);
    let out = g.pass("ann", 1, 19_500);
    let seen = shown(&out, "bob").flatten().unwrap();
    let rows: Vec<_> =
        seen.rows.iter().map(|r| (r.end.as_str(), r.time, r.gap.map(|g| (g.total, g.section)))).collect();
    assert_eq!(rows, [("2", 19_500, Some((500, -500))), ("1", 10_000, Some((1_000, 1_000)))]);
    assert_eq!(seen.reference.as_deref(), Some("RPG 1"));
    // Never for drivers: the last gap is beside their time.
    assert_eq!(shown(&out, "ann"), Some(None));
    let out = g.input(Input::Answer { login: "bob".into(), answer: action::SECTORS });
    assert_eq!(shown(&out, "bob"), Some(None));
    assert!(said(&out, "Gap History is off: /w gaps."));
    assert!(shown(&g.chat("bob", "/w gaps"), "bob").flatten().is_some());
    // Its name until 0.36.
    assert_eq!(shown(&g.chat("bob", "/w sectors"), "bob"), Some(None));
}

fn on_one_of_three() -> Settings {
    let open_servers = vec![("test".into(), None), ("mini".into(), None)];
    Settings { open_servers, plain_name: "Not in the game".into(), ..settings() }
}

/// The open server beside this one, and a private one that must never show.
fn crowds(drivers: usize, spectators: usize) -> Crowds {
    let crowd =
        |name: &str| Crowd { login: format!("{name}_login"), name: name.into(), drivers, spectators, places: 20 };
    ["mini", "private", "test"].map(|key| (key.to_owned(), crowd(key))).into()
}

/// The panel this player got last, `None` inside when it was taken away.
fn switch(out: &[Action], who: &str) -> Option<Option<warden::ui::Servers>> {
    out.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::Servers(s), .. } if to == who => Some(Some(s.clone())),
        Action::Hide { to, slot: Slot::Servers } if to == who => Some(None),
        _ => None,
    })
}

#[test]
fn the_other_server_is_a_click_away() {
    let mut g = Game::new(on_one_of_three());
    g.start(&["ann", "bob"]);
    let shown = switch(&g.input(Input::Others(crowds(2, 1))), "ann").flatten().unwrap();
    let rows: Vec<_> = shown.rows.iter().map(|r| (r.name.as_str(), r.login.as_str(), r.players, r.full)).collect();
    assert_eq!(rows, [("mini", "mini_login", 3, false)], "spectators count, private servers never show");
    let draw = |s: &warden::ui::Servers| warden::ui::theme("classic").draw(&View::Servers(s.clone()));
    assert!(draw(&shown).contains("manialink=\"tmtp://#join=mini_login\""));

    // Many arrivals are one change.
    assert_eq!(switch(&g.input(Input::Others(crowds(3, 1))), "ann"), None);
    assert_eq!(switch(&g.input(Input::Others(crowds(4, 1))), "ann"), None);
    let out: Vec<Action> = (0..5).flat_map(|_| g.tick()).collect();
    assert_eq!(switch(&out, "ann").flatten().unwrap().rows[0].players, 5);
    assert_eq!(out.iter().filter(|a| matches!(a, Action::Show { view: View::Servers(_), .. })).count(), 2);

    // Its new colours do not wait.
    let mut recoloured = crowds(4, 1);
    recoloured.get_mut("mini").unwrap().name = "$F00mini".into();
    assert_eq!(switch(&g.input(Input::Others(recoloured)), "ann").flatten().unwrap().rows[0].name, "$F00mini");

    // Nobody is led to a full server, nor to one that does not answer.
    g.now += 5;
    let full = switch(&g.input(Input::Others(crowds(20, 0))), "ann").flatten().unwrap();
    assert!(full.rows[0].full && !draw(&full).contains("tmtp"));
    g.now += 5;
    assert_eq!(switch(&g.input(Input::Others(Crowds::new())), "ann"), Some(None));
}

#[test]
fn a_run_is_not_lost_by_a_click_on_the_other_server() {
    let mut g = Game::new(on_one_of_three());
    g.start(&["ann", "bob"]);
    assert!(!switch(&g.input(Input::Others(crowds(1, 0))), "ann").flatten().unwrap().asks);
    let out = g.pass("ann", 0, 10_000);
    let asks = switch(&out, "ann").flatten().unwrap();
    assert!(asks.asks && switch(&out, "bob").is_none());
    assert!(!warden::ui::theme("classic").draw(&View::Servers(asks)).contains("tmtp"));
    assert_eq!(switch(&g.pass("ann", 1, 20_000), "ann"), None, "not at each checkpoint");
    let out = g.click("ann", action::JOIN.start);
    let link = window(&out).rows.iter().flatten().find_map(|c| c.url.clone());
    assert_eq!(link.as_deref(), Some("tmtp://#join=mini_login"));
    let page = warden::ui::theme("classic").draw(&View::Window(window(&out).clone()));
    assert!(page.contains("manialink=\"tmtp://#join=mini_login\""), "the game follows it, not a web browser");
    assert!(!switch(&g.input(Input::Finish { login: "ann".into(), time: 0 }), "ann").flatten().unwrap().asks);
}

#[test]
fn the_tiles_stand_below_the_server_switch() {
    use warden::ui::Edit;
    let mut g = Game::new(on_one_of_three());
    g.start(&["ann"]);
    let up = |out: &[Action]| place_of(out, Slot::Tiles).map(|p| p.up);
    assert_eq!(up(&g.chat("ann", "/w tiles")), Some(0), "no other server answers yet");
    let out = g.input(Input::Others(crowds(1, 0)));
    let below = up(&out).unwrap();
    assert!(below < 0 && place_of(&out, Slot::Clock).unwrap().up == below);
    // They are not sent again for a number that changes.
    g.now += 5;
    let out = g.input(Input::Others(crowds(2, 0)));
    assert!(switch(&out, "ann").flatten().is_some() && up(&out).is_none());
    assert_eq!(up(&g.click("ann", action::SERVERS)), Some(0));
    assert_eq!(up(&g.chat("ann", "/w switch")), Some(below));
    // They go where it goes, and keep the place they were given alone.
    g.click("ann", Edit::Open.action());
    g.click("ann", Edit::Pick(Panel::Servers).action());
    let out = g.click("ann", Edit::Drop(120).action());
    let servers = place_of(&out, Slot::Servers).unwrap();
    assert!(servers.up < 0 && up(&out) == Some(servers.up + below));
    assert_eq!(up(&g.click("ann", Edit::Reset.action())), Some(below));
    g.click("ann", Edit::Pick(Panel::Tiles).action());
    let moved = up(&g.click("ann", Edit::Drop(120).action())).unwrap();
    assert!(moved < below);
    g.click("ann", Edit::Done.action());
    assert_eq!(up(&g.click("ann", action::SERVERS)), None);
    // The server that is gone comes back.
    g.click("ann", Edit::Open.action());
    g.click("ann", Edit::Pick(Panel::Tiles).action());
    g.click("ann", Edit::Reset.action());
    g.click("ann", Edit::Done.action());
    g.chat("ann", "/w switch");
    g.now += 5;
    assert_eq!(up(&g.input(Input::Others(Crowds::new()))), Some(0));
    g.now += 5;
    assert_eq!(up(&g.input(Input::Others(crowds(1, 0)))), Some(below));
}

#[test]
fn the_server_switch_stays_closed() {
    let mut g = Game::new(on_one_of_three());
    g.start(&["ann"]);
    g.input(Input::Others(crowds(1, 0)));
    let out = g.click("ann", action::SERVERS);
    assert_eq!(switch(&out, "ann"), Some(None));
    assert!(said(&out, "Server switch is off: /w switch."));
    g.relaunch(on_one_of_three());
    g.start(&["ann"]);
    assert!(switch(&g.input(Input::Others(crowds(2, 0))), "ann").flatten().is_none());
    assert!(switch(&g.chat("ann", "/w switch"), "ann").flatten().is_some());

    // Without another server, there is nothing to choose.
    let rows = |out: &[Action]| window(out).rows.iter().flatten().any(|c| c.text == "Server switch");
    assert!(rows(&g.chat("ann", "/w")));
    assert!(!rows(&Game::with(&["ann"]).chat("ann", "/w")));
}

#[test]
fn only_an_open_server_tells_who_is_there() {
    let told = |settings: Settings| {
        let mut g = Game::new(settings);
        g.start(&["ann", "bob"]);
        g.input(changed("bob", true));
        let name = "$o$n$f00Big $wone".into();
        g.input(Input::Server(ServerDetails { name, login: "big".into(), max_players: 20, ..Default::default() }));
        let mut out = g.tick();
        out.extend(g.tick());
        out.into_iter().filter_map(|a| if let Action::TellOthers(c) = a { Some(c) } else { None }).collect::<Vec<_>>()
    };
    let crowd = |name: &str| Crowd { login: "big".into(), name: name.into(), drivers: 1, spectators: 1, places: 20 };
    assert_eq!(told(on_one_of_three()), [crowd("$o$n$F00Big one")], "once");
    let names = vec!["$0f0Big".to_owned()];
    assert_eq!(
        told(Settings { names, name_minutes: 15, ..on_one_of_three() }),
        [crowd("$0F0Big")],
        "never the old name"
    );
    assert_eq!(told(Settings { key: "private".into(), members_only: true, ..on_one_of_three() }), []);
}

#[test]
fn the_comment_follows_the_name_of_another_server() {
    let comment = "RPG maps\nShorter: $l[tmtp://#join=mini_login]{mini}$l$z".to_owned();
    let mut g = Game::new(Settings { comment: comment.clone(), ..on_one_of_three() });
    g.start(&["ann"]);
    let told = |out: &[Action]| -> Vec<String> {
        let comment = |a: &Action| match a {
            Action::Call(c) if c.method == "SetServerComment" => Some(c.params[0].str().to_owned()),
            _ => None,
        };
        out.iter().filter_map(comment).collect()
    };
    let named = |name: &str| {
        let mut all = crowds(1, 0);
        all.get_mut("mini").unwrap().name = name.into();
        Input::Others(all)
    };
    assert!(told(&g.tick()).is_empty(), "the other name is not known yet");
    g.input(named("$F00mini"));
    assert_eq!(told(&g.tick()), ["RPG maps\nShorter: $l[tmtp://#join=mini_login]$F00mini$l$z"]);
    // Neither a player who comes nor a server that stops is a new comment.
    g.input(Input::Others(crowds(5, 0)));
    g.input(named("$F00mini"));
    assert!(told(&g.tick()).is_empty());
    g.input(Input::Others(Crowds::new()));
    assert!(told(&g.tick()).is_empty());
    g.input(named("$0F0mini"));
    assert_eq!(told(&g.tick()).len(), 1);
    assert!(told(&g.tick()).is_empty());
    // The game server may have started again with its own.
    g.start(&["ann"]);
    assert_eq!(told(&g.tick()).len(), 1);

    let mut without = Game::new(on_one_of_three());
    without.start(&["ann"]);
    without.input(named("$F00mini"));
    assert!(told(&without.tick()).is_empty());
}

#[test]
fn the_game_server_delivers_the_chat_alone() {
    let chat = |out: &[Action]| calls(out).into_iter().filter(|c| c.starts_with("Chat")).collect::<Vec<_>>();
    let mut g = Game::new(settings());
    let start = g.start(&["ann", "bob"]);
    assert_eq!(chat(&start).iter().filter(|c| c.starts_with("ChatEnableManualRouting")).count(), 1);
    assert!(!g.session.chat_is_routed());
    assert!(chat(&g.chat("bob", "hello")).is_empty());
    assert!(said(&g.chat("ann", "/ignore bob"), "Unknown command"));
}

#[test]
fn a_cup_starts_from_the_window_and_ends_tracks_by_itself() {
    use warden::game::mode::Mode;
    let mut g = Game::with(&["ann", "boss"]);
    assert!(said(&g.chat("ann", "/mode"), "required admin rights"));
    let cup = g.chat("boss", "/mode cup");
    let row =
        |out: &[Action], name: &str| window(out).rows.iter().find(|r| !r.is_empty() && r[0].text == name).cloned();
    let before = row(&cup, "Winners").unwrap();
    assert_eq!(before[1].text, "3");
    let fewer = g.click("boss", before[2].action.unwrap());
    assert_eq!(row(&fewer, "Winners").unwrap()[1].text, "2");
    assert_eq!(row(&g.chat("boss", "/mode rounds"), "Winners"), None);
    assert!(row(&g.chat("boss", "/mode ta"), "Points to win").is_none());

    let out = g.chat("boss", "/mode cup now");
    let sent = calls(&out);
    for call in ["SetCupNbWinners", "SetCupPointsLimit", "SetCupRoundsPerChallenge", "SetGameMode", "ChallengeRestart"]
    {
        assert!(sent.iter().any(|c| c.starts_with(call)), "{call}: {sent:?}");
    }
    assert!(said(&out, "MasterAdmin boss sets game mode to Cup!"));
    let mode = |mode| Input::Server(ServerDetails { name: "Mine".into(), mode, ..Default::default() });
    g.input(Input::MapBegan(map(1)));
    g.input(mode(Mode::Cup));

    // The jukebox comes first, and Warden does not go back to the old track.
    g.chat("ann", "/juke 3");
    assert_eq!(calls(&g.input(Input::MapEnded)), ["ChooseNextChallenge Challenges/3.Challenge.Gbx"]);
    let out = g.input(Input::MapBegan(map(3)));
    assert!(!calls(&out).iter().any(|c| c.starts_with("NextChallenge")));
    g.input(mode(Mode::Cup));
    g.input(Input::Racing(true));
    assert!(calls(&g.chat("boss", "/er")).contains(&"ForceEndRound".into()));

    // The numbers are there for the next time.
    g.store.flush();
    assert_eq!(g.store.reader().unwrap().setting("test", "mode cup winners").as_deref(), Some("2"));
    let out = g.chat("boss", "/mode ta next");
    assert!(calls(&out).contains(&"SetTimeAttackLimit".into()) && said(&out, "Time Attack from the next track"));
    assert!(!calls(&out).iter().any(|c| c.starts_with("ChallengeRestart")));
}

#[test]
fn times_of_a_cup_are_not_sent() {
    use warden::game::mode::Mode;
    for (mode, sent) in [(Mode::TimeAttack, true), (Mode::Cup, false), (Mode::Rounds, false)] {
        let mut g = Game::new(Settings { send_rpg: true, rpg: true, ..settings() });
        g.start(&["ann"]);
        g.input(Input::Server(ServerDetails { mode, ..Default::default() }));
        g.input(Input::RemoteRecords {
            remote: Remote::Rpg,
            uid: map(1).uid,
            result: Ok(Some(RemoteRecords { records: vec![], stars: None, part: None })),
        });
        let out = g.drive("ann", &[3_000, 5_000, 9_000]);
        assert_eq!(out.iter().any(|a| matches!(a, Action::SendReplay { .. })), sent, "{mode:?}");
        assert!(said(&out, "Local"));
    }
}

#[test]
fn the_ranking_of_tmrpg_is_shown_once_it_was_read() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Mini), ..settings() });
    g.start(&["ann"]);
    assert!(said(&g.chat("ann", "/avg"), "No records on this server yet!"));
    let ranked = |login: &str, points, average, finished| {
        let (login, nickname) = (login.to_owned(), format!("$f00{login}"));
        Ranked { login, nickname, points, average, finished, medals: Some([finished / 2, 3, 6]) }
    };
    let players = vec![ranked("x", 9_000, 1.5, 300), ranked("ann", 5_162, 1.18, 101)];
    g.store.write(Write::Ranking { game: Ranking::Mini, players });
    g.store.flush();
    let line = "Mini RPG rank: 2/2  Score: 5162  Average: 1.18  Tracks: 101";
    assert!(said(&g.chat("ann", "/avg"), line));
    assert_eq!(
        texts(&g.chat("ann", "/top100")),
        ["1.|$F00x|9000|1.50|150|3|6|300", "$ffc2.|$F00ann|$ffc5162|$ffc1.18|$ffc50|$ffc3|$ffc6|$ffc101"]
    );
    let rows = texts(&g.chat("ann", "/stats ann"));
    assert_eq!(rows.last().unwrap(), "RPG points|5162 (rank 2)");
    g.input(Input::Left { login: "ann".into() });
    assert!(said(&g.input(Input::Joined(person("ann"))), line));
}

#[test]
fn only_records_with_a_replay_have_the_button() {
    let mut g = Game::new(Settings { tmx_replays: true, ..settings() });
    g.start(&["ann"]);
    let records = [("x", 28_000), ("y", 31_000), ("w", 31_000), ("z", 40_000)];
    g.remote(Remote::Rpg, records.map(|(login, time)| record(login, &[time])).to_vec());
    let buttons = |g: &mut Game| -> Vec<bool> {
        texts(&g.chat("ann", "/rpgrecs")).iter().map(|row| row.ends_with("|Replay")).collect()
    };
    assert_eq!(buttons(&mut g), [false; 4]);
    // The same time on TMX: of the only one with it, or of the one with that name.
    let replay = |id, time, driver: &str| TmxReplay { id, time, driver: driver.into() };
    let replays = vec![replay(1, 28_000, "Someone"), replay(2, 31_000, "W"), replay(3, 50_000, "z")];
    let track = Some(TmxTrack { id: 5, awards: 0, released: None });
    g.input(Input::Replays { uid: "uid1".into(), result: Ok(TmxMap { track, replays, older: vec![] }) });
    assert_eq!(buttons(&mut g), [true, false, true, false]);
    // Sent by Warden, and still known when the map comes back.
    let out = g.input(Input::RpgReplaySent { uid: "uid1".into(), login: "z".into(), time: 40_000 });
    let panel = out.iter().find_map(|a| match a {
        Action::Show { view: View::Records(p), .. } if p.panel == Panel::Rpg => Some(p.list.rows.clone()),
        _ => None,
    });
    let pages: Vec<_> = panel.unwrap().into_iter().map(|r| r.replay).collect();
    assert!(!pages[3].as_ref().unwrap().contains("_tmx") && pages[0].as_ref().unwrap().contains("_tmx"));
    assert_eq!(pages.iter().map(Option::is_some).collect::<Vec<_>>(), [true, false, true, true, false]);
    assert!(pages[3].as_ref().unwrap().contains("z_40000_tmrpg.Replay.Gbx"));
    g.store.flush();
    assert_eq!(g.store.reader().unwrap().site_replays("uid1"), [("z".to_owned(), 40_000)]);
}

#[test]
fn the_leaderboard_has_an_order_and_a_source() {
    let server = |key: &str, game| (key.to_owned(), game);
    let open_servers = vec![server("test", None), server("a", Some(Ranking::Rpg)), server("b", Some(Ranking::Mini))];
    let mut g = Game::new(Settings { open_servers, ..settings() });
    g.start(&["ann"]);
    let chosen = |out: &[Action]| -> Vec<String> {
        let window = window(out);
        window.tabs().map(|t| if t.selected { format!("[{}]", t.text) } else { t.text.clone() }).collect()
    };
    // Nothing of the site yet.
    assert_eq!(chosen(&g.chat("ann", "/lb")), ["[RPG]", "Local", "[Average]", "Top 3", "Tracks", "Cleared"]);

    let ranked = |login: &str, points, average, finished, medals| Ranked {
        login: login.into(),
        nickname: login.into(),
        points,
        average,
        finished,
        medals,
    };
    let rpg = vec![
        ranked("x", 900, 3.0, 90, Some([1, 9, 9])),
        ranked("ann", 500, 2.0, 40, Some([4, 0, 0])),
        ranked("y", 100, 1.0, 29, Some([0, 0, 0])),
    ];
    g.store.write(Write::Ranking { game: Ranking::Rpg, players: rpg });
    // Read by an older version, which did not keep the medals.
    g.store.write(Write::Ranking { game: Ranking::Mini, players: vec![ranked("z", 7, 5.0, 3, None)] });
    g.store.flush();
    // This server has no ranking of its own: it shows those of the others.
    let out = g.chat("ann", "/leaderboard");
    assert_eq!(chosen(&out), ["[RPG]", "Mini RPG", "Local", "[Points]", "Average", "Top 3", "Tracks", "Cleared"]);
    let ranks = |out: &[Action]| -> Vec<String> {
        let first = |row: &String| row.replace("$ffc", "").split('|').take(2).collect::<Vec<_>>().join("");
        texts(out).iter().map(first).collect()
    };
    assert_eq!(ranks(&out), ["1.x", "2.ann", "3.y"]);
    // A few good tracks are not enough.
    assert_eq!(ranks(&g.chat("ann", "/lb average")), ["1.ann", "2.x", "-y"]);
    assert_eq!(ranks(&g.chat("ann", "/topsums")), ["1.ann", "2.x"]);
    assert_eq!(ranks(&g.chat("ann", "/toprecs")), ["1.x", "2.ann", "3.y"]);

    // The medals are not there yet, and the tab tells when they come.
    let mini = g.chat("ann", "/topsums mini");
    assert_eq!(chosen(&mini), ["RPG", "[Mini RPG]", "Local", "Points", "Average", "[Top 3]", "Tracks", "Cleared"]);
    assert_eq!(texts(&mini), ["Top 3 available soon."]);
    g.store.write(Write::RankingAsked { game: Ranking::Mini, at: g.now - 3_600 });
    g.store.flush();
    let mini = g.chat("ann", "/topsums mini");
    assert_eq!(texts(&mini), ["Top 3 available in 23h 00min."]);
    assert_eq!(texts(&g.chat("ann", "/lb mini")), ["1.|z|7|5.00|-|-|-|3"]);

    // Without points here, but they are back with the ranking that has some.
    g.chat("ann", "/lb");
    let out = g.chat("ann", "/lb local points");
    assert_eq!(chosen(&out), ["RPG", "Mini RPG", "[Local]", "[Average]", "Top 3", "Tracks"]);
    let rpg = window(&out).tabs().next().unwrap().action;
    let out = g.click("ann", rpg);
    assert_eq!((chosen(&out)[3].as_str(), window(&out).back), ("[Points]", false));
    assert!(said(&g.chat("ann", "/lb nothing"), "Use /lb"));
}

/// On tmrpg.com, with the part of the site that has the track.
fn on_the_site(g: &mut Game, n: u32, part: Ranking, records: &[(&str, u32)]) {
    let records = records.iter().map(|(login, time)| ((*login).to_owned(), *time)).collect();
    g.store.write(Write::RpgRanks { uid: map(n).uid, records, part: Some(part) });
    g.store.write(Write::MapOnRpg { uid: map(n).uid, known: true });
}

#[test]
fn a_track_is_cleared_near_the_record_until_the_record_falls() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Rpg), ..settings() });
    g.start(&["ann"]);
    on_the_site(&mut g, 1, Ranking::Rpg, &[("x", 27_000), ("ann", 33_000)]);
    // 90 percent: up to 100 s for a record of 90 s.
    on_the_site(&mut g, 2, Ranking::Rpg, &[("x", 90_000), ("ann", 100_000), ("y", 100_010)]);
    on_the_site(&mut g, 3, Ranking::Rpg, &[("y", 50_000), ("x", 80_000)]);
    let clear = |out: &[Action]| {
        let times = out.iter().rev().find_map(|a| match a {
            Action::Show { view: View::Times(times), .. } => Some(times.clear),
            _ => None,
        });
        times.unwrap()
    };
    let cleared = |g: &mut Game| {
        g.store.flush();
        g.reads_again();
        texts(&g.chat("ann", "/lb cleared"))
    };
    assert_eq!(cleared(&mut g), ["1.|x|2/3|66%", "$ffc2.|$0F0ann|$ffc1/3|$ffc33%", "3.|y|1/3|33%"]);

    let out =
        g.remote(Remote::Rpg, vec![record("x", &[9_000, 18_000, 27_000]), record("ann", &[11_000, 22_000, 33_000])]);
    assert_eq!(clear(&out), Some((30_000, false)));
    let list = |g: &mut Game| {
        let out = g.chat("ann", "/list notcleared");
        (window(&out).title.clone(), texts(&out))
    };
    let (title, rows) = list(&mut g);
    assert_eq!(title, "Not cleared: 2 (1/3 cleared)");
    // Those almost there first.
    assert_eq!(rows, ["1|$F00Map 1|--|81.8%|33.00|30.00", "3|$F00Map 3|--|--|--|55.55"]);

    assert_eq!(clear(&g.drive("ann", &[10_000, 20_000, 30_000])), Some((30_000, true)));
    assert_eq!(list(&mut g).0, "Not cleared: 1 (2/3 cleared)");
    assert_eq!(cleared(&mut g)[..2], ["$ffc1.|$0F0ann|$ffc2/3|$ffc66%", "2.|x|2/3|66%"]);

    // Somebody drives a better record: it is there to clear again.
    let better = vec![record("y", &[8_000, 16_000, 24_000]), record("ann", &[10_000, 20_000, 30_000])];
    assert_eq!(clear(&g.remote(Remote::Rpg, better)), Some((26_660, false)));
    assert_eq!(list(&mut g).0, "Not cleared: 2 (1/3 cleared)");
    assert_eq!(cleared(&mut g)[0], "1.|y|2/3|66%");
}

#[test]
fn what_is_known_here_counts_until_the_times_of_the_site_are_read() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Rpg), ..settings() });
    let out = g.start(&["ann", "bob"]);
    let asked = |out: &[Action]| {
        let pages = out.iter().filter_map(|a| match a {
            Action::ReadPages { game, logins } => Some((*game, logins.join(" "))),
            _ => None,
        });
        pages.collect::<Vec<_>>()
    };
    assert!(asked(&out).is_empty());
    for n in 1..=3 {
        on_the_site(&mut g, n, Ranking::Rpg, &[("x", 27_000), ("ann", 28_000), ("bob", 29_000)]);
    }
    // The site has Bob's replay of the second one.
    g.store.write(Write::SiteReplay { uid: map(2).uid, login: "bob".into(), time: 30_000 });
    g.store.flush();
    let db = rusqlite::Connection::open(g._dir.path().join("w.db")).unwrap();
    db.execute("UPDATE rpg_ranks SET time = NULL", []).unwrap();
    db.execute("UPDATE maps SET listed_record = 27000 WHERE uid IN ('uid1', 'uid2')", []).unwrap();
    let title = |out: &[Action]| window(out).title.clone();
    assert_eq!(title(&g.chat("bob", "/list notcleared")), "Not cleared: 0 (1/3 cleared, 2 not loaded)");

    // Too slow, but the one on the site may be better.
    g.drive("ann", &[11_000, 22_000, 33_000]);
    g.store.flush();
    assert_eq!(title(&g.chat("ann", "/list notcleared")), "Not cleared: 0 (0/3 cleared, 3 not loaded)");
    g.drive("ann", &[10_000, 20_000, 30_000]);
    g.reads_again();
    assert_eq!(title(&g.chat("ann", "/list notcleared")), "Not cleared: 0 (1/3 cleared, 2 not loaded)");
    let board = g.chat("ann", "/lb cleared");
    assert_eq!(title(&board), "Leaderboard: RPG (0 of 3 tracks)");
    assert_eq!(texts(&board), ["1.|x|3/3|100%", "$ffc2.|$0F0ann|$ffc1/3|$ffc33%", "3.|$0F0bob|1/3|33%"]);

    // Her page says all. Her latest time is not there yet, and the record of the third fell.
    let times = [(1, 2, 40_000), (2, 2, 28_000), (3, 3, 29_000)];
    g.store.write(Write::Page {
        game: Ranking::Rpg,
        login: "ann".into(),
        at: 1,
        times: times.map(|(n, rank, time)| (map(n).uid, rank, time)).to_vec(),
        records: [(1, 27_000), (2, 27_000), (3, 20_000)].map(|(n, record)| (map(n).uid, record)).to_vec(),
    });
    g.store.flush();
    g.reads_again();
    assert_eq!(title(&g.chat("ann", "/list notcleared")), "Not cleared: 1 (2/3 cleared)");
    let board = g.chat("bob", "/lb cleared");
    // The numbers of the others are too low.
    assert_eq!(title(&board), "Leaderboard: RPG (players loaded: 1)");
    assert_eq!(texts(&board), ["1.|$0F0ann|2/3|66%"]);

    // The site has the last word, and then nobody is left out.
    for n in 1..=3 {
        on_the_site(&mut g, n, Ranking::Rpg, &[("x", 20_000), ("ann", 21_000), ("bob", 29_000)]);
    }
    g.reads_again();
    let board = g.chat("bob", "/lb cleared");
    assert_eq!(title(&board), "Leaderboard: RPG");
    assert_eq!(texts(&board), ["1.|$0F0ann|3/3|100%", "2.|x|3/3|100%"]);
    assert_eq!(title(&g.chat("bob", "/list notcleared")), "Not cleared: 3 (0/3 cleared)");

    // For those who are here with each track, and for those who come.
    let out = g.remote(Remote::Rpg, vec![record("x", &[9_000, 18_000, 20_000])]);
    assert_eq!(asked(&out).len(), 2);
    g.input(Input::Joined(person("boss")));
    g.chat("boss", "/link bob ann");
    g.input(Input::Left { login: "bob".into() });
    assert_eq!(asked(&g.input(Input::Joined(person("bob")))), [(Ranking::Rpg, "ann bob".to_owned())]);
}

#[test]
fn a_new_time_does_not_pass_for_a_reading_of_the_site() {
    let mut g = Game::with(&["ann"]);
    let old = vec![record("x", &[9_000, 18_000, 27_000]), record("ann", &[11_000, 22_000, 33_000])];
    g.remote(Remote::Rpg, old);
    // Read again since, for another server.
    on_the_site(&mut g, 1, Ranking::Rpg, &[("x", 27_000), ("y", 29_000), ("z", 31_000), ("ann", 33_000)]);
    g.store.flush();
    let db = rusqlite::Connection::open(g._dir.path().join("w.db")).unwrap();
    db.execute("UPDATE maps SET ranks_at = 100 WHERE uid = 'uid1'", []).unwrap();
    let stored = |g: &Game| {
        g.store.flush();
        let mut list = db.prepare("SELECT login, rank, time FROM rpg_ranks ORDER BY rank").unwrap();
        let rows = list.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        rows.map(Result::unwrap).collect::<Vec<(String, u32, u32)>>()
    };
    let rows = |all: [(&str, u32, u32); 4]| all.map(|(login, rank, time)| (login.to_owned(), rank, time));

    g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(stored(&g), rows([("x", 1, 27_000), ("y", 2, 29_000), ("ann", 3, 30_000), ("z", 4, 31_000)]));
    g.drive("ann", &[8_000, 16_000, 26_000]);
    assert_eq!(stored(&g), rows([("ann", 1, 26_000), ("x", 2, 27_000), ("y", 3, 29_000), ("z", 4, 31_000)]));
    // Records made elsewhere before that are still to be read.
    let read_at = db.query_row("SELECT ranks_at FROM maps WHERE uid = 'uid1'", [], |r| r.get::<_, i64>(0));
    assert_eq!(read_at, Ok(100));
}

#[test]
fn a_track_cleared_by_two_accounts_of_a_player_counts_once() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Rpg), ..settings() });
    g.start(&["boss", "ann2", "ann"]);
    // Both accounts cleared the first, one only the second, and none the third.
    on_the_site(&mut g, 1, Ranking::Rpg, &[("x", 27_000), ("ann2", 28_000), ("ann", 29_000)]);
    on_the_site(&mut g, 2, Ranking::Rpg, &[("x", 90_000), ("ann2", 95_000), ("ann", 130_000)]);
    on_the_site(&mut g, 3, Ranking::Rpg, &[("x", 50_000), ("ann", 80_000), ("ann2", 90_000)]);
    g.chat("boss", "/link ann2 ann");
    g.reads_again();
    for login in ["ann", "ann2"] {
        assert_eq!(texts(&g.chat(login, "/lb cleared")), ["1.|x|3/3|100%", "$ffc2.|$0F0ann|$ffc2/3|$ffc66%"]);
        let out = g.chat(login, "/list notcleared");
        assert_eq!(window(&out).title, "Not cleared: 1 (2/3 cleared)");
        assert_eq!(texts(&out), ["3|$F00Map 3|--|62.5%|1:20.00|55.55"]);
    }
}

#[test]
fn each_part_of_the_site_has_its_own_percentage() {
    let server = |key: &str, game| (key.to_owned(), Some(game));
    let open_servers = vec![server("a", Ranking::Rpg), server("b", Ranking::Mini)];
    let mut g = Game::new(Settings { open_servers, ..settings() });
    g.start(&["ann"]);
    let ranked = |login: &str| Ranked {
        login: login.into(),
        nickname: login.into(),
        points: 9,
        average: 1.0,
        finished: 1,
        medals: None,
    };
    for game in [Ranking::Rpg, Ranking::Mini] {
        g.store.write(Write::Ranking { game, players: vec![ranked("x")] });
    }
    on_the_site(&mut g, 1, Ranking::Mini, &[("x", 97_000), ("ann", 100_010)]);
    on_the_site(&mut g, 2, Ranking::Rpg, &[("x", 90_000), ("ann", 100_000)]);
    // Read before the times were kept: only the first place is sure.
    let old = Write::RpgRanks {
        uid: map(3).uid,
        records: vec![("x".into(), 0), ("ann".into(), 0)],
        part: Some(Ranking::Rpg),
    };
    g.store.write(old);
    g.store.write(Write::MapOnRpg { uid: map(3).uid, known: true });
    g.store.flush();
    let db = rusqlite::Connection::open(g._dir.path().join("w.db")).unwrap();
    db.execute("UPDATE rpg_ranks SET time = NULL WHERE time = 0", []).unwrap();
    g.reads_again();
    let mini = g.chat("ann", "/lb mini cleared");
    assert_eq!(
        (window(&mini).title.as_str(), texts(&mini)),
        ("Leaderboard: Mini RPG", vec!["1.|x|1/1|100%".to_owned()])
    );
    let rpg = g.chat("ann", "/lb cleared");
    assert_eq!(window(&rpg).title, "Leaderboard: RPG (1 of 2 tracks)");
    assert_eq!(texts(&rpg), ["1.|x|2/2|100%", "$ffc2.|$0F0ann|$ffc1/2|$ffc50%"]);
    let list = g.chat("ann", "/list notcleared");
    assert_eq!(window(&list).title, "Not cleared: 1 (1/3 cleared, 1 not loaded)");
    // The times of the server alone say nothing.
    assert!(!window(&g.chat("ann", "/lb local cleared")).tabs().any(|t| t.text == "Cleared"));
}

#[test]
fn the_top_3_counts_first_places_then_second_then_third() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Rpg), ..settings() });
    g.start(&["ann"]);
    let medals = [("a", [2, 0, 9]), ("b", [1, 9, 9]), ("c", [2, 1, 0]), ("d", [2, 0, 10]), ("e", [0, 0, 0])];
    let ranked = |(login, medals): (&str, [i64; 3])| Ranked {
        login: login.into(),
        nickname: login.into(),
        points: 100,
        average: 2.0,
        finished: 50,
        medals: Some(medals),
    };
    g.store.write(Write::Ranking { game: Ranking::Rpg, players: medals.into_iter().map(ranked).collect() });
    // The same way with the ranks of the server.
    for (n, order) in [(1, ["y", "x", "z"]), (2, ["x", "z", "y"]), (3, ["w", "y", "z"])] {
        for (login, time) in order.into_iter().zip([30_000, 31_000, 32_000]) {
            let (server, uid, login) = ("test".into(), map(n).uid, login.into());
            g.store.write(Write::Run { server, uid, login, time, checkpoints: vec![time], at: g.now });
        }
    }
    g.store.flush();
    let shown = texts(&g.chat("ann", "/topsums"));
    assert_eq!(
        shown,
        ["1.|c|100|2.00|2|1|0|50", "2.|d|100|2.00|2|0|10|50", "3.|a|100|2.00|2|0|9|50", "4.|b|100|2.00|1|9|9|50"]
    );
    let local = texts(&g.chat("ann", "/topsums local"));
    let local: Vec<&str> = local.iter().map(|row| row.split_once('|').unwrap().1).collect();
    assert_eq!(local, ["y|2.0|1|1|1|3", "x|1.5|1|1|0|2", "w|1.0|1|0|0|1", "z|2.7|0|1|2|3"]);
}

#[test]
fn a_new_record_moves_the_averages_of_tmrpg() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Rpg), ..settings() });
    g.start(&["ann"]);
    let ranked = |login: &str, average, finished| Ranked {
        login: login.into(),
        nickname: login.into(),
        points: 100,
        average,
        finished,
        medals: Some([2, 1, 0]),
    };
    let players = vec![ranked("x", 2.0, 4), ranked("ann", 4.0, 9), ranked("y", 3.0, 2), ranked("z", 5.0, 1)];
    g.store.write(Write::Ranking { game: Ranking::Rpg, players });
    let records = ["x", "y", "z"].iter().zip([28_000, 31_000, 40_000]);
    g.remote(Remote::Rpg, records.map(|(login, time)| record(login, &[time])).collect());
    let averages = |g: &Game| -> Vec<(f64, i64)> {
        g.store.flush();
        let reader = g.store.reader().unwrap();
        reader.ranking(Ranking::Rpg).iter().map(|p| ((p.average * 100.0).round() / 100.0, p.finished)).collect()
    };
    // Third on a track that was not finished yet: (4 x 9 + 3) / 10, and the fourth loses a place.
    g.drive("ann", &[10_000, 20_000, 35_000]);
    assert_eq!(averages(&g), [(2.0, 4), (3.9, 10), (3.0, 2), (6.0, 1)]);
    // From third to second.
    g.input(Input::Finish { login: "ann".into(), time: 0 });
    g.drive("ann", &[10_000, 20_000, 30_000]);
    assert_eq!(averages(&g), [(2.0, 4), (3.8, 10), (3.5, 2), (6.0, 1)]);
    // Ann won a second place, y went from second to third, and z lost a third it did not have.
    let medals: Vec<_> = g.store.reader().unwrap().ranking(Ranking::Rpg).iter().map(|p| p.medals.unwrap()).collect();
    assert_eq!(medals, [[2, 1, 0], [2, 2, 0], [2, 0, 1], [2, 1, 0]]);
}

#[test]
fn averages_only_count_the_tracks_a_player_finished() {
    let mut g = Game::with(&["ann", "bob"]);
    assert!(said(&g.chat("ann", "/avg"), "No records on this server yet!"));
    for (n, logins) in [(1, vec!["ann", "bob"]), (2, vec!["x", "bob", "ann"]), (3, vec!["bob", "x", "y", "ann"])] {
        let records = logins.into_iter().map(|l| (l.to_owned(), 0)).collect();
        g.store.write(Write::RpgRanks { uid: map(n).uid, records, part: None });
    }
    g.store.flush();
    g.reads_again();
    // The site has more players than those who came here.
    let out = g.chat("ann", "/top100");
    assert_eq!(
        texts(&out),
        [
            "1.|$0F0bob|1.7|1|2|0|3",
            "$ffc2.|$0F0ann|$ffc2.7|$ffc1|$ffc0|$ffc1|$ffc3",
            "-|x|1.5|1|1|0|2",
            "-|y|3.0|0|0|1|1"
        ]
    );
    assert_eq!(window(&out).title, "Leaderboard: RPG (3 of 3 tracks)");
    assert_eq!(
        texts(&g.chat("ann", "/topsums rpg")),
        [
            "1.|$0F0bob|1.7|1|2|0|3",
            "2.|x|1.5|1|1|0|2",
            "$ffc3.|$0F0ann|$ffc2.7|$ffc1|$ffc0|$ffc1|$ffc3",
            "4.|y|3.0|0|0|1|1"
        ]
    );
    assert_eq!(texts(&g.chat("ann", "/toprecs rpg")).len(), 4);
    assert!(said(&g.chat("ann", "/avg"), "RPG rank: 2/2  Average: 2.7  Tracks: 3"));
    assert!(said(&g.chat("ann", "/avg bob"), "bob  RPG rank: 1/2  Average: 1.7"));

    // One good track is not enough for a rank.
    let records = ["x", "y", "ann"].map(|l| (l.to_owned(), 0)).into();
    g.store.write(Write::RpgRanks { uid: map(3).uid, records, part: None });
    g.store.flush();
    g.reads_again();
    let rows = texts(&g.chat("ann", "/top100"));
    assert_eq!(
        (&*rows[0], rows.contains(&"-|$0F0bob|2.0|0|2|0|2".into())),
        ("$ffc1.|$0F0ann|$ffc2.3|$ffc1|$ffc0|$ffc2|$ffc3", true)
    );
    assert!(said(&g.chat("bob", "/avg"), "RPG rank: None  Average: 2.0  Tracks: 2"));

    g.input(Input::Left { login: "ann".into() });
    let out = g.input(Input::Joined(person("ann")));
    assert!(said(&out, "Player: ann joined") && said(&out, "ann  RPG rank: 1/1  Average: 2.3  Tracks: 3"));
}

#[test]
fn the_welcome_comes_back_until_the_player_uses_a_command() {
    let mut g = Game::with(&["ann"]);
    g.input(Input::Server(ServerDetails { name: "$f00Warden RPG".into(), ..Default::default() }));
    let visit = |g: &mut Game| {
        g.store.flush();
        g.input(Input::Left { login: "eve".into() });
        g.input(Input::Joined(person("eve")))
    };
    let out = visit(&mut g);
    assert_eq!(window(&out).title, "Welcome to Warden RPG!");
    assert!(said(&g.chat("eve", "/nothing"), "Unknown command!"));
    g.chat("eve", "hello");
    let out = visit(&mut g);
    // A click on it counts as the command.
    let list = button(&out, "/list");
    assert!(window(&g.click("eve", list)).title.starts_with("Tracks"));
    assert!(window_after(&visit(&mut g), "eve").is_none());
    assert_eq!(window(&g.chat("eve", "/welcome")).title, "Welcome to Warden RPG!");
    // From the menu of Warden too.
    let menu = g.chat("ann", "/w");
    let out = g.input(Input::Answer { login: "ann".into(), answer: button(&menu, "Welcome message") });
    assert_eq!(window(&out).title, window(&g.chat("ann", "/welcome")).title);
}

#[test]
fn a_track_ends_unless_a_vote_extends_it() {
    let mut g = Game::new(Settings { time_limit: 180, extension: 60, ..settings() });
    g.start(&["ann"]);
    g.input(Input::Racing(true));
    g.wait(2 * 3600);
    assert!(!said(&g.wait(2_999), "ends in"));
    let out = g.wait(1);
    assert!(said(&out, "This track ends in 10 minutes. /extend to stay longer."));
    // Alone, the vote passes at once.
    assert!(said(&g.chat("ann", "/extend"), "This track will last 1 hour longer."));
    assert!(!said(&g.wait(600), "ends in"));
    // As often as they want, also after the 4 hours of the game server.
    g.wait(3_000);
    for _ in 0..3 {
        assert!(said(&g.chat("ann", "/extend"), "1 hour longer"));
        g.wait(100);
    }
    let out = g.wait(3 * 3600 - 301);
    assert!(!said(&out, "track") && !changes(&out));
    assert!(said(&g.wait(1), "ends in 10 minutes"));
    // The time goes on when the game server starts the race again by itself.
    g.input(Input::MapEnded);
    g.arrive(1);
    assert!(said(&g.wait(540), "ends in 1 minute"));
    assert_eq!(calls(&g.wait(60)), ["NextChallenge"]);
}

fn time_left(out: &[Action], login: &str) -> Option<(String, &'static str)> {
    out.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::TimeLeft(t), .. } if to == login => Some((t.text.clone(), t.colour)),
        _ => None,
    })
}

#[test]
fn the_time_left_is_on_the_screen() {
    let shown = |text: &str, colour| Some((text.to_owned(), colour));
    let mut g = Game::new(Settings { time_limit: 60, extension: 60, ..settings() });
    let out = g.start(&["ann", "bob"]);
    assert_eq!(time_left(&out, "ann"), shown("01:00:00", "fff"));
    g.input(Input::Racing(true));
    let out = g.wait(1);
    assert_eq!(time_left(&out, "ann"), shown("59:59", "fff"));
    let out = g.wait(1);
    assert_eq!(out.len(), 2, "nothing else each second: {out:?}");
    assert_eq!(time_left(&g.wait(3_600 - 2 - 299), "bob"), shown("04:59", "ff4"));
    assert_eq!(time_left(&g.wait(240), "bob"), shown("00:59", "f44"));
    // Bob did nothing for a long time: he has no say.
    assert_eq!(time_left(&g.chat("ann", "/extend"), "bob"), shown("01:00:59", "fff"));
    // After a relaunch, and for those who arrive.
    g.store.flush();
    let limited = Settings { time_limit: 60, extension: 60, ..settings() };
    g.session = Session::new(limited, g.store.reader().unwrap());
    assert_eq!(time_left(&g.start(&["ann"]), "ann"), shown("01:00:59", "fff"));
    assert_eq!(time_left(&g.input(Input::Joined(person("eve"))), "eve"), shown("01:00:59", "fff"));
    // Not on the scoreboard, and back with the race.
    let ended = g.input(Input::MapEnded);
    assert!(ended.contains(&Action::Hide { to: "ann".into(), slot: Slot::TimeLeft }));
    assert_eq!(time_left(&g.arrive(1), "ann"), shown("01:00:59", "fff"));
}

/// How much lower than usual the local records are.
fn lower(out: &[Action]) -> Option<i32> {
    out.iter().rev().find_map(|a| match a {
        Action::Show { place, view: View::Records(r), .. } if r.panel == Panel::Local => Some(-place.up),
        _ => None,
    })
}

#[test]
fn the_time_left_is_changed_in_the_game() {
    let mut g = Game::with(&["ann", "boss"]);
    g.input(Input::Racing(true));
    g.drive("ann", &[9_000, 20_000, 30_000]);
    // Nothing without a limit, not even in the list of panels.
    let editor = |out: &[Action]| {
        out.iter().find_map(|a| match a {
            Action::Show { view: View::Editor(e), .. } => Some(e.panels.iter().any(|(p, _)| *p == Panel::TimeLeft)),
            _ => None,
        })
    };
    let out = g.chat("ann", "/w edit");
    assert_eq!((editor(&out), lower(&out)), (Some(false), Some(0)));
    g.chat("ann", "/w edit");
    assert!(said(&g.chat("boss", "/timeleft"), "This track has no time limit!"));
    assert!(!said(&g.chat("ann", "/timeleft 5"), "sets the time left"));
    assert!(said(&g.chat("boss", "/timeleft soon"), "You must include a time, like 45, 1h30 or 90s!"));
    let out = g.chat("boss", "/timeleft 1h30");
    assert!(said(&out, "MasterAdmin boss sets the time left to 1 hour 30 minutes."));
    assert_eq!(time_left(&out, "ann").unwrap().0, "01:30:00");
    // The lists make room for it.
    assert_eq!(lower(&out), Some(48));
    assert!(said(&g.chat("boss", "/timeleft"), "Time left: 01:30:00."));
    assert!(said(&g.chat("ann", "/extend"), "is requesting to extend this track"));
    g.chat("boss", "/cancel");
    // A moderator may, also after a relaunch.
    g.chat("boss", "/admin mod ann");
    g.store.flush();
    g.session = Session::new(settings(), g.store.reader().unwrap());
    assert_eq!(time_left(&g.start(&["ann"]), "ann").unwrap().0, "01:30:00");
    assert!(said(&g.chat("ann", "/timeleft 90s"), "Moderator ann sets the time left to 1 minute 30 seconds."));
    assert!(said(&g.wait(30), "This track ends in 1 minute."));
    assert_eq!(calls(&g.wait(60)), ["NextChallenge"]);
    // Only this track.
    g.input(Input::MapEnded);
    let out = g.arrive(2);
    assert_eq!(time_left(&out, "ann"), None);
    assert_eq!(lower(&out).unwrap_or(0), 0);
}

#[test]
fn a_server_without_a_track_of_the_week_says_so() {
    let mut g = Game::with(&["boss"]);
    for line in ["/thisweek off", "/nextweek auto", "/week"] {
        assert!(said(&g.chat("boss", line), "This server has no track of the week!"), "{line}");
    }
}

/// Whether Warden acts on the track.
fn changes(out: &[Action]) -> bool {
    calls(out).iter().any(|c| c.contains("Challenge"))
}

#[test]
fn nothing_happens_after_4_hours_with_somebody() {
    let mut g = Game::with(&["ann"]);
    g.input(Input::Racing(true));
    let out = g.wait(4 * 3600 - 600);
    assert!(!said(&out, "track") && !changes(&out));
    for _ in 0..3 {
        let out = g.wait(600);
        assert!(!said(&out, "track") && !changes(&out));
    }
    // Only spectators are left: nobody loses a run.
    g.input(changed("ann", true));
    assert_eq!(calls(&g.wait(1)), ["ChallengeRestart"]);
}

#[test]
fn only_one_vote_goes_on_at_a_time() {
    let mut g = Game::new(Settings { time_limit: 60, extension: 30, ..settings() });
    g.start(&["ann", "bob"]);
    g.input(Input::Racing(true));
    for login in ["ann", "bob"] {
        g.pass(login, 0, 1_000);
    }
    g.wait(3_590);
    assert!(said(&g.chat("ann", "/extend"), "is requesting to extend this track"));
    assert!(said(&g.chat("bob", "/skip"), "There is already another vote!"));
    // The track waits for the end of the vote.
    assert!(calls(&g.wait(20)).is_empty());
    assert!(said(&g.chat("bob", "/extend"), "30 minutes longer"));
    assert!(calls(&g.wait(60)).is_empty());
}

#[test]
fn a_track_can_be_extended_at_any_time() {
    let mut g = Game::new(Settings { time_limit: 180, extension: 60, ..settings() });
    g.start(&["ann", "bob", "boss"]);
    g.input(Input::Racing(true));
    for login in ["ann", "bob"] {
        g.pass(login, 0, 1_000);
    }
    for login in ["bob", "boss"] {
        g.input(Input::Changed { login: login.into(), nickname: login.into(), spectator: true, watching: None });
    }
    // Those with a rank need no vote, also while they watch.
    let out = g.chat("boss", "/extend");
    assert!(said(&out, "MasterAdmin boss extends this track by 1 hour."), "{:?}", chat(&out));
    g.chat("boss", "/admin friend bob");
    assert!(said(&g.chat("bob", "/extends"), "Friend bob extends this track by 1 hour."));
    // Other spectators ask those who drive.
    g.chat("boss", "/admin unfriend bob");
    let out = g.chat("bob", "/extend");
    assert!(said(&out, "bob is requesting to extend this track") && !said(&out, "longer"), "{:?}", chat(&out));
    assert!(said(&g.chat("ann", "/y"), "This track will last 1 hour longer."));
    assert!(said(&g.chat("bob", "/skip"), "Spectators not allowed"));
    // Six hours in all, whatever the relaunch.
    g.store.flush();
    let limited = Settings { time_limit: 180, extension: 60, ..settings() };
    g.session = Session::new(limited, g.store.reader().unwrap());
    g.start(&["ann"]);
    assert!(texts(&g.chat("ann", "/map")).iter().any(|t| t.contains("6h 00min") || t.contains("5h 59min")));
}

#[test]
fn the_time_limit_is_changed_in_the_game() {
    let mut g = Game::with(&["ann", "boss"]);
    g.input(Input::Racing(true));
    assert!(!said(&g.chat("ann", "/timelimit 60"), "sets the time limit"));
    assert!(said(&g.chat("boss", "/timelimit x"), "You must include a number of minutes"));
    assert!(said(&g.chat("boss", "/timelimit 60 90"), "MasterAdmin boss sets the time limit to 1 hour."));
    assert!(said(&g.wait(3_000), "ends in 10 minutes"));
    g.store.flush();
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.start(&["boss"]);
    assert!(said(&g.chat("boss", "/extend"), "by 90 minutes."));
    assert!(said(&g.chat("boss", "/timelimit 0"), "removes the time limit."));
    assert!(!calls(&g.wait(4 * 3600)).contains(&"NextChallenge".into()));
}

#[test]
fn a_relaunch_does_not_change_the_end_of_a_track() {
    let limited = Settings { time_limit: 60, extension: 30, ..settings() };
    let mut g = Game::new(limited.clone());
    g.start(&["ann"]);
    g.input(Input::Racing(true));
    g.wait(2_000);
    g.chat("ann", "/extend");
    g.store.flush();
    g.session = Session::new(limited, g.store.reader().unwrap());
    g.start(&["ann"]);
    assert!(said(&g.wait(2_800), "ends in 10 minutes"));
}

#[test]
fn the_time_a_track_was_played_goes_on_after_a_relaunch() {
    let played = |g: &mut Game, time: &str| {
        let out = g.chat("ann", "/playtime");
        assert!(said(&out, &format!("has been played for {time}.")), "{time}: {:?}", chat(&out));
    };
    let mut g = Game::with(&["ann"]);
    g.input(Input::Racing(true));
    g.now += 8_000;
    played(&mut g, "02:13:20");
    let relaunch = |g: &mut Game| {
        g.store.flush();
        g.relaunch(settings());
        g.now += 60;
        g.start(&["ann"]);
    };
    relaunch(&mut g);
    played(&mut g, "02:14:20");
    let live = g.tick().into_iter().find_map(|a| match a {
        Action::Save(Write::Live { live, .. }) => Some(live.map_since),
        _ => None,
    });
    assert_eq!(live, Some(g.now - 8_061));
    // Restarted on purpose.
    g.input(Input::Joined(person("boss")));
    g.chat("boss", "/restart");
    g.input(Input::MapBegan(map(1)));
    g.input(Input::Racing(true));
    g.now += 100;
    played(&mut g, "01:40");
    // Another track came while Warden was away.
    g.store.write(Write::Setting { server: "test".into(), name: "track began".into(), value: "5 uid9".into() });
    relaunch(&mut g);
    played(&mut g, "00:00");
}

#[test]
fn words_a_command_does_not_know_are_errors() {
    let mut g = Game::with(&["ann", "boss"]);
    for line in ["/w styme classic", "/w gap line", "/karma x", "/top100 x", "/w style nothing"] {
        assert!(said(&g.chat("ann", line), "Use /"), "{line}");
    }
    assert!(said(&g.chat("boss", "/mode nothing"), "Use /mode"));
}

#[test]
fn points_of_rounds_are_written_by_hand() {
    let mut g = Game::with(&["boss"]);
    let out = g.chat("boss", "/mode rounds points write");
    assert!(window(&out).title.contains("Points per round"));
    let out = g.chat("boss", "/ 12 9 7,5 3 1");
    assert!(texts(&out).iter().any(|t| t.contains("12, 9, 7, 5, 3, 1")), "{:?}", texts(&out));
    assert!(texts(&g.chat("boss", "/mode rounds limit 85")).iter().any(|t| t.contains("85")));
    assert!(texts(&g.chat("boss", "/mode rounds limit +")).iter().any(|t| t.contains("100")));
    // The lists are still there, and so is what was written.
    assert!(texts(&g.chat("boss", "/mode rounds points -")).iter().any(|t| t.contains("25, 20, 16")));
    assert!(texts(&g.chat("boss", "/mode rounds points +")).iter().any(|t| t.contains("12, 9, 7")));
    assert!(said(&g.chat("boss", "/mode rounds points a b"), "must be like"));
    let points = Action::Call(Call::new(
        "SetRoundCustomPoints",
        vec![Value::Array([12, 9, 7, 5, 3, 1].map(Value::Int).to_vec()), true.into()],
    ));
    assert!(g.chat("boss", "/mode rounds next").contains(&points));
}

#[test]
fn a_player_has_statistics_for_each_open_server() {
    let mut g = Game::new(Settings {
        open_servers: vec![("test".into(), Some(Ranking::Rpg)), ("mini".into(), Some(Ranking::Mini))],
        ..settings()
    });
    g.start(&["ann"]);
    g.store.write(Write::ServerMaps { server: "mini".into(), uids: vec!["uid2".into()] });
    let (login, nickname) = ("ann".to_owned(), "ann".to_owned());
    let players = vec![Ranked { login, nickname, points: 40_120, average: 3.1, finished: 390, medals: None }];
    g.store.write(Write::Ranking { game: Ranking::Rpg, players });
    g.drive("ann", &[9_000, 20_000, 30_000]);
    g.store.flush();
    let out = texts(&g.chat("ann", "/stats ann"));
    assert!(out.iter().any(|row| row.starts_with("|$ff0") && row.contains("$ff0All")), "{out:?}");
    assert!(out.iter().any(|row| row.starts_with("Local records|1|0|1")), "{out:?}");
    assert!(out.last().unwrap().starts_with("RPG points|40120 (rank 1)|-|-"), "{out:?}");
}

#[test]
fn ideal_times_have_a_ranking() {
    let mut g = Game::with(&["ann"]);
    g.remote(Remote::Rpg, vec![]);
    g.drive("ann", &[9_000, 20_000, 30_000]);
    g.input(Input::Joined(person("bob")));
    g.drive("bob", &[10_000, 19_000, 31_000]);
    // Slower, but not in the first section.
    g.drive("bob", &[8_000, 20_000, 32_000]);
    let out = g.chat("ann", "/secrecs");
    let out = g.click("ann", button(&out, "Ideal time"));
    assert!(window(&out).title.starts_with("Ideal Times"));
    assert_eq!(texts(&out), ["1.|$0F0bob|bob|29.00||$f76+2.00", "$ffc2.|$0F0ann|$ffcann|$ffc30.00|$f76+1.00|$6bf0.00"]);
}

fn from_dashboard(g: &mut Game, by: &str, command: &str) -> (Vec<Action>, Option<Reply>) {
    let out = g.input(Input::Dashboard { id: 7, by: by.into(), command: command.into() });
    let reply = out.iter().find_map(|a| match a {
        Action::Reply { id: 7, reply } => Some(reply.clone()),
        _ => None,
    });
    (out, reply)
}

#[test]
fn the_dashboard_acts_for_a_master_admin_who_is_away() {
    let mut g = Game::new(Settings { activity_days: 30, ..settings() });
    g.start(&["ann", "bob"]);
    let ask = |g: &mut Game, command: &str| {
        let (out, reply) = from_dashboard(g, "boss", command);
        (out, reply.unwrap())
    };
    let (out, reply) = ask(&mut g, "kick bob being rude");
    assert!(calls(&out)[0].starts_with("Kick bob") && said(&out, "MasterAdmin boss kicked bob!"));
    assert_eq!((reply.ok, &reply.text[..]), (true, &["MasterAdmin boss kicked bob!".to_owned()][..]));
    assert!(ask(&mut g, "warn ann").1.ok);
    assert!(ask(&mut g, "mute ann").1.ok);
    // Nothing happens twice, and it says so.
    assert!(!ask(&mut g, "mute ann").1.ok);
    assert!(ask(&mut g, "unmute ann").1.ok);
    // Somebody who is away.
    for command in ["ban ann 24 rude", "unban ann", "friend ann", "mod ann", "unmod ann"] {
        assert!(ask(&mut g, command).1.ok, "{command}");
    }
    assert!(ask(&mut g, "juke uid:uid2").1.ok);
    assert!(!ask(&mut g, "juke uid:uid2").1.ok);
    assert!(ask(&mut g, "drop uid:uid2").1.ok);
    assert!(!ask(&mut g, "drop uid:uid2").1.ok);
    assert!(calls(&ask(&mut g, "next confirm").0).iter().any(|c| c.starts_with("NextChallenge")));

    // A question comes back instead of a window, and nothing is done yet.
    let (out, reply) = ask(&mut g, "remove uid:uid3");
    assert!(calls(&out).is_empty() && !reply.ok);
    let question = reply.confirm.unwrap();
    assert_eq!(question.yes, "Remove");
    assert!(ask(&mut g, &question.command).1.ok);
    g.input(Input::MapBegan(map(1)));
    g.input(Input::Racing(true));
    g.input(Input::MapList(vec![map(1), map(2), map(3)]));
    let question = ask(&mut g, "shuffle").1.confirm.unwrap();
    assert_eq!(question.warning, "Their current order will be lost!");
    assert!(ask(&mut g, &question.command).1.ok);

    // Everything is in the logs, with where it came from.
    let filter = ActivityFilter { kinds: &["admin"], player: "", failed: false, words: "dashboard", before: 0 };
    let logs = g.store.reader().unwrap().activity("test", &filter, 100);
    assert!(logs.iter().any(|e| e.login == "boss" && e.text == "/admin kick bob being rude (dashboard)"));
}

#[test]
fn the_dashboard_may_not_do_everything() {
    let mut g = Game::with(&["ann", "mod", "boss"]);
    g.chat("boss", "/mod mod");
    for (by, command) in [
        ("mod", "kick ann"),
        ("ann", "say hello"),
        ("", "next"),
        ("boss", "password secret"),
        ("boss", "/admin password secret"),
        ("boss", "pm ann secret"),
        ("boss", "/PM ann secret"),
        ("boss", "delrec 1"),
        ("boss", "ban ann"),
        ("boss", "remove 99"),
        ("boss", "thisweek"),
        ("boss", "y"),
        ("boss", "warden edit"),
        ("boss", "recs"),
        ("boss", "help"),
        ("boss", "nothing"),
        ("boss", "kick nobody"),
        ("boss", "kick boss"),
        ("boss", "say /admin password secret"),
        ("boss", "say"),
        ("boss", ""),
    ] {
        let (out, reply) = from_dashboard(&mut g, by, command);
        let reply = reply.unwrap();
        assert!(!reply.ok && !reply.text.is_empty(), "{command}");
        // They would see it in the game too, where they may be.
        assert!(calls(&out).is_empty() && chat(&out).is_empty(), "{command}");
        assert!(!out.iter().any(|a| matches!(a, Action::Show { .. })), "{command}");
    }
}

#[test]
fn a_command_from_the_dashboard_is_written_like_in_the_game() {
    let limited = Settings { time_limit: 60, extension: 30, activity_days: 30, ..settings() };
    let mut g = Game::new(limited);
    g.start(&["ann"]);
    let ask = |g: &mut Game, command: &str| {
        let (out, reply) = from_dashboard(g, "boss", command);
        (out, reply.unwrap())
    };
    let first = |reply: &Reply| reply.text.first().cloned().unwrap_or_default();
    let (out, reply) = ask(&mut g, "/extend");
    assert!(reply.ok && said(&out, "MasterAdmin boss extends this track by 30 minutes."));
    assert!(ask(&mut g, "/Admin TimeLeft 45").1.ok);
    assert_eq!(first(&ask(&mut g, "timeleft").1), "Time left: 45:00.");
    // One is alone with a track of this name, the others come as a list.
    assert!(said(&ask(&mut g, "/juke map 2").0, "Map 2 was added to the jukebox"));
    let (out, reply) = ask(&mut g, "/juke map");
    assert!(reply.ok && chat(&out).is_empty());
    assert_eq!(reply.text[..2], ["Tracks: 3", "1  Map 1  author  --  Not loaded"]);
    assert_eq!(
        first(&ask(&mut g, "/ban ann").1),
        "This command is not complete! Use /ban <login> [hours|forever] [reason]"
    );
    assert_eq!(first(&ask(&mut g, "/stats").1), "This command only works in the game!");
    assert_eq!(first(&ask(&mut g, "/extends").1), "MasterAdmin boss extends this track by 30 minutes.");

    // What ends the runs of others is asked first, and only for them.
    for command in ["/skip", "/res", "/prev", "/mode rounds now", "/cjb"] {
        let (out, reply) = ask(&mut g, command);
        assert!(calls(&out).is_empty() && chat(&out).is_empty() && !reply.ok, "{command}");
        assert!(reply.confirm.unwrap().command.ends_with(" confirm"), "{command}");
    }
    assert!(calls(&ask(&mut g, "res confirm").0).iter().any(|c| c.starts_with("ChallengeRestart")));
    let filter = ActivityFilter { kinds: &["admin"], player: "", failed: false, words: "dashboard", before: 0 };
    let logs = g.store.reader().unwrap().activity("test", &filter, 100);
    assert_eq!(logs[0].text, "/admin res (dashboard)");
    g.input(Input::Left { login: "ann".into() });
    assert!(ask(&mut g, "/skip").1.ok, "nobody is there to lose anything");

    // The game refuses a whole call for one emoji.
    let (out, reply) = ask(&mut g, "/name Warden \u{1f600}");
    assert!(calls(&out).iter().any(|c| c == "SetServerName Warden"));
    assert!(reply.ok && reply.text.last().unwrap().starts_with("Sent without the emojis"));
}

#[test]
fn a_vote_to_extend_may_be_passed() {
    let mut g = Game::new(Settings { time_limit: 60, extension: 30, ..settings() });
    g.start(&["ann", "bob", "cat", "boss"]);
    g.chat("ann", "/extend");
    let out = g.chat("boss", "/pass");
    assert!(calls(&out).is_empty(), "the track goes on");
    assert!(said(&out, "passes vote!") && said(&out, "This track will last 30 minutes longer."));
    assert!(said(&g.chat("boss", "/pass"), "There is no vote right now!"));
}

#[test]
fn a_message_from_the_dashboard_is_in_the_chat() {
    let mut g = Game::new(Settings { keep_chat: true, ..settings() });
    g.start(&["ann"]);
    let (out, reply) = from_dashboard(&mut g, "boss", "say who is there?");
    assert!(reply.unwrap().ok && said(&out, "[boss] who is there?"));
    let kept = Write::Chat { server: "test".into(), login: "boss".into(), text: "who is there?".into(), at: g.now };
    assert!(out.contains(&Action::Save(kept)));
    assert!(texts(&g.chat("ann", "/chatlog")).iter().any(|r| r.contains("boss|who is there?")));
}

#[test]
fn the_dashboard_waits_for_a_track_of_tmx() {
    let mut g = Game::with(&["boss"]);
    let (out, reply) = from_dashboard(&mut g, "boss", "add 12");
    assert!(reply.is_none() && chat(&out).is_empty());
    assert!(out.contains(&Action::AddFromTmx { by: "boss".into(), id: 12, confirmed: false }));
    let reply = |out: Vec<Action>| {
        out.into_iter().find_map(|a| match a {
            Action::Reply { id: 7, reply } => Some(reply),
            _ => None,
        })
    };
    let unknown = TmxResult::NeedsConfirmation { name: "$f00Nine".into() };
    let out = g.input(Input::TmxMap { by: "boss".into(), id: 12, result: Ok(unknown) });
    assert!(!out.iter().any(|a| matches!(a, Action::Show { .. })));
    assert_eq!(reply(out).unwrap().confirm.unwrap().question, "Nine is not on tmrpg.com");
    from_dashboard(&mut g, "boss", "add 12 confirm");
    let out = g.input(Input::TmxMap { by: "boss".into(), id: 12, result: Ok(TmxResult::Added(map(9))) });
    assert!(said(&out, "adds track: Map 9") && reply(out).unwrap().ok);
    from_dashboard(&mut g, "boss", "add 13");
    let out = g.input(Input::TmxMap { by: "boss".into(), id: 13, result: Err("No such track on TMX!".into()) });
    assert_eq!(reply(out).unwrap().text, ["No such track on TMX!"]);
    // One asked for in the game is still answered there.
    g.chat("boss", "/add 14");
    let out = g.input(Input::TmxMap { by: "boss".into(), id: 14, result: Err("No such track on TMX!".into()) });
    assert!(said(&out, "No such track on TMX!") && reply(out).is_none());
}

#[test]
fn each_list_of_records_is_a_panel_of_its_own() {
    use warden::ui::{Edit, Place, Size, action};
    let mut g = Game::with(&["ann"]);
    let find = |wanted: Edit| action::EDIT.clone().find(|&n| Edit::read(n) == Some(wanted)).unwrap();
    let list = |out: &[Action], panel| {
        out.iter().rev().find_map(|a| match a {
            Action::Show { place, view: View::Records(p), .. } if p.panel == panel => Some((*place, p.clone())),
            _ => None,
        })
    };
    let records = |n: u32| (1..=n).map(|i| remote_record(&format!("p{i}"), 20_000 + i, &[])).collect::<Vec<_>>();
    // Dedimania takes the place of tmrpg.com on a map it does not have.
    let out = g.input(loaded(Remote::Dedimania, records(30)));
    assert_eq!(list(&out, Panel::Rpg).unwrap().1.list.title, "Dedimania Records");
    let out = g.input(loaded(Remote::Rpg, records(30)));
    let (below, rpg) = list(&out, Panel::Rpg).unwrap();
    assert_eq!((rpg.list.title.as_str(), rpg.list.rows.len()), ("RPG Records", 10));
    assert!(below.up < 0 && list(&out, Panel::Dedi).is_none());

    g.chat("ann", "/w edit");
    let out = g.click("ann", find(Edit::Toggle(Panel::Dedi)));
    assert_eq!(list(&out, Panel::Dedi).unwrap().1.list.rows.len(), 10);
    g.click("ann", find(Edit::Pick(Panel::Rpg)));
    let out = g.click("ann", find(Edit::Resize(Size::Lines, 1)));
    assert_eq!(list(&out, Panel::Rpg).unwrap().1.list.rows.len(), 11);
    assert_eq!(list(&out, Panel::Local).unwrap().1.list.rows.len(), 1, "the others keep theirs");
    let wide = |out: &[Action]| list(out, Panel::Rpg).unwrap();
    let (place, view) = wide(&g.click("ann", find(Edit::Resize(Size::Width, 1))));
    assert_eq!((view.width, place.scale), (110, 100));
    // The same again gives the same step, wherever the list stands.
    let (twice, _) = wide(&g.click("ann", find(Edit::Resize(Size::Width, 1))));
    assert_eq!(twice.right - place.right, place.right - below.right);
    let out = g.click("ann", find(Edit::Toggle(Panel::Rpg)));
    assert!(out.contains(&Action::Hide { to: "ann".into(), slot: Slot::RpgRecords }));
    let asked = g.click("ann", find(Edit::ResetAll));
    g.click("ann", button(&asked, "Reset them"));
    let out = g.click("ann", find(Edit::Done));
    assert_eq!(wide(&out).0, Place { up: below.up, ..Panel::Rpg.usual() });
    assert!(list(&out, Panel::Dedi).is_none());
}

#[test]
fn linked_panels_move_together() {
    use warden::ui::{Edit, Editor, Nudge};
    let mut g = Game::with(&["ann", "bob"]);
    let records = |n: u32| (1..=n).map(|i| remote_record(&format!("p{i}"), 20_000 + i, &[])).collect::<Vec<_>>();
    g.input(loaded(Remote::Rpg, records(30)));
    g.input(loaded(Remote::Dedimania, records(30)));
    let at = |out: &[Action], slot| place_of(out, slot).map(|p| (p.right, p.up));
    let visit = |g: &mut Game| {
        g.store.flush();
        g.input(Input::Left { login: "ann".into() });
        g.input(Input::Joined(person("ann")))
    };
    let edit = |g: &mut Game, edits: &[Edit]| {
        g.click("ann", Edit::Open.action());
        edits.iter().for_each(|e| drop(g.click("ann", e.action())));
        g.click("ann", Edit::Done.action())
    };
    let (local, rpg, dedi) = (Slot::Records, Slot::RpgRecords, Slot::DediRecords);
    // The first one takes the others along. They are as near as the list above is short.
    let out = edit(&mut g, &[Edit::Toggle(Panel::Dedi), Edit::Pick(Panel::Local), Edit::Drop(16)]);
    let (right, up) = at(&out, local).unwrap();
    assert!(right < -1000);
    assert_eq!((at(&out, rpg), at(&out, dedi)), (Some((right, up - 91)), Some((right, up - 91 - 217))));
    let out = visit(&mut g);
    assert_eq!(at(&out, dedi), Some((right, up - 91 - 217)), "the same at the next visit");
    // A longer list pushes those below it, each sent once.
    let times = |out: &[Action], slot| {
        let mut sent: Vec<_> = out
            .iter()
            .filter(|a| matches!(a, Action::Show { to, view, .. } if to == "ann" && view.slot() == slot))
            .collect();
        // The same page again is not sent, see `Screens`.
        sent.dedup();
        sent.len()
    };
    for (i, who) in ["c", "d", "e", "f"].into_iter().enumerate() {
        g.input(Input::Joined(person(who)));
        g.drive(who, &[10_000, 20_000, 30_000 + i as u32]);
    }
    let out = visit(&mut g);
    let below = at(&out, rpg).unwrap().1;
    assert!(below < up - 91, "{below}");
    // That of tmrpg.com comes again with its arrow: ann compares with it.
    assert_eq!([local, rpg, dedi].map(|slot| times(&out, slot)), [1, 2, 1]);

    // The arrows move the group, whichever was picked.
    let step = |up| Edit::Nudge(Nudge { right: 0, up, far: true });
    let out = edit(&mut g, &[Edit::Pick(Panel::Rpg), step(-1)]);
    assert_eq!((at(&out, local), at(&out, rpg)), (Some((right, up - 20)), Some((right, below - 20))));
    edit(&mut g, &[Edit::Pick(Panel::Dedi), step(1)]);

    // One in the middle leaves alone, the others close up.
    let out = edit(&mut g, &[Edit::Pick(Panel::Rpg), Edit::Drop(130)]);
    assert_eq!(at(&out, dedi), Some((right, below)));
    let alone = at(&out, rpg).unwrap();
    g.tick();
    // Then it follows another panel, which goes away and comes back.
    let out = edit(&mut g, &[Edit::Pick(Panel::Rpg), Edit::Attach(Panel::Servers), Edit::Attach(Panel::Live)]);
    let linked = at(&out, rpg).unwrap();
    assert!(linked != alone && linked.0 < -1000);
    let out = g.click("ann", action::LIVE);
    assert_eq!((at(&out, rpg), times(&out, rpg)), (Some((linked.0, -14)), 1), "where Checkpoints Live was");
    assert_eq!(at(&g.chat("ann", "/w live"), rpg), Some(linked));
    // Another player on the server is another line there.
    g.now += 1;
    let out = g.input(Input::Joined(person("eve")));
    assert_eq!((at(&out, rpg), times(&out, rpg)), (Some((linked.0, linked.1 - 18)), 1));
    g.now += 1;
    assert_eq!(at(&g.input(Input::Left { login: "eve".into() }), rpg), Some(linked));

    // Below the second one, the first one leaves it the lead, at the same place.
    let out = edit(&mut g, &[Edit::Pick(Panel::Local), Edit::Attach(Panel::Dedi)]);
    assert_eq!(at(&out, dedi), Some((right, up)));
    assert_eq!(at(&out, local), Some((right, up - 217)));
    // Back below those that are still in their usual place: none.
    let out = edit(&mut g, &[Edit::Pick(Panel::Rpg), Edit::Reset]);
    assert_eq!(at(&out, rpg), Some((0, 0)));
    let out = edit(&mut g, &[Edit::Pick(Panel::Local), Edit::Reset]);
    assert_eq!((at(&out, local), at(&out, rpg).unwrap().0), (Some((0, 0)), 0));
    assert!(at(&out, rpg).unwrap().1 < 0);

    // All is as before, at the next visit too.
    g.click("ann", Edit::Open.action());
    let asked = g.click("ann", Edit::ResetAll.action());
    assert!(texts(&asked).concat().contains("Dedi Records"));
    g.click("ann", button(&asked, "Reset them"));
    g.click("ann", Edit::Done.action());
    let out = visit(&mut g);
    assert_eq!((at(&out, local), at(&out, dedi)), (Some((0, 0)), None));
    let editor: Option<Editor> = g.click("ann", Edit::Open.action()).into_iter().find_map(|a| match a {
        Action::Show { view: View::Editor(e), .. } => Some(e),
        _ => None,
    });
    assert_eq!(editor.unwrap().groups, warden::ui::Groups::default());
}

#[test]
fn a_list_moved_until_0_36_left_the_others() {
    let mut g = Game::with(&["bob"]);
    g.input(loaded(Remote::Rpg, vec![remote_record("x", 20_000, &[])]));
    let (name, value) = ("place local records".into(), "-1129 120 100 100 10 1 0".into());
    g.store.write(Write::Preference { login: "ann".into(), name, value });
    g.store.flush();
    let out = g.input(Input::Joined(person("ann")));
    let at = |slot| place_of(&out, slot).map(|p| (p.right, p.up));
    assert_eq!((at(Slot::Records), at(Slot::RpgRecords)), (Some((-1129, 120)), Some((0, 0))));
}

#[test]
fn the_scoreboard_moves_no_panel() {
    use warden::ui::Edit;
    let mut g = Game::with(&["ann"]);
    g.click("ann", Edit::Open.action());
    let edits = [Edit::Pick(Panel::Live), Edit::Attach(Panel::Karma), Edit::Done];
    let below = place_of(&edits.map(|e| g.click("ann", e.action()))[2], Slot::Live);
    let ended = g.input(Input::MapEnded);
    assert!(ended.contains(&Action::Hide { to: "ann".into(), slot: Slot::Karma }));
    g.now += 1;
    let out = g.input(Input::Joined(person("eve")));
    assert_eq!(place_of(&[ended, out].concat(), Slot::Live), below);
    let out = g.arrive(1);
    assert!(place_of(&out, Slot::Karma).is_some());
    assert!(place_of(&out, Slot::Live).is_none_or(|p| Some(p) == below));
}

/// 2026-12-28 is a Monday.
const MONDAY: i64 = 20_815 * 86_400;

fn weekly(players: &[&str]) -> Game {
    let mut game = Game::new(Settings { weekly_track: true, ..settings() });
    for n in 1..=3 {
        game.store.write(Write::Map(map(n)));
        game.store.write(Write::RoundsRead { uid: map(n).uid, at: START });
    }
    game.store.flush();
    let (_, offset) = game.store.reader().unwrap().local_time(MONDAY).unwrap();
    game.now = MONDAY - offset - 3 * 86_400;
    game.start(players);
    game
}

#[test]
fn warden_chooses_the_track_of_the_week_again() {
    let mut g = weekly(&["boss"]);
    g.wait(60);
    g.chat("boss", "/thisweek 2");
    g.store.flush();
    let week = |g: &Game| g.store.reader().unwrap().weekly_tracks("test", 1).remove(0).uid;
    assert_eq!(week(&g), map(2).uid);
    assert!(said(&g.chat("boss", "/thisweek auto"), "Track of the Week: "));
    g.store.flush();
    assert_ne!(week(&g), map(2).uid);
    assert!(said(&g.chat("boss", "/nextweek 3"), "Next Track of the Week: "));
    assert!(said(&g.chat("boss", "/nextweek"), "Next Track of the Week: "));
    assert!(said(&g.chat("boss", "/nextweek auto"), "chosen by Warden"));
    assert!(!said(&g.chat("boss", "/nextweek"), "Next Track of the Week"));
}

#[test]
fn the_track_of_the_week_has_a_winner_on_sunday() {
    let mut g = weekly(&["boss", "ann", "bob"]);
    assert!(said(&g.wait(60), "Track of the Week: "));
    assert!(!said(&g.wait(60), "Track of the Week"), "said once");
    let out = g.chat("boss", "/thisweek 1");
    assert!(said(&out, "Track of the Week: "), "{:?}", chat(&out));
    assert!(!said(&g.chat("ann", "/nextweek 2"), "Next Track of the Week"));
    assert!(said(&g.chat("boss", "/nextweek 2"), "Next Track of the Week"));

    g.drive("bob", &[10_000, 20_000, 30_000]);
    g.drive("ann", &[10_000, 20_000, 29_000]);
    g.drive("ann", &[10_000, 20_000, 31_000]);
    let out = g.chat("ann", "/week");
    let shown = window(&out);
    assert!(shown.title.contains("2 days left"), "{}", shown.title);
    let rows: Vec<Vec<&str>> = shown.rows.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect()).collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0][1].contains("ann") && rows[0][2].contains("29.00"), "{rows:?}");
    assert!(rows[1][1].contains("bob") && rows[1][3].contains("1.00"), "{rows:?}");
    assert!(!shown.tabs().any(|t| t.text.contains("next week") || t.text.contains("Next week")));
    assert!(window(&g.chat("boss", "/week")).tabs().any(|t| t.text.starts_with("Next week: ")));

    // Monday, and Warden was started again.
    let reader = g.store.reader().unwrap();
    g.session = Session::new(Settings { weekly_track: true, ..settings() }, reader);
    g.now += 3 * 86_400;
    g.start(&["boss"]);
    let out = g.wait(60);
    assert!(said(&out, "ann wins the Track of the Week: "), "{:?}", chat(&out));
    assert!(said(&out, "29.00"));
    let saved = g.store.reader().unwrap().weekly_tracks("test", 5);
    assert_eq!((saved[0].uid.as_str(), saved[0].winner.clone()), ("uid2", None));
    assert_eq!((saved[1].uid.as_str(), saved[1].winner.clone()), ("uid1", Some(("ann".into(), 29_000))));
    assert!(said(&g.input(Input::Joined(person("ann"))), "Weekly Winner"));
    assert!(!said(&g.input(Input::Joined(person("bob"))), "Weekly Winner"));
    assert!(window(&g.chat("bob", "/week winners")).rows[0][2].text.contains("ann"));

    // Everybody starts again, also on a track that was driven before.
    g.chat("boss", "/thisweek 1");
    assert!(window(&g.chat("bob", "/week")).rows[0][1].text.contains("No time yet"));
    assert!(!said(&g.arrive(2), "Track of the Week!"));
    assert!(said(&g.arrive(1), "Track of the Week! No time yet."));

    // Two weeks later nobody won, and nobody is told so. The last winner stays it.
    let title = |g: &mut Game, login: &str| {
        g.input(Input::Left { login: login.into() });
        said(&g.input(Input::Joined(person(login))), "Weekly Winner: ")
    };
    g.now += 14 * 86_400;
    let out = g.wait(60);
    assert!(!said(&out, "wins") && said(&out, "Track of the Week: "), "{:?}", chat(&out));
    assert!(title(&mut g, "ann") && !title(&mut g, "bob"));
    g.store.flush();
    g.session = Session::new(Settings { weekly_track: true, ..settings() }, g.store.reader().unwrap());
    g.start(&["boss"]);
    g.wait(60);
    assert!(title(&mut g, "ann"));

    // Until somebody else wins.
    g.chat("boss", "/thisweek 1");
    assert!(!title(&mut g, "bob"));
    g.drive("bob", &[10_000, 20_000, 32_000]);
    g.store.flush();
    assert!(title(&mut g, "ann"));
    g.now += 7 * 86_400;
    assert!(said(&g.wait(60), "bob wins the Track of the Week: "));
    assert!(title(&mut g, "bob") && !title(&mut g, "ann"));
}

/// The panel this player got last, `None` inside when it was taken away.
fn week_panel(out: &[Action], who: &str) -> Option<Option<warden::ui::WeekPanel>> {
    out.iter().rev().find_map(|a| match a {
        Action::Show { to, view: View::Week(w), .. } if to == who => Some(Some(w.clone())),
        Action::Hide { to, slot: Slot::Week } if to == who => Some(None),
        _ => None,
    })
}

#[test]
fn the_track_of_the_week_is_on_the_screen() {
    let mut g = weekly(&["boss"]);
    let set = |coppers: &[u32]| {
        let weekly_prizes = WeeklyPrizes { coppers: coppers.to_vec(), weekly_limit: 2_000 };
        Settings { weekly_track: true, weekly_prizes, ..settings() }
    };
    g.relaunch(set(&[1_500, 500]));
    g.start(&["boss", "ann"]);
    g.wait(60);
    let shown = week_panel(&g.chat("boss", "/thisweek 2"), "ann").flatten().unwrap();
    assert_eq!((shown.track.as_str(), shown.prize), ("$F00Map 2", Some(1_500)));
    assert_eq!(shown.left, "2 days left");
    assert_eq!(week_panel(&g.wait(60), "ann"), None, "not sent again for nothing");
    let page = warden::ui::theme("classic").draw(&View::Week(shown));
    assert!(page.contains("1500 C") && page.contains(&format!("action=\"{}\"", action::WEEK)));

    // The prizes show before anybody has a time.
    let out = g.click("ann", action::WEEK);
    assert!(window(&out).tabs().any(|t| t.text == "Juke"));
    let rows: Vec<Vec<&str>> = window(&out).rows.iter().map(|r| r.iter().map(|c| &*c.text).collect()).collect();
    assert_eq!(rows, [["1.", "No time yet.", "--", "--", "1500 C"], ["2.", "--", "--", "--", "500 C"]]);
    g.arrive(2);
    g.drive("ann", &[10_000, 20_000, 29_000]);
    g.store.flush();
    let out = g.chat("boss", "/week");
    let row = |i: usize| window(&out).rows[i].iter().map(|c| c.text.clone()).collect::<Vec<_>>();
    assert!(row(0)[1].contains("ann") && row(0)[4] == "1500 C" && row(1)[4] == "500 C", "{:?}", row(0));

    // A new player reads it first.
    let out = g.input(Input::Joined(person("eve")));
    assert!(week_panel(&out, "eve").flatten().is_some());
    let first = window(&out).rows.iter().find(|r| r.len() == 2).unwrap();
    assert_eq!(first[1].text, "Track of the Week: 1500 coppers for the winner");

    // Its cross takes it away for good.
    let out = g.click("ann", action::CLOSE_WEEK);
    assert!(week_panel(&out, "ann") == Some(None) && said(&out, "Track of the Week is off: /w week."));
    g.relaunch(set(&[]));
    g.start(&["boss", "ann"]);
    let out = g.wait(60);
    assert!(week_panel(&out, "ann").flatten().is_none());
    assert_eq!(week_panel(&out, "boss").flatten().unwrap().prize, None);
    assert!(week_panel(&g.chat("ann", "/w week"), "ann").flatten().is_some());

    // Without any, there is nothing to show nor to choose.
    let rows = |out: &[Action]| window(out).rows.iter().flatten().any(|c| c.text == "Track of the Week");
    assert!(rows(&g.chat("ann", "/w")));
    assert_eq!(week_panel(&g.chat("boss", "/thisweek off"), "ann"), Some(None));
    assert!(!rows(&g.chat("ann", "/w")));
    let out = g.chat("ann", "/welcome");
    assert!(!window(&out).rows.iter().flatten().any(|c| c.text.contains("Week")));
}

#[test]
fn the_track_of_the_week_can_be_removed() {
    let mut g = weekly(&["boss", "ann"]);
    g.wait(60);
    g.drive("ann", &[10_000, 20_000, 29_000]);
    let relaunched = |g: &mut Game| {
        g.store.flush();
        g.session = Session::new(Settings { weekly_track: true, ..settings() }, g.store.reader().unwrap());
        g.start(&["boss", "ann"]);
    };
    assert!(said(&g.chat("boss", "/thisweek off"), "Track of the Week: off."));
    g.store.flush();
    assert!(g.store.reader().unwrap().weekly_tracks("test", 5).is_empty());
    assert!(window_after(&g.chat("ann", "/week"), "ann").is_none());
    // Not after a relaunch, nor the next weeks.
    relaunched(&mut g);
    assert!(!said(&g.wait(60), "Track of the Week"));
    g.now += 7 * 86_400;
    let out = g.wait(60);
    assert!(!said(&out, "Track of the Week"), "{:?}", chat(&out));
    // One for the next week: back on Monday.
    assert!(said(&g.chat("boss", "/nextweek 3"), "Next Track of the Week: "));
    relaunched(&mut g);
    assert!(!said(&g.wait(60), "Track of the Week"));
    g.now += 7 * 86_400;
    let out = g.wait(60);
    assert!(said(&out, "Track of the Week: ") && !said(&out, "wins"), "{:?}", chat(&out));
    g.store.flush();
    assert_eq!(g.store.reader().unwrap().weekly_tracks("test", 1)[0].uid, map(3).uid);
    // Warden may choose again at any time.
    g.chat("boss", "/thisweek off");
    assert!(said(&g.chat("boss", "/thisweek on"), "Track of the Week: "));
    g.wait(60);
    assert!(window(&g.chat("ann", "/week")).title.contains("Track of the Week"));
}

#[test]
fn a_removed_track_of_the_week_is_replaced() {
    let mut g = weekly(&["boss"]);
    g.wait(60);
    g.chat("boss", "/thisweek 1");
    g.input(Input::Started { map: map(2), maps: vec![map(2), map(3)], players: vec![person("boss")], ranking: vec![] });
    assert!(said(&g.wait(60), "Track of the Week: "));
    assert_ne!(g.store.reader().unwrap().weekly_tracks("test", 1)[0].uid, "uid1");
}

#[test]
fn a_server_may_do_without_a_track_of_the_week() {
    let mut g = Game::with(&["ann"]);
    assert!(!said(&g.wait(60), "Track of the Week"));
}

#[test]
fn themes_are_chosen_from_their_own_window() {
    let mut g = Game::with(&["ann"]);
    let menu = g.chat("ann", "/w");
    assert_eq!(window(&menu).tabs().count(), 0);
    let current =
        |out: &[Action]| window(out).rows.iter().find(|r| r.len() > 1 && r[0].text == "Theme").unwrap()[1].text.clone();
    assert_eq!(current(&menu), "Classic");
    for line in ["/w theme", "/w style"] {
        assert_eq!(window(&g.chat("ann", line)).title, "Theme", "{line}");
    }
    let menu = g.chat("ann", "/w");
    let list = g.click("ann", button(&menu, "Theme"));
    assert_eq!(window(&list).title, "Theme");
    // It stays open, in the new look, to try the others.
    let out = g.click("ann", button(&list, "Smoke"));
    let look = out.iter().rev().find_map(|a| match a {
        Action::Show { theme, view: View::Window(_), .. } => Some(theme.as_str()),
        _ => None,
    });
    assert_eq!((window(&out).title.as_str(), look), ("Theme", Some("smoke")));
    let out = g.click("ann", button(&out, "Veil"));
    assert!(window(&out).back);
    assert_eq!(current(&g.click("ann", action::BACK)), "Veil");
}

#[test]
fn pictures_that_come_late_are_shown_all_the_same() {
    warden::ui::find_pictures_at("http://example.org/themes");
    let mut g = Game::with(&["ann", "boss"]);
    let fetches =
        |out: &[Action]| out.iter().any(|a| matches!(a, Action::Show { to, view: View::Pictures, .. } if to == "boss"));
    let again = |out: &[Action]| out.contains(&Action::Redraw { login: "boss".into() });
    assert!(fetches(&g.chat("boss", "/w style")), "before the look is chosen");
    assert!(!again(&g.wait(60)));
    g.chat("boss", "/w theme parchment");
    assert!(!again(&g.wait(9)) && again(&g.wait(1)));
    assert!(!again(&g.wait(29)) && again(&g.wait(1)) && !again(&g.wait(60)));
    // At the next visit too.
    g.input(Input::Left { login: "boss".into() });
    let out = g.input(Input::Joined(person("boss")));
    assert!(fetches(&out) && again(&g.wait(10)));
    g.input(Input::Left { login: "ann".into() });
    g.input(Input::Joined(person("ann")));
    assert!(!g.wait(10).contains(&Action::Redraw { login: "ann".into() }), "nothing to fetch");
}

#[test]
fn everybody_may_choose_parchment() {
    warden::ui::find_pictures_at("http://example.org/themes");
    let mut g = Game::with(&["ann"]);
    let list = g.chat("ann", "/w theme");
    let fetches = |a: &Action| matches!(a, Action::Show { to, view: View::Pictures, .. } if to == "ann");
    assert!(list.iter().any(fetches), "before the look is chosen");
    let out = g.click("ann", button(&list, "Parchment"));
    let chosen = |a: &Action| matches!(a, Action::Show { theme, view: View::Window(_), .. } if theme == "parchment");
    assert!(out.iter().any(chosen));
}

#[test]
fn only_the_master_admin_tests_a_picture() {
    let mut g = Game::with(&["ann", "boss"]);
    let shown = |out: &[Action]| {
        out.iter().find_map(|a| match a {
            Action::Show { to, view: View::Image(address), .. } => Some((to.clone(), address.clone())),
            _ => None,
        })
    };
    let address = "http://example.org/New.png";
    assert_eq!(shown(&g.chat("ann", &format!("/image {address}"))), None);
    assert_eq!(shown(&g.chat("boss", "/image file:c")), None);
    assert_eq!(shown(&g.chat("boss", &format!("/image {address}"))), Some(("boss".into(), address.into())));
    let out = g.chat("boss", "/image");
    assert!(out.iter().any(|a| matches!(a, Action::Hide { slot: Slot::Image, .. })), "{out:?}");
}

/// A week that ended with these times on the first track, in this order.
fn prizes(coppers: &[u32], times: &[(&str, u32)]) -> Game {
    let mut g = weekly(&["boss"]);
    let limit = coppers.iter().sum();
    g.settings_of_prizes(coppers, limit);
    g.start(&["boss", "ann", "bob"]);
    g.wait(60);
    g.chat("boss", "/thisweek 1");
    for (login, time) in times {
        g.now += 1;
        g.drive(login, &[10_000, 20_000, *time]);
    }
    g.store.flush();
    g.now += 3 * 86_400;
    g
}

impl Game {
    /// Started again with these prizes, before the game server answers.
    fn settings_of_prizes(&mut self, coppers: &[u32], weekly_limit: u32) {
        self.store.flush();
        let weekly_prizes = WeeklyPrizes { coppers: coppers.to_vec(), weekly_limit };
        let set = Settings { weekly_track: true, weekly_prizes, news: true, activity_days: 30, ..settings() };
        self.session = Session::new(set, self.store.reader().unwrap());
    }

    fn prize(&self, place: usize) -> Option<String> {
        self.store.flush();
        self.store.reader().unwrap().prize_state("test", 20_808, place)
    }
}

/// How often the coppers of the server are asked for.
fn asked(out: &[Action]) -> usize {
    out.iter().filter(|a| matches!(a, Action::ReadCoppers)).count()
}

fn paid(out: &[Action]) -> Vec<Prize> {
    let pay = |a: &Action| if let Action::Pay { prize, .. } = a { Some(prize.clone()) } else { None };
    out.iter().filter_map(pay).collect()
}

/// For two hours, even when the server has enough: only its fees are looked at.
fn nothing_leaves(g: &mut Game) {
    for _ in 0..12 {
        let out = g.wait(600);
        assert!(paid(&out).is_empty());
        if asked(&out) > 0 {
            assert!(paid(&g.input(Input::Coppers(Ok(9_000)))).is_empty());
        }
    }
}

/// Who to pay by hand, for how much, and why.
fn alerts(out: &[Action]) -> Vec<[String; 3]> {
    let alert = |a: &Action| match a {
        Action::News(News::Alert { login, text, failure, .. }) => Some([login, text, failure].map(String::clone)),
        _ => None,
    };
    out.iter().filter_map(alert).collect()
}

/// Whether only this player reads what is in the chat.
fn only_for(out: &[Action], login: &str) -> bool {
    out.iter().all(|a| !matches!(a, Action::Chat { to, .. } if to.as_deref() != Some(login)))
}

#[test]
fn prizes_leave_once() {
    let mut g = prizes(&[1_500, 500, 100], &[("ann", 29_000), ("boss", 30_000), ("bob", 31_000)]);
    let out = g.wait(60);
    assert!(said(&out, "ann wins"));
    assert_eq!(asked(&g.wait(60)), 1);
    let places = [1, 2, 3].map(|p| g.prize(p));
    assert_eq!(places, [Some("due".into()), None, Some("due".into())], "none for the owner");
    assert_eq!(asked(&g.wait(60)), 0, "one at a time");

    // 1500, 5 % and 2.
    let prize = paid(&g.input(Input::Coppers(Ok(1_577)))).remove(0);
    assert_eq!((prize.login.as_str(), prize.coppers, g.prize(1).as_deref()), ("ann", 1_500, Some("sent")));
    assert!(paid(&g.input(Input::Coppers(Ok(9_000)))).is_empty(), "a late answer pays nothing");
    let out = g.input(Input::Prize { prize: prize.clone(), result: BillResult::Paid });
    assert!(said(&out, "ann receives 1500 coppers for the Track of the Week."));
    assert_eq!(g.prize(1).as_deref(), Some("paid"));

    // The third one keeps its own prize, and the balance is read again.
    assert_eq!(asked(&g.wait(60)), 1);
    let third = paid(&g.input(Input::Coppers(Ok(9_000)))).remove(0);
    assert_eq!((third.login.as_str(), third.place, third.coppers), ("bob", 3, 100));
    g.input(Input::Prize { prize: third, result: BillResult::Paid });
    nothing_leaves(&mut g);
    assert_eq!(g.store.reader().unwrap().prizes_sent("test", 20_808), 1_600);

    // Neither the same week again, nor an old state, makes it due again.
    let place = |login: &str| WeeklyPlace { login: login.into(), time: 1, coppers: Some(1_500) };
    g.store.write(Write::WeeklyPlaces { server: "test".into(), week: 20_808, places: vec![place("bob")] });
    for state in ["due", "sent", "failed"] {
        let why = String::new();
        g.store.write(Write::PrizeState { server: "test".into(), week: 20_808, place: 1, state, why });
        assert_eq!(g.prize(1).as_deref(), Some("paid"), "{state}");
    }
    g.settings_of_prizes(&[1_500, 500, 100], 2_100);
    g.start(&["boss"]);
    assert_eq!(asked(&g.wait(7_200)), 0);

    let out = g.chat("boss", "/week leaderboard");
    let row = |i: usize| window(&out).rows[i].iter().map(|c| c.text.clone()).collect::<Vec<_>>();
    assert!(row(0)[1].contains("ann") && row(0)[2].contains('1') && row(2)[4].contains('1'), "{:?}", row(0));
}

#[test]
fn a_prize_the_server_cannot_pay_is_for_the_owner() {
    let mut g = prizes(&[1_500, 500], &[("ann", 29_000), ("bob", 31_000)]);
    g.wait(60);
    g.wait(60);
    // One copper is missing. The second one is less, and leaves.
    let out = g.input(Input::Coppers(Ok(1_576)));
    assert!(paid(&out).is_empty());
    let what = "To pay by hand: 1500 coppers, place 1 of the week of 21/12/2026";
    let why = "the server has 1576 coppers and needs 1577 with the fees: 1 missing";
    assert_eq!(alerts(&out), [["ann", what, why].map(String::from)]);
    assert!(said(&out, "Weekly prize to pay by hand: 1500 coppers to ann.") && only_for(&out, "boss"));
    assert_eq!(g.prize(1).as_deref(), Some("failed"));
    g.wait(60);
    let second = paid(&g.input(Input::Coppers(Ok(1_576)))).remove(0);
    g.input(Input::Prize { prize: second, result: BillResult::Paid });

    // The owner may have paid it: Warden never does, even with enough coppers.
    nothing_leaves(&mut g);
    g.settings_of_prizes(&[1_500, 500], 2_000);
    let out = g.start(&["ann"]);
    assert_eq!((asked(&g.wait(7_200)), alerts(&out).len()), (0, 0), "said once");
    let out = g.input(Input::Joined(person("boss")));
    assert!(said(&out, "1 weekly prize to pay by hand: /prizes."));
    assert!(!said(&g.input(Input::Joined(person("bob"))), "by hand"));

    // Until they say so.
    assert!(said(&g.chat("ann", "/prizes"), "You don't have the required admin rights to do that!"));
    let out = g.chat("boss", "/prizes");
    let rows = &window(&out).rows;
    assert!(rows[0][2].text.contains("ann") && rows[0][3].text == "1500 C", "{rows:?}");
    assert!(rows[1][0].text.contains("Not paid, the server has 1576 coppers"), "{rows:?}");
    let out = g.click("boss", button(&out, "Paid"));
    assert!(said(&out, "Weekly prize paid: 1500 coppers to ann.") && only_for(&out, "boss"));
    assert_eq!(g.prize(1).as_deref(), Some("paid"));
    assert!(said(&g.chat("boss", "/prizes"), "No weekly prize to pay by hand."));
    assert!(said(&g.chat("boss", "/prizes paid 20808 1"), "There is no such prize to pay!"));
    g.settings_of_prizes(&[1_500, 500], 2_000);
    assert!(!said(&g.start(&["boss"]), "by hand"));
    assert!(g.store.reader().unwrap().setting("test", "prize 20808 1").is_none());
}

#[test]
fn a_prize_without_a_clear_answer_is_never_sent_again() {
    let unclear = "Perhaps not paid, check before paying by hand: 1500 coppers, place 1 of the week of 21/12/2026";
    let sent = || {
        let mut g = prizes(&[1_500], &[("ann", 29_000)]);
        g.wait(60);
        g.wait(60);
        let prize = paid(&g.input(Input::Coppers(Ok(9_000)))).remove(0);
        (g, prize)
    };
    let never_again = |g: &mut Game| {
        assert_eq!(g.prize(1).as_deref(), Some("sent"));
        nothing_leaves(g);
        g.settings_of_prizes(&[1_500], 1_500);
        assert!(alerts(&g.start(&["boss"])).is_empty(), "said once");
        assert_eq!(asked(&g.wait(7_200)), 0);
    };
    let only = |out: &[Action], why: &str| {
        assert_eq!(alerts(out), [["ann", unclear, why].map(String::from)]);
        assert!(only_for(out, "boss"));
    };

    // The game says nothing clear.
    let (mut g, prize) = sent();
    let out = g.input(Input::Prize { prize: prize.clone(), result: BillResult::Unknown("timeout".into()) });
    only(&out, "no clear answer of the game: timeout");
    never_again(&mut g);

    // Warden stops before the answer, even without the setting afterwards.
    for coppers in [vec![1_500], vec![]] {
        let (mut g, _) = sent();
        g.settings_of_prizes(&coppers, 1_500);
        only(&g.start(&[]), "Warden stopped before the answer of the game");
        never_again(&mut g);
    }

    // The game server is lost, then answers after all.
    let (mut g, _) = sent();
    only(&g.start(&[]), "the game server was lost before its answer");
    let lost = Input::Prize { prize: prize.clone(), result: BillResult::Unknown("closed".into()) };
    assert!(alerts(&g.input(lost)).is_empty(), "said once");
    never_again(&mut g);
    assert!(said(&g.input(Input::Prize { prize, result: BillResult::Paid }), "ann receives 1500 coppers"));
    assert_eq!(g.prize(1).as_deref(), Some("paid"));
    assert!(said(&g.chat("boss", "/prizes"), "No weekly prize to pay by hand."));
}

#[test]
fn a_prize_that_the_game_refuses_is_for_the_owner() {
    let mut g = prizes(&[1_500], &[("ann", 29_000)]);
    g.wait(60);
    g.wait(60);
    let prize = paid(&g.input(Input::Coppers(Ok(9_000)))).remove(0);
    let out = g.input(Input::Prize { prize, result: BillResult::Failed("Login unknown.".into()) });
    assert_eq!(alerts(&out)[0][2], "the game says: Login unknown.");
    assert_eq!(g.prize(1).as_deref(), Some("failed"));
    assert_eq!(asked(&g.wait(7_200)), 0);
}

#[test]
fn a_prize_waits_when_the_coppers_cannot_be_read() {
    let mut g = prizes(&[1_500], &[("ann", 29_000)]);
    g.wait(60);
    assert_eq!(asked(&g.wait(60)), 1);
    let out = g.input(Input::Coppers(Err("no answer".into())));
    assert!(paid(&out).is_empty() && alerts(&out).is_empty());
    assert_eq!(g.prize(1).as_deref(), Some("due"));
    assert_eq!(asked(&g.wait(60)), 0, "not every minute");
    assert_eq!(asked(&g.wait(3_600)), 1);
    let prize = paid(&g.input(Input::Coppers(Ok(9_000)))).remove(0);
    // Nothing left when it could not be saved: it is tried again too.
    let out = g.input(Input::Prize { prize, result: BillResult::Failed(NOT_SAVED.into()) });
    assert!(alerts(&out).is_empty());
}

#[test]
fn a_prize_above_the_limit_stays() {
    let mut g = weekly(&["boss"]);
    let place = |login: &str| WeeklyPlace { login: login.into(), time: 1, coppers: Some(1_000) };
    g.store.write(Write::WeeklyPlaces { server: "test".into(), week: 20_801, places: vec![place("ann")] });
    g.settings_of_prizes(&[1_000], 999);
    g.start(&["boss"]);
    g.wait(60);
    let out = g.input(Input::Coppers(Ok(9_000)));
    assert!(paid(&out).is_empty());
    assert_eq!(alerts(&out)[0][2], "it is above weekly_limit");
}

/// What `/pay` sends.
fn sends(out: &[Action]) -> Vec<Payment> {
    let pay = |a: &Action| if let Action::PayPlayer { payment, .. } = a { Some(payment.clone()) } else { None };
    out.iter().filter_map(pay).collect()
}

/// The question of `/pay`, line by line, for a server that has so many coppers.
fn question(g: &mut Game, command: &str, coppers: i64) -> (Vec<Action>, String) {
    assert_eq!(asked(&g.chat("boss", command)), 1, "{command}");
    let out = g.input(Input::Coppers(Ok(coppers)));
    let line = |r: &Vec<warden::ui::Cell>| r.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join(": ");
    let lines = window(&out).rows.iter().map(line).collect::<Vec<_>>().join("\n");
    (out, lines)
}

/// The payment that leaves once the button is pressed.
fn sent(g: &mut Game, question: &[Action], coppers: i64) -> Payment {
    let out = g.click("boss", button(question, "Pay"));
    assert_eq!((asked(&out), sends(&out).len()), (1, 0), "the coppers are read again before");
    sends(&g.input(Input::Coppers(Ok(coppers)))).remove(0)
}

fn paying(g: &Game) -> Option<String> {
    g.store.flush();
    g.store.reader().unwrap().setting("test", PAYMENT).filter(|value| !value.is_empty())
}

fn ended(payment: &Payment, result: BillResult) -> Input {
    Input::Payment { payment: payment.clone(), result }
}

#[test]
fn a_payment_leaves_once_after_its_question() {
    let mut g = Game::new(Settings { news: true, activity_days: 30, ..settings() });
    g.start(&["boss", "ann"]);
    let (out, lines) = question(&mut g, "/pay ann 5", 2_200);
    assert!(sends(&out).is_empty() && paying(&g).is_none(), "nothing leaves before the button");
    for line in ["Coppers: 5", "Fees, at most: 3", "The server has: 2200", "Left, at least: 2192"] {
        assert!(lines.contains(line), "{line}: {lines}");
    }
    assert!(lines.contains("ann") && !lines.contains("Nobody came") && !lines.contains("weekly"), "{lines}");

    // The button counts once, however often it is pressed.
    let pay = button(&out, "Pay");
    assert_eq!(asked(&g.click("boss", pay)), 1);
    assert_eq!(asked(&g.click("boss", pay)), 0);
    assert_eq!(asked(&g.chat("boss", &format!("/pay yes {}", g.now))), 0);
    assert!(said(&g.chat("boss", "/pay bob 5"), "Another payment is being made, try again in a minute!"));
    let out = g.input(Input::Coppers(Ok(2_200)));
    let payment = sends(&out).remove(0);
    assert_eq!((payment.order.login.as_str(), payment.order.coppers, payment.before), ("ann", 5, 2_200));
    let place = |wanted: fn(&Action) -> bool| out.iter().position(wanted).unwrap();
    let saved = place(|a| matches!(a, Action::Save(Write::Setting { name, .. }) if name == PAYMENT));
    assert!(saved < place(|a| matches!(a, Action::PayPlayer { .. })), "saved before it leaves");
    assert_eq!(paying(&g), Some(payment.saved()));
    assert!(sends(&g.input(Input::Coppers(Ok(2_200)))).is_empty(), "a late answer pays nothing");

    // The game takes its fees later: nothing is said of them now.
    let out = g.input(ended(&payment, BillResult::Paid));
    assert!(said(&out, "Paid 5 coppers to ann. The game takes its fees a few minutes later."));
    assert!(only_for(&out, "boss") && alerts(&out).is_empty());
    assert!(paying(&g).is_none());
    assert_eq!(asked(&g.click("boss", pay)), 0);
    assert!(said(&g.chat("boss", &format!("/pay yes {}", payment.number)), "This question has expired, start again!"));
}

#[test]
fn the_fees_of_a_payment_are_told_once_the_game_took_them() {
    let begin = || {
        let mut g = Game::new(Settings { donations: true, activity_days: 30, ..settings() });
        g.start(&["boss", "ann"]);
        let (out, _) = question(&mut g, "/pay ann 50", 100);
        let payment = sent(&mut g, &out, 100);
        g.input(ended(&payment, BillResult::Paid));
        g
    };
    let read = |g: &mut Game, coppers: i64| {
        assert_eq!(asked(&g.wait(600)), 1);
        assert_eq!(asked(&g.wait(60)), 0, "one answer at a time");
        g.input(Input::Coppers(Ok(coppers)))
    };

    let mut g = begin();
    assert_eq!(asked(&g.wait(599)), 0, "not at once");
    // Not taken yet: they are kept aside, 5 for 50.
    let (_, lines) = question(&mut g, "/pay ann 5", 50);
    assert!(lines.contains("The server has: 45"), "{lines}");
    assert!(!said(&read(&mut g, 50), "Fees"), "nothing is said of no fees");
    assert!(!said(&read(&mut g, 45), "Fees"), "they may still grow");
    let (_, lines) = question(&mut g, "/pay ann 5", 45);
    assert!(lines.contains("The server has: 45"), "counted once: {lines}");
    let out = read(&mut g, 45);
    assert!(said(&out, "Fees of the 50 coppers paid: 5. The server has 45 left.") && only_for(&out, "boss"));
    assert_eq!(asked(&g.wait(7_200)), 0);

    // An hour without any.
    let mut g = begin();
    let said_at = |g: &mut Game| said(&read(g, 50), "Fees of the 50 coppers paid: 0. The server has 50 left.");
    assert_eq!([1, 2, 3, 4, 5, 6].map(|_| said_at(&mut g)), [false, false, false, false, false, true]);

    // A donation came meanwhile, or the answer was lost.
    let mut g = begin();
    g.input(bill_end(1, "ann", 20, BillResult::Paid));
    assert_eq!(asked(&g.wait(600)), 1);
    g.start(&["boss"]);
    for _ in 0..6 {
        assert!(!said(&read(&mut g, 60), "Fees"));
    }
    assert_eq!(asked(&g.wait(7_200)), 0);
}

#[test]
fn the_second_prize_counts_the_fees_of_the_first() {
    let second = |before: i64, left: i64| {
        let mut g = prizes(&[1_500, 500], &[("ann", 29_000), ("bob", 31_000)]);
        g.wait(60);
        g.wait(60);
        let first = paid(&g.input(Input::Coppers(Ok(before)))).remove(0);
        g.input(Input::Prize { prize: first, result: BillResult::Paid });
        g.wait(60);
        let out = g.input(Input::Coppers(Ok(left)));
        (paid(&out).len(), alerts(&out), g)
    };
    // Whether the game took the 77 of the first one already, or not.
    assert_eq!(second(2_104, 604).0, 1);
    assert_eq!(second(2_104, 527).0, 1);
    let (sent, alert, _) = second(2_103, 603);
    assert_eq!((sent, alert[0][2].as_str()), (0, "the server has 526 coppers and needs 527 with the fees: 1 missing"));

    // Their fees are kept together in the logs, never told to the players.
    let (_, _, mut g) = second(2_200, 700);
    let prize = Prize { week: 20_808, place: 2, login: "bob".into(), coppers: 500 };
    g.input(Input::Prize { prize, result: BillResult::Paid });
    let mut read = || {
        g.wait(600);
        g.input(Input::Coppers(Ok(96)))
    };
    read();
    let out = read();
    let kept = |a: &Action| matches!(a, Action::News(News::Log { text, .. }) if text == "Fees of 2000 coppers paid: 104, 96 left");
    assert!(out.iter().any(kept) && chat(&out).is_empty(), "{out:?}");
}

#[test]
fn a_payment_needs_an_owner_in_the_game_and_enough_coppers() {
    let mut g = Game::new(Settings { news: true, ..settings() });
    g.start(&["boss", "ann"]);
    g.input(Input::Joined(PlayerInfo { united: false, ..person("nat") }));
    assert!(said(&g.chat("ann", "/pay ann 5"), "You don't have the required admin rights to do that!"));
    g.chat("boss", "/mod ann");
    assert!(said(&g.chat("ann", "/pay ann 5"), "You don't have the required admin rights to do that!"));
    for wrong in ["", " ann", " ann 0", " ann -5", " ann 5.5", " ann 5 6", " ann 3000000000", " 5 ann"] {
        let out = g.chat("boss", &format!("/pay{wrong}"));
        assert_eq!(asked(&out), 0, "{wrong}");
    }
    assert!(said(&g.chat("boss", "/pay nat 5"), "which cannot receive coppers!"));
    for command in ["pay ann 5", "admin pay ann 5", "prizes pay 20808 1"] {
        let (by, command) = ("boss".to_owned(), command.to_owned());
        let dashboard = Input::Dashboard { id: 1, by: by.clone(), command: command.clone() };
        assert_eq!(asked(&g.input(dashboard)) + asked(&g.input(Input::Discord { id: 2, by, command })), 0);
    }

    // 5, 5 % and 2, read before the question and again before it leaves.
    assert_eq!(asked(&g.chat("boss", "/pay ann 5")), 1);
    let out = g.input(Input::Coppers(Ok(7)));
    assert!(said(&out, "Nothing was paid: the server has 7 coppers and needs 8 with the fees!"));
    let (out, _) = question(&mut g, "/pay ann 5", 8);
    g.click("boss", button(&out, "Pay"));
    let out = g.input(Input::Coppers(Ok(7)));
    assert!(sends(&out).is_empty() && said(&out, "Nothing was paid"));
    assert_eq!(asked(&g.chat("boss", "/pay ann 5")), 1);
    let out = g.input(Input::Coppers(Err("a long story".into())));
    assert!(said(&out, "the coppers of the server cannot be read!") && !said(&out, "story"));

    // A login that never came may be a mistake.
    let (_, lines) = question(&mut g, "/pay an 5", 100);
    assert!(lines.contains("Nobody with this login has been here: check it."), "{lines}");
    // A question from before a relaunch says nothing any more.
    let (out, _) = question(&mut g, "/pay ann 5", 100);
    let pay = button(&out, "Pay");
    g.store.flush();
    g.session = Session::new(settings(), g.store.reader().unwrap());
    g.start(&["boss"]);
    assert_eq!(asked(&g.click("boss", pay)) + asked(&g.chat("boss", &format!("/pay yes {}", g.now))), 0);
}

#[test]
fn a_payment_without_a_clear_answer_is_for_the_owner() {
    let what = "Perhaps not paid, check before paying again: 5 coppers";
    let set = || Settings { news: true, activity_days: 30, ..settings() };
    let begin = || {
        let mut g = Game::new(set());
        g.start(&["boss", "ann"]);
        let (out, _) = question(&mut g, "/pay ann 5", 100);
        let payment = sent(&mut g, &out, 100);
        (g, payment)
    };
    let only = |g: &Game, out: &[Action], why: &str| {
        assert_eq!(alerts(out), [["ann", what, why].map(String::from)]);
        assert!(only_for(out, "boss") && sends(out).is_empty() && paying(g).is_none());
    };

    let (mut g, payment) = begin();
    let out = g.input(ended(&payment, BillResult::Unknown("timeout".into())));
    only(&g, &out, "no clear answer of the game: timeout");
    assert!(said(&out, "5 coppers to ann may not have been paid: check before paying again."));

    // Warden stops before the answer.
    let (mut g, _) = begin();
    g.store.flush();
    g.session = Session::new(set(), g.store.reader().unwrap());
    let out = g.start(&["boss"]);
    only(&g, &out, "Warden stopped before the answer of the game");
    g.session = Session::new(set(), g.store.reader().unwrap());
    assert!(alerts(&g.start(&["boss"])).is_empty(), "said once");

    // The game server is lost, then answers after all, during another payment.
    let (mut g, first) = begin();
    let out = g.start(&["boss"]);
    only(&g, &out, "the game server was lost before its answer");
    let (out, _) = question(&mut g, "/pay ann 5", 100);
    let second = sent(&mut g, &out, 100);
    assert_ne!(first.number, second.number);
    assert!(said(&g.input(ended(&first, BillResult::Paid)), "Paid 5 coppers to ann."));
    assert_eq!(paying(&g), Some(second.saved()), "the other one still leaves");
    assert!(alerts(&g.input(ended(&first, BillResult::Unknown("closed".into())))).is_empty());

    // Refused, nothing left: the reason is only in the logs.
    let out = g.input(ended(&second, BillResult::Failed("Login unknown.".into())));
    assert!(said(&out, "Nothing was paid: the game refused it!") && !said(&out, "Login unknown"));
    assert!(alerts(&out).is_empty() && paying(&g).is_none());
}

#[test]
fn a_weekly_prize_is_paid_from_its_list() {
    let mut g = prizes(&[1_500, 500], &[("ann", 29_000), ("bob", 31_000)]);
    g.wait(60);
    assert_eq!(asked(&g.wait(60)), 1);
    assert!(said(&g.chat("boss", "/pay ann 5"), "Another payment is being made"), "a prize is leaving");
    g.input(Input::Coppers(Ok(10)));
    // Only one payment uses the coppers of the server at a time.
    let (out, lines) = question(&mut g, "/pay ann 5", 2_111);
    assert!(lines.contains("Not enough is left for the weekly prizes: they need 2104."), "{lines}");
    let payment = sent(&mut g, &out, 2_111);
    assert_eq!(asked(&g.wait(120)), 0, "the second prize waits");
    g.input(ended(&payment, BillResult::Paid));
    assert_eq!(asked(&g.wait(60)), 1);
    g.input(Input::Coppers(Ok(10)));
    let (_, lines) = question(&mut g, "/pay ann 5", 2_115);
    assert!(!lines.contains("Not enough"), "{lines}");

    // Only in the game, also for a prize.
    let from_afar = Input::Dashboard { id: 1, by: "boss".into(), command: "prizes pay 20808 1".into() };
    let out = g.input(from_afar);
    assert!(asked(&out) == 0 && format!("{out:?}").contains("This command only works in the game!"), "{out:?}");

    // The first of the list, without a clear answer: it may be paid then.
    let list = g.chat("boss", "/prizes");
    let pay = |g: &mut Game, list: &[Action]| {
        assert_eq!(asked(&g.click("boss", button(list, "Pay"))), 1);
        g.input(Input::Coppers(Ok(5_000)))
    };
    let out = pay(&mut g, &list);
    let payment = sent(&mut g, &out, 5_000);
    assert_eq!((payment.order.login.as_str(), payment.order.coppers), ("ann", 1_500));
    g.input(ended(&payment, BillResult::Unknown("timeout".into())));
    assert_eq!(g.prize(1).as_deref(), Some("sent"));
    let list = g.chat("boss", "/prizes");
    assert!(window(&list).rows[1][0].text.contains("Perhaps paid, no clear answer of the game: timeout"));

    let out = pay(&mut g, &list);
    let warns = |a: &Action| format!("{a:?}").contains("may have been paid already");
    assert!(out.iter().any(warns), "{out:?}");
    let payment = sent(&mut g, &out, 5_000);
    g.input(ended(&payment, BillResult::Paid));
    assert_eq!(g.prize(1).as_deref(), Some("paid"));
    let list = g.chat("boss", "/prizes");
    assert!(window(&list).rows[0][2].text.contains("bob"));
    // Said to be paid before the button is pressed.
    pay(&mut g, &list);
    g.chat("boss", "/prizes paid 20808 2");
    let out = g.chat("boss", &format!("/pay yes {}", g.now.max(payment.number + 1)));
    assert!(said(&out, "There is no such prize to pay!") && asked(&out) == 0);
}

#[test]
fn with_the_same_time_the_first_who_drove_it_wins() {
    let times = [("bob", 29_000), ("ann", 29_000), ("bob", 29_000), ("ann", 30_000)];
    let mut g = prizes(&[1_500, 500], &times);
    assert!(said(&g.wait(60), "bob wins"));
    g.wait(60);
    let first = paid(&g.input(Input::Coppers(Ok(9_000)))).remove(0);
    assert_eq!((first.login.as_str(), first.coppers), ("bob", 1_500));
}

/// Prizes that a master admin chose for one week, once the button is pressed.
fn change_prizes(g: &mut Game, command: &str, coppers: i64) -> (String, Vec<Action>) {
    let (out, lines) = question(g, command, coppers);
    assert!(sends(&out).is_empty() && paid(&out).is_empty());
    (lines, g.click("boss", button(&out, "Change")))
}

/// A running week with the usual prizes, and the day that it ends on.
fn usual_prizes() -> Game {
    let mut g = weekly(&["boss"]);
    g.settings_of_prizes(&[1_500, 500], 2_000);
    g.start(&["boss", "ann", "bob"]);
    g.wait(60);
    g.chat("boss", "/thisweek 1");
    g
}

fn prize_shown(out: &[Action]) -> Option<u32> {
    week_panel(out, "ann").flatten().and_then(|w| w.prize)
}

#[test]
fn the_prizes_of_this_week_alone_change() {
    let mut g = usual_prizes();
    let (out, lines) = question(&mut g, "/weekprizes this 3000 1000", 2_200);
    for line in [
        "This week: from 21/12/2026",
        "1st: 3000  $ccc(usual: 1500)",
        "2nd: 1000  $ccc(usual: 500)",
        "Fees, at most: 204",
        "Needed, with fees: 4204",
        "The server has: 2200",
        "Not enough: 2004 coppers are missing.",
        "Above weekly_limit (2000): accepted for this one week only.",
    ] {
        assert!(lines.contains(line), "{line}: {lines}");
    }
    assert!(!lines.contains("Discord") && !lines.contains("This week needs"), "{lines}");
    assert!(g.chat("ann", "/week").iter().all(|a| !format!("{a:?}").contains("3000 C")), "nothing before the button");

    // The button counts once, and sends nothing.
    let change = button(&out, "Change");
    let out = g.click("boss", change);
    assert!(said(&out, "Prizes of this week: 3000, 1000 coppers.") && only_for(&out, "boss"));
    assert_eq!((asked(&out), paid(&out).len(), prize_shown(&out)), (0, 0, Some(3_000)));
    let again = g.chat("boss", &format!("/weekprizes yes {}", g.now));
    assert!(said(&again, "This question has expired, start again!"));
    let welcome = g.chat("ann", "/welcome");
    assert!(window(&welcome).rows.iter().flatten().any(|c| c.text.contains("3000 coppers for the winner")));

    // Started again, they are still there.
    g.settings_of_prizes(&[1_500, 500], 2_000);
    g.start(&["boss", "ann", "bob"]);
    assert_eq!(prize_shown(&g.wait(60)), Some(3_000));
    let list = g.chat("ann", "/week");
    let coppers: Vec<_> = window(&list).rows.iter().map(|r| r[4].text.clone()).collect();
    assert_eq!(coppers, ["3000 C", "1000 C"]);

    // Who wins this week gets them, and the next one has the usual prizes.
    g.now += 1;
    g.drive("ann", &[10_000, 20_000, 29_000]);
    g.now += 1;
    g.drive("bob", &[10_000, 20_000, 31_000]);
    g.store.flush();
    g.now += 3 * 86_400;
    assert_eq!(prize_shown(&g.wait(60)), Some(1_500));
    g.store.flush();
    assert_eq!(asked(&g.wait(60)), 1);
    let first = paid(&g.input(Input::Coppers(Ok(9_000)))).remove(0);
    assert_eq!((first.login.as_str(), first.coppers), ("ann", 3_000));
    g.input(Input::Prize { prize: first, result: BillResult::Paid });
    g.store.flush();
    assert_eq!(asked(&g.wait(60)), 1);
    let second = paid(&g.input(Input::Coppers(Ok(6_000)))).remove(0);
    assert_eq!((second.login.as_str(), second.coppers), ("bob", 1_000));
}

#[test]
fn the_prizes_of_the_next_week_wait_for_it() {
    let mut g = usual_prizes();
    let (lines, out) = change_prizes(&mut g, "/weekprizes next 1800", 5_000);
    for line in ["Next week: from 28/12/2026", "2nd: nothing  $ccc(usual: 500)", "This week needs: 2104"] {
        assert!(lines.contains(line), "{line}: {lines}");
    }
    assert!(!lines.contains("missing") && !lines.contains("weekly_limit"), "{lines}");
    assert!(said(&out, "Prizes of next week: 1800 coppers."));
    assert_eq!(prize_shown(&out), None, "the panel stays");
    let list = window(&g.chat("boss", "/weekprizes")).rows.clone();
    assert_eq!((&*list[0][2].text, &*list[1][2].text), ("1500, 500 C", "1800 C"));
    assert_eq!((&*list[0][4].text, &*list[1][4].text), ("", "Usual"));

    // The winner of this week gets the usual prize.
    g.drive("ann", &[10_000, 20_000, 29_000]);
    g.store.flush();
    g.now += 3 * 86_400;
    assert_eq!(prize_shown(&g.wait(60)), Some(1_800));
    g.store.flush();
    g.wait(60);
    assert_eq!(paid(&g.input(Input::Coppers(Ok(9_000))))[0].coppers, 1_500);

    // They are of this week now.
    let out = g.chat("boss", "/weekprizes this usual");
    assert!(said(&out, "Prizes of this week: 1500, 500 coppers."));
    assert_eq!(prize_shown(&out), Some(1_500));
    g.store.flush();
    g.settings_of_prizes(&[1_500, 500], 2_000);
    g.start(&["boss", "ann"]);
    assert_eq!(prize_shown(&g.wait(60)), Some(1_500));
}

#[test]
fn a_question_about_prizes_ends_with_its_week() {
    let mut g = usual_prizes();
    let (out, _) = question(&mut g, "/weekprizes this 3000", 9_000);
    g.now += 3 * 86_400;
    assert!(said(&g.click("boss", button(&out, "Change")), "This question has expired, start again!"));
    assert_eq!(prize_shown(&g.wait(60)), Some(1_500));
    // Another question replaces the first one.
    question(&mut g, "/weekprizes this 3000", 9_000);
    let old = format!("/weekprizes yes {}", g.now);
    question(&mut g, "/weekprizes this 4000", 9_000);
    assert!(said(&g.chat("boss", &old), "This question has expired, start again!"));
    g.chat("boss", "/weekprizes this 5000");
    let out = g.input(Input::Coppers(Err("timeout".into())));
    assert!(said(&out, "Nothing was changed: the coppers of the server cannot be read!"));
}

#[test]
fn the_prizes_told_on_discord_are_not_changed_there() {
    let mut g = usual_prizes();
    let told = Write::Setting { server: "test".into(), name: TOLD.into(), value: "20808".into() };
    g.store.write(told);
    g.store.flush();
    let text = "Discord has already announced the old prizes.";
    let (lines, out) = change_prizes(&mut g, "/weekprizes this 3000", 9_000);
    assert!(lines.contains(text) && said(&out, text));
    let (lines, out) = change_prizes(&mut g, "/weekprizes next 3000", 9_000);
    assert!(!lines.contains(text) && !said(&out, text));
}

#[test]
fn only_master_admins_change_the_prizes() {
    let mut g = usual_prizes();
    let refused = "You don't have the required admin rights to do that!";
    assert!(said(&g.chat("ann", "/weekprizes this 3000"), refused));
    for wrong in ["soon 5", "this 0", "this 5 x", "this 1 2 3 4", "next -5", "this 2147483647 1"] {
        let out = g.chat("boss", &format!("/weekprizes {wrong}"));
        assert!(said(&out, "Use /weekprizes next 3000 1000 or") && asked(&out) == 0, "{wrong}");
    }
    let from_afar = Input::Dashboard { id: 1, by: "boss".into(), command: "weekprizes this 3000".into() };
    assert_eq!(asked(&g.input(from_afar)), 0);
    // The amounts can be written after the window.
    g.chat("boss", "/weekprizes this");
    assert_eq!(asked(&g.chat("boss", "/ 3000 1000")), 1);
    g.input(Input::Coppers(Ok(1)));
    g.chat("boss", "/thisweek off");
    assert!(said(&g.chat("boss", "/weekprizes next 5"), "There is no track of the week then"));

    // Without the setting, nothing is ever paid.
    let mut g = weekly(&["boss"]);
    assert!(said(&g.chat("boss", "/weekprizes this 5"), "This server has no weekly prizes!"));
    let own = Write::Setting { server: "test".into(), name: prizes_setting(20_808), value: "3000".into() };
    g.store.write(own);
    g.settings_of_prizes(&[], 0);
    g.start(&["boss", "ann"]);
    g.wait(60);
    assert_eq!(prize_shown(&g.chat("boss", "/thisweek 1")), None);
}

#[test]
fn a_week_without_times_has_no_prize() {
    let mut g = prizes(&[1_500], &[]);
    let out = g.wait(60);
    assert!(!said(&out, "wins") && said(&out, "Track of the Week: "));
    assert_eq!((asked(&g.wait(7_200)), g.prize(1)), (0, None));
}

#[test]
fn a_reset_keeps_what_was_added_and_reset_all_does_not() {
    use warden::ui::{Edit, Editor};
    let mut g = Game::with(&["ann"]);
    let shown = |out: &[Action], panel: Panel| {
        let editor: &Editor = out
            .iter()
            .rev()
            .find_map(|a| if let Action::Show { view: View::Editor(e), .. } = a { Some(e) } else { None })
            .unwrap();
        !editor.panels.iter().find(|(p, _)| *p == panel).unwrap().1.hidden
    };
    g.click("ann", Edit::Open.action());
    for panel in [Panel::Dedi, Panel::Tiles, Panel::Live] {
        g.click("ann", Edit::Toggle(panel).action());
    }
    g.click("ann", Edit::Pick(Panel::Dedi).action());
    let out = g.click("ann", Edit::Reset.action());
    assert!(shown(&out, Panel::Dedi));
    g.click("ann", Edit::Back.action());
    let asked = g.click("ann", Edit::ResetAll.action());
    let out = g.click("ann", button(&asked, "Reset them"));
    let all = [Panel::Dedi, Panel::Tiles, Panel::Live, Panel::Local].map(|p| shown(&out, p));
    assert_eq!(all, [false, false, true, true]);
    assert!(out.iter().any(|a| matches!(a, Action::Hide { slot: Slot::Tiles, .. })), "gone from the screen");
}

#[test]
fn names_have_their_number_of_cleared_tracks_in_the_chat_when_configured() {
    let servers = vec![("test".into(), None), ("mini".into(), Some(Ranking::Mini))];
    let mut g = Game::new(Settings { chat_prefix: true, open_servers: servers, ..settings() });
    let start = g.start(&["ann", "bob", "boss"]);
    on_the_site(&mut g, 1, Ranking::Rpg, &[("ann", 90_000), ("bob", 100_010)]);
    on_the_site(&mut g, 2, Ranking::Rpg, &[("x", 90_000), ("ann", 100_000)]);
    // A track of another server, which says what part it is.
    g.store.write(Write::ServerMaps { server: "mini".into(), uids: vec!["uid9".into()] });
    g.store.write(Write::Map(map(9)));
    g.store.write(Write::RpgRanks { uid: "uid9".into(), records: vec![("bob".into(), 60_000)], part: None });
    g.store.write(Write::MapOnRpg { uid: "uid9".into(), known: true });
    g.store.flush();
    let full = |out: &[Action]| -> Vec<String> {
        let texts = out.iter().filter_map(|a| if let Action::Call(c) = a { Some(c) } else { None });
        let words = |c: &warden::rpc::Call| c.params.iter().map(|p| p.str().to_owned()).collect::<Vec<_>>();
        texts.filter(|c| c.method.starts_with("Chat")).map(|c| format!("{} {}", c.method, words(c).join("|"))).collect()
    };
    assert_eq!(calls(&start).iter().filter(|c| c.starts_with("ChatEnableManualRouting")).count(), 1);
    assert!(g.session.chat_is_routed());
    let line = |who: &str| format!("ChatSendServerMessageToLogin $z$s{who}$z$s$ff0] $f00hello|ann,bob,boss");
    assert_eq!(full(&g.chat("ann", "$f00hello")), [line("$ff0[$fff2$ff0]$fff $ff0[$fff$0F0ann")]);
    assert_eq!(full(&g.chat("bob", "$f00hello")), [line("$ff0[$fff1$ff0]$fff $ff0[$fff$0F0bob")]);
    assert!(full(&g.chat("ann", "/pb")).is_empty(), "commands stay private");
    assert!(full(&g.chat("ann", "/pm bob hi")).is_empty());
    g.chat("boss", "/mute bob");
    assert!(full(&g.chat("bob", "hello")).is_empty());
    assert!(texts(&g.chat("bob", "/players"))[0].starts_with("$ff0[$fff2$ff0]$fff $0F0ann"));

    // This server has tracks of both parts: they add up, whatever the track is.
    g.input(Input::MapEnded);
    g.input(Input::MapBegan(map(9)));
    g.chat("boss", "/unmute bob");
    assert_eq!(full(&g.chat("bob", "$f00hello")), [line("$ff0[$fff1$ff0]$fff $ff0[$fff$0F0bob")]);
    assert_eq!(full(&g.chat("ann", "$f00hello")), [line("$ff0[$fff2$ff0]$fff $ff0[$fff$0F0ann")]);
    let page = texts(&g.chat("bob", "/cleared"));
    assert_eq!(page[0], "You have cleared 1 of 3 tracks: 0 RPG and 1 Mini RPG.");
    assert!(page.iter().any(|l| l == "It is shown before your name in the chat."));
    assert!(page.iter().all(|l| !l.contains('$')), "the same style everywhere");
    // Both pages are read there.
    let out = g.input(Input::Joined(person("zed")));
    assert_eq!(out.iter().filter(|a| matches!(a, Action::ReadPages { .. })).count(), 1);
}

#[test]
fn a_server_with_one_part_of_the_site_only_counts_that_one() {
    let servers = vec![("test".into(), Some(Ranking::Mini)), ("rpg".into(), Some(Ranking::Rpg))];
    let mut g = Game::new(Settings { ranking: Some(Ranking::Mini), open_servers: servers.clone(), ..settings() });
    g.start(&["ann"]);
    on_the_site(&mut g, 1, Ranking::Mini, &[("ann", 90_000)]);
    on_the_site(&mut g, 2, Ranking::Rpg, &[("ann", 90_000)]);
    g.store.flush();
    assert_eq!(texts(&g.chat("ann", "/cleared"))[0], "You have cleared 1 of 1 tracks.");
    let asked = |out: &[Action]| {
        let pages = out.iter().filter_map(|a| if let Action::ReadPages { game, .. } = a { Some(*game) } else { None });
        pages.collect::<Vec<_>>()
    };
    assert_eq!(asked(&g.input(Input::Joined(person("bob")))), [Ranking::Mini]);
    let mut g = Game::new(Settings { open_servers: servers, ..settings() });
    g.start(&[]);
    assert_eq!(asked(&g.input(Input::Joined(person("bob")))), [Ranking::Rpg, Ranking::Mini]);
}

#[test]
fn a_stranger_at_the_door_still_reads_and_writes_in_a_chat_that_passes_through_warden() {
    let mut g = Game::new(Settings { chat_prefix: true, members_only: true, ..settings() });
    g.start(&[]);
    g.input(Input::Joined(person("eve")));
    g.input(Input::Joined(person("dan")));
    let sent = |out: &[Action]| -> Vec<String> {
        let calls = out.iter().filter_map(|a| if let Action::Call(c) = a { Some(c) } else { None });
        let sent = calls.filter(|c| c.method == "ChatSendServerMessageToLogin");
        sent.map(|c| format!("{} to {}", warden::game::text::plain(c.params[0].str()), c.params[1].str())).collect()
    };
    assert_eq!(sent(&g.chat("eve", "hello")), ["[eve] hello to dan,eve"]);
    assert!(sent(&g.chat("eve", "/list")).is_empty());
}

#[test]
fn what_a_cleared_track_is_opens_when_asked_and_never_by_itself() {
    let mut g = Game::new(Settings { ranking: Some(Ranking::Rpg), ..settings() });
    g.start(&["ann"]);
    on_the_site(&mut g, 1, Ranking::Rpg, &[("x", 27_000), ("ann", 33_000)]);
    on_the_site(&mut g, 2, Ranking::Rpg, &[("x", 90_000), ("ann", 100_000)]);
    let visit = |g: &mut Game| {
        g.store.flush();
        g.input(Input::Left { login: "ann".into() });
        g.input(Input::Joined(person("ann")))
    };
    let welcome = visit(&mut g);
    assert!(window(&welcome).title.starts_with("Welcome"));
    let row = texts(&welcome).into_iter().find(|r| r.starts_with("/cleared")).unwrap();
    assert_eq!(row, "/cleared|You have cleared 1 of 2 tracks");
    g.chat("ann", "/list");
    assert!(window_after(&visit(&mut g), "ann").is_none());
    let out = g.chat("ann", "/cleared");
    assert_eq!(texts(&out)[0], "You have cleared 1 of 2 tracks.");
    assert!(!texts(&out).iter().any(|l| l.contains("in the chat")), "only where it is");
    // From everywhere the number is.
    for command in ["/lb cleared", "/list notcleared"] {
        let out = g.chat("ann", command);
        let about = window(&out).tabs().find(|t| t.text == "What is a cleared track?").unwrap().action;
        let out = g.click("ann", about);
        assert_eq!(window(&out).title, "Cleared tracks");
    }
    assert_eq!(window(&g.click("ann", warden::ui::action::CLEAR)).title, "Cleared tracks");
}

#[test]
fn coppers_are_given_only_when_the_server_wants_them() {
    let asked = |out: &[Action]| out.iter().any(|a| matches!(a, Action::AskCoppers { .. }));
    let mut g = Game::with(&["ann"]);
    let out = g.chat("ann", "/donate 100");
    assert!(!asked(&out) && said(&out, "Donations are disabled on this server!"));

    let mut g = Game::new(Settings { donations: true, ..settings() });
    g.start(&["ann", "bob"]);
    assert!(said(&g.chat("ann", "/donate"), "Use /donate <number>"));
    assert!(said(&g.chat("ann", "/donate 9"), "Minimum donation amount is 10 coppers!"));
    assert!(!asked(&g.chat("ann", "/donate -50")));
    assert!(asked(&g.chat("ann", "/donate 50")));
    assert!(!asked(&g.chat("ann", "/donate 50")), "one question at a time");
    bill(&g, 1, "ann", 50);
    let out = g.input(bill_end(1, "ann", 50, BillResult::Failed(REFUSED.into())));
    assert!(said(&out, "Transaction refused!"), "{:?}", chat(&out));
    assert!(said(&g.chat("ann", "/topdons"), "No donations yet!"));
    assert!(asked(&g.chat("ann", "/donate 50")));
    bill(&g, 2, "ann", 50);
    assert!(said(&g.input(bill_end(2, "ann", 50, BillResult::Paid)), "You made a donation of 50 coppers. Thank You!"));
    g.chat("bob", "/donate 200");
    bill(&g, 3, "bob", 200);
    assert!(said(
        &g.input(bill_end(3, "bob", 200, BillResult::Paid)),
        "Received a donation of 200 coppers from bob. Thank You!"
    ));
    let out = g.chat("ann", "/topdons");
    assert_eq!(window(&out).rows[1][2].text, "$ffc50");
}

/// The game server gave a number to the question.
fn bill(g: &Game, id: i64, login: &str, coppers: u32) {
    g.store.write(Write::Bill { server: "test".into(), bill: Bill { id, login: login.into(), coppers, at: g.now } });
}

fn bill_end(id: i64, login: &str, coppers: u32, result: BillResult) -> Input {
    Input::Donation { bill: Some(id), login: login.into(), coppers, result }
}

#[test]
fn a_donation_counts_once_and_only_when_it_is_paid() {
    let watched = |out: &[Action]| -> Vec<i64> {
        out.iter().filter_map(|a| if let Action::WatchBill(b) = a { Some(b.id) } else { None }).collect()
    };
    let mut g = Game::new(Settings { donations: true, ..settings() });
    g.start(&["ann", "bob"]);
    g.chat("ann", "/donate 50");
    bill(&g, 7, "ann", 50);
    // The game server was lost before the answer: nothing is known, nothing counts.
    let out = g.input(bill_end(7, "ann", 50, BillResult::Unknown("lost".into())));
    assert!(chat(&out).is_empty(), "{:?}", chat(&out));
    assert!(g.reader().donators(10).is_empty());

    // Back again, Warden asks how it ended, and the player gets no second question meanwhile.
    assert_eq!(watched(&g.start(&["ann", "bob"])), [7]);
    assert!(said(&g.chat("ann", "/donate 50"), "Answer the last donation request first!"));
    g.input(bill_end(7, "ann", 50, BillResult::Paid));
    g.input(bill_end(7, "ann", 50, BillResult::Paid));
    assert_eq!(g.reader().donators(10), [("ann".to_owned(), 50)], "told twice, counted once");
    assert!(watched(&g.start(&["ann", "bob"])).is_empty());

    // Neither a refusal, an error, nor a question that was never asked counts.
    for (id, why) in [(8, REFUSED), (9, "error")] {
        bill(&g, id, "bob", 90);
        g.input(bill_end(id, "bob", 90, BillResult::Failed(why.into())));
    }
    let failed = BillResult::Failed("Not enough coppers.".into());
    let out = g.input(Input::Donation { bill: None, login: "bob".into(), coppers: 90, result: failed });
    assert!(said(&out, "Transaction failed!") && !said(&out, "Not enough"), "{:?}", chat(&out));
    assert_eq!(g.reader().donators(10).len(), 1);

    // A window of the game that stays open: another question later, and both may be paid.
    g.chat("bob", "/donate 20");
    bill(&g, 10, "bob", 20);
    g.now += 299;
    assert!(said(&g.chat("bob", "/donate 30"), "Answer the last donation request first!"));
    g.now += 1;
    assert!(g.chat("bob", "/donate 30").iter().any(|a| matches!(a, Action::AskCoppers { .. })));
    bill(&g, 11, "bob", 30);
    g.input(bill_end(10, "bob", 20, BillResult::Paid));
    g.input(bill_end(11, "bob", 30, BillResult::Paid));
    assert_eq!(g.reader().donators(10)[1], ("bob".to_owned(), 50));

    // After a day, nobody answers any more.
    bill(&g, 12, "ann", 40);
    g.store.flush();
    g.now += 24 * 3600;
    assert!(watched(&g.start(&["ann"])).is_empty());
}

#[test]
fn donations_need_a_united_account() {
    let mut g = Game::new(Settings { donations: true, ..settings() });
    g.start(&["bob"]);
    g.input(Input::Joined(PlayerInfo { united: false, ..person("ann") }));
    let out = g.chat("ann", "/donate 100");
    assert!(said(&out, "This requires a TM United Forever account!"), "{:?}", chat(&out));
    assert!(!out.iter().any(|a| matches!(a, Action::AskCoppers { .. })));
    // Without the setting, the help does not name them.
    let helped = |g: &mut Game| {
        let out = g.chat("bob", "/help in Players");
        window(&out).rows.iter().filter(|r| ["/donate", "/topdons"].iter().any(|c| r[0].text.contains(c))).count()
    };
    assert_eq!(helped(&mut g), 2);
    let mut off = Game::with(&["bob"]);
    assert_eq!(helped(&mut off), 0);
    assert!(said(&off.chat("bob", "/topdons"), "Donations are disabled on this server!"));
}

fn news(out: &[Action]) -> Vec<News> {
    let news = |a: &Action| if let Action::News(n) = a { Some(n.clone()) } else { None };
    out.iter().filter_map(news).filter(|n| !matches!(n, News::Log { .. })).collect()
}

#[test]
fn only_personal_bests_and_public_words_leave_the_game() {
    let mut g = Game::new(Settings { news: true, activity_days: 30, ..settings() });
    g.start(&["bob"]);
    let out = g.input(Input::Joined(person("ann")));
    assert_eq!(news(&out), [News::Joined { name: "ann".into(), first_visit: true }]);

    let best = |time, gain, ranks: &str| {
        [News::Record { name: "ann".into(), map: "Map 1".into(), time, gain, ranks: ranks.into() }]
    };
    assert_eq!(news(&g.drive("ann", &[10_000, 20_000, 30_000])), best(30_000, None, "1. Local"));
    assert!(news(&g.drive("ann", &[10_000, 20_000, 31_000])).is_empty(), "slower");
    assert!(news(&g.drive("ann", &[10_000, 20_000, 30_000])).is_empty(), "the same");
    assert_eq!(news(&g.drive("ann", &[10_000, 20_000, 29_000])), best(29_000, Some(1_000), "1. Local"));

    // Faster elsewhere: a local record is not their best time.
    let known =
        vec![Record { login: "bob".into(), nickname: "bob".into(), time: 20_000, set_at: 0, checkpoints: vec![] }];
    let result = Ok(Some(RemoteRecords { records: known, stars: None, part: None }));
    g.input(Input::RemoteRecords { remote: Remote::Rpg, uid: map(1).uid, result });
    let out = g.drive("bob", &[9_000, 19_000, 28_000]);
    assert!(said(&out, "1. Local") && news(&out).is_empty());

    assert_eq!(news(&g.chat("ann", "$f00hi $$5")), [News::Chat { name: "ann".into(), text: "hi $5".into() }]);
    for hidden in ["/pm bob s3cret", "/r s3cret", "/password s3cret", "/nothing s3cret", "+++"] {
        let out = g.chat("ann", hidden);
        assert!(news(&out).is_empty(), "{hidden}");
        assert!(!out.iter().any(|a| matches!(a, Action::News(_)) && format!("{a:?}").contains("s3cret")), "{hidden}");
    }
    g.chat("boss", "/mute ann");
    let out = g.input(Input::Dashboard { id: 1, by: "boss".into(), command: "mute ann".into() });
    let log =
        |text: &str| News::Log { login: "boss".into(), name: "boss".into(), text: text.into(), failure: String::new() };
    assert!(out.contains(&Action::News(log("/admin mute ann (dashboard)"))));
    assert!(news(&g.chat("ann", "hello")).is_empty(), "nobody reads a muted player");
}

#[test]
fn nothing_leaves_the_game_when_nobody_asked() {
    let mut g = Game::with(&["ann"]);
    let out = [g.chat("ann", "hi"), g.drive("ann", &[1, 2, 3]), g.input(Input::Joined(person("bob")))].concat();
    assert!(!out.iter().any(|a| matches!(a, Action::News(_))));
}

#[test]
fn words_from_discord_are_only_words() {
    let mut g = Game::new(Settings { news: true, keep_chat: true, ..settings() });
    g.start(&["ann"]);
    let out = g.input(Input::Discord { id: 7, by: "boss".into(), command: "say hi $f00all, 5$.".into() });
    let sent = out.iter().find_map(|a| if let Action::Chat { text, .. } = a { Some(text.as_str()) } else { None });
    assert_eq!(sent, Some("$z$s[Discord] [boss$z$s] hi $$f00all, 5$$."));
    assert!(news(&out).is_empty(), "Discord has it already");
    assert!(texts(&g.chat("ann", "/chatlog")).iter().any(|r| r.contains("boss|hi $$f00all")));
    let mut say = |text: &str| g.input(Input::Dashboard { id: 8, by: "boss".into(), command: format!("say {text}") });
    assert_eq!(news(&say("hello.")), [News::Chat { name: "boss".into(), text: "hello.".into() }]);
    // The game refuses a whole message for one emoji.
    let reply = |out: &[Action]| {
        out.iter().find_map(|a| {
            if let Action::Reply { reply, .. } = a { Some((reply.ok, reply.text.concat())) } else { None }
        })
    };
    let out = say("gg. \u{1f600}");
    assert_eq!(news(&out), [News::Chat { name: "boss".into(), text: "gg.".into() }]);
    assert_eq!(reply(&out), Some((true, "Sent without the emojis: the game cannot show them.".into())));
    let out = say("\u{1f600}");
    assert!(news(&out).is_empty() && !out.iter().any(|a| matches!(a, Action::Chat { .. })));
    assert_eq!(reply(&out), Some((false, "The game cannot show emojis!".into())));
}

#[test]
fn members_of_discord_only_talk() {
    let mut g = Game::new(Settings { news: true, keep_chat: true, activity_days: 30, ..settings() });
    g.start(&["ann"]);
    let mut write = |name: &str, words: &str| {
        let out = g.input(Input::Member { id: 7, name: name.into(), words: words.into() });
        let reply =
            out.iter().find_map(|a| if let Action::Reply { reply, .. } = a { Some(reply.clone()) } else { None });
        (out, reply.unwrap())
    };
    let sent = |out: &[Action]| {
        let text = |a: &Action| if let Action::Chat { text, .. } = a { Some(text.clone()) } else { None };
        out.iter().filter_map(text).collect::<Vec<_>>()
    };
    let (out, reply) = write("$f00leo", "gg $l[http://example.org]here$l 5$.");
    assert!(reply.ok && news(&out).is_empty(), "Discord has it already");
    assert_eq!(sent(&out), ["$z$s[Discord] [$$f00leo$z$s] gg $$l[http://example.org]here$$l 5$$."]);
    // Nobody passes for somebody else, even a master admin or a player.
    let (out, _) = write("x] [ann", "hi.");
    assert_eq!(sent(&out), ["$z$s[Discord] [x) (ann$z$s] hi."]);
    let (out, _) = write("boss", "say hello.");
    assert_eq!(sent(&out), ["$z$s[Discord] [boss$z$s] say hello."]);
    for words in ["/admin next", "/kick ann", "  /relaunch", "//", "", " "] {
        let (out, reply) = write("boss", words);
        assert!(!reply.ok && sent(&out).is_empty() && calls(&out).is_empty(), "{words}");
        assert!(!out.contains(&Action::Restart));
    }
    assert!(texts(&g.chat("ann", "/chatlog")).iter().any(|r| r.contains("gg $$l[http://example.org]")));
}

#[test]
fn the_owner_runs_the_server_from_discord() {
    let mut g = Game::with(&["ann", "bob"]);
    g.wait(60);
    let ask = |g: &mut Game, by: &str, command: &str| {
        let out = g.input(Input::Discord { id: 7, by: by.into(), command: command.into() });
        let reply =
            out.iter().find_map(|a| if let Action::Reply { reply, .. } = a { Some(reply.clone()) } else { None });
        (out, reply.unwrap())
    };
    for command in ["next", "restart", "relaunch"] {
        let (out, reply) = ask(&mut g, "ann", command);
        assert!(!reply.ok && reply.confirm.is_none() && chat(&out).is_empty(), "{command}: not a master admin");
        let (out, reply) = ask(&mut g, "boss", command);
        assert!(!reply.ok && chat(&out).is_empty() && calls(&out).is_empty(), "{command}");
        assert!(!out.contains(&Action::Restart));
        assert_eq!(reply.confirm.unwrap().command, format!("{command} confirm"));
    }
    let (out, reply) = ask(&mut g, "boss", "relaunch confirm");
    assert!(reply.ok && out.contains(&Action::Restart));
    let (out, reply) = ask(&mut g, "boss", "kick ann being rude");
    assert!(reply.ok && said(&out, "boss kicked ann!"), "{reply:?}");
    assert_eq!(calls(&out), ["Kick ann"]);
    let (_, reply) = ask(&mut g, "boss", "kick nobody");
    assert!(!reply.ok);
    let (out, reply) = ask(&mut g, "boss", "next confirm");
    assert!(reply.ok && !calls(&out).is_empty());

    // Nobody loses anything, but Warden still asks.
    let mut g = Game::with(&[]);
    let (_, reply) = ask(&mut g, "boss", "restart");
    assert!(reply.confirm.is_none());
    let (out, reply) = ask(&mut g, "boss", "relaunch");
    assert!(reply.confirm.is_some() && !out.contains(&Action::Restart));
}

#[test]
fn discord_only_has_some_commands() {
    let mut g = weekly(&["ann"]);
    g.wait(60);
    let mut ask = |by: &str, command: &str| {
        let out = g.input(Input::Discord { id: 7, by: by.into(), command: command.into() });
        let reply =
            out.iter().find_map(|a| if let Action::Reply { reply, .. } = a { Some(reply.clone()) } else { None });
        (out, reply.unwrap())
    };
    let (out, reply) = ask("boss", "thisweek uid:uid2");
    assert!(reply.ok && said(&out, "Track of the Week: Map 2"));
    let (_, reply) = ask("boss", "nextweek uid:uid3");
    assert_eq!((reply.ok, &reply.text[0][..]), (true, "Next Track of the Week: Map 3"));
    for (by, command) in [
        ("ann", "thisweek uid:uid1"),
        ("boss", "thisweek uid:nothing"),
        ("boss", "thisweek 1"),
        ("boss", "ban ann"),
        ("boss", "mode laps now"),
        ("boss", "previous"),
        ("ann", "kick ann"),
        ("ann", "say hello"),
        ("boss", "say /kick ann"),
        ("boss", "say"),
    ] {
        let (out, reply) = ask(by, command);
        assert!(!reply.ok && chat(&out).is_empty() && calls(&out).is_empty(), "{command}");
    }
    let chosen = |g: &Game| g.store.reader().unwrap().weekly_tracks("test", 1)[0].uid.clone();
    assert_eq!(chosen(&g), "uid2");
    let (_, reply) = from_dashboard(&mut g, "boss", "thisweek uid:uid1");
    assert!(reply.unwrap().ok);
    assert_eq!(chosen(&g), "uid1");
}

#[test]
fn a_relaunch_knows_who_only_watches() {
    let mut g = Game::with(&["ann"]);
    g.store.flush();
    g.relaunch(settings());
    let bob = PlayerInfo { spectator: true, ..person("bob") };
    g.input(Input::Started { map: map(1), maps: vec![map(1)], players: vec![person("ann"), bob], ranking: vec![] });
    g.chat("bob", "hi");
    g.now += 600;
    let time = |out: &[Action], watching: bool| -> i64 {
        out.iter()
            .filter_map(|a| match a {
                Action::Save(Write::PlayTime { login, spectating, seconds, .. })
                    if login == "bob" && *spectating == watching =>
                {
                    Some(*seconds)
                }
                _ => None,
            })
            .sum()
    };
    let out = g.input(Input::Left { login: "bob".into() });
    assert_eq!((time(&out, false), time(&out, true)), (0, 600));
}
