//! Warden and a stand-in for Discord: its requests, and its open connection.

#[allow(dead_code)]
mod support;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
    time::Duration,
};
use support::{FakeServer, web_with_bodies};
use tokio::{net::TcpListener, sync::broadcast, sync::mpsc, sync::watch, task::JoinHandle};
use tokio_tungstenite::tungstenite::{
    Message,
    protocol::{CloseFrame, frame::coding::CloseCode},
};
use warden::{
    config::Config,
    discord,
    game::News,
    server::{self, Shared},
    store::{Store, WeeklyPlace, WeeklyTrack, Write},
};

const TOKEN: &str = "very.secret.token";

const VIEW: u64 = 1 << 10;
const SEND: u64 = 1 << 11;
const WRITE_IN_THREADS: u64 = 1 << 38;
/// What everybody may do on the stand-in for Discord, and so the bot too.
const EVERYBODY: u64 = VIEW | SEND | WRITE_IN_THREADS;

/// The rights allowed and denied in a channel, by channel and by who has them.
type Rights = HashMap<(String, String), (u64, u64)>;

/// A bot only changes the rights that it has itself in the category, or in the
/// whole server for what is in no category.
fn may_change(rights: &Rights, category: &str, before: (u64, u64), after: (u64, u64)) -> bool {
    let of = |who: &str| rights.get(&(category.to_owned(), who.to_owned())).copied().unwrap_or_default();
    let ((yes, no), (mine, not_mine)) = (of("11"), of("2"));
    let has = (EVERYBODY & !no | yes) & !not_mine | mine;
    ((before.0 ^ after.0) | (before.1 ^ after.1)) & !has == 0
}

#[derive(Clone, Copy, PartialEq)]
enum Reading {
    /// It only has to ask.
    Asked,
    /// Its page has to be changed by hand.
    Refused,
    /// Its page says so, but not the open connection.
    Closed,
}

#[derive(Clone)]
struct FakeDiscord {
    api: String,
    requests: support::Requests,
    /// Answers of the messages: 0 when they are taken.
    status: Arc<AtomicU32>,
    /// Whether the bot may read messages.
    reading: Reading,
    /// Whether it may manage roles.
    roles: Arc<AtomicBool>,
    rights: Arc<Mutex<Rights>>,
    /// Roles and channels that somebody made by hand.
    by_hand: Arc<Mutex<(Vec<Value>, Vec<Value>)>>,
    /// What bots say on the open connection.
    heard: Arc<Mutex<Vec<Value>>>,
    say: broadcast::Sender<Message>,
}

