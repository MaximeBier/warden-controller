//! Dedimania, the shared record database. Off unless configured: a new
//! controller needs the consent of Dedimania first.

use super::{Failure, nations};
use crate::{
    config::Dedimania,
    game::{MapInfo, PlayerInfo, Presence, RemoteRecords, records::Record},
    rpc::{Call, Value, client::split_multicall, xml},
};
use flate2::{Compression, read::GzDecoder, read::ZlibDecoder, write::GzEncoder};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

const GAME: &str = "TMF";
const ROUNDS: i32 = 0;
const TIME_ATTACK: i32 = 1;
/// Dedimania keeps this many records for a server like this one.
pub const MAX_RANK: i32 = 30;

/// A time waiting to be sent, with all that is needed to send it later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    pub uid: String,
    name: String,
    environment: String,
    author: String,
    login: String,
    pub time: u32,
    checkpoints: Vec<u32>,
    /// A new first record when it was driven.
    #[serde(default)]
    pub first: bool,
}

impl Delivery {
    pub fn new(map: &MapInfo, record: &Record, first: bool) -> Self {
        Self {
            uid: map.uid.clone(),
            name: map.name.clone(),
            environment: map.environment.clone(),
            author: map.author.clone(),
            login: record.login.clone(),
            time: record.time,
            checkpoints: record.checkpoints.clone(),
            first,
        }
    }
}

/// What Dedimania wants to know about the server.
#[derive(Debug, Clone, Default)]
pub struct ServerInfo {
    pub name: String,
    pub comment: String,
    pub private: bool,
    pub max_players: i32,
    pub max_spectators: i32,
    pub ladder_mode: i32,
    pub next_uid: String,
    pub players: Vec<PlayerInfo>,
}

