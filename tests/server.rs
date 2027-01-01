//! Warden as a whole, against a stand-in for the game server and the web sites.

mod support;

use std::{
    os::unix::fs::PermissionsExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use support::{FakeServer, replay_file, track_file, way_of, ways_file, web};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, watch},
    task::JoinHandle,
};
use warden::{
    config::{Config, Ranking},
    game::{MapInfo, PAYMENT, replays::TmxTrack},
    rpc::Value,
    server::{self, Shared, now},
    store::{Bill, Store, WeeklyPlace, Write},
    ui::action,
};

struct Running {
    store: Store,
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
    restart: mpsc::Receiver<()>,
}

impl Running {
    fn start(config: &str, tmx_url: &str) -> Self {
        let _ = tracing_subscriber::fmt().with_test_writer().with_env_filter("warden=debug").try_init();
        let config = Config::parse(config).unwrap();
        let (store, _) = Store::start(&config.database).unwrap();
        let shared = Arc::new(Shared::new(config, store.clone(), tmx_url).unwrap());
        let (stop, stopped) = watch::channel(false);
        let (ask, restart) = mpsc::channel(1);
        let task = tokio::spawn(async move {
            let mut all = tokio::task::JoinSet::new();
            for s in shared.config.servers.clone() {
                all.spawn(server::run(shared.clone(), s, stopped.clone(), ask.clone()));
            }
            tokio::spawn(warden::dashboard::listen(shared.clone()));
            tokio::spawn(warden::services::ranking::keep(shared.clone()));
            while let Some(end) = all.join_next().await {
                end.unwrap().unwrap();
            }
        });
        Self { store, stop, task, restart }
    }

    async fn stop(self) {
        self.stop.send(true).unwrap();
        self.task.await.unwrap();
        self.store.flush();
    }
}

fn config(dir: &std::path::Path, tmrpg: &str, servers: &[&FakeServer], more: &str) -> String {
    let mut text = format!(
        "database = {:?}\nmaster_admins = [\"boss\"]\n[tmrpg]\nurl = \"{tmrpg}\"\nsend = true\nupload_hosts = [\"127.0.0.1\"]\n",
        dir.join("w.db")
    );
    for (i, s) in servers.iter().enumerate() {
        text += &format!("[[servers]]\nkey = \"s{i}\"\naddress = \"{}\"\npassword = \"secret\"\n{more}", s.address);
    }
    text
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timeout: {what}");
}

fn no_site(_: &str, _: &str) -> (u16, Vec<u8>) {
    (404, vec![])
}

#[tokio::test]
async fn a_whole_evening() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let site_down = Arc::new(AtomicBool::new(true));
    let down = site_down.clone();
    let (site, requests) = web(move |request, base| match request {
        "GET /api/pyxaseco/maps/uid1/records" => {
            (200, br#"{"challenge_uid":"uid1","stars":3,"records":[{"login":"x","best_score":20000}]}"#.to_vec())
        }
        "POST /createReplayUrl" if down.load(Ordering::SeqCst) => (503, vec![]),
        "POST /createReplayUrl" => (200, format!("{{\"url\":\"{base}/upload?signature=1\"}}").into_bytes()),
        "PUT /upload?signature=1" => (200, vec![]),
        _ => (404, vec![]),
    })
    .await;
    let text = config(dir.path(), &site, &[&game], "");
    let warden = Running::start(&text, "http://127.0.0.1:1");
    game.expect("SetTimeAttackLimit", "").await;
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(requests.lock().unwrap().is_empty(), "nobody is here, no site is read");

    game.join("ann");
    game.expect("ChatSendServerMessage", "New Player: ann joined").await;
    game.expect("SendDisplayManialinkPageToLogin", "20.00").await;

    // A record, sent to the site although it is down at first.
    for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time);
    }
    game.finish("ann", &[10_000, 20_000, 30_000]);
    game.expect("ChatSendServerMessage", "ann finished in 30.00: 1. Local, 2. RPG").await;
    until("first try", || requests.lock().unwrap().iter().any(|(r, _)| r.starts_with("POST"))).await;
    assert_eq!(warden.store.reader().unwrap().outbox_counts("tmrpg"), (1, 0), "the replay still waits");

    // The connection drops in the middle of a run, then Warden itself restarts.
    game.checkpoint("ann", 0, 9_000);
    let reader = warden.store.reader().unwrap();
    until("run saved", || reader.live_run("s0", "ann", "uid1") == Some(vec![9_000])).await;
    game.cut();
    until("reconnection", || game.count("Authenticate", "") == 2).await;
    warden.stop().await;
    let mut warden = Running::start(&text, "http://127.0.0.1:1");
    until("second start", || game.count("GetCurrentRanking", "") == 3).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    game.checkpoint("ann", 1, 18_000);
    game.checkpoint("ann", 2, 27_000);
    game.finish("ann", &[9_000, 18_000, 27_000]);
    game.expect("ChatSendServerMessage", "ann finished in 27.00 (-3.00)").await;
    assert_eq!(game.count("ChatSendServerMessage", "ann joined"), 1);

    // The site is back: the best replay leaves, once.
    site_down.store(false, Ordering::SeqCst);
    let reader = warden.store.reader().unwrap();
    until("delivery", || requests.lock().unwrap().iter().any(|(r, _)| r.starts_with("PUT"))).await;
    until("empty outbox", || reader.outbox_counts("tmrpg") == (0, 0)).await;
    let sent: Vec<_> = requests.lock().unwrap().iter().filter(|(r, _)| r.starts_with("PUT")).cloned().collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, b"GBX replay of ann");
    let left = std::fs::read_dir(dir.path().join("Replays/Warden")).unwrap().count();
    assert_eq!(left, 0, "sent replays do not pile up");
    assert_eq!(reader.records("uid1")[0].checkpoints, [9_000, 18_000, 27_000]);

    // A queued map comes next.
    game.chat("ann", "/nextmap");
    game.expect("ChatSendServerMessageToLogin", "The next track will be Map 2 & co.").await;
    game.chat("ann", "/juke 3");
    game.expect("ChatSendServerMessage", "Map 3 & co").await;
    game.chat("ann", "/skip");
    until("map 3", || game.state.lock().unwrap().current == 2).await;

    game.join("boss");
    game.expect("ChatSendServerMessage", "MasterAdmin: boss joined").await;
    game.chat("boss", "/admin relaunch");
    warden.restart.recv().await.unwrap();
    warden.stop().await;
}

#[tokio::test]
async fn the_map_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    // The game server goes to another map by itself.
    game.state.lock().unwrap().current = 1;
    game.change_to(support::challenge(2));
    until("return", || game.state.lock().unwrap().current == 0).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(game.count("NextChallenge", ""), 1);
    warden.stop().await;
}

#[tokio::test]
async fn the_ways_of_the_cars_tell_their_checkpoints() {
    ways_are_read("", ["SaveCurrentReplay", "SaveBestGhostsReplay"], ("ann", &RUN)).await;
}

#[tokio::test]
async fn a_run_that_finished_is_read_alone_when_all_of_them_take_too_long() {
    // What the file says besides the time and the way does not matter.
    for saved in [("ann", &RUN[..]), ("someone", &RUN), ("ann", &RUN[3..]), ("ann", &[390, 810, 1_190, 1_600])] {
        ways_are_read("[sections]\npause = 1\n", ["SaveBestGhostsReplay", "SaveCurrentReplay"], saved).await;
    }
}

const RUN: [u32; 4] = [400, 800, 1_200, 1_600];

