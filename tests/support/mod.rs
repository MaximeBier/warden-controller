//! A stand-in for the dedicated server, and a small web server. They only
//! know what Warden uses, and remember what they were asked.

include!("replay.rs");
include!("gbx.rs");

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::broadcast,
};
use warden::rpc::{Call, Value, xml};

pub fn members(list: Vec<(&str, Value)>) -> Value {
    Value::Struct(list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

pub struct State {
    /// A map change is going on, so another one is refused.
    pub changing: bool,
    pub calls: Vec<(String, Vec<Value>)>,
    pub maps: Vec<Value>,
    pub current: usize,
    pub next: Option<usize>,
    pub players: Vec<(String, bool)>,
    pub ranking: Vec<Value>,
    pub tracks: PathBuf,
    /// What `SaveCurrentReplay` writes.
    pub ways: Vec<u8>,
    /// What `SaveBestGhostsReplay` writes, when it matters.
    pub best: Option<Vec<u8>>,
    /// The same from the second time on.
    pub best_again: Option<Vec<u8>>,
    /// How many times it refuses before it writes.
    pub refusals: usize,
    /// What `GetBillState` says.
    pub bill: &'static str,
    pub coppers: i32,
    /// It closes the connection when it has to pay, and never says whether it did.
    pub dies: bool,
    /// Seconds since the game server started.
    pub uptime: i32,
    /// Tracks removed one by one, each after a part of the list was read.
    pub leaving: Vec<String>,
}

#[derive(Clone)]
pub struct FakeServer {
    pub address: String,
    pub state: Arc<Mutex<State>>,
    callbacks: broadcast::Sender<Option<Call>>,
}

pub fn challenge(n: u32) -> Value {
    members(vec![
        ("UId", format!("uid{n}").into()),
        ("Name", format!("$f00Map {n} & co").into()),
        ("FileName", format!("Challenges/{n}.Challenge.Gbx").into()),
        ("Author", "author".into()),
        ("Environnement", "Stadium".into()),
        ("AuthorTime", 60_000.into()),
        ("NbCheckpoints", 3.into()),
    ])
}

impl FakeServer {
    pub async fn start(tracks: PathBuf) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let state = State {
            calls: vec![],
            maps: (1..=3).map(challenge).collect(),
            current: 0,
            next: None,
            players: vec![],
            changing: false,
            ranking: vec![],
            tracks,
            ways: vec![],
            best: None,
            best_again: None,
            refusals: 0,
            bill: "Payed",
            coppers: 5_000,
            dies: false,
            uptime: 1_000,
            leaving: vec![],
        };
        let server = Self { address, state: Arc::new(Mutex::new(state)), callbacks: broadcast::channel(1000).0 };
        let accept = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let server = accept.clone();
                tokio::spawn(async move {
                    let _ = server.serve(stream).await;
                });
            }
        });
        server
    }

    async fn serve(&self, stream: TcpStream) -> std::io::Result<()> {
        let mut callbacks = self.callbacks.subscribe();
        let (mut read, mut write) = stream.into_split();
        write.write_all(b"\x0b\0\0\0GBXRemote 2").await?;
        let (tx, mut requests) = tokio::sync::mpsc::channel(100);
        tokio::spawn(async move {
            while let Ok(size) = read.read_u32_le().await {
                let handle = read.read_u32_le().await?;
                let mut body = vec![0; size as usize];
                read.read_exact(&mut body).await?;
                if tx.send((handle, body)).await.is_err() {
                    break;
                }
            }
            Ok::<_, std::io::Error>(())
        });
        let (late, mut answers) = tokio::sync::mpsc::channel(100);
        let packet = |handle: u32, xml: String| {
            let mut p = (xml.len() as u32).to_le_bytes().to_vec();
            p.extend(handle.to_le_bytes());
            p.extend(xml.into_bytes());
            p
        };
        loop {
            tokio::select! {
                Some((handle, body)) = requests.recv() => {
                    let Ok(xml::Message::Call(call)) = xml::decode(&body) else { panic!("unreadable request") };
                    let encode = |answer: Result<Value, String>| match answer {
                        Ok(v) => xml::encode_response(&v),
                        Err(e) => xml::encode_fault(-1000, &e),
                    };
                    // A track takes a moment to leave, and the other calls do not wait for it.
                    let removes = |c: &Value| c.get("methodName").str() == "RemoveChallenge";
                    if call.params.first().is_some_and(|calls| calls.items().iter().any(removes)) {
                        let (server, late) = (self.clone(), late.clone());
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(300)).await;
                            let _ = late.send((handle, encode(server.answer(&call)))).await;
                        });
                        continue;
                    }
                    write.write_all(&packet(handle, encode(self.answer(&call)))).await?;
                }
                Some((handle, xml)) = answers.recv() => write.write_all(&packet(handle, xml)).await?,
                Ok(callback) = callbacks.recv() => match callback {
                    Some(call) => write.write_all(&packet(1, xml::encode_call(&call))).await?,
                    // Cut the connection.
                    None => return Ok(()),
                },
                else => return Ok(()),
            }
        }
    }

    /// The events of a map change, in the order of a real server.
    pub fn change_to(&self, map: Value) {
        self.state.lock().unwrap().changing = true;
        self.emit("StatusChanged", vec![2.into(), "Launching".into()]);
        self.emit("BeginChallenge", vec![map, false.into(), false.into()]);
        self.emit("StatusChanged", vec![3.into(), "Running - Synchronization".into()]);
        let server = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            server.state.lock().unwrap().changing = false;
            server.emit("StatusChanged", vec![4.into(), "Running - Play".into()]);
        });
    }

    fn answer(&self, call: &Call) -> Result<Value, String> {
        if call.method == "system.multicall" {
            let results = call.params[0].items().iter().map(|c| {
                let call = Call::new(c.get("methodName").str(), c.get("params").items().to_vec());
                match self.answer(&call) {
                    Ok(v) => Value::Array(vec![v]),
                    Err(e) => xml::fault(-1000, &e),
                }
            });
            return Ok(Value::Array(results.collect()));
        }
        let mut s = self.state.lock().unwrap();
        s.calls.push((call.method.clone(), call.params.clone()));
        let text = |i: usize| call.params.get(i).map_or("", |p| p.str());
        let find = |s: &State, file: &str| s.maps.iter().position(|m| m.get("FileName").str() == file);
        Ok(match call.method.as_str() {
            "Authenticate" if text(1) != "secret" => return Err("Permission denied.".into()),
            "GetStatus" => members(vec![("Code", 4.into()), ("Name", "Running - Play".into())]),
            "GetTracksDirectory" => s.tracks.to_str().unwrap().into(),
            "GetCurrentChallengeInfo" => s.maps[s.current].clone(),
            "GetNextChallengeInfo" => s.maps[s.next.unwrap_or((s.current + 1) % s.maps.len())].clone(),
            "GetChallengeList" => {
                let (count, start) = (call.params[0].int() as usize, call.params[1].int() as usize);
                if start >= s.maps.len() {
                    return Err("Start index out of bound.".into());
                }
                let part = s.maps.iter().skip(start).take(count).cloned().collect();
                if let Some(file) = s.leaving.pop() {
                    s.maps.retain(|m| m.get("FileName").str() != file);
                }
                Value::Array(part)
            }
            "RemoveChallenge" => {
                let at = find(&s, text(0)).ok_or("Challenge not found.")?;
                s.maps.remove(at);
                true.into()
            }
            "GetCurrentRanking" => Value::Array(s.ranking.clone()),
            "GetPlayerList" => Value::Array(
                s.players
                    .iter()
                    .map(|(login, spec)| {
                        members(vec![
                            ("Login", login.as_str().into()),
                            ("SpectatorStatus", i32::from(*spec).into()),
                            ("Flags", 0.into()),
                        ])
                    })
                    // The server itself is in the list.
                    .chain([members(vec![("Login", "server".into()), ("Flags", 101_000.into())])])
                    .collect(),
            ),
            "GetDetailedPlayerInfo" => match s.players.iter().find(|(l, _)| l == text(0)) {
                Some((login, spec)) => members(vec![
                    ("Login", login.as_str().into()),
                    ("NickName", format!("$0f0{login}").into()),
                    ("Path", "World|France".into()),
                    ("IsSpectator", (*spec).into()),
                    ("OnlineRights", 3.into()),
                ]),
                None => return Err("Login unknown.".into()),
            },
            "GetSystemInfo" => members(vec![("ServerLogin", "server".into())]),
            "GetServerName" => "My server".into(),
            "GetGameMode" => 1.into(),
            "GetServerCoppers" => s.coppers.into(),
            "Pay" if s.dies => {
                drop(s);
                self.cut();
                return Err("closed".into());
            }
            "Pay" | "SendBill" => 7.into(),
            "GetBillState" => members(vec![("State", 4.into()), ("StateName", s.bill.into())]),
            "GetNetworkStats" => members(vec![("Uptime", s.uptime.into())]),
            "GetServerOptions" => members(vec![
                ("Name", "My server".into()),
                ("CurrentMaxPlayers", 40.into()),
                ("CurrentMaxSpectators", 16.into()),
            ]),
            "ChooseNextChallenge" => {
                s.next = Some(find(&s, text(0)).ok_or("Challenge not found.")?);
                true.into()
            }
            // Those of the list go right after the current one, in this order.
            "ChooseNextChallengeList" => {
                let current = s.maps[s.current].clone();
                let mut chosen: Vec<Value> = Vec::new();
                for file in call.params[0].items() {
                    if let Some(at) = find(&s, file.str()) {
                        chosen.push(s.maps.remove(at));
                    }
                }
                let file = current.get("FileName").str();
                s.current = find(&s, file).ok_or("The current one moved.")?;
                s.next = None;
                let (after, count) = (s.current + 1, chosen.len() as i32);
                s.maps.splice(after..after, chosen);
                count.into()
            }
            "AddChallenge" => {
                if !s.tracks.join(text(0)).is_file() {
                    return Err("Challenge not found.".into());
                }
                let mut map = challenge(9);
                if let Value::Struct(m) = &mut map {
                    m.iter_mut().find(|(k, _)| k == "FileName").unwrap().1 = text(0).into();
                }
                s.maps.push(map);
                true.into()
            }
            "NextChallenge" if s.changing => return Err("Change in progress.".into()),
            "NextChallenge" => {
                s.current = s.next.take().unwrap_or((s.current + 1) % s.maps.len());
                s.ranking.clear();
                let map = s.maps[s.current].clone();
                drop(s);
                self.emit("EndChallenge", vec![]);
                self.change_to(map);
                true.into()
            }
            "ChallengeRestart" if s.changing => return Err("Change in progress.".into()),
            "ChallengeRestart" => {
                s.ranking.clear();
                let map = s.maps[s.current].clone();
                drop(s);
                self.emit("EndChallenge", vec![]);
                self.change_to(map);
                true.into()
            }
            "SaveBestGhostsReplay" if s.refusals > 0 => {
                s.refusals -= 1;
                return Err("No new replay.".into());
            }
            "SaveBestGhostsReplay" => {
                let path = s.tracks.join("Replays").join(text(1));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                let best = s.best.clone().unwrap_or_else(|| format!("GBX replay of {}", text(0)).into());
                std::fs::write(path, best).unwrap();
                s.best = s.best_again.clone().or(s.best.take());
                true.into()
            }
            "SaveCurrentReplay" => {
                let path = s.tracks.join("Replays/My server/Autosaves").join(text(0));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, &s.ways).unwrap();
                true.into()
            }
            _ => true.into(),
        })
    }

    pub fn emit(&self, name: &str, params: Vec<Value>) {
        let _ = self.callbacks.send(Some(Call::new(&format!("TrackMania.{name}"), params)));
    }

    /// What becomes of every bill, and for how long the game server has been running.
    pub fn set_bill(&self, state: &'static str, uptime: i32) {
        let mut s = self.state.lock().unwrap();
        (s.bill, s.uptime) = (state, uptime);
    }

    pub fn cut(&self) {
        let _ = self.callbacks.send(None);
    }

    pub fn join(&self, login: &str) {
        self.state.lock().unwrap().players.push((login.into(), false));
        self.emit("PlayerConnect", vec![login.into(), false.into()]);
    }

    pub fn chat(&self, login: &str, text: &str) {
        self.emit("PlayerChat", vec![7.into(), login.into(), text.into(), false.into()]);
    }

    pub fn checkpoint(&self, login: &str, index: i32, time: i32) {
        self.emit("PlayerCheckpoint", vec![7.into(), login.into(), time.into(), 0.into(), index.into()]);
    }

    pub fn finish(&self, login: &str, checkpoints: &[i32]) {
        let time = *checkpoints.last().unwrap();
        let entry = members(vec![
            ("Login", login.into()),
            ("NickName", login.into()),
            ("BestTime", time.into()),
            ("BestCheckpoints", Value::Array(checkpoints.iter().map(|&c| c.into()).collect())),
        ]);
        self.state.lock().unwrap().ranking = vec![entry];
        self.emit("PlayerFinish", vec![7.into(), login.into(), time.into()]);
    }

    pub fn calls(&self, method: &str) -> Vec<Vec<Value>> {
        let s = self.state.lock().unwrap();
        s.calls.iter().filter(|(m, _)| m == method).map(|(_, p)| p.clone()).collect()
    }

    pub fn count(&self, method: &str, words: &str) -> usize {
        let s = self.state.lock().unwrap();
        s.calls
            .iter()
            .filter(|(m, p)| {
                m == method
                    && (words.is_empty() || p.iter().any(|v| warden::game::text::plain(v.str()).contains(words)))
            })
            .count()
    }

    /// Waits until Warden made such a call.
    pub async fn expect(&self, method: &str, words: &str) {
        for _ in 0..200 {
            if self.count(method, words) > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let s = self.state.lock().unwrap();
        panic!("no {method} with {words:?} among {:#?}", s.calls.iter().rev().take(15).collect::<Vec<_>>());
    }
}