fn members(list: Vec<(&str, Value)>) -> Value {
    Value::Struct(list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn milliseconds(time: u32) -> Value {
    Value::Int(i32::try_from(time).unwrap_or(i32::MAX))
}

impl ServerInfo {
    fn to_values(&self) -> (Value, Value) {
        let spectators = self.players.iter().filter(|p| p.spectator).count() as i32;
        let server = members(vec![
            ("SrvName", self.name.as_str().into()),
            ("Comment", self.comment.as_str().into()),
            ("Private", self.private.into()),
            ("SrvIP", "".into()),
            ("SrvPort", 0.into()),
            ("XmlrpcPort", 0.into()),
            ("NumPlayers", (self.players.len() as i32 - spectators).into()),
            ("MaxPlayers", self.max_players.into()),
            ("NumSpecs", spectators.into()),
            ("MaxSpecs", self.max_spectators.into()),
            ("LadderMode", self.ladder_mode.into()),
            ("NextFiveUID", self.next_uid.as_str().into()),
        ]);
        let players = self
            .players
            .iter()
            .map(|p| {
                members(vec![
                    ("Login", p.login.as_str().into()),
                    ("Nation", "".into()),
                    ("TeamName", "".into()),
                    ("TeamId", (-1).into()),
                    ("IsSpec", p.spectator.into()),
                    ("Ranking", (p.ladder as i32).into()),
                    ("IsOff", false.into()),
                ])
            })
            .collect();
        (server, Value::Array(players))
    }
}

async fn request(http: &Client, config: &Dedimania, call: Call) -> Result<Value, Failure> {
    let answers = request_all(http, config, vec![call]).await?;
    answers.into_iter().next().unwrap_or_else(|| Err(Failure::Retry("incomplete answer".into())))
}

/// Sends calls together, for Dedimania to run in this order. Every request
/// carries the authentication. Gives one answer for each call.
async fn request_all(
    http: &Client,
    config: &Dedimania,
    calls: Vec<Call>,
) -> Result<Vec<Result<Value, Failure>>, Failure> {
    let account = members(vec![
        ("Game", GAME.into()),
        ("Login", config.login.as_str().into()),
        ("Password", config.password.0.as_str().into()),
        ("Tool", "Warden".into()),
        ("Version", env!("CARGO_PKG_VERSION").into()),
        ("Nation", config.nation.as_str().into()),
        ("Packmask", "Stadium".into()),
        ("PlayersGame", true.into()),
    ]);
    let count = calls.len();
    let first = Call::new("dedimania.Authenticate", vec![account]);
    let last = Call::new("dedimania.WarningsAndTTR", vec![]);
    let list = [first].into_iter().chain(calls).chain([last]).map(Call::into_value).collect::<Vec<_>>();
    let body = xml::encode_call(&Call::new("system.multicall", vec![Value::Array(list)]));
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    let body = gzip.write_all(body.as_bytes()).and_then(|()| gzip.finish());
    let response = http
        .post(&config.url)
        .header("content-type", "text/xml; charset=UTF-8")
        .header("content-encoding", "gzip")
        .header("accept-encoding", "gzip, deflate")
        .body(body.map_err(|e| Failure::Final(e.to_string()))?)
        .send()
        .await?
        .error_for_status()?;
    let encoding = response.headers().get("content-encoding").and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let bytes = response.bytes().await?;
    let bytes = unpack(&encoding, &bytes).map_err(|e| Failure::Retry(format!("unreadable answer: {e}")))?;
    read_answer(&bytes, count)
}

fn unpack(encoding: &str, bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    // Far above any real answer, so a broken one cannot fill the memory.
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut out = Vec::new();
    match encoding {
        "gzip" | "x-gzip" => GzDecoder::new(bytes).take(LIMIT).read_to_end(&mut out)?,
        "deflate" => ZlibDecoder::new(bytes).take(LIMIT).read_to_end(&mut out)?,
        _ => return Ok(bytes.to_vec()),
    };
    Ok(out)
}

fn read_answer(bytes: &[u8], count: usize) -> Result<Vec<Result<Value, Failure>>, Failure> {
    let answer = match xml::decode(bytes) {
        Ok(xml::Message::Response(v)) => v,
        Ok(xml::Message::Fault { message, .. }) => return Err(Failure::Refused(message)),
        _ => return Err(Failure::Retry("unreadable answer".into())),
    };
    let mut results = split_multicall(answer.first().unwrap_or(&Value::Array(vec![]))).into_iter();
    let account = results.next();
    if !matches!(&account, Some(Ok(_))) {
        return Err(Failure::Refused(format!("Dedimania refused the server account: {account:?}")));
    }
    let mut values = Vec::new();
    for _ in 0..count {
        values.push(match results.next() {
            Some(Ok(value)) => Ok(value),
            Some(Err(e)) => Err(Failure::Refused(e.to_string())),
            None => return Err(Failure::Retry("incomplete answer".into())),
        });
    }
    if let Some(Ok(warnings)) = results.next() {
        for method in warnings.get("methods").items() {
            let errors = method.get("errors").str();
            if !errors.is_empty() {
                tracing::warn!("Dedimania about {}: {errors}", method.get("methodName").str());
            }
        }
    }
    Ok(values)
}

/// Announces the map in this mode. The answer holds its records there.
fn current_map(map: &MapInfo, info: &ServerInfo, mode: i32) -> Call {
    let (server, players) = info.to_values();
    let params = vec![
        map.uid.as_str().into(),
        map.name.as_str().into(),
        map.environment.as_str().into(),
        map.author.as_str().into(),
        GAME.into(),
        mode.into(),
        server,
        MAX_RANK.into(),
        players,
    ];
    Call::new("dedimania.CurrentChallenge", params)
}

/// Announces the map and returns its records, checkpoints included.
pub async fn records(
    http: &Client,
    config: &Dedimania,
    map: &MapInfo,
    info: &ServerInfo,
) -> Result<RemoteRecords, Failure> {
    let answer = request(http, config, current_map(map, info, TIME_ATTACK)).await?;
    if !answer.has("Records") {
        return Err(Failure::Retry("the answer holds no records".into()));
    }
    Ok(RemoteRecords { records: read_records(answer.get("Records")), ..Default::default() })
}

/// The records of the map in Rounds, only to read them. Dedimania gives them to
/// a server that announces this mode, and agreed that any controller does so for this.
/// The same request announces Time Attack again, and nobody is said to play Rounds.
pub async fn rounds_records(
    http: &Client,
    config: &Dedimania,
    map: &MapInfo,
    info: &ServerInfo,
) -> Result<Vec<Record>, Failure> {
    let nobody = ServerInfo { players: Vec::new(), ..info.clone() };
    let calls = vec![current_map(map, &nobody, ROUNDS), current_map(map, info, TIME_ATTACK)];
    let answers = request_all(http, config, calls).await;
    if !matches!(answers.as_deref(), Ok([_, Ok(_)])) {
        tracing::warn!("Dedimania may still have this server in Rounds, Time Attack is announced again");
        records(http, config, map, info).await?;
    }
    let answer = answers?.swap_remove(0)?;
    if !answer.has("Records") {
        return Err(Failure::Retry("the answer holds no records".into()));
    }
    Ok(read_records(answer.get("Records")))
}

fn read_records(list: &Value) -> Vec<Record> {
    let time = |v: &Value| u32::try_from(v.int()).ok();
    list.items()
        .iter()
        .filter_map(|r| {
            let best = time(r.get("Best")).filter(|&t| t > 0)?;
            let checkpoints: Vec<u32> = r.get("Checks").items().iter().filter_map(time).collect();
            Some(Record {
                login: r.get("Login").str().to_owned(),
                nickname: r.get("NickName").str().replace('\n', ""),
                time: best,
                set_at: 0,
                checkpoints: if checkpoints.last() == Some(&best) { checkpoints } else { Vec::new() },
            })
        })
        .collect()
}

/// Whether the time is among the records of Dedimania now.
pub async fn send(http: &Client, config: &Dedimania, d: &Delivery) -> Result<bool, Failure> {
    let checkpoints = d.checkpoints.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let time = members(vec![
        ("Login", d.login.as_str().into()),
        ("Best", milliseconds(d.time)),
        ("Checks", checkpoints.into()),
    ]);
    let params = vec![
        d.uid.as_str().into(),
        d.name.as_str().into(),
        d.environment.as_str().into(),
        d.author.as_str().into(),
        GAME.into(),
        TIME_ATTACK.into(),
        (d.checkpoints.len() as i32).into(),
        MAX_RANK.into(),
        Value::Array(vec![time]),
    ];
    let answer = request(http, config, Call::new("dedimania.ChallengeRaceTimes", params)).await?;
    // The answer holds the records once the time is in.
    let records = read_records(answer.get("Records"));
    let (login, time) = (&d.login, d.time);
    let place = records.iter().position(|r| r.login == *login && r.time == time);
    match place {
        Some(i) => tracing::info!("time of {login} ({time} ms) sent to Dedimania: rank {}", i + 1),
        None => tracing::warn!("time of {login} ({time} ms) sent to Dedimania, but not among its records"),
    }
    Ok(place.is_some())
}

fn presence(presence: &Presence) -> Call {
    match presence {
        Presence::Arrived(p) => {
            let params = vec![
                GAME.into(),
                p.login.as_str().into(),
                p.nickname.as_str().into(),
                nations::code(&p.zone).into(),
                "".into(),
                (p.ladder as i32).into(),
                p.spectator.into(),
                false.into(),
            ];
            Call::new("dedimania.PlayerArrive", params)
        }
        Presence::Left(login) => Call::new("dedimania.PlayerLeave", vec![GAME.into(), login.as_str().into()]),
    }
}

/// Tells Dedimania who came and who left, in this order. It keeps the last server of each player.
pub async fn tell(http: &Client, config: &Dedimania, news: &[Presence]) -> Result<(), Failure> {
    let answers = request_all(http, config, news.iter().map(presence).collect()).await?;
    answers.into_iter().collect::<Result<Vec<_>, _>>().map(|_| ())
}

/// Tells Dedimania, every few minutes, that the server is alive.
pub async fn update(http: &Client, config: &Dedimania, info: &ServerInfo) -> Result<(), Failure> {
    let (server, players) = info.to_values();
    let params = vec![GAME.into(), TIME_ATTACK.into(), server, players];
    request(http, config, Call::new("dedimania.UpdateServerPlayers", params)).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read() {
        let record = |login: &str, best: i32, checks: Vec<Value>| {
            members(vec![
                ("Login", login.into()),
                ("NickName", "a\nb".into()),
                ("Best", best.into()),
                ("Checks", checks.into()),
            ])
        };
        let list =
            vec![record("x", 90, vec![50.into(), 90.into()]), record("y", 95, vec![50.into()]), record("z", 0, vec![])];
        let ok = Value::Array(vec![Value::Array(vec![members(vec![("Records", list.into())])])]);
        let account = Value::Array(vec![true.into()]);
        let full = Value::Array(vec![account.clone(), ok.at(0).clone(), account.clone()]);
        let answers = read_answer(xml::encode_response(&full).as_bytes(), 1).unwrap();
        let answer = answers[0].as_ref().unwrap();
        let records = read_records(answer.get("Records"));
        assert_eq!(records.len(), 2);
        assert_eq!((records[0].nickname.as_str(), records[0].checkpoints.clone()), ("ab", vec![50, 90]));
        assert!(records[1].checkpoints.is_empty(), "checkpoints that do not reach the finish are useless");

        let refused = Value::Array(vec![xml::fault(1, "bad account"), account]);
        assert!(matches!(read_answer(xml::encode_response(&refused).as_bytes(), 1), Err(Failure::Refused(_))));
    }

    #[test]
    fn compressed_answers_are_unpacked() {
        let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
        gzip.write_all(b"hello").unwrap();
        assert_eq!(unpack("gzip", &gzip.finish().unwrap()).unwrap(), b"hello");
        assert_eq!(unpack("", b"hello").unwrap(), b"hello");
    }
}