/// The first of these calls is used, and not the other one. `saved` is the player and the times in
/// the replay of the run.
async fn ways_are_read(more: &str, [used, other]: [&str; 2], saved: (&str, &[u32])) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Challenges")).unwrap();
    std::fs::write(dir.path().join("Challenges/1.Challenge.Gbx"), track_file()).unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let mut map = support::challenge(1);
    if let Value::Struct(m) = &mut map {
        m.iter_mut().find(|(k, _)| k == "NbCheckpoints").unwrap().1 = 4.into();
    }
    // The second and the third checkpoint come first. The race is as long as the test.
    let places = [
        (0, [300.0, 30.0, 720.0]),
        (350, [368.0, 28.0, 696.0]),
        (450, [368.0, 28.0, 680.0]),
        (750, [400.0, 45.0, 712.0]),
        (850, [400.0, 45.0, 728.0]),
        (1_150, [344.0, 20.0, 656.0]),
        (1_250, [328.0, 20.0, 656.0]),
        (1_550, [424.0, 45.0, 752.0]),
        (1_650, [440.0, 45.0, 752.0]),
    ];
    let points: Vec<_> = (0..=1_650_u32)
        .step_by(10)
        .map(|t| {
            let next = places.iter().position(|p| p.0 >= t).unwrap().max(1);
            let ((from, a), (to, b)) = (places[next - 1], places[next]);
            let part = (t - from) as f32 / (to - from) as f32;
            (5_000 + t, [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part))
        })
        .collect();
    {
        let mut state = game.state.lock().unwrap();
        state.maps[0] = map;
        state.ways = ways_file(&[way_of("ann", &points, 17)]);
        // Its clock begins with the run.
        let run: Vec<_> = points.iter().map(|(t, place)| (t - 5_000, *place)).collect();
        state.best = Some([replay_file("uid1", saved.0, saved.1, false), way_of("ann", &run, 17)].concat());
    }

    // tmrpg.com wants the run too, when it is read alone.
    let alone = used == "SaveBestGhostsReplay";
    let (site, requests) = web(move |request, base| match request {
        "GET /api/pyxaseco/maps/uid1/records" if alone => {
            (200, br#"{"challenge_uid":"uid1","stars":3,"records":[]}"#.to_vec())
        }
        "POST /createReplayUrl" => (200, format!("{{\"url\":\"{base}/upload?signature=1\"}}").into_bytes()),
        "PUT /upload?signature=1" => (200, vec![]),
        _ => no_site(request, base),
    })
    .await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], more), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    game.expect("ChatSendServerMessage", "ann joined").await;
    let asked = |what: &str| requests.lock().unwrap().iter().filter(|(r, _)| r.contains(what)).count();
    until("records", || asked("/records") > 0).await;
    let start = tokio::time::Instant::now();
    for (i, time) in RUN.into_iter().enumerate() {
        tokio::time::sleep_until(start + Duration::from_millis(time as u64)).await;
        game.checkpoint("ann", i as i32, time as i32);
    }
    game.finish("ann", &RUN.map(|t| t as i32));
    let reader = warden.store.reader().unwrap();
    until("route", || !reader.drives("uid1").routes.is_empty()).await;
    let routes = reader.drives("uid1").routes;
    assert_eq!((routes[0].gates.as_slice(), routes[0].time), (&[2, 3, 1, u16::MAX][..], Some(1_600)));
    assert!(game.count(used, "") > 0 && game.count(other, "") == 0);
    if alone {
        until("upload", || asked("PUT") == 1).await;
        assert_eq!(game.count(used, ""), 1, "one file for both");
    }
    let folder = if used == "SaveCurrentReplay" { "Replays/My server/Autosaves" } else { "Replays" };
    let files = std::fs::read_dir(dir.path().join(folder)).unwrap().flatten().filter(|f| f.path().is_file());
    assert_eq!(files.count(), 0, "the files do not pile up");
    warden.stop().await;
}

#[tokio::test]
async fn servers_do_not_mix() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&a, &b], ""), "");
    for s in [&a, &b] {
        until("start", || s.count("GetCurrentRanking", "") > 0).await;
    }
    a.join("ann");
    b.join("bob");
    a.expect("ChatSendServerMessage", "ann joined").await;
    b.expect("ChatSendServerMessage", "bob joined").await;
    a.chat("ann", "/juke 2");
    a.expect("ChatSendServerMessage", "added to the jukebox by").await;
    assert_eq!(b.count("ChatSendServerMessage", "ann"), 0);
    let reader = warden.store.reader().unwrap();
    until("queue", || reader.queue("s0").len() == 1).await;
    assert!(reader.queue("s1").is_empty());

    // A rank holds on both, without a relaunch.
    a.join("boss");
    a.expect("ChatSendServerMessage", "boss joined").await;
    a.chat("boss", "/friend bob");
    until("rank", || !reader.ranks().is_empty()).await;
    tokio::time::sleep(std::time::Duration::from_secs(7)).await;
    let skips = b.count("NextChallenge", "");
    b.chat("bob", "/next");
    until("bob is a friend on the other server", || b.count("NextChallenge", "") > skips).await;

    // One loses its game server: the other goes on, and the first comes back.
    a.cut();
    b.chat("bob", "/juke 3");
    b.expect("ChatSendServerMessage", "added to the jukebox by").await;
    let starts = a.count("GetCurrentRanking", "");
    until("back", || a.count("GetCurrentRanking", "") > starts || a.count("Authenticate", "") > 1).await;
    warden.stop().await;
}