impl FakeDiscord {
    async fn start(reading: Reading) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gateway = format!("ws://{}", listener.local_addr().unwrap());
        let status = Arc::new(AtomicU32::new(0));
        let (made, failing, resume) = (AtomicUsize::new(100), status.clone(), gateway.clone());
        let roles = Arc::new(AtomicBool::new(true));
        let (may, given) = (roles.clone(), AtomicUsize::new(500));
        let rights = Arc::new(Mutex::new(Rights::new()));
        let (all_rights, parents) = (rights.clone(), Mutex::new(HashMap::new()));
        let topics = Mutex::new(HashMap::new());
        let by_hand = Arc::new(Mutex::new((Vec::new(), Vec::new())));
        let others = by_hand.clone();
        let written = Mutex::new(Vec::new());
        let (api, requests) = web_with_bodies(move |request, body, _| {
            let body: Value = serde_json::from_slice(body).unwrap_or_default();
            let both = |o: &Value| {
                let number = |name: &str| o[name].as_str().map_or(0, |n| n.parse::<u64>().unwrap());
                (number("allow"), number("deny"))
            };
            let answer = match request {
                "GET /applications/@me" => json!({ "id": "1", "owner": { "id": "42" }, "team": null,
                    "flags": if reading == Reading::Closed { 1 << 18 } else { 1 << 23 } }),
                "PATCH /applications/@me" if reading == Reading::Asked => json!({ "flags": 1 << 23 | 1 << 19 }),
                "GET /users/@me" => json!({ "id": "2" }),
                // The first one belongs to somebody else, who added the bot too.
                "GET /users/@me/guilds" => json!([{ "id": "10" }, { "id": "11" }]),
                "GET /guilds/10" => json!({ "id": "10", "owner_id": "666" }),
                "GET /guilds/11" => json!({ "id": "11", "owner_id": "42" }),
                "GET /guilds/11/channels" => {
                    let made = made.load(Ordering::SeqCst);
                    // Some of the first ones have a name with an old key.
                    let name = |id| match id {
                        90 => "long",
                        93 => "chat-long",
                        _ => "renamed",
                    };
                    let rights = all_rights.lock().unwrap();
                    let of = |id: String| -> Value {
                        let own = rights.iter().filter(|((channel, _), _)| *channel == id);
                        own.map(|((_, who), (yes, no))| json!({ "id": who, "allow": yes.to_string(), "deny": no.to_string() }))
                            .collect()
                    };
                    (90..made)
                        .map(|id| {
                            json!({ "id": id.to_string(), "name": name(id), "topic": topics.lock().unwrap().get(&id.to_string()),
                                "permission_overwrites": of(id.to_string()) })
                        })
                        .chain(others.lock().unwrap().1.clone())
                        .collect()
                }
                "POST /guilds/11/channels" => {
                    let id = made.fetch_add(1, Ordering::SeqCst).to_string();
                    for o in body["permission_overwrites"].as_array().into_iter().flatten() {
                        let who = o["id"].as_str().unwrap().to_owned();
                        all_rights.lock().unwrap().insert((id.clone(), who), both(o));
                    }
                    if let Some(category) = body["parent_id"].as_str() {
                        parents.lock().unwrap().insert(id.clone(), category.to_owned());
                    }
                    topics.lock().unwrap().insert(id.clone(), body["topic"].clone());
                    json!({ "id": id })
                }
                "GET /gateway/bot" => json!({ "url": gateway }),
                r if r.starts_with("GET /channels/") => json!(*written.lock().unwrap()),
                r if r.starts_with("POST /channels/") => match failing.load(Ordering::SeqCst) as u16 {
                    0 => {
                        let said = json!({ "author": { "id": "2" }, "content": body["content"] });
                        written.lock().unwrap().push(said);
                        json!({ "id": "9" })
                    }
                    429 => return (429, br#"{"retry_after":0.3,"message":"slow down"}"#.to_vec()),
                    status => return (status, vec![]),
                },
                "GET /guilds/11/emojis" => json!([{ "id": "70", "name": "my_car", "animated": false }]),
                "GET /guilds/11/roles" => {
                    // Everybody may see, write, and write in threads.
                    let everybody = json!({ "id": "11", "permissions": EVERYBODY.to_string() });
                    let made = (500..given.load(Ordering::SeqCst)).map(|id| json!({ "id": id.to_string() }));
                    [everybody].into_iter().chain(others.lock().unwrap().0.clone()).chain(made).collect()
                }
                r if (r.contains("/roles") || r.contains("/permissions/")) && !may.load(Ordering::SeqCst) => {
                    return (403, br#"{"message":"Missing Permissions"}"#.to_vec());
                }
                "POST /guilds/11/roles" => json!({ "id": given.fetch_add(1, Ordering::SeqCst).to_string() }),
                r if r.contains("/permissions/") => {
                    let parts: Vec<_> = r.split('/').collect();
                    let (channel, who) = (parts[2].to_owned(), parts[4].to_owned());
                    let mut rights = all_rights.lock().unwrap();
                    let before = rights.get(&(channel.clone(), who.clone())).copied().unwrap_or_default();
                    let category = parents.lock().unwrap().get(&channel).cloned().unwrap_or_default();
                    if !may_change(&rights, &category, before, both(&body)) {
                        return (403, br#"{"message":"Missing Permissions"}"#.to_vec());
                    }
                    rights.insert((channel, who), both(&body));
                    return (204, vec![]);
                }
                // This one is above the bot.
                r if r.contains("/members/2/roles/601") => return (403, br#"{"message":"Missing Permissions"}"#.to_vec()),
                r if r.starts_with("PATCH /guilds/11/roles/") => json!({}),
                r if r.contains("/members/") => return (204, vec![]),
                r if r.starts_with("PUT /applications/1/guilds/11/commands") => json!([]),
                r if r.starts_with("POST /interactions/") => return (204, vec![]),
                r if r.starts_with("PATCH /channels/") && !body["topic"].is_null() => {
                    let channel = r.split('/').nth(2).unwrap().to_owned();
                    topics.lock().unwrap().insert(channel, body["topic"].clone());
                    json!({})
                }
                r if r.starts_with("PATCH /webhooks/1/") || r.starts_with("PATCH /channels/") => json!({}),
                _ => return (404, br#"{"message":"Unknown"}"#.to_vec()),
            };
            (200, answer.to_string().into_bytes())
        })
        .await;
        let heard = Arc::new(Mutex::new(Vec::new()));
        let say = broadcast::channel(100).0;
        let fake = Self { api, requests, status, reading, roles, rights, by_hand, heard, say };
        let accept = fake.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (fake, resume) = (accept.clone(), resume.clone());
                tokio::spawn(async move { fake.serve(stream, resume).await });
            }
        });
        fake
    }

    async fn serve(&self, stream: tokio::net::TcpStream, resume: String) {
        let mut say = self.say.subscribe();
        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        let text = |v: Value| Message::text(v.to_string());
        let _ = socket.send(text(json!({ "op": 10, "d": { "heartbeat_interval": 300 } }))).await;
        loop {
            tokio::select! {
                message = socket.next() => {
                    let Some(Ok(Message::Text(message))) = message else { return };
                    let message: Value = serde_json::from_str(&message).unwrap();
                    self.heard.lock().unwrap().push(message.clone());
                    let answer = match message["op"].as_i64().unwrap() {
                        2 if message["d"]["token"] != TOKEN => {
                            let frame = CloseFrame { code: CloseCode::from(4004), reason: "Authentication failed.".into() };
                            let _ = socket.close(Some(frame)).await;
                            return;
                        }
                        2 if message["d"]["intents"] != 0 && self.reading != Reading::Asked => {
                            let frame = CloseFrame { code: CloseCode::from(4014), reason: "Disallowed intent(s).".into() };
                            let _ = socket.close(Some(frame)).await;
                            return;
                        }
                        2 => json!({ "op": 0, "s": 1, "t": "READY",
                            "d": { "session_id": "sitting", "resume_gateway_url": resume } }),
                        6 => json!({ "op": 0, "s": 8, "t": "RESUMED", "d": {} }),
                        _ => json!({ "op": 11 }),
                    };
                    let _ = socket.send(text(answer)).await;
                }
                Ok(message) = say.recv() => {
                    let _ = socket.send(message).await;
                }
            }
        }
    }

    /// Bodies of the requests that begin like this.
    fn asked(&self, request: &str) -> Vec<Value> {
        let requests = self.requests.lock().unwrap();
        let of = requests.iter().filter(|(r, _)| r.starts_with(request));
        of.map(|(_, body)| serde_json::from_slice(body).unwrap_or(Value::Null)).collect()
    }

    /// Everything said in a channel: joins, records and chat are 101 to 103, after
    /// their category, and logs 105. Those before 100 were made long ago.
    fn lines(&self, channel: u32) -> String {
        let all = self.asked(&format!("POST /channels/{channel}/"));
        all.iter().map(|b| b["content"].as_str().unwrap().to_owned() + "\n").collect()
    }

    fn count(&self, op: i64) -> usize {
        self.heard.lock().unwrap().iter().filter(|m| m["op"] == op).count()
    }

    /// Somebody writes in a channel.
    fn writes(&self, channel: &str, user: &str, content: &str, more: Value) {
        let mut message = json!({ "id": "5", "type": 0, "guild_id": "11", "channel_id": channel,
            "author": { "id": user }, "content": content, "mentions": [] });
        message.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let event = json!({ "op": 0, "s": 7, "t": "MESSAGE_CREATE", "d": message });
        self.say.send(Message::text(event.to_string())).unwrap();
    }

    fn intents(&self) -> Vec<Value> {
        let heard = self.heard.lock().unwrap();
        heard.iter().filter(|m| m["op"] == 2).map(|m| m["d"]["intents"].clone()).collect()
    }

    fn answers(&self) -> Vec<String> {
        let all = self.asked("PATCH /webhooks/1/");
        all.iter().map(|a| a["content"].as_str().unwrap().to_owned()).collect()
    }

    /// The answer to the owner. The tracks may still be read, for a minute at most.
    async fn this_week(&self, track: &str) -> String {
        self.of_the_week("thisweek", track).await
    }

    async fn of_the_week(&self, command: &str, track: &str) -> String {
        for _ in 0..80 {
            let answered = self.answers().len();
            self.command(&format!("w{answered}"), "42", 2, command, json!([{ "name": "track", "value": track }]));
            until("answer", || self.answers().len() > answered).await;
            let answer = self.answers().pop().unwrap();
            if !answer.contains("still being read") {
                return answer;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        panic!("the tracks are never read");
    }

    /// Somebody presses the button of the last answer, some seconds after they got it.
    fn press_last(&self, user: &str, seconds: u64, question: u64) {
        let button = self.asked("PATCH /webhooks/1/").pop().unwrap()["components"][0]["components"][0].clone();
        // The numbers of Discord begin with a time.
        let number = |ms: u64, n: u64| (ms << 22 | n).to_string();
        let event = json!({ "op": 0, "s": 7, "t": "INTERACTION_CREATE", "d": {
            "id": number(1_000_000 + seconds * 1000, question), "token": "answers", "type": 3, "guild_id": "11",
            "message": { "id": number(1_000_000, question) },
            "member": { "user": { "id": user }, "roles": [] }, "data": { "custom_id": button["custom_id"] }
        }});
        self.say.send(Message::text(event.to_string())).unwrap();
    }

    fn command(&self, id: &str, user: &str, kind: i64, name: &str, options: Value) {
        let event = json!({ "op": 0, "s": 7, "t": "INTERACTION_CREATE", "d": {
            "id": id, "token": "answers", "type": kind, "guild_id": "11",
            "member": { "user": { "id": user } }, "data": { "name": name, "options": options }
        }});
        self.say.send(Message::text(event.to_string())).unwrap();
    }
}

struct Running {
    shared: Arc<Shared>,
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
    discord: JoinHandle<()>,
    /// How many times somebody asked to relaunch Warden.
    relaunches: Arc<AtomicUsize>,
}

impl Running {
    fn start(config: &str) -> Self {
        let _ = tracing_subscriber::fmt().with_test_writer().with_env_filter("warden=debug").try_init();
        let config = Config::parse(config).unwrap();
        let (store, _) = Store::start(&config.database).unwrap();
        let shared = Arc::new(Shared::new(config, store, "http://127.0.0.1:1").unwrap());
        let (stop, stopped) = watch::channel(false);
        let discord = tokio::spawn(discord::run(shared.clone()));
        let all = shared.clone();
        let (ask, mut asked) = mpsc::channel(1);
        let relaunches = Arc::new(AtomicUsize::new(0));
        let count = relaunches.clone();
        tokio::spawn(async move {
            while asked.recv().await.is_some() {
                count.fetch_add(1, Ordering::SeqCst);
            }
        });
        let task = tokio::spawn(async move {
            let mut servers = tokio::task::JoinSet::new();
            for s in all.config.servers.clone() {
                servers.spawn(server::run(all.clone(), s, stopped.clone(), ask.clone()));
            }
            while let Some(end) = servers.join_next().await {
                end.unwrap().unwrap();
            }
        });
        Self { shared, stop, task, discord, relaunches }
    }

    async fn stop(self) {
        self.stop.send(true).unwrap();
        self.task.await.unwrap();
        self.shared.desks.finish().await;
        self.shared.discord.finish().await;
        self.shared.store.flush();
        self.discord.abort();
    }
}

fn config(dir: &Path, api: &str, servers: &[(&FakeServer, &str)]) -> String {
    let mut text = format!(
        "database = {:?}\nmaster_admins = [\"boss\"]\n[tmrpg]\nread = false\n[discord]\ntoken_file = {:?}\napi = \"{api}\"\n",
        dir.join("w.db"),
        dir.join("token")
    );
    for (i, (s, more)) in servers.iter().enumerate() {
        text += &format!("[[servers]]\nkey = \"s{i}\"\naddress = \"{}\"\npassword = \"secret\"\n{more}\n", s.address);
    }
    text
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..300 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timeout: {what}");
}

#[tokio::test]
async fn an_evening_on_discord() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), format!("{TOKEN}\n")).unwrap();
    let (open, private) =
        (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let text = config(dir.path(), &fake.api, &[(&open, ""), (&private, "access = \"members\"\nweekly_track = false")]);
    let warden = Running::start(&text);
    until("ready", || fake.count(2) == 1).await;

    // It made its channels, the last one hidden, in the server of its owner.
    let made = fake.asked("POST /guilds/11/channels");
    let names: Vec<_> = made.iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["My server", "joins-s0", "records-s0", "chat-s0", "Warden", "logs"]);
    assert!(made[1..4].iter().all(|c| c["parent_id"] == "100") && made[5]["parent_id"] == "104");
    let denied = |c: &Value| {
        let rights = c["permission_overwrites"].as_array().unwrap();
        rights.iter().find(|o| o["id"] == "11").unwrap()["deny"].clone()
    };
    assert_eq!([denied(&made[1]), denied(&made[5])], ["2048", "1024"], "nobody writes, nobody sees");
    let owner = |c: &Value| {
        let rights = c["permission_overwrites"].as_array().unwrap();
        rights.iter().find(|o| o["id"] == "42").map(|o| o["allow"].clone())
    };
    assert_eq!([1, 2, 3].map(|i| owner(&made[i])), [None, None, Some(json!("3072"))], "the owner writes in the chat");
    assert_eq!(fake.asked("PATCH /applications/@me"), [json!({ "flags": 1 << 23 | 1 << 19 })]);
    assert_eq!(fake.intents(), [1 << 9 | 1 << 15]);
    let commands = &fake.asked("PUT /applications/1/guilds/11/commands")[0];
    assert_eq!(commands[0]["name"], "thisweek");
    assert!(
        commands.as_array().unwrap().iter().all(|c| c["default_member_permissions"] == "0"),
        "only shown to admins"
    );
    assert_eq!(commands[0]["options"].as_array().unwrap().len(), 1, "only one server has a track of the week");