pub type Requests = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// Answers `METHOD /path` with a status and a body. Returns its address and
/// the requests it received.
pub async fn web(answers: impl Fn(&str, &str) -> (u16, Vec<u8>) + Send + Sync + 'static) -> (String, Requests) {
    web_with_bodies(move |request, _, base| answers(request, base)).await
}

/// What the storage behind tmrpg.com says of a file it does not have, with a 403.
pub const ABSENT: &[u8] = b"<Error><Code>AccessDenied</Code></Error>";

/// The same, for answers that depend on what is sent.
pub async fn web_with_bodies(
    answers: impl Fn(&str, &[u8], &str) -> (u16, Vec<u8>) + Send + Sync + 'static,
) -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Requests::default();
    let (log, answers, base) = (requests.clone(), Arc::new(answers), url.clone());
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (log, answers, base) = (log.clone(), answers.clone(), base.clone());
            tokio::spawn(async move {
                let mut stream = BufReader::new(stream);
                let mut line = String::new();
                stream.read_line(&mut line).await.unwrap();
                let request = line.rsplit_once(" HTTP").map(|(r, _)| r.to_owned()).unwrap_or_default();
                let mut headers = HashMap::new();
                loop {
                    let mut line = String::new();
                    stream.read_line(&mut line).await.unwrap();
                    let Some((name, value)) = line.trim().split_once(':') else { break };
                    headers.insert(name.to_lowercase(), value.trim().to_owned());
                }
                let size = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut body = vec![0; size];
                stream.read_exact(&mut body).await.unwrap();
                let (status, answer) = answers(&request, &body, &base);
                log.lock().unwrap().push((request, body));
                let signed = if answer == ABSENT { "x-amz-request-id: 1\r\n" } else { "" };
                let size = answer.len();
                let head =
                    format!("HTTP/1.1 {status} X\r\n{signed}content-length: {size}\r\nconnection: close\r\n\r\n");
                stream.write_all(head.as_bytes()).await.unwrap();
                stream.write_all(&answer).await.unwrap();
            });
        }
    });
    (url, requests)
}