#[tokio::test]
async fn open_servers_lead_to_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let start = || FakeServer::start(dir.path().to_owned());
    let (a, b, private) = (start().await, start().await, start().await);
    let (site, _) = web(no_site).await;
    let mut text = config(dir.path(), &site, &[&a, &b, &private], "");
    for (i, name) in ["Big", "Mini", "Secret"].into_iter().enumerate() {
        let key = format!("key = \"s{i}\"\n");
        text = text.replace(&key, &format!("{key}names = [\"$f70{name}\"]\nname_minutes = 20\n"));
    }
    text += "access = \"members\"\n";
    let warden = Running::start(&text, "");
    for s in [&a, &b, &private] {
        until("start", || s.count("GetCurrentRanking", "") > 0).await;
    }
    let panel = "SendDisplayManialinkPageToLogin";
    a.join("ann");
    private.join("boss");
    a.expect(panel, r#"text="Mini""#).await;
    private.expect(panel, r#"text="Mini""#).await;
    private.expect(panel, r#"text="Big""#).await;
    b.join("bob");
    a.expect(panel, "1 player").await;
    for s in [&a, &b] {
        assert_eq!(s.count(panel, "Secret"), 0);
    }
    b.expect(panel, r#"text="Big""#).await;
    assert_eq!(b.count(panel, r#"text="Mini""#), 0, "not to itself");
    warden.stop().await;
}

/// The game keeps the pages of the server a player comes from.
#[tokio::test]
async fn nothing_stays_from_the_server_before() {
    let dir = tempfile::tempdir().unwrap();
    let (timed, private) =
        (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let (site, _) = web(no_site).await;
    let text = config(dir.path(), &site, &[&timed, &private], "");
    let text = text.replace("key = \"s0\"\n", "key = \"s0\"\ntime_limit = 60\n") + "access = \"members\"\n";
    let warden = Running::start(&text, "");
    for s in [&timed, &private] {
        until("start", || s.count("GetCurrentRanking", "") > 0).await;
    }
    let panel = "SendDisplayManialinkPageToLogin";
    let no_clock = r#"<manialink id="22"></manialink>"#;
    let has_clock = |p: &String| p.starts_with(r#"<manialink id="22">"#) && p != no_clock;
    // The pages for a player, in their order.
    let pages = |s: &FakeServer, login: &str| -> Vec<String> {
        s.calls(panel).iter().filter(|p| p[0].str() == login).map(|p| p[1].str().to_owned()).collect()
    };
    timed.join("boss");
    until("the time left", || pages(&timed, "boss").iter().any(has_clock)).await;
    timed.emit("PlayerDisconnect", vec!["boss".into()]);
    timed.expect("ChatSendServerMessage", "boss left").await;

    private.join("boss");
    private.expect(panel, no_clock).await;
    let sent = pages(&private, "boss");
    let sweeps: Vec<usize> = (0..sent.len()).filter(|&i| sent[i].contains(no_clock)).collect();
    assert_eq!(sweeps.len(), 1, "a single page: {sent:#?}");
    let (before, sweep) = (&sent[..sweeps[0]], &sent[sweeps[0]]);
    assert!(before.iter().any(|p| p.starts_with(r#"<manialink id="7">"#)), "the panels come first");
    assert!(!sweep.contains(r#"id="7""#), "and stay: {sweep}");
    assert!(!sent.iter().any(has_clock));

    // The other way, the time left comes and is not taken away.
    private.emit("PlayerDisconnect", vec!["boss".into()]);
    private.expect("ChatSendServerMessage", "boss left").await;
    let seen = pages(&timed, "boss").len();
    timed.join("boss");
    until("the time left", || pages(&timed, "boss")[seen..].iter().any(has_clock)).await;
    until("the sweep", || {
        pages(&timed, "boss")[seen..]
            .iter()
            .any(|p| p.starts_with("<manialinks><manialink id=") && !p.contains("custom_ui"))
    })
    .await;
    assert!(!pages(&timed, "boss").iter().any(|p| p.contains(no_clock)));

    // A stranger who waits at the door has nothing else than its window.
    private.join("stranger");
    until("the door", || pages(&private, "stranger").iter().any(|p| p.contains(no_clock))).await;
    let sent = pages(&private, "stranger");
    assert!(sent[0].starts_with(r#"<manialink id="1"><"#) && !sent[1].contains(r#"id="1""#), "{sent:#?}");
    warden.stop().await;
}

#[tokio::test]
async fn a_map_is_added_from_tmx() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(|request, _| match request {
        "GET /trackgbx/123" => (200, br#"GBX....<header type="challenge"><ident uid="uid9" name="Nine" author="a"/><desc envir="Stadium"/><times authortime="5"/></header>"#.to_vec()),
        "GET /trackgbx/503" => (503, vec![]),
        "GET /api/pyxaseco/maps/uid9/records" => (200, br#"{"challenge_uid":"uid9","stars":1,"records":[]}"#.to_vec()),
        _ => (404, vec![]),
    })
    .await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), &site);
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("boss");
    game.expect("ChatSendServerMessage", "boss joined").await;
    game.chat("boss", "/admin add 404");
    game.expect("ChatSendServerMessageToLogin", "No such track on TMX!").await;
    game.chat("boss", "/admin add 503");
    game.expect("ChatSendServerMessageToLogin", "TMX is not responding, try again later!").await;
    game.chat("boss", "/admin add 123");
    game.expect("ChatSendServerMessage", "adds track: Nine").await;
    game.expect("SaveMatchSettings", "MatchSettings/warden.txt").await;
    assert!(dir.path().join("Challenges/Warden/123.Challenge.Gbx").is_file());
    game.chat("boss", "/next");
    until("new map", || game.state.lock().unwrap().current == 3).await;
    warden.stop().await;
}

/// The tracks that the database gives to the server, by their number.
fn tracks_of(store: &Store, folder: &std::path::Path) -> Vec<u32> {
    store.flush();
    let db = rusqlite::Connection::open(folder.join("w.db")).unwrap();
    let mut list = db.prepare("SELECT uid FROM server_maps").unwrap();
    let uids = list.query_map([], |r| r.get::<_, String>(0)).unwrap();
    let mut numbers: Vec<u32> = uids.map(|uid| uid.unwrap()[3..].parse().unwrap()).collect();
    numbers.sort_unstable();
    numbers
}

#[tokio::test]
async fn a_removed_map_does_not_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("boss");
    game.expect("ChatSendServerMessage", "boss joined").await;
    let read = game.count("GetChallengeList", "");
    game.chat("boss", "/admin remove uid:uid2 confirm");
    until("the list", || game.count("GetChallengeList", "") > read).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(game.count("RemoveChallenge", "2.Challenge.Gbx"), 1);
    assert_eq!(tracks_of(&warden.store, dir.path()), [1, 3]);
    warden.stop().await;
}

#[tokio::test]
async fn shuffled_tracks_are_all_still_there() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("boss");
    game.expect("ChatSendServerMessage", "boss joined").await;
    let read = game.count("GetChallengeList", "");
    game.chat("boss", "/shuffle confirm");
    game.expect("ChatSendServerMessage", "boss shuffles the tracks!").await;
    game.expect("SaveMatchSettings", "MatchSettings/warden.txt").await;
    until("the list", || game.count("GetChallengeList", "") > read).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(game.count("ChooseNextChallengeList", ""), 1);
    assert_eq!(game.count("NextChallenge", ""), 0, "the race goes on");
    assert_eq!(tracks_of(&warden.store, dir.path()), [1, 2, 3]);
    warden.stop().await;
}

#[tokio::test]
async fn a_list_that_changes_while_it_is_read_is_read_again() {
    // With 500 tracks, the list becomes shorter than what is asked next.
    for (count, leaving) in [(1_000, vec![700, 5]), (500, vec![5])] {
        let dir = tempfile::tempdir().unwrap();
        let game = FakeServer::start(dir.path().to_owned()).await;
        {
            let mut state = game.state.lock().unwrap();
            state.maps = (1..=count).map(support::challenge).collect();
            state.leaving = leaving.iter().map(|n| format!("Challenges/{n}.Challenge.Gbx")).collect();
        }
        let (site, _) = web(no_site).await;
        let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
        until("start", || game.count("GetCurrentRanking", "") > 0).await;
        until("the list", || !tracks_of(&warden.store, dir.path()).is_empty()).await;
        let left: Vec<u32> = (1..=count).filter(|n| !leaving.contains(n)).collect();
        assert_eq!(tracks_of(&warden.store, dir.path()), left);
        warden.stop().await;
    }
}

/// Dedimania, with these records on every track.
fn dedimania(request: &str, records: &[(&str, i32)]) -> (u16, Vec<u8>) {
    use warden::rpc::{Value, xml};
    if request != "POST /Dedimania" {
        return (404, vec![]);
    }
    let one = |v: Value| Value::Array(vec![v]);
    let record = |&(login, time): &(&str, i32)| support::members(vec![("Login", login.into()), ("Best", time.into())]);
    let map = support::members(vec![("Records", Value::Array(records.iter().map(record).collect()))]);
    (200, xml::encode_response(&Value::Array(vec![one(true.into()), one(map), one(true.into())])).into_bytes())
}

#[tokio::test]
async fn dedimania_gets_the_times_once_the_map_is_over() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    // Somebody is faster, so these times are not the first ones.
    let (site, requests) = web(|request, _| dedimania(request, &[("zed", 20_000)])).await;
    let account = format!(
        "[servers.dedimania]\nurl = \"{site}/Dedimania\"\nlogin = \"s\"\npassword = \"p\"\nnation = \"FRA\"\nsend = true\n"
    );
    let warden = Running::start(&config(dir.path(), &site, &[&game], &account), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    let sent = |method: &str| {
        let unpack = |body: &[u8]| {
            use std::io::Read;
            let mut text = String::new();
            flate2::read::GzDecoder::new(body).read_to_string(&mut text).unwrap();
            text
        };
        let r = requests.lock().unwrap();
        r.iter().filter(|(r, _)| r == "POST /Dedimania").filter(|(_, b)| unpack(b).contains(method)).count()
    };
    until("records read", || sent("dedimania.CurrentChallenge") == 1).await;
    for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time);
    }
    game.finish("ann", &[10_000, 20_000, 30_000]);
    game.expect("ChatSendServerMessage", "1. Local").await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(sent("dedimania.ChallengeRaceTimes"), 0, "the map is still played");
    game.chat("ann", "/skip");
    until("times sent", || sent("dedimania.ChallengeRaceTimes") == 1).await;
    let reader = warden.store.reader().unwrap();
    until("empty outbox", || reader.outbox_counts("dedimania") == (0, 0)).await;
    warden.stop().await;
}

#[tokio::test]
async fn dedimania_gets_the_times_when_the_track_is_restarted() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    // Somebody is faster, so these times are not the first ones.
    let (site, requests) = web(|request, _| dedimania(request, &[("zed", 20_000)])).await;
    let account = format!(
        "[servers.dedimania]\nurl = \"{site}/Dedimania\"\nlogin = \"s\"\npassword = \"p\"\nnation = \"FRA\"\nsend = true\n"
    );
    let text = config(dir.path(), &site, &[&game], &account);
    let asked =
        |method: &str| modes(&requests).iter().filter(|calls| calls.iter().any(|(name, _)| name == method)).count();
    let times = || asked("dedimania.ChallengeRaceTimes");
    let drive = |end: i32| {
        for (i, time) in [10_000, 20_000, end].into_iter().enumerate() {
            game.checkpoint("ann", i as i32, time);
        }
        game.finish("ann", &[10_000, 20_000, end]);
    };
    let warden = Running::start(&text, "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    game.join("boss");
    until("records read", || asked("dedimania.CurrentChallenge") == 1).await;
    drive(30_000);
    game.expect("ChatSendServerMessage", "1. Local").await;

    // The race goes on after a relaunch of Warden.
    warden.stop().await;
    let warden = Running::start(&text, "");
    until("records read again", || asked("dedimania.CurrentChallenge") == 2).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(times(), 0, "the race goes on");

    game.chat("boss", "/restart");
    until("time sent", || times() == 1).await;
    let reader = warden.store.reader().unwrap();
    until("empty outbox", || reader.outbox_counts("dedimania") == (0, 0)).await;

    // A better one waits for the end of the new race, and leaves once.
    until("racing", || !game.state.lock().unwrap().changing).await;
    drive(29_000);
    until("waiting", || reader.outbox_counts("dedimania") == (1, 0)).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(times(), 1, "the new race goes on");
    game.chat("boss", "/restart");
    until("better time sent", || times() == 2).await;
    until("empty outbox again", || reader.outbox_counts("dedimania") == (0, 0)).await;
    until("racing again", || !game.state.lock().unwrap().changing).await;
    game.chat("boss", "/next");
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(times(), 2, "nothing twice");
    warden.stop().await;
}

/// Who is said to come and leave, on a server with these settings.
async fn presence(access: &str, more: &str) -> Vec<String> {
    use std::io::Read;
    use warden::rpc::xml;
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| dedimania(request, &[])).await;
    let settings = format!(
        "{access}[servers.dedimania]\nurl = \"{site}/Dedimania\"\nlogin = \"s\"\npassword = \"p\"\nnation = \"FRA\"\nsend = true\n{more}"
    );
    let warden = Running::start(&config(dir.path(), &site, &[&game], &settings), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("boss");
    // Not a message: they may be there already when Warden starts.
    game.expect("SendDisplayManialinkPageToLogin", "").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    game.emit("PlayerDisconnect", vec!["boss".into()]);
    game.expect("ChatSendServerMessage", "left after").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    warden.stop().await;

    let mut told = Vec::new();
    for (_, body) in requests.lock().unwrap().iter().filter(|(r, _)| r == "POST /Dedimania") {
        let mut text = Vec::new();
        flate2::read::GzDecoder::new(&body[..]).read_to_end(&mut text).unwrap();
        let Ok(xml::Message::Call(call)) = xml::decode(&text) else { panic!("not a call") };
        for c in call.params[0].items() {
            let p = |i: usize| c.get("params").at(i).str().to_owned();
            match c.get("methodName").str() {
                "dedimania.PlayerArrive" => told.push(format!("arrive {} {} {} {}", p(0), p(1), p(2), p(3))),
                "dedimania.PlayerLeave" => told.push(format!("leave {} {}", p(0), p(1))),
                _ => {}
            }
        }
    }
    told
}

#[tokio::test]
async fn dedimania_hears_who_plays_on_an_open_server() {
    let (members, allowed) = ("access = \"members\"\n", "tell_players = true\n");
    let both = ["arrive TMF boss $0f0boss FRA", "leave TMF boss"];
    let (open, off, closed, told) = tokio::join!(
        presence("", ""),
        presence("", "tell_players = false\n"),
        presence(members, ""),
        presence(members, allowed)
    );
    assert_eq!(open, both);
    assert!(off.is_empty() && closed.is_empty(), "{off:?} {closed:?}");
    assert_eq!(told, both);
}

/// Drives a new first record, then plays another track. Gives the times sent during the race and in
/// all, and what still waits.
async fn first_record(taken: bool, more: &str) -> (usize, usize, i64) {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let driven = Arc::new(AtomicBool::new(false));
    let shows = driven.clone();
    let (site, requests) = web(move |request, _| {
        let there = taken && shows.load(Ordering::SeqCst);
        dedimania(request, if there { &[("ann", 30_000)] } else { &[] })
    })
    .await;
    let account = format!(
        "[servers.dedimania]\nurl = \"{site}/Dedimania\"\nlogin = \"s\"\npassword = \"p\"\nnation = \"FRA\"\nsend = true\n{more}"
    );
    let asked =
        |method: &str| modes(&requests).iter().filter(|calls| calls.iter().any(|(name, _)| name == method)).count();
    let warden = Running::start(&config(dir.path(), &site, &[&game], &account), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    until("records read", || asked("dedimania.CurrentChallenge") == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    driven.store(true, Ordering::SeqCst);
    for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time);
    }
    game.finish("ann", &[10_000, 20_000, 30_000]);
    game.expect("ChatSendServerMessage", "1. Dedimania").await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    let during = asked("dedimania.ChallengeRaceTimes");
    game.chat("ann", "/skip");
    until("next track", || asked("dedimania.CurrentChallenge") == 2).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let waits = warden.store.reader().unwrap().outbox_counts("dedimania");
    assert_eq!(waits.1, 0, "nothing is given up");
    warden.stop().await;
    (during, asked("dedimania.ChallengeRaceTimes"), waits.0)
}

#[tokio::test]
async fn dedimania_gets_a_first_record_at_once() {
    let off = "send_during_map = false\n";
    let (taken, refused, later) =
        tokio::join!(first_record(true, ""), first_record(false, ""), first_record(true, off));
    assert_eq!(taken, (1, 1, 0), "once");
    // It leaves again a minute later at the soonest.
    assert_eq!(refused, (1, 1, 1), "kept for the end of the race");
    assert_eq!(later, (0, 1, 0), "only at the end");
}

/// Name and game mode of each call to Dedimania that has one, by request.
fn modes(requests: &support::Requests) -> Vec<Vec<(String, i64)>> {
    use std::io::Read;
    use warden::rpc::xml;
    let read = |body: &[u8]| {
        let mut text = Vec::new();
        flate2::read::GzDecoder::new(body).read_to_end(&mut text).unwrap();
        let Ok(xml::Message::Call(call)) = xml::decode(&text) else { panic!("not a call") };
        let mode = |c: &warden::rpc::Value| {
            let name = c.get("methodName").str().to_owned();
            let place = match name.as_str() {
                "dedimania.CurrentChallenge" | "dedimania.ChallengeRaceTimes" => 5,
                "dedimania.UpdateServerPlayers" => 1,
                _ => return None,
            };
            Some((name, c.get("params").at(place).int()))
        };
        call.params[0].items().iter().filter_map(mode).collect()
    };
    let requests = requests.lock().unwrap();
    let all = requests.iter().filter(|(r, _)| r == "POST /Dedimania").map(|(_, body)| read(body));
    all.filter(|calls: &Vec<(String, i64)>| !calls.is_empty()).collect()
}

#[tokio::test]
async fn rounds_is_only_announced_to_read_and_never_for_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| match request {
        "POST /Dedimania" => {
            use warden::rpc::{Value, xml};
            let one = |v: Value| Value::Array(vec![v]);
            let checks = Value::Array([9_000, 19_000, 28_000].map(Value::Int).into());
            let record =
                support::members(vec![("Login", "zed".into()), ("Best", Value::Int(28_000)), ("Checks", checks)]);
            let map = support::members(vec![("Records", Value::Array(vec![record]))]);
            let answers = vec![one(true.into()), one(map.clone()), one(map), one(true.into())];
            (200, xml::encode_response(&Value::Array(answers)).into_bytes())
        }
        "GET /api/pyxaseco/maps/uid1/records" => {
            (200, br#"{"challenge_uid":"uid1","stars":1,"records":[{"login":"yan","best_score":29000}]}"#.to_vec())
        }
        _ => (404, vec![]),
    })
    .await;
    let account = format!(
        "[servers.dedimania]\nurl = \"{site}/Dedimania\"\nlogin = \"s\"\npassword = \"p\"\nnation = \"FRA\"\nsend = true\n"
    );
    let warden = Running::start(&config(dir.path(), &site, &[&game], &account), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    until("both modes read", || modes(&requests).len() == 2).await;
    for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time);
    }
    game.finish("ann", &[10_000, 20_000, 30_000]);
    game.expect("ChatSendServerMessage", "1. Local").await;
    game.chat("ann", "/skip");
    let is_time = |calls: &Vec<(String, i64)>| calls[0].0 == "dedimania.ChallengeRaceTimes";
    until("times sent", || modes(&requests).iter().any(is_time)).await;
    warden.stop().await;

    let all = modes(&requests);
    let current = |mode| ("dedimania.CurrentChallenge".to_owned(), mode);
    assert_eq!(all[1], [current(0), current(1)], "Time Attack again in the same request");
    assert!(all.iter().all(|calls| calls.last().unwrap().1 == 1), "never left in Rounds");
    assert!(all.iter().filter(|c| is_time(c)).all(|c| *c == [("dedimania.ChallengeRaceTimes".to_owned(), 1)]));
}

#[tokio::test]
async fn a_wrong_password_is_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let text = config(dir.path(), &site, &[&game], "").replace("secret", "wrong");
    let warden = Running::start(&text, "");
    until("two tries", || game.count("Authenticate", "") >= 2).await;
    assert_eq!(game.count("EnableCallbacks", ""), 0);
    warden.stop().await;
}

#[tokio::test]
async fn an_rpg_record_gets_its_checkpoints_from_tmx() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| match request {
        "GET /api/pyxaseco/maps/uid1/records" => (
            200,
            br#"{"challenge_uid":"uid1","stars":1,"records":[{"login":"zed","nickname_raw":"Zed","best_score":28000}]}"#.to_vec(),
        ),
        r if r.starts_with("GET /api/tracks?") => {
            (200, br#"{"More":false,"Results":[{"TrackId":5,"Awards":3,"UpdatedAt":"2011-12-02T19:10:16","UploadedAt":"2011-11-27T16:54:19"}]}"#.to_vec())
        }
        r if r.starts_with("GET /api/replays?") => {
            // The last one was driven on the track before it changed.
            let rows = r#"{"ReplayId":1,"ReplayTime":28000,"User":{"Name":"Zed"},"TrackAt":"2011-12-02T19:10:16"},
                {"ReplayId":2,"ReplayTime":28000},
                {"ReplayId":3,"ReplayTime":27000,"User":{"Name":"Old"},"TrackAt":"2011-11-27T16:54:19"}"#;
            (200, format!(r#"{{"More":false,"Results":[{rows}]}}"#).into_bytes())
        }
        // Somebody else drove the same time.
        "GET /recordgbx/1" => (200, support::replay_file("uid1", "other", &[8_000, 18_000, 28_000], true)),
        "GET /recordgbx/2" => (200, support::replay_file("uid1", "zed", &[9_000, 19_000, 28_000], true)),
        _ => (404, vec![]),
    })
    .await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), &site);
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    until("replay read", || requests.lock().unwrap().iter().any(|(r, _)| r == "GET /recordgbx/2")).await;
    let reader = warden.store.reader().unwrap();
    let saved = (("zed".to_owned(), 28_000), vec![9_000, 19_000, 28_000]);
    until("times saved", || reader.replay_times("uid1", 0).contains(&saved)).await;
    let (track, best, _) = reader.tmx("uid1").unwrap();
    assert_eq!((track, best), (Some(TmxTrack { id: 5, awards: 3, released: Some(15_305) }), Some(28_000)));
    game.chat("ann", "/c 1");
    game.expect("ChatSendServerMessageToLogin", "Comparing with").await;
    assert_eq!(game.count("ChatSendServerMessageToLogin", "checkpoint times"), 0);
    warden.stop().await;
}

#[tokio::test]
async fn a_replay_leaves_with_the_times_of_its_checkpoints_when_the_game_gives_them() {
    let run = LONG_RUN;
    let whole = replay_file("uid1", "ann", &run, false);
    // The list is there, and empty.
    let list: Vec<u8> = run.iter().flat_map(|t: &u32| [t.to_le_bytes(), [0; 4]].concat()).collect();
    let at = whole.windows(list.len()).position(|w| w == list).unwrap();
    let bare = [&whole[..at - 8], &4_u32.to_le_bytes(), &0_u32.to_le_bytes(), &whole[at + list.len()..]].concat();
    let other = replay_file("uid1", "ann", &[9_000, 18_000, 26_000], false);
    // The refusals, the first file, those after it, what leaves, and how many were asked for.
    let mut cases = tokio::task::JoinSet::new();
    for (refusals, first, again, sent, asked) in [
        (0, &whole, &other, Some(&whole), 1),
        (0, &bare, &whole, Some(&whole), 2),
        (0, &bare, &bare, Some(&bare), 2),
        (0, &bare, &other, Some(&bare), 2),
        (1, &whole, &other, Some(&whole), 2),
        (1, &other, &whole, Some(&whole), 3),
        (2, &bare, &whole, Some(&whole), 4),
        (1, &other, &other, None, 3),
        (3, &whole, &whole, None, 3),
    ] {
        let sent = sent.cloned();
        cases.spawn(a_replay_leaves(refusals, [first.clone(), again.clone()], sent, asked));
    }
    while let Some(done) = cases.join_next().await {
        done.unwrap();
    }
}

const LONG_RUN: [u32; 3] = [9_000, 18_000, 27_000];

/// The game server refuses a few times, then writes the first file, and the second one from then on.
/// `sent` is what the site gets, after this many requests.
async fn a_replay_leaves(refusals: usize, [first, again]: [Vec<u8>; 2], sent: Option<Vec<u8>>, asked: usize) {
    let run = LONG_RUN;
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, base| match request {
        "GET /api/pyxaseco/maps/uid1/records" => (200, br#"{"challenge_uid":"uid1","stars":3,"records":[]}"#.to_vec()),
        "POST /createReplayUrl" => (200, format!("{{\"url\":\"{base}/upload?signature=1\"}}").into_bytes()),
        "PUT /upload?signature=1" => (200, vec![]),
        _ => (404, vec![]),
    })
    .await;
    {
        let mut state = game.state.lock().unwrap();
        (state.best, state.best_again) = (Some(first), Some(again));
        state.refusals = refusals;
    }
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    game.expect("ChatSendServerMessage", "ann joined").await;
    until("records", || requests.lock().unwrap().iter().any(|(r, _)| r.contains("/records"))).await;
    for (i, time) in run.into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time as i32);
    }
    game.finish("ann", &run.map(|t| t as i32));
    let uploads = || -> Vec<Vec<u8>> {
        let requests = requests.lock().unwrap();
        requests.iter().filter(|(r, _)| r.starts_with("PUT")).map(|(_, body)| body.clone()).collect()
    };
    match &sent {
        Some(_) => until("upload", || !uploads().is_empty()).await,
        None => {
            until("the last one", || game.count("SaveBestGhostsReplay", "") == asked).await;
            tokio::time::sleep(Duration::from_millis(1_500)).await;
        }
    }
    assert!(uploads().iter().eq(&sent));
    assert_eq!(game.count("SaveBestGhostsReplay", ""), asked);
    let left = |folder: &str| {
        let files = std::fs::read_dir(dir.path().join(folder)).into_iter().flatten().flatten();
        files.filter(|f| f.path().is_file()).count()
    };
    assert_eq!(left("Replays"), 0, "the files do not pile up");
    assert!(sent.is_some() || left("Replays/Warden") == 0, "nor the one of another run");
    warden.stop().await;
}

#[tokio::test]
async fn no_replay_leaves_for_a_map_the_site_does_not_know() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let site_down = Arc::new(AtomicBool::new(true));
    let down = site_down.clone();
    let (site, requests) =
        web(move |_, _| if down.load(Ordering::SeqCst) { (503, vec![]) } else { (404, vec![]) }).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    until("records asked", || !requests.lock().unwrap().is_empty()).await;
    site_down.store(false, Ordering::SeqCst);
    for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time);
    }
    game.finish("ann", &[10_000, 20_000, 30_000]);
    let reader = warden.store.reader().unwrap();
    until("replay given up", || reader.outbox_counts("tmrpg") == (0, 1)).await;
    assert!(requests.lock().unwrap().iter().all(|(r, _)| r.starts_with("GET")), "nothing was sent");
    assert_eq!(game.count("ChatSendServerMessage", "RPG"), 0);
    warden.stop().await;
}