    let reader = warden.shared.store.reader().unwrap();
    until("names", || reader.server_names().values().filter(|n| *n == "My server").count() == 2).await;
    open.join("ann");
    private.join("boss");
    private.expect("ChatSendServerMessage", "boss joined").await;
    private.join("bob");
    until("arrival", || fake.lines(101).contains("**ann** joined for the first time.")).await;
    open.chat("ann", "@everyone *hi*");
    open.chat("ann", "/pm bob s3cret");
    private.chat("bob", "between us");
    for s in [&open, &private] {
        let who = if s.address == open.address { "ann" } else { "bob" };
        for (i, time) in [10_000, 20_000, 30_000].into_iter().enumerate() {
            s.checkpoint(who, i as i32, time);
        }
        s.finish(who, &[10_000, 20_000, 30_000]);
    }
    until("chat", || !fake.lines(103).is_empty()).await;
    until("record", || !fake.lines(102).is_empty()).await;
    until("logs", || fake.lines(105).contains("**bob** finished **Map 1 & co**")).await;
    assert_eq!(fake.lines(103), "**ann**: @\u{200b}everyone \\*hi\\*\n");
    open.chat("ann", ":my_car: :red_car:");
    until("an emoji of the server", || fake.lines(103).ends_with("**ann**: <:my_car:70> :red_car:\n")).await;
    assert_eq!(fake.lines(102), "**ann** finished **Map 1 & co** in **30.00**: 1. Local\n");
    assert!([101, 102, 103].iter().all(|c| !fake.lines(*c).contains("bob")), "the private server stays private");
    assert!(fake.lines(105).contains("/pm") && !fake.lines(105).contains("s3cret"));
    assert!(!fake.lines(105).contains("between us"));
    for message in fake.asked("POST /channels/") {
        assert_eq!(message["allowed_mentions"], json!({ "parse": [] }));
        assert_eq!(message["flags"], 4);
    }

    // Only the owner is called, for what they have to do, and nobody else reads it.
    let alert = News::Alert {
        login: "ann".into(),
        name: "<@666>".into(),
        text: "To pay by hand: 1500 coppers".into(),
        failure: "1458 missing".into(),
    };
    warden.shared.discord.tell(Some("s0"), 0, alert);
    until("the alert", || fake.lines(105).contains("To pay by hand")).await;
    let called = fake.asked("POST /channels/").into_iter().filter(|m| m["allowed_mentions"] != json!({ "parse": [] }));
    let called: Vec<Value> = called.collect();
    assert_eq!(called.len(), 1);
    assert_eq!(called[0]["allowed_mentions"], json!({ "parse": [], "users": ["42"] }));
    let line = called[0]["content"].as_str().unwrap();
    assert!(line.starts_with("<@42> ") && line.contains("1500 coppers - *1458 missing*") && !line.contains("<@666>"));
    assert!([101, 102, 103].iter().all(|c| !fake.lines(*c).contains("coppers")));

    // The track of the week, chosen from a part of its name.
    let words = |w: &str| json!([{ "name": "track", "value": w, "focused": true }]);
    fake.command("i1", "42", 4, "thisweek", words("map 2"));
    until("choices", || !fake.asked("POST /interactions/i1/").is_empty()).await;
    let choices = fake.asked("POST /interactions/i1/")[0]["data"]["choices"].clone();
    assert_eq!(choices, json!([{ "name": "Map 2 & co (author)", "value": "uid:uid2" }]));
    assert!(fake.this_week("uid:uid2").await.contains("Map 2 & co"));
    open.expect("ChatSendServerMessage", "Track of the Week: Map 2 & co").await;
    until("in the logs", || fake.lines(105).contains("/admin thisweek Map 2 & co (Discord)")).await;
    fake.command("i6", "42", 4, "thisweek", words("of"));
    until("the word", || !fake.asked("POST /interactions/i6/").is_empty()).await;
    assert_eq!(fake.asked("POST /interactions/i6/")[0]["data"]["choices"][0]["value"], "off");
    assert!(fake.this_week("off").await.contains("Track of the Week: off."));
    fake.this_week("auto").await;
    open.expect("ChatSendServerMessage", "Track of the Week: ").await;
    // Several tracks, and somebody else.
    let answered = fake.answers().len();
    fake.command("i3", "42", 2, "nextweek", words("map"));
    until("answer", || fake.answers().len() > answered).await;
    assert!(fake.answers()[answered].starts_with("Several tracks"));
    fake.command("i4", "666", 2, "nextweek", words("uid:uid3"));
    until("refusal", || !fake.asked("POST /interactions/i4/").is_empty()).await;
    assert!(fake.asked("POST /interactions/i4/")[0]["data"]["content"].as_str().unwrap().starts_with("Only the owner"));
    fake.command("i5", "666", 4, "nextweek", words("map"));
    until("no choices", || !fake.asked("POST /interactions/i5/").is_empty()).await;
    assert_eq!(fake.asked("POST /interactions/i5/")[0]["data"]["choices"], json!([]));

    // The owner writes in the game, and nobody else does.
    let before = fake.lines(103);
    let none = json!({});
    fake.writes("103", "666", "not the owner", none.clone());
    fake.writes("103", "2", "the bot itself", none.clone());
    fake.writes("103", "42", "a webhook", json!({ "webhook_id": "8" }));
    fake.writes("103", "42", "a pin", json!({ "type": 6 }));
    fake.writes("103", "42", "elsewhere", json!({ "guild_id": "10" }));
    fake.writes("102", "42", "in the records", none.clone());
    fake.writes("103", "42", "hi $f00all <:gg:12>", none.clone());
    open.expect("ChatSendServerMessage", "[Discord] [boss] hi $$f00all :gg:").await;
    fake.writes("103", "42", "/admin next", none.clone());
    fake.writes("103", "42", "😀", none.clone());
    fake.writes("103", "42", &"a".repeat(301), none.clone());
    until("answers", || fake.lines(103).matches("Not sent: ").count() == 3).await;
    let said = fake.lines(103).replace(&before, "");
    let refusals = [
        "Not sent: Commands do not work in the Discord chat!",
        "Not sent: only text goes to the game.",
        "Not sent: 300 characters at most.",
    ];
    assert_eq!(said.lines().collect::<Vec<_>>(), refusals, "what was sent does not come back");
    for wrong in ["not the owner", "the bot itself", "a webhook", "a pin", "elsewhere", "in the records", "[Discord]"] {
        assert!(private.count("ChatSendServerMessage", wrong) == 0, "{wrong}");
        assert!(wrong == "[Discord]" || open.count("ChatSendServerMessage", wrong) == 0, "{wrong}");
    }

    // Discord closes the connection: the same sitting goes on.
    fake.say.send(Message::text(r#"{"op":7,"d":null}"#)).unwrap();
    until("resumed", || fake.count(6) == 1).await;
    let resumed = fake.heard.lock().unwrap().iter().find(|m| m["op"] == 6).unwrap()["d"].clone();
    assert_eq!((&resumed["session_id"], &resumed["seq"]), (&json!("sitting"), &json!(7)));
    until("signs of life", || fake.count(1) > 2).await;

    // The last words leave before Warden does, and the channels are found again.
    warden.stop().await;
    assert!(fake.lines(105).contains("Warden stops"));
    let warden = Running::start(&text);
    until("second start", || fake.count(2) == 2).await;
    assert_eq!(fake.asked("POST /guilds/11/channels").len(), 6);
    warden.stop().await;
}

#[tokio::test]
async fn the_game_goes_on_when_discord_does_not() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let fake = FakeDiscord::start(Reading::Asked).await;
    let warden = Running::start(&config(dir.path(), &fake.api, &[(&game, "")]));
    until("ready", || fake.count(2) == 1).await;
    game.join("ann");
    until("arrival", || !fake.lines(101).is_empty()).await;

    // Nothing is said twice, and nothing is lost.
    fake.status.store(503, Ordering::SeqCst);
    let tried = fake.asked("POST /channels/103/").len();
    game.chat("ann", "one");
    until("a try", || fake.asked("POST /channels/103/").len() > tried).await;
    game.chat("ann", "/juke 2");
    game.expect("ChatSendServerMessage", "added to the jukebox by").await;
    fake.status.store(429, Ordering::SeqCst);
    game.chat("ann", "two");
    let tried = fake.asked("POST /channels/103/").len();
    until("another try", || fake.asked("POST /channels/103/").len() > tried).await;
    fake.status.store(0, Ordering::SeqCst);
    until("both", || fake.lines(103).contains("two")).await;
    let sent = fake.asked("POST /channels/103/");
    let of = |word: &str| -> Vec<_> {
        sent.iter().filter(|m| m["content"].as_str().unwrap().contains(word)).map(|m| m["nonce"].clone()).collect()
    };
    let one = of("one");
    assert!(one.len() >= 2 && one.iter().all(|n| *n == one[0]), "the same message has the same number");
    assert!(of("two").iter().all(|n| *n != one[0]));

    // It does not answer at all while Warden stops.
    fake.status.store(503, Ordering::SeqCst);
    let start = std::time::Instant::now();
    warden.stop().await;
    assert!(start.elapsed() < Duration::from_secs(4));
}

#[tokio::test]
async fn channels_that_were_shared_go_to_the_first_server() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let before = json!({ "guild": "11", "channels": { "category": "90", "joins": "91", "records": "92",
        "chat-s0": "93", "chat-s1": "94", "logs": "95" } });
    std::fs::write(dir.path().join("discord.json"), before.to_string()).unwrap();
    let (one, two) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let text = config(dir.path(), &fake.api, &[(&one, ""), (&two, "weekly_track = false")]);
    for start in 1..=2 {
        let warden = Running::start(&text);
        until("ready", || fake.count(2) == start).await;
        let made = fake.asked("POST /guilds/11/channels");
        let names: Vec<_> = made[1..].iter().map(|c| (c["name"].as_str().unwrap(), &c["parent_id"])).collect();
        assert_eq!(names, [("joins-s1", &json!("100")), ("records-s1", &json!("100"))]);
        one.join("ann");
        two.join("bob");
        until("arrivals", || fake.lines(91).contains("**ann**") && fake.lines(101).contains("**bob**")).await;
        assert!(!fake.lines(91).contains("bob") && !fake.lines(101).contains("ann"));
        one.chat("ann", "/juke 2");
        until("logs", || fake.lines(95).contains("\\[My server\\] **ann** /juke")).await;
        warden.stop().await;
    }
}

#[tokio::test]
async fn a_server_with_a_new_key_keeps_its_channels() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let before = json!({ "guild": "11", "channels": { "category-long": "90", "joins-long": "91", "records-long": "92",
        "chat-long": "93", "category": "94", "logs": "95" } });
    std::fs::write(dir.path().join("discord.json"), before.to_string()).unwrap();
    let one = FakeServer::start(dir.path().to_owned()).await;
    let fake = FakeDiscord::start(Reading::Asked).await;
    let text = config(dir.path(), &fake.api, &[(&one, "old_key = \"long\"\ndiscord_name = \"Long RPG\"")]);
    let warden = Running::start(&text);
    until("ready", || fake.count(2) == 1).await;
    assert!(fake.asked("POST /guilds/11/channels").is_empty(), "nothing is made again");
    assert_eq!(fake.asked("PATCH /channels/90"), [json!({ "name": "Long RPG" })]);
    assert_eq!(fake.asked("PATCH /channels/").len(), 1, "the others keep their names");
    one.join("ann");
    until("arrival", || fake.lines(91).contains("**ann**")).await;
    warden.stop().await;
}

#[tokio::test]
async fn servers_have_their_names_there() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let (one, two) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let servers = [(&one, "discord_name = \"Long RPG\""), (&two, "")];
    let warden = Running::start(&config(dir.path(), &fake.api, &servers));
    until("ready", || fake.count(2) == 1).await;
    assert_eq!(fake.asked("POST /guilds/11/channels")[0]["name"], "Long RPG");
    // The second one was not known yet when the commands were offered first.
    let all = json!([{ "name": "Long RPG", "value": "s0" }, { "name": "My server", "value": "s1" }]);
    let offered = || fake.asked("PUT /applications/1/guilds/11/commands");
    until("names", || offered().last().is_some_and(|c| c[0]["options"][0]["choices"] == all)).await;
    warden.stop().await;
}