#[tokio::test]
async fn votes_go_to_the_karma_service() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| {
        let answer = |body: &str| (200, format!("<result><status>200</status>{body}</result>").into_bytes());
        match request {
            r if r.contains("Action=Auth") => {
                answer("<authcode>c0de</authcode><api_url>http://elsewhere.example/</api_url>")
            }
            r if r.contains("Action=Get") && r.contains("authcode=c0de") => {
                answer(r#"<votes><karma>81</karma><good count="12" percent="100"/></votes>"#)
            }
            r if r.contains("Action=Vote") && r.contains("authcode=c0de") => answer(""),
            _ => (404, vec![]),
        }
    })
    .await;
    let link = format!("[servers.karma]\nurl = \"{site}/api.php\"\nnation = \"FRA\"\n");
    let warden = Running::start(&config(dir.path(), &site, &[&game], &link), "");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    let sent = |what: &str| requests.lock().unwrap().iter().filter(|(r, _)| r.contains(what)).count();
    assert_eq!(sent("Action="), 0, "nobody is there");
    game.join("ann");
    until("ratings read", || sent("Action=Get") == 1).await;
    for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
        game.checkpoint("ann", i as i32, time);
    }
    game.finish("ann", &[10_000, 20_000, 30_000]);
    game.expect("ChatSendServerMessage", "1. Local").await;
    game.chat("ann", "/++");
    until("vote sent", || sent("votes=ann%3D2") == 1).await;
    until("read again", || sent("Action=Get") == 2).await;
    assert_eq!(sent("Action=Auth"), 1);
    let reader = warden.store.reader().unwrap();
    until("empty outbox", || reader.outbox_counts("karma") == (0, 0)).await;
    warden.stop().await;
}