#[tokio::test]
async fn members_choose_the_servers_they_see() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let (one, two) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let servers = [(&one, "discord_name = \"Long RPG\""), (&two, "access = \"members\"")];
    let closed =
        config(dir.path(), &fake.api, &servers).replace("[discord]\n", "[discord]\nroles = true\nsilent = true\n");

    // Without the right to do it, nothing is hidden.
    fake.roles.store(false, Ordering::SeqCst);
    let warden = Running::start(&closed);
    until("a try", || !fake.asked("POST /guilds/11/roles").is_empty()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(fake.asked("PUT /channels/").is_empty());
    assert_eq!(fake.asked("POST /guilds/11/channels").len(), 6, "no buttons that do nothing");
    warden.stop().await;

    // With it: a role that gives no right, the buttons, then the channels are hidden.
    fake.roles.store(true, Ordering::SeqCst);
    let warden = Running::start(&closed);
    let all = || fake.requests.lock().unwrap().iter().map(|(r, _)| r.clone()).collect::<Vec<_>>();
    let hidden = |r: &String| r.starts_with("PUT /channels/") && r.ends_with("/permissions/11");
    until("hidden", || all().iter().filter(|r| hidden(r)).count() == 4).await;
    let role = json!({ "name": "Long RPG", "permissions": "0" });
    assert_eq!(fake.asked("POST /guilds/11/roles").last(), Some(&role), "none for the private server");
    let doors = fake.asked("POST /guilds/11/channels").pop().unwrap();
    assert_eq!((&doors["name"], &doors["permission_overwrites"][1]["allow"]), (&json!("roles"), &json!("1024")));
    let buttons = &fake.asked("POST /channels/106/messages")[0];
    assert_eq!(buttons["components"][0]["components"][0]["custom_id"], "see:s0");
    let requests = all();
    let first = |what: &dyn Fn(&String) -> bool| requests.iter().position(what).unwrap();
    assert!(first(&|r| r == "POST /channels/106/messages") < first(&hidden));
    assert!(first(&|r| r == "PUT /guilds/11/members/2/roles/500") < first(&hidden), "it tried first");
    for channel in 100..104 {
        let rights = |who: &str| fake.asked(&format!("PUT /channels/{channel}/permissions/{who}")).pop().unwrap();
        let denied = if channel == 100 { VIEW } else { VIEW | SEND | WRITE_IN_THREADS };
        assert_eq!(rights("11"), json!({ "type": 0, "allow": "0", "deny": denied.to_string() }));
        assert_eq!(rights("500"), json!({ "type": 0, "allow": "1024", "deny": "0" }));
    }
    let bot = json!({ "type": 1, "allow": EVERYBODY.to_string(), "deny": "0" });
    assert_eq!(fake.asked("PUT /channels/100/permissions/2"), [bot], "in the category only");
    assert!(all().iter().all(|r| !r.starts_with("PUT /channels/105/")), "the logs stay as they are");

    // Pressed once, then again, by a member whose other roles stay.
    let press = |id: &str, key: &str, roles: Value| {
        let event = json!({ "op": 0, "s": 7, "t": "INTERACTION_CREATE", "d": {
            "id": id, "token": "answers", "type": 3, "guild_id": "11",
            "member": { "user": { "id": "77" }, "roles": roles }, "data": { "custom_id": key }
        }});
        fake.say.send(Message::text(event.to_string())).unwrap();
    };
    press("b1", "see:s0", json!(["9"]));
    until("seen", || fake.answers().last().is_some_and(|a| a.starts_with("You now see the channels of **Long RPG**.")))
        .await;
    assert_eq!(fake.asked("PUT /guilds/11/members/77/roles/500").len(), 1);
    press("b2", "see:s0", json!(["9", "500"]));
    until("hidden", || fake.answers().last().is_some_and(|a| a.ends_with("are hidden now."))).await;
    assert_eq!(fake.asked("DELETE /guilds/11/members/77/roles/").len(), 1);
    press("b3", "see:s1", json!([]));
    until("no role", || fake.answers().last().is_some_and(|a| a.starts_with("Not ready yet"))).await;
    assert_eq!(all().iter().filter(|r| r.contains("/members/77/")).count(), 2);

    // Nobody's phone rings, but for the owner.
    one.join("ann");
    until("arrival", || !fake.lines(101).is_empty()).await;
    assert_eq!(fake.asked("POST /channels/101/")[0]["flags"], 1 << 2 | 1 << 12);
    assert_eq!(fake.asked("POST /channels/105/")[0]["flags"], 1 << 2);
    warden.stop().await;

    // Nothing is made twice.
    let before = (fake.asked("POST /guilds/").len(), fake.asked("POST /channels/106/").len());
    let warden = Running::start(&closed);
    until("the same message", || !fake.asked("PATCH /channels/106/messages/9").is_empty()).await;
    assert_eq!((fake.asked("POST /guilds/").len(), fake.asked("POST /channels/106/").len()), before);
    until("done", || std::fs::read_to_string(dir.path().join("discord.json")).unwrap().contains("\"closed\": true"))
        .await;
    warden.stop().await;

    // Without the choice, everybody sees all of them again.
    let warden = Running::start(&config(dir.path(), &fake.api, &servers));
    until("open", || std::fs::read_to_string(dir.path().join("discord.json")).unwrap().contains("\"closed\": false"))
        .await;
    let seen = json!({ "type": 0, "allow": "1024", "deny": "0" });
    let mut opened = (100..104).map(|c| fake.asked(&format!("PUT /channels/{c}/permissions/11")).pop().unwrap());
    assert!(opened.all(|o| o["allow"] == seen["allow"]), "all are open");
    warden.stop().await;

    // 0.15 closed the category first, threads included, and could not go on.
    let right = |channel: &str, who: &str| (channel.to_owned(), who.to_owned());
    {
        let mut rights = fake.rights.lock().unwrap();
        rights.insert(right("100", "11"), (0, VIEW | WRITE_IN_THREADS));
        rights.insert(right("100", "2"), (VIEW | SEND, 0));
        for channel in ["101", "102", "103"] {
            rights.insert(right(channel, "11"), (0, SEND));
            rights.remove(&right(channel, "500"));
        }
    }
    let warden = Running::start(&closed);
    let hidden = |c: &str| fake.rights.lock().unwrap()[&right(c, "11")] == (0, VIEW | SEND | WRITE_IN_THREADS);
    until("repaired", || ["101", "102", "103"].into_iter().all(hidden)).await;
    warden.stop().await;
}

#[tokio::test]
async fn members_choose_to_be_called_for_the_track_of_the_week() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let one = FakeServer::start(dir.path().to_owned()).await;
    let fake = FakeDiscord::start(Reading::Asked).await;
    let without = config(dir.path(), &fake.api, &[(&one, "")]).replace("[discord]\n", "[discord]\nroles = true\n");
    let text = without.replace("[discord]\n", "[discord]\ntrack_of_the_week = true\n");
    assert!(Config::parse(&text.replace("roles = true\n", "")).is_err(), "nowhere for the button");

    let warden = Running::start(&text);
    until("the buttons", || !fake.asked("POST /channels/107/messages").is_empty()).await;
    let role = json!({ "name": "Track of the Week", "permissions": "0", "mentionable": false });
    assert_eq!(fake.asked("POST /guilds/11/roles").iter().filter(|r| **r == role).count(), 1);
    let made = fake.asked("POST /guilds/11/channels");
    let channel = made.iter().find(|c| c["name"] == "track-of-the-week").unwrap();
    assert!(channel["parent_id"].is_null());
    let (reads, no) = (VIEW.to_string(), (SEND | WRITE_IN_THREADS).to_string());
    assert_eq!(
        channel["permission_overwrites"],
        json!([
            { "id": "42", "type": 1, "allow": (VIEW | SEND).to_string() },
            { "id": "2", "type": 1, "allow": (VIEW | SEND).to_string() },
            { "id": "11", "type": 0, "allow": reads, "deny": no }
        ]),
        "everybody reads, only the owner and Warden write"
    );
    let message = fake.asked("POST /channels/107/messages")[0].clone();
    assert!(message["content"].as_str().unwrap().contains("<#106>"));
    assert_eq!(message["components"][1]["components"][0]["custom_id"], "call:week");

    let press = |id: &str, roles: Value| {
        let event = json!({ "op": 0, "s": 7, "t": "INTERACTION_CREATE", "d": {
            "id": id, "token": "answers", "type": 3, "guild_id": "11",
            "member": { "user": { "id": "77" }, "roles": roles }, "data": { "custom_id": "call:week" }
        }});
        fake.say.send(Message::text(event.to_string())).unwrap();
    };
    until("closed", || std::fs::read_to_string(dir.path().join("discord.json")).unwrap().contains("\"closed\": true"))
        .await;
    press("b1", json!(["9"]));
    until("called", || fake.answers().last().is_some_and(|a| a.starts_with("You will be mentioned"))).await;
    press("b2", json!(["9", "500"]));
    until("quiet", || fake.answers().last().is_some_and(|a| a.starts_with("You are not mentioned any more"))).await;
    let of = |what: &str| fake.asked(&format!("{what} /guilds/11/members/77/roles/500")).len();
    assert_eq!((of("PUT"), of("DELETE")), (1, 1));
    assert!(fake.lines(106).is_empty(), "this week is told already");
    warden.stop().await;

    // Nothing is made twice. Without the setting only the button goes.
    let count = || (fake.asked("POST /guilds/").len(), fake.asked("DELETE /channels/").len());
    let before = count();
    let buttons =
        || fake.asked("PATCH /channels/107/messages/").last().map(|m| m["components"].as_array().unwrap().len());
    let warden = Running::start(&text);
    until("both rows", || buttons() == Some(2)).await;
    warden.stop().await;
    let warden = Running::start(&without);
    until("one row", || buttons() == Some(1)).await;
    warden.stop().await;
    assert_eq!(count(), before);
    assert!(fake.asked("DELETE /guilds/11/roles").is_empty());
}

#[tokio::test]
async fn a_new_week_is_told_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let (one, two) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let prizes = "plain_name = \"Long RPG\"\nweekly_prizes = { coppers = [70, 30], weekly_limit = 100 }";
    let servers = [(&one, prizes), (&two, "weekly_track = false")];
    let text = config(dir.path(), &fake.api, &servers)
        .replace("[discord]\n", "[discord]\nroles = true\ntrack_of_the_week = true\n");

    // The one that runs when the setting comes is not told.
    let warden = Running::start(&text);
    let store = warden.shared.store.clone();
    let reader = store.reader().unwrap();
    until("a week", || !reader.weekly_tracks("s0", 1).is_empty()).await;
    until("the buttons", || !fake.asked("POST /channels/111/messages").is_empty()).await;
    one.join("ann");
    one.join("bob");
    until("the players", || reader.player("ann").is_some() && reader.player("bob").is_some()).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let told = || fake.asked("POST /channels/110/messages");
    assert!(told().is_empty());
    warden.stop().await;

    // A new one is, even late, with who won the last one.
    let WeeklyTrack { week, uid, name, .. } = reader.weekly_tracks("s0", 1).remove(0);
    store.write(Write::MapTmxId { uid: uid.clone(), tmx_id: 12 });
    store.write(Write::MapOnRpg { uid, known: true });
    let name = warden::game::text::plain(&name);
    let link = format!("**This week**: [{name}](https://tmrpg.com/maps?game=tmnf&map=12)\n**Start**: <t:");
    let forget = || {
        let (server, name) = ("s0".to_owned(), "week told on Discord".to_owned());
        store.write(Write::Setting { server, name, value: (week - 7).to_string() });
        store.flush();
    };
    let last = WeeklyTrack { week: week - 7, uid: "uid1".into(), name: String::new(), winner: None };
    store.write(Write::WeeklyTrack { server: "s0".into(), track: last });
    let place = |login: &str, time| WeeklyPlace { login: login.into(), time, coppers: None };
    let places = vec![place("ann", 61_230), place("bob", 62_000)];
    store.write(Write::WeeklyPlaces { server: "s0".into(), week: week - 7, places });
    // This week has its own prizes, chosen in the game.
    let (server, name) = ("s0".to_owned(), warden::game::prizes_setting(week));
    store.write(Write::Setting { server, name, value: "90 40".into() });
    forget();
    fake.status.store(503, Ordering::SeqCst);
    let warden = Running::start(&text);
    until("a try", || !told().is_empty()).await;
    fake.status.store(0, Ordering::SeqCst);
    until("told", || reader.setting("s0", "week told on Discord") == Some(week.to_string())).await;
    assert!(told().len() >= 2);
    let sent = told().len();
    let message = told().pop().unwrap();
    assert_eq!(message["nonce"], told()[0]["nonce"]);
    assert_eq!(message["allowed_mentions"], json!({ "parse": [], "roles": ["500"] }));
    let words = message["content"].as_str().unwrap();
    for part in [
        "<@&500>\n\n**Track of the Week on Long RPG**\n\n",
        "**Last week**: ann won on Map 1 & co in 1:01.23. GG!\n**2nd**: bob in 1:02.00\n\n**This week**: ",
        ":R>)\n\n1st: 90 coppers\n2nd: 40 coppers\n\nOnly times driven on Long RPG",
        "\n\nTrack requests are welcome: send them to <@42>.",
        &link,
    ] {
        assert!(words.contains(part), "{part} in {words}");
    }
    // The role can be mentioned for this message only.
    let all: Vec<_> = fake.requests.lock().unwrap().iter().map(|(r, _)| r.clone()).collect();
    let at = all.iter().rposition(|r| r == "POST /channels/110/messages").unwrap();
    assert!([at - 1, at + 1].iter().all(|i| all[*i] == "PATCH /guilds/11/roles/500"));
    let allowed: Vec<_> = fake.asked("PATCH /guilds/11/roles/500").iter().map(|r| r["mentionable"].clone()).collect();
    assert_eq!(allowed, [true, false].repeat(sent));
    warden.stop().await;

    // Warden stopped before it wrote it down: the channel knows.
    forget();
    let warden = Running::start(&text);
    until("found", || reader.setting("s0", "week told on Discord") == Some(week.to_string())).await;
    warden.stop().await;
    // Nothing without the setting.
    forget();
    let warden = Running::start(&text.replace("roles = true\n", "roles = true\nannounce_week = false\n"));
    until("ready", || fake.count(2) == 4).await;
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(told().len(), sent);
    warden.stop().await;
}