async fn ask(socket: &std::path::Path, line: &str) -> serde_json::Value {
    let mut stream = tokio::net::UnixStream::connect(socket).await.unwrap();
    stream.write_all(line.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    serde_json::from_str(&answer).unwrap()
}

#[tokio::test]
async fn the_dashboard_asks_through_its_socket() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(|request, _| match request {
        "GET /trackgbx/123" => (200, br#"GBX....<header type="challenge"><ident uid="uid9" name="Nine" author="a"/><desc envir="Stadium"/><times authortime="5"/></header>"#.to_vec()),
        _ => (404, vec![]),
    })
    .await;
    let socket = dir.path().join("w.sock");
    let text = format!("{}[dashboard]\nsocket = {socket:?}\n", config(dir.path(), &site, &[&game], ""));
    let warden = Running::start(&text, &site);
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    until("socket", || socket.exists()).await;
    let mode = std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o660);

    let add = |more: &str| format!("{{\"server\":\"s0\",\"by\":\"boss\",\"command\":\"add 123{more}\"}}\n");
    let mut answer = ask(&socket, &add("")).await;
    // It may come before the first map is known.
    if answer["confirm"].is_null() {
        tokio::time::sleep(Duration::from_millis(300)).await;
        answer = ask(&socket, &add("")).await;
    }
    assert_eq!(answer["confirm"]["question"], "Nine is not on tmrpg.com");
    let answer = ask(&socket, &add(" confirm")).await;
    assert_eq!(answer["ok"], true, "{answer}");
    // What changed is in the database as soon as the answer is there.
    let db = rusqlite::Connection::open(dir.path().join("w.db")).unwrap();
    let known: i64 = db.query_row("SELECT count(*) FROM server_maps WHERE uid = 'uid9'", [], |r| r.get(0)).unwrap();
    assert_eq!(known, 1);

    for line in [
        "nonsense\n".to_owned(),
        "{\"server\":\"other\",\"by\":\"boss\",\"command\":\"next\"}\n".to_owned(),
        "{\"server\":\"s0\",\"by\":\"ann\",\"command\":\"next\"}\n".to_owned(),
    ] {
        assert_eq!(ask(&socket, &line).await["ok"], false, "{line}");
    }
    // Too long: not even read to its end.
    let long = format!("{{\"server\":\"s0\",\"by\":\"boss\",\"command\":\"say {}\"}}\n", "x".repeat(5000));
    let mut stream = tokio::net::UnixStream::connect(&socket).await.unwrap();
    stream.write_all(long.as_bytes()).await.unwrap();
    let _ = stream.read_to_end(&mut Vec::new()).await;
    assert_eq!(game.count("NextChallenge", "") + game.count("ChatSendServerMessage", "xxx"), 0);
    // Without the game server, the answer comes at once.
    game.cut();
    let next = "{\"server\":\"s0\",\"by\":\"boss\",\"command\":\"kick ann\"}\n";
    assert_eq!(ask(&socket, next).await["ok"], false);
    warden.stop().await;
}

#[tokio::test]
async fn a_weekly_prize_is_paid_once() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let off = config(dir.path(), &site, &[&game], "");
    let on = config(dir.path(), &site, &[&game], "weekly_prizes = { coppers = [1000], weekly_limit = 1000 }\n");

    let warden = Running::start(&off, "http://127.0.0.1:1");
    let place = |login: &str, coppers| WeeklyPlace { login: login.into(), time: 30_000, coppers };
    let places = vec![place("ann", Some(1_000)), place("bob", None)];
    warden.store.write(Write::WeeklyPlaces { server: "s0".into(), week: 20_000, places: places.clone() });
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(game.count("GetServerCoppers", ""), 0, "without the setting, nothing is paid");
    warden.stop().await;

    let warden = Running::start(&on, "http://127.0.0.1:1");
    game.expect("Pay", "ann").await;
    game.expect("ChatSendServerMessage", "ann receives 1000 coppers").await;
    warden.store.flush();
    let state = |s: &Store| s.reader().unwrap().prize_state("s0", 20_000, 1);
    assert_eq!(state(&warden.store).as_deref(), Some("paid"));
    // Saved again, it is not due again.
    warden.store.write(Write::WeeklyPlaces { server: "s0".into(), week: 20_000, places });
    warden.stop().await;

    let warden = Running::start(&on, "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 2).await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!((state(&warden.store).as_deref(), game.count("Pay", "")), (Some("paid"), 1));
    warden.stop().await;
}

/// One prize of last week, with a game server that has so many coppers.
async fn one_prize(coppers: i32, dies: bool) -> (tempfile::TempDir, FakeServer, String) {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    {
        let mut s = game.state.lock().unwrap();
        (s.coppers, s.dies) = (coppers, dies);
    }
    let (site, _) = web(no_site).await;
    let config = config(dir.path(), &site, &[&game], "weekly_prizes = { coppers = [1500], weekly_limit = 1500 }\n");
    let warden = Running::start(&config, "http://127.0.0.1:1");
    let place = WeeklyPlace { login: "ann".into(), time: 30_000, coppers: Some(1_500) };
    warden.store.write(Write::WeeklyPlaces { server: "s0".into(), week: 20_000, places: vec![place] });
    warden.stop().await;
    (dir, game, config)
}

#[tokio::test]
async fn a_lost_answer_is_never_paid_again() {
    let (_dir, game, config) = one_prize(5_000, true).await;
    let warden = Running::start(&config, "http://127.0.0.1:1");
    let open = |s: &Store| s.reader().unwrap().open_prizes("s0");
    until("the alert", || open(&warden.store).iter().any(|o| o.unclear && !o.why.is_empty())).await;
    warden.stop().await;
    // It answers again, to another Warden.
    game.state.lock().unwrap().dies = false;
    let started = game.count("GetCurrentRanking", "");
    let warden = Running::start(&config, "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > started).await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!((game.count("Pay", ""), open(&warden.store).len()), (1, 1));
    warden.stop().await;
}

#[tokio::test]
async fn a_server_without_enough_coppers_pays_nothing() {
    let (_dir, game, config) = one_prize(1_576, false).await;
    let warden = Running::start(&config, "http://127.0.0.1:1");
    let open = |s: &Store| s.reader().unwrap().open_prizes("s0");
    until("the alert", || !open(&warden.store).is_empty()).await;
    let left = open(&warden.store).remove(0);
    assert!(!left.unclear && left.why.ends_with("needs 1577 with the fees: 1 missing"), "{}", left.why);
    assert_eq!((game.count("Pay", ""), game.count("ChatSendServerMessage", "prize")), (0, 0));
    warden.stop().await;
}

/// Asks for 5 coppers to ann, and presses the button of the question.
async fn pay_ann(game: &FakeServer) {
    game.join("boss");
    game.expect("ChatSendServerMessage", "MasterAdmin: boss joined").await;
    game.chat("boss", "/pay ann 5");
    let page = "SendDisplayManialinkPageToLogin";
    game.expect(page, "Send these coppers?").await;
    game.chat("boss", "/pay yes 12345");
    game.expect("ChatSendServerMessageToLogin", "This question has expired").await;
    assert_eq!(game.count("Pay", ""), 0, "only its own button counts");
    let shown = game
        .calls(page)
        .into_iter()
        .filter_map(|p| p.iter().map(|v| v.str().to_owned()).find(|t| t.contains("Send these")));
    let shown = shown.collect::<Vec<_>>().pop().unwrap();
    let actions = shown.split("action=\"").skip(1).filter_map(|t| t.split('"').next()?.parse::<i64>().ok());
    let press = i32::try_from(actions.filter(|n| *n >= action::DYNAMIC).min().unwrap()).unwrap();
    for _ in 0..2 {
        game.emit("PlayerManialinkPageAnswer", vec![7.into(), "boss".into(), press.into()]);
    }
}

#[tokio::test]
async fn coppers_leave_once() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    pay_ann(&game).await;
    game.expect("Pay", "ann").await;
    game.expect("ChatSendServerMessageToLogin", "Paid 5 coppers to ann. The game takes its fees").await;
    warden.store.flush();
    let saved = warden.store.reader().unwrap().setting("s0", PAYMENT);
    assert_eq!((game.count("Pay", ""), saved.as_deref()), (1, Some("")));
    warden.stop().await;
}

#[tokio::test]
async fn a_payment_without_an_answer_is_never_sent_again() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let config = config(dir.path(), &site, &[&game], "");
    game.state.lock().unwrap().dies = true;
    let warden = Running::start(&config, "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    pay_ann(&game).await;
    game.expect("Pay", "ann").await;
    game.expect("ChatSendServerMessageToLogin", "may not have been paid: check before paying again").await;
    warden.stop().await;

    game.state.lock().unwrap().dies = false;
    let started = game.count("GetCurrentRanking", "");
    let warden = Running::start(&config, "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > started).await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(game.count("Pay", ""), 1);
    warden.stop().await;
}

#[tokio::test]
async fn a_player_gives_coppers() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], "donations = true\n"), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    game.expect("ChatSendServerMessage", "ann").await;
    game.chat("ann", "/donate 150");
    game.expect("SendBill", "ann").await;
    game.expect("ChatSendServerMessage", "Received a donation of 150 coppers from ann").await;
    warden.store.flush();
    assert_eq!(warden.store.reader().unwrap().donators(10), [("ann".to_owned(), 150)]);
    warden.stop().await;
}