#[tokio::test]
async fn the_track_chosen_for_next_week_is_told() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let server = FakeServer::start(dir.path().to_owned()).await;
    let fake = FakeDiscord::start(Reading::Asked).await;
    let text = config(dir.path(), &fake.api, &[(&server, "")])
        .replace("[discord]\n", "[discord]\nroles = true\ntrack_of_the_week = true\n");
    let warden = Running::start(&text);
    until("ready", || fake.count(2) == 1).await;
    assert!(fake.this_week("uid:uid1").await.contains("Map 1 & co"));
    let answer = fake.of_the_week("nextweek", "uid:uid3").await;
    assert!(answer.contains("Next Track of the Week: Map 3 & co"), "{answer}");
    server.join("ann");
    let reader = warden.shared.store.reader().unwrap();
    until("the player", || reader.player("ann").is_some()).await;
    until("the week", || reader.weekly_tracks("s0", 1).first().is_some_and(|w| w.uid == "uid1")).await;
    warden.stop().await;

    // A week goes by: what was of this one is of the last one.
    let (store, _) = Store::start(&dir.path().join("w.db")).unwrap();
    let now = reader.weekly_tracks("s0", 1).remove(0);
    let (week, before) = (now.week, now.week - 7);
    let at = (before + 3) * 86_400;
    let (uid, login) = (now.uid.clone(), "ann".to_owned());
    store.write(Write::Run { server: "s0".into(), uid, login, time: 61_230, checkpoints: vec![61_230], at });
    store.write(Write::NoWeeklyTrack { server: "s0".into(), week });
    store.write(Write::WeeklyTrack { server: "s0".into(), track: WeeklyTrack { week: before, ..now } });
    let name = "week told on Discord".to_owned();
    store.write(Write::Setting { server: "s0".into(), name, value: before.to_string() });
    store.flush();
    drop(store);

    let warden = Running::start(&text);
    until("told", || reader.setting("s0", "week told on Discord") == Some(week.to_string())).await;
    let all = fake.asked("POST /channels/");
    let told: Vec<_> = all.iter().filter(|m| m["content"].as_str().is_some_and(|c| c.starts_with("<@&"))).collect();
    assert_eq!(told.len(), 1);
    let words = told[0]["content"].as_str().unwrap();
    assert!(words.contains("**Last week**: ann won on Map 1 & co in 1:01.23. GG!\n\n**This week**: "), "{words}");
    assert!(words.contains("**This week**: Map 3 & co\n") || words.contains("**This week**: [Map 3 & co]("), "{words}");
    // The choice was for one week.
    assert_eq!(reader.setting("s0", "next track of the week").as_deref(), Some(""));
    warden.stop().await;
}

#[tokio::test]
async fn a_channel_and_a_role_made_by_hand_are_kept() {
    // The rights of the role, its number, and whether Warden takes it.
    for (rights, number, taken) in [("1024", "600", true), ("8", "600", false), ("0", "601", false)] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("token"), TOKEN).unwrap();
        let one = FakeServer::start(dir.path().to_owned()).await;
        let fake = FakeDiscord::start(Reading::Asked).await;
        *fake.by_hand.lock().unwrap() = (
            vec![json!({ "id": number, "name": "track of the week", "permissions": rights, "mentionable": true })],
            vec![json!({ "id": "700", "name": "track-of-the-week", "type": 0, "permission_overwrites": [] })],
        );
        let text = config(dir.path(), &fake.api, &[(&one, "")])
            .replace("[discord]\n", "[discord]\nroles = true\ntrack_of_the_week = true\n");
        let warden = Running::start(&text);
        until("the buttons", || !fake.asked("POST /channels/106/messages").is_empty()).await;
        assert!(fake.asked("POST /guilds/11/channels").iter().all(|c| c["name"] != "track-of-the-week"));
        let of = |who: &str| fake.rights.lock().unwrap()[&("700".to_owned(), who.to_owned())];
        assert_eq!((of("11"), of("42")), ((VIEW, SEND | WRITE_IN_THREADS), (VIEW | SEND, 0)));
        assert_eq!(of("2"), (VIEW | SEND, 0), "Warden writes there");
        let made = fake.asked("POST /guilds/11/roles").iter().filter(|r| r["name"] == "Track of the Week").count();
        let quiet = fake.asked(&format!("PATCH /guilds/11/roles/{number}"));
        assert_eq!((made, quiet.len()), if taken { (0, 1) } else { (1, 0) }, "{rights} {number}");
        assert!(quiet.iter().all(|r| *r == json!({ "permissions": "0", "mentionable": false })));
        warden.stop().await;
    }
}

#[tokio::test]
async fn members_write_in_the_chats_they_see() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let (one, two) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let servers = [(&one, ""), (&two, "access = \"members\"")];
    let closed = config(dir.path(), &fake.api, &servers).replace("[discord]\n", "[discord]\nroles = true\n");
    let open = closed.replace("[discord]\n", "[discord]\nmembers_write = true\n");
    let everybody = |c: &str| {
        let rights = fake.rights.lock().unwrap();
        rights.get(&(c.to_owned(), "11".to_owned())).copied().unwrap_or_default()
    };
    let hidden = VIEW | WRITE_IN_THREADS;

    // As before: nobody but the owner writes, and nobody is told anything.
    let warden = Running::start(&closed);
    until("hidden", || everybody("100").1 == VIEW).await;
    assert_eq!(everybody("103"), (0, hidden | SEND));
    fake.writes("103", "77", "closed", json!({}));
    warden.stop().await;

    // The chat opens, stays hidden to who did not choose it, and only the chat.
    let warden = Running::start(&open);
    until("open", || everybody("103") == (SEND, hidden)).await;
    assert_eq!([everybody("101"), everybody("102")], [(0, hidden | SEND); 2]);
    until("the topic", || !fake.asked("PATCH /channels/103").is_empty()).await;
    assert!(fake.asked("PATCH /channels/103")[0]["topic"].as_str().unwrap().contains("goes there too"));
    until("the buttons", || {
        fake.asked("PATCH /channels/106/messages/")
            .last()
            .is_some_and(|m| m["content"].as_str().unwrap().contains("💬"))
    })
    .await;

    one.join("ann");
    until("arrival", || !fake.lines(101).is_empty()).await;
    let leo = json!({ "author": { "id": "77", "username": "leo_7", "global_name": "Leo" },
        "member": { "nick": "[$f00Leo] 😀" } });
    let writes = |channel: &str, words: &str, more: Value| {
        let mut all = leo.clone();
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        fake.writes(channel, "77", words, all);
    };
    writes("103", "gg $f00all\n$l[http://example.org]x", json!({}));
    one.expect("ChatSendServerMessage", "[Discord] [($$f00Leo)] gg $$f00all $$l[http://example.org]x").await;
    let robot = json!({ "author": { "id": "78", "username": "robot", "bot": true } });
    writes("103", "from a bot", robot);
    writes("103", "from the bot itself", json!({ "author": { "id": "2", "username": "warden" } }));
    writes("103", "from a webhook", json!({ "webhook_id": "8" }));
    writes("101", "in the arrivals", json!({}));
    writes("105", "in the logs", json!({}));

    // Never a command, and not too much of it.
    let kicks = one.count("Kick", "");
    for words in ["/admin kick ann", "/kick ann", "/relaunch", "/next"] {
        writes("103", words, json!({}));
    }
    writes("103", "one too many", json!({}));
    writes("103", "and more", json!({}));
    until("refusals", || fake.lines(103).contains("too many messages")).await;
    let refused = "Not sent, \\[$f00Leo\\]: ";
    let told = fake.lines(103);
    assert_eq!(told.matches("Commands do not work").count(), 4, "{told}");
    assert_eq!((told.matches(refused).count(), told.matches("too many").count()), (5, 1), "{told}");
    // Somebody else still writes, and the owner too.
    fake.writes("103", "79", "me too", json!({ "author": { "id": "79", "username": "max.7" } }));
    one.expect("ChatSendServerMessage", "[Discord] [max.7] me too").await;
    fake.writes("103", "42", "hello", json!({}));
    one.expect("ChatSendServerMessage", "[Discord] [boss] hello").await;
    let game = |words: &str| one.count("ChatSendServerMessage", words) + two.count("ChatSendServerMessage", words);
    for wrong in ["closed", "from a", "from the bot", "in the", "one too many", "and more", "admin", "relaunch"] {
        assert_eq!(game(wrong), 0, "{wrong}");
    }
    assert_eq!((one.count("Kick", ""), two.count("ChatSendServerMessage", "[Discord]")), (kicks, 0));
    assert_eq!(warden.relaunches.load(Ordering::SeqCst), 0);
    warden.stop().await;

    // Closed again.
    let warden = Running::start(&closed);
    until("closed", || everybody("103") == (0, hidden | SEND)).await;
    until("the topic", || fake.asked("PATCH /channels/103").len() == 2).await;
    fake.writes("103", "79", "closed", json!({}));
    fake.writes("103", "42", "the end", json!({}));
    one.expect("ChatSendServerMessage", "[Discord] [boss] the end").await;
    assert_eq!(game("closed"), 0);
    warden.stop().await;
}