#[tokio::test]
async fn a_donation_survives_a_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let config = config(dir.path(), &site, &[&game], "donations = true\n");
    let donators = |s: &Store| s.reader().unwrap().donators(10);
    game.set_bill("Issued", 1_000);
    let warden = Running::start(&config, "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    game.expect("ChatSendServerMessage", "ann").await;
    game.chat("ann", "/donate 150");
    until("the question", || game.count("GetBillState", "") > 0).await;
    warden.stop().await;

    // The player says yes while Warden is away.
    game.set_bill("Payed", 1_000);
    let warden = Running::start(&config, "http://127.0.0.1:1");
    game.expect("ChatSendServerMessage", "Received a donation of 150 coppers from ann").await;
    warden.store.flush();
    assert_eq!(donators(&warden.store), [("ann".to_owned(), 150)]);
    assert_eq!(game.count("SendBill", ""), 1, "nobody is asked again");

    // After a restart of the game server, the same number is the bill of somebody else.
    let bill = Bill { id: 7, login: "ann".into(), coppers: 90, at: now() - 60 };
    warden.store.write(Write::Bill { server: "s0".into(), bill });
    warden.store.flush();
    game.set_bill("Payed", 30);
    warden.stop().await;
    let warden = Running::start(&config, "http://127.0.0.1:1");
    until("the question", || game.count("GetNetworkStats", "") > 1).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    warden.store.flush();
    assert_eq!(donators(&warden.store), [("ann".to_owned(), 150)]);
    assert_eq!(game.count("Pay", ""), 0, "no copper ever leaves the account of the server");
    warden.stop().await;
}

#[tokio::test]
async fn the_chat_goes_back_to_the_game_server() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let text = config(dir.path(), &site, &[&game], "chat_prefix = true\n");
    let warden = Running::start(&text, "http://127.0.0.1:1");
    until("start", || game.count("ChatEnableManualRouting", "") > 0).await;
    game.join("ann");
    game.expect("ChatSendServerMessage", "ann joined").await;
    let routing = |on: bool| {
        let calls = game.calls("ChatEnableManualRouting");
        calls.last().is_some_and(|c| c[0] == on.into())
    };
    assert!(routing(true));
    game.chat("ann", "hello");
    game.expect("ChatSendServerMessageToLogin", "hello").await;
    // As after a crash, by the service manager.
    server::free_chat(&Config::parse(&text).unwrap().servers[0]).await.unwrap();
    assert!(routing(false));
    warden.stop().await;
    assert!(routing(false));
}

#[tokio::test]
async fn the_clock_goes_on_every_second_whatever_players_do() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, _) = web(no_site).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], "time_limit = 60\n"), "http://127.0.0.1:1");
    game.join("ann");
    game.expect("SendDisplayManialinkPageToLogin", "59:5").await;

    // A lot happens in one second out of two, and the whole screen changes.
    let start = std::time::Instant::now();
    let mut seen: Vec<(String, f64)> = Vec::new();
    let mut n = 0;
    while start.elapsed() < Duration::from_secs(6) {
        let busy = server::now() % 2 == 0;
        if busy && n % 9 == 0 {
            game.checkpoint("ann", 0, 1000 + n);
        }
        if busy && n % 60 == 0 {
            game.chat("ann", if n % 120 == 0 { "/w style smoke" } else { "/w style veil" });
        }
        n += 1;
        tokio::time::sleep(Duration::from_millis(5)).await;
        let pages = game.calls("SendDisplayManialinkPageToLogin");
        for page in pages.iter().rev().take(60).rev() {
            let Some(at) = page[1].str().find("$fff59:") else { continue };
            let text = page[1].str()[at + 4..at + 9].to_owned();
            if seen.iter().all(|(t, _)| *t != text) {
                seen.push((text, start.elapsed().as_secs_f64()));
            }
        }
    }
    // The first one was there before.
    let gaps: Vec<f64> = seen[1..].windows(2).map(|two| two[1].1 - two[0].1).collect();
    println!("between two seconds: {gaps:.3?}");
    assert!(gaps.len() >= 4, "{seen:?}");
    assert!(gaps.iter().all(|gap| (0.6..1.4).contains(gap)), "{gaps:.3?}");
    warden.stop().await;
}

#[tokio::test]
async fn checkpoints_come_from_the_replay_of_the_record_somebody_compares_with() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| match request {
        "GET /api/pyxaseco/maps/uid1/records" => (
            200,
            br#"{"challenge_uid":"uid1","stars":1,"records":[{"login":"zed","best_score":28000},{"login":"yan","best_score":29000}]}"#
                .to_vec(),
        ),
        "GET /files/uid1/zed_28000_tmx.Replay.Gbx" => (403, support::ABSENT.to_vec()),
        "GET /files/uid1/zed_28000_tmrpg.Replay.Gbx" => {
            (200, support::replay_file("uid1", "zed", &[9_000, 19_000, 28_000], true))
        }
        _ => (404, vec![]),
    })
    .await;
    let text = config(dir.path(), &site, &[&game], "")
        .replace("[tmrpg]\n", &format!("[tmrpg]\nreplays = true\nreplays_url = \"{site}/files/\"\n"));
    let warden = Running::start(&text, "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    game.expect("SendDisplayManialinkPageToLogin", "RPG Records").await;
    let files = || requests.lock().unwrap().iter().filter(|(r, _)| r.contains("/files/")).count();
    game.chat("ann", "/c off");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let before = files();
    game.chat("ann", "/c 1");
    game.expect("ChatSendServerMessageToLogin", "Comparing with RPG 1").await;
    let reader = warden.store.reader().unwrap();
    let saved = (("zed".to_owned(), 28_000), vec![9_000, 19_000, 28_000]);
    until("times saved", || reader.replay_times("uid1", 0).contains(&saved)).await;
    assert!(before == 0 && files() == 1, "one file, and only of this record: {before}, {}", files());
    warden.stop().await;
}

#[tokio::test]
async fn a_replay_that_is_refused_is_not_one_that_is_absent() {
    for (body, refused) in [(support::ABSENT, false), (b"blocked", true)] {
        let (site, _) = web(move |_, _| (403, body.to_vec())).await;
        let dir = tempfile::tempdir().unwrap();
        let game = FakeServer::start(dir.path().to_owned()).await;
        let text = config(dir.path(), &site, &[&game], "")
            .replace("[tmrpg]\n", &format!("[tmrpg]\nreplays = true\nreplays_url = \"{site}/files/\"\n"));
        let config = Config::parse(&text).unwrap();
        let (store, _) = Store::start(&config.database).unwrap();
        let shared = Shared::new(config, store.clone(), "http://127.0.0.1:1").unwrap();
        let found = warden::services::tmrpg::checkpoints(&shared, "uid1", "zed", 28_000, None, None).await;
        store.flush();
        assert_eq!((found.is_err(), store.reader().unwrap().site_rest() > 0), (refused, refused));
    }
}

#[tokio::test]
async fn a_refusal_of_the_site_stops_the_reading() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| match request {
        "GET /activity/maps?game=tmnf" => (200, br#"{"events":[]}"#.to_vec()),
        _ => (403, vec![]),
    })
    .await;
    let text = config(dir.path(), &site, &[&game], "").replace("[tmrpg]\n", "[tmrpg]\nrefresh_ranks = 86400\n");
    let text = text.replacen("[[servers]]\n", "[[servers]]\nranking = \"rpg\"\n", 1);
    let config = Config::parse(&text).unwrap();
    let (store, _) = Store::start(&config.database).unwrap();
    for uid in ["one", "two", "three"] {
        store.write(Write::Map(MapInfo { uid: uid.into(), name: uid.into(), ..MapInfo::default() }));
        store.write(Write::MapOnRpg { uid: uid.into(), known: true });
    }
    store.flush();
    let count = || requests.lock().unwrap().iter().filter(|(r, _)| r.ends_with("/records")).count();
    let reader = store.reader().unwrap();
    // Also after a relaunch.
    for _ in 0..2 {
        let shared = Arc::new(Shared::new(Config::parse(&text).unwrap(), store.clone(), "http://127.0.0.1:1").unwrap());
        let task = tokio::spawn(warden::services::activity::keep_every(shared, Duration::from_millis(100)));
        until("refused", || reader.site_rest() > 0).await;
        tokio::time::sleep(Duration::from_millis(2500)).await;
        task.abort();
        assert_eq!(count(), 1);
    }
}

#[tokio::test]
async fn the_page_of_a_player_is_read_once_a_day_and_never_after_a_refusal() {
    const PAGE: &str = r#"<table><tr><th>#</th><th>Map</th><th>Place</th><th>Time</th><th>Delta</th></tr>
        <tr><td>1</td><td><a href="/maps?game=tmnf&map=7"><div class="player_name">One</div></a></td>
        <td data-raw="2">2</td><td data-raw="61000">x</td><td data-raw="1000">x</td></tr></table>
        <table><tr><th>#</th><th>Map</th><th>WR Time</th></tr>
        <tr><td>1</td><td><a href="/maps?game=tmnf&map=8"><div class="player_name">Two</div></a></td>
        <td data-raw="90000">x</td></tr></table>"#;
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| match request {
        "GET /?game=tmnf&player=an.n" => (200, PAGE.into()),
        _ => (403, vec![]),
    })
    .await;
    for wanted in [false, true] {
        let setting = format!("[tmrpg]\nplayer_pages = {wanted}\n");
        let text = config(dir.path(), &site, &[&game], "").replace("[tmrpg]\n", &setting);
        let config = Config::parse(&text).unwrap();
        let (store, _) = Store::start(&config.database).unwrap();
        for (uid, number) in [("one", 7), ("two", 8)] {
            store.write(Write::Map(MapInfo { uid: uid.into(), name: uid.into(), ..MapInfo::default() }));
            store.write(Write::MapOnRpg { uid: uid.into(), known: true });
            store.write(Write::TmxNumbers(vec![(uid.into(), number)]));
        }
        let ranks = ["an.n", "bob", "cat"].map(|login| (login.to_owned(), 99_000)).to_vec();
        store.write(Write::RpgRanks { uid: "two".into(), records: ranks, part: None });
        store.flush();
        let shared = Arc::new(Shared::new(config, store.clone(), "http://127.0.0.1:1").unwrap());
        // The site does not know Zoe, and refuses with Bob.
        for login in ["zoe", "an.n", "an.n", "bob", "cat"] {
            shared.want_page(Ranking::Rpg, login.into());
        }
        let task = tokio::spawn(warden::services::pages::keep_every(shared.clone(), Duration::from_millis(200)));
        tokio::time::sleep(Duration::from_secs(1)).await;
        shared.want_page(Ranking::Rpg, "an.n".into());
        tokio::time::sleep(Duration::from_secs(1)).await;
        task.abort();
        store.flush();
        let asked: Vec<String> = requests.lock().unwrap().iter().map(|(r, _)| r.clone()).collect();
        if !wanted {
            assert!(asked.is_empty());
            continue;
        }
        assert_eq!(asked, ["GET /?game=tmnf&player=an.n", "GET /?game=tmnf&player=bob"]);
        let mut times = store.reader().unwrap().site_times("an.n", true);
        times.sort_by(|a, b| a.uid.cmp(&b.uid));
        let times: Vec<_> = times.iter().map(|t| (t.part, t.record, t.rank, t.time)).collect();
        let part = Some(Ranking::Rpg);
        assert_eq!(times, [(part, Some(60_000), Some(2), Some(61_000)), (part, Some(90_000), Some(1), Some(99_000))]);
    }
}

#[tokio::test]
async fn the_pages_of_the_first_players_follow_when_nobody_waits() {
    const PAGE: &str = r#"<table><tr><th>#</th><th>Map</th><th>WR Time</th></tr>
        <tr><td>1</td><td><a href="/maps?game=tmnf&map=8"><div class="player_name">Two</div></a></td>
        <td data-raw="90000">x</td></tr></table>"#;
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|_, _| (200, PAGE.into())).await;
    let text = config(dir.path(), &site, &[&game], "ranking = \"rpg\"\n");
    let text = text.replace("[tmrpg]\n", "[tmrpg]\nplayer_pages = true\ntop_pages = 3\n");
    let config = Config::parse(&text).unwrap();
    let (store, _) = Store::start(&config.database).unwrap();
    let ranked = |login: &str| warden::services::ranking::Ranked {
        login: login.into(),
        nickname: login.into(),
        points: 1,
        average: 1.0,
        finished: 1,
        medals: None,
    };
    store.write(Write::Ranking { game: Ranking::Rpg, players: ["a", "b", "c", "d"].map(ranked).to_vec() });
    // Read a while ago, and not long ago.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    for (login, days) in [("a", 8), ("b", 2)] {
        let at = now - days * 86_400;
        store.write(Write::Page { game: Ranking::Rpg, login: login.into(), at, times: vec![], records: vec![] });
    }
    store.flush();
    let shared = Arc::new(Shared::new(config, store, "http://127.0.0.1:1").unwrap());
    shared.want_page(Ranking::Rpg, "d".into());
    let task = tokio::spawn(warden::services::pages::keep_every(shared, Duration::from_millis(50)));
    tokio::time::sleep(Duration::from_secs(2)).await;
    task.abort();
    let asked: Vec<String> = requests.lock().unwrap().iter().map(|(r, _)| r.clone()).collect();
    assert_eq!(asked, ["d", "c", "a"].map(|login| format!("GET /?game=tmnf&player={login}")));
}

#[tokio::test]
async fn a_refusal_of_tmx_stops_the_reading() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|_, _| (429, vec![])).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), &site);
    let reader = warden.store.reader().unwrap();
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    game.join("ann");
    until("refused", || reader.tmx_rest() > 0).await;
    let asked = requests.lock().unwrap().iter().filter(|(r, _)| r.starts_with("GET /api/tracks?")).count();
    assert_eq!(asked, 1);
    warden.stop().await;
}

#[tokio::test]
async fn replays_wait_together_when_the_site_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|_, _| (403, vec![])).await;
    let warden = Running::start(&config(dir.path(), &site, &[&game], ""), "http://127.0.0.1:1");
    until("start", || game.count("GetCurrentRanking", "") > 0).await;
    for uid in ["one", "two", "three"] {
        let payload = format!(r#"{{"file":"{uid}","uid":"{uid}","login":"ann","time":9000}}"#);
        let (server, service, subject) = ("s0".into(), "tmrpg".into(), uid.into());
        warden.store.write(Write::Deliver { server, service, subject, payload, at: 0 });
    }
    until("refused", || !requests.lock().unwrap().is_empty()).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert_eq!(warden.store.reader().unwrap().outbox_counts("tmrpg"), (3, 0));
    warden.stop().await;
}

#[tokio::test]
async fn ranks_are_read_again_where_the_site_has_news() {
    let dir = tempfile::tempdir().unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let (site, requests) = web(|request, _| match request {
        "GET /activity/maps?game=tmnf" => (
            200,
            br#"{"events":[{"map_id":"70002","map_name":"Two","timestamp":4000000000},{"map_id":9,"map_name":"Else","timestamp":4000000000}]}"#
                .to_vec(),
        ),
        "GET /api/pyxaseco/maps/new/records" => {
            (200, br#"{"stars":2,"records":[{"login":"zed","best_score":28000}]}"#.to_vec())
        }
        "GET /api/pyxaseco/maps/old/records" => {
            (200, br#"{"stars":3,"records":[{"login":"yan","best_score":28000}]}"#.to_vec())
        }
        _ => (404, vec![]),
    })
    .await;
    let text = config(dir.path(), &site, &[&game], "").replace("[tmrpg]\n", "[tmrpg]\nrefresh_ranks = 86400\n");
    let text = text.replacen("[[servers]]\n", "[[servers]]\nranking = \"rpg\"\n", 1);
    let config = Config::parse(&text).unwrap();
    let (store, _) = Store::start(&config.database).unwrap();
    for (uid, stars) in [("new", 1), ("old", 3), ("easy", 1)] {
        let map = MapInfo { uid: uid.into(), name: uid.into(), ..MapInfo::default() };
        store.write(Write::Map(map));
        store.write(Write::MapOnRpg { uid: uid.into(), known: true });
        store.write(Write::MapStars { uid: uid.into(), stars });
    }
    store.write(Write::TmxNumbers(vec![("new".into(), 70002)]));
    store.flush();
    let shared = Arc::new(Shared::new(config, store.clone(), "http://127.0.0.1:1").unwrap());
    let task = tokio::spawn(warden::services::activity::keep_every(shared, Duration::from_millis(20)));
    let reader = store.reader().unwrap();
    until("both read", || reader.rpg_ranks("zed").len() + reader.rpg_ranks("yan").len() == 2).await;
    task.abort();
    let asked: Vec<String> = requests.lock().unwrap().iter().map(|(r, _)| r.clone()).collect();
    // What changed first. With one star, only when it did.
    assert_eq!(asked[0], "GET /activity/maps?game=tmnf");
    assert_eq!(asked[1], "GET /api/pyxaseco/maps/new/records");
    assert!(!asked.iter().any(|r| r.contains("/easy/")));
    assert_eq!(asked.iter().filter(|r| r.contains("activity")).count(), 1);
}