#[tokio::test]
async fn the_owner_runs_the_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), TOKEN).unwrap();
    let (one, two) = (FakeServer::start(dir.path().to_owned()).await, FakeServer::start(dir.path().to_owned()).await);
    let fake = FakeDiscord::start(Reading::Asked).await;
    let servers = [(&one, "plain_name = \"Long RPG\""), (&two, "plain_name = \"Mini\"")];
    let warden = Running::start(&config(dir.path(), &fake.api, &servers));
    until("ready", || fake.count(2) == 1).await;
    for (server, players) in [(&one, ["ann", "bob"]), (&two, ["leo", "max"])] {
        for login in players {
            server.join(login);
            server.expect("ChatSendServerMessage", &format!("{login} joined")).await;
        }
    }
    let reader = warden.shared.store.reader().unwrap();
    until("players", || ["s0", "s1"].iter().all(|s| reader.players_there(s).len() == 2)).await;
    let on = |server: &str, more: Value| {
        let mut options = vec![json!({ "name": "server", "value": server })];
        options.extend(more.as_array().unwrap().iter().cloned());
        json!(options)
    };
    let player = |words: &str| json!([{ "name": "player", "value": words }]);
    let answered = async |n: usize| {
        until("answer", || fake.answers().len() >= n).await;
        fake.answers()[n - 1].clone()
    };

    // The players of this server, for the owner alone.
    fake.command("p1", "42", 4, "kick", on("s0", player("an")));
    fake.command("p2", "666", 4, "kick", on("s0", player("an")));
    until("choices", || !fake.asked("POST /interactions/p2/").is_empty()).await;
    until("choices", || !fake.asked("POST /interactions/p1/").is_empty()).await;
    let choices = |id: &str| fake.asked(&format!("POST /interactions/{id}/"))[0]["data"]["choices"].clone();
    assert_eq!((choices("p1"), choices("p2")), (json!([{ "name": "ann (ann)", "value": "login:ann" }]), json!([])));

    // Nobody else does anything, whatever Discord let them do.
    for (i, name) in ["kick", "next", "restart", "relaunch"].into_iter().enumerate() {
        let id = format!("r{i}");
        fake.command(&id, "666", 2, name, on("s0", player("login:ann")));
        until("refusal", || !fake.asked(&format!("POST /interactions/{id}/")).is_empty()).await;
        let refusal = fake.asked(&format!("POST /interactions/{id}/"))[0]["data"].clone();
        assert_eq!(refusal, json!({ "content": "Only the owner may do this!", "flags": 64 }));
    }
    assert!(fake.answers().is_empty());

    // One player, on one server, once.
    let reason = json!([{ "name": "player", "value": "login:bob" }, { "name": "reason", "value": "being rude" }]);
    fake.command("k1", "42", 2, "kick", on("s0", reason.clone()));
    fake.command("k1", "42", 2, "kick", on("s0", reason));
    assert!(answered(1).await.contains("boss kicked bob!"));
    assert_eq!(fake.asked("POST /interactions/k1/")[0], json!({ "type": 5, "data": { "flags": 64 } }));
    fake.command("k2", "42", 2, "kick", on("s1", player("login:ann")));
    assert!(answered(2).await.contains("ann"));
    fake.command("k3", "42", 2, "kick", on("s1", player("nobody")));
    assert_eq!(answered(3).await, "This player is not on the server!");
    fake.command("k4", "42", 2, "kick", player("login:ann"));
    assert!(answered(4).await.contains("no longer exists"), "which server?");
    assert_eq!((one.count("Kick", "bob"), one.count("Kick", ""), two.count("Kick", "")), (1, 1, 0));
    until("in the logs", || fake.lines(109).contains("(Discord)")).await;

    // Skipping a track asks first, says yes once, and only for a while.
    fake.command("n1", "42", 2, "next", on("s1", json!([])));
    assert_eq!(answered(5).await, "Mini: Skip this track? Everybody on the track will lose their run.");
    fake.press_last("666", 5, 1);
    until("refusal", || fake.asked("POST /interactions/").iter().filter(|b| b["type"] == 4).count() == 5).await;
    fake.press_last("42", 90, 2);
    assert!(answered(6).await.starts_with("Too late"));
    assert_eq!(two.count("NextChallenge", ""), 0);
    fake.command("n2", "42", 2, "next", on("s1", json!([])));
    answered(7).await;
    let again = fake.asked("PATCH /webhooks/1/").pop().unwrap()["components"][0]["components"][0].clone();
    assert_eq!(again["custom_id"], "do:s1:next confirm");
    fake.press_last("42", 5, 3);
    fake.press_last("42", 6, 3);
    two.expect("NextChallenge", "").await;
    assert!(answered(8).await.contains("boss"));
    assert_eq!(fake.asked("PATCH /webhooks/1/").pop().unwrap()["components"], json!([]), "no button any more");
    fake.command("s1", "42", 2, "restart", on("s0", json!([])));
    assert_eq!(answered(9).await, "Long RPG: Restart this track? Everybody on the track will lose their run.");
    assert_eq!((one.count("NextChallenge", ""), two.count("NextChallenge", "")), (0, 1));

    // Its answer leaves before Warden does.
    fake.command("w1", "42", 2, "relaunch", json!([]));
    assert!(answered(10).await.starts_with("Relaunch Warden? "));
    assert_eq!(warden.relaunches.load(Ordering::SeqCst), 0);
    fake.press_last("42", 5, 4);
    until("the relaunch", || warden.relaunches.load(Ordering::SeqCst) == 1).await;
    warden.stop().await;
    assert_eq!(fake.answers().len(), 11);
    assert!(fake.answers()[10].contains("boss relaunches Warden!"));
}

#[tokio::test]
async fn without_the_right_to_read_the_rest_works() {
    for (reading, intents) in [(Reading::Refused, vec![0]), (Reading::Closed, vec![1 << 9 | 1 << 15, 0])] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("token"), TOKEN).unwrap();
        let game = FakeServer::start(dir.path().to_owned()).await;
        let fake = FakeDiscord::start(reading).await;
        let warden = Running::start(&config(dir.path(), &fake.api, &[(&game, "")]));
        until("ready", || fake.count(1) > 1).await;
        assert_eq!(fake.intents(), intents);
        game.join("ann");
        until("arrival", || !fake.lines(101).is_empty()).await;
        fake.this_week("uid:uid2").await;
        game.expect("ChatSendServerMessage", "Track of the Week: Map 2 & co").await;
        warden.stop().await;
    }
}

#[tokio::test]
async fn a_token_may_come_late_and_a_wrong_one_is_tried_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("token"), "wrong.token").unwrap();
    let game = FakeServer::start(dir.path().to_owned()).await;
    let fake = FakeDiscord::start(Reading::Asked).await;
    let warden = Running::start(&config(dir.path(), &fake.api, &[(&game, "")]));
    until("refused", || fake.count(2) == 1).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!((fake.count(2), fake.asked("GET /applications/@me").len()), (1, 1));
    game.join("ann");
    game.expect("ChatSendServerMessage", "ann joined").await;
    warden.stop().await;
}
