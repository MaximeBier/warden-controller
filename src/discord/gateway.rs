//! The connection on which Discord says that somebody used a command. Warden
//! opens it: nothing has to be reachable from outside.

use super::{
    commands,
    home::{CANNOT_READ, Home},
    rest::Problem,
    roles, speak,
};
use crate::server::Shared;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    hash::{BuildHasher, RandomState},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{Instant, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{Message, protocol::WebSocketConfig},
};

const PATIENCE: Duration = Duration::from_secs(15);
const LONGEST_PAUSE: Duration = Duration::from_secs(300);
/// Nothing Discord sends here is longer.
const LARGEST: usize = 4 << 20;

/// The messages of the channels, and what they say. Commands come without any.
const MESSAGES: u64 = 1 << 9 | 1 << 15;

/// To go on where the last connection ended.
#[derive(Clone)]
struct Sitting {
    id: String,
    url: String,
}

enum End {
    /// The same sitting may go on.
    Lost(String),
    /// A new one has to begin.
    Over(String),
    /// The bot may not read messages.
    Deaf,
    /// Discord will never accept this token.
    Refused(String),
}

/// A part of a second and more, so that not all bots come back at once.
fn part_of(time: Duration) -> Duration {
    time.mul_f64(RandomState::new().hash_one(0) as f64 / u64::MAX as f64)
}

/// Ends only when the token is refused.
pub async fn run(shared: &Arc<Shared>, home: &Arc<Home>) -> String {
    let mut sitting: Option<Sitting> = None;
    let mut seen = Value::Null;
    let mut reads = home.reads;
    let (written, messages) = mpsc::unbounded_channel();
    tokio::spawn(speak::run(shared.clone(), home.clone(), messages));
    let mut pause = Duration::from_secs(1);
    loop {
        let started = Instant::now();
        let url = match &sitting {
            Some(s) => Ok(s.url.clone()),
            None => home.rest.get("/gateway/bot").await.map(|v| v["url"].as_str().unwrap_or_default().to_owned()),
        };
        let end = match url {
            Ok(url) => connection(shared, home, &url, reads, &written, &mut sitting, &mut seen).await,
            Err(Problem::Token) => End::Refused(Problem::Token.to_string()),
            Err(Problem::Wait(time)) => {
                sleep(time).await;
                continue;
            }
            Err(e) => End::Over(e.to_string()),
        };
        if started.elapsed() > Duration::from_secs(60) {
            pause = Duration::from_secs(1);
        }
        let why = match end {
            End::Refused(why) => return why,
            End::Lost(why) => why,
            End::Deaf => {
                tracing::warn!("Discord: {CANNOT_READ}");
                reads = false;
                sitting = None;
                seen = Value::Null;
                "without messages".into()
            }
            End::Over(why) => {
                sitting = None;
                seen = Value::Null;
                why
            }
        };
        tracing::info!("connection to Discord lost: {why}; again in {} s", pause.as_secs());
        sleep(pause + part_of(Duration::from_secs(1))).await;
        // The other address may be the one that does not answer.
        if pause >= Duration::from_secs(30) {
            sitting = None;
        }
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

async fn connection(
    shared: &Arc<Shared>,
    home: &Arc<Home>,
    url: &str,
    reads: bool,
    written: &mpsc::UnboundedSender<Value>,
    sitting: &mut Option<Sitting>,
    seen: &mut Value,
) -> End {
    let url = format!("{}/?v=10&encoding=json", url.trim_end_matches('/'));
    let limits = WebSocketConfig::default().max_message_size(Some(LARGEST)).max_frame_size(Some(LARGEST));
    let mut socket = match timeout(PATIENCE, connect_async_with_config(url, Some(limits), true)).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(e)) => return End::Lost(e.to_string()),
        Err(_) => return End::Lost("no answer".into()),
    };
    // Until the first message, which says how often to show signs of life.
    let mut every = PATIENCE;
    let mut beat = Instant::now() + PATIENCE;
    let mut answered = false;
    loop {
        let message = tokio::select! {
            message = socket.next() => message,
            () = sleep_until(beat) => {
                if !std::mem::replace(&mut answered, false) {
                    return End::Lost("it does not answer any more".into());
                }
                if let Err(e) = socket.send(text(&json!({ "op": 1, "d": seen }))).await {
                    return End::Lost(e.to_string());
                }
                beat = Instant::now() + every;
                continue;
            }
        };
        let message = match message {
            Some(Ok(Message::Text(message))) => message,
            Some(Ok(Message::Close(frame))) => {
                let (code, why) = frame.map_or((0, String::new()), |f| (u16::from(f.code), f.reason.to_string()));
                let why = format!("closed with {code} {why}");
                return match code {
                    4014 if reads => End::Deaf,
                    4004 | 4010..=4014 => End::Refused(why),
                    4003 | 4007 | 4009 => End::Over(why),
                    _ => End::Lost(why),
                };
            }
            Some(Ok(_)) => continue,
            Some(Err(e)) => return End::Lost(e.to_string()),
            None => return End::Lost("closed".into()),
        };
        let Ok(event) = serde_json::from_str::<Value>(&message) else { continue };
        let answer = match event["op"].as_i64() {
            Some(10) => {
                every = Duration::from_millis(event["d"]["heartbeat_interval"].as_u64().unwrap_or(40_000).max(100));
                (beat, answered) = (Instant::now() + part_of(every), true);
                let token = home.rest.token();
                match &sitting {
                    Some(s) => json!({ "op": 6, "d": { "token": token, "session_id": s.id, "seq": seen } }),
                    None => {
                        let me = json!({ "os": "linux", "browser": "warden", "device": "warden" });
                        json!({ "op": 2, "d": { "token": token, "intents": if reads { MESSAGES } else { 0 }, "properties": me } })
                    }
                }
            }
            Some(1) => json!({ "op": 1, "d": seen }),
            Some(11) => {
                answered = true;
                continue;
            }
            Some(7) => return End::Lost("Discord asks for it".into()),
            Some(9) if event["d"] == true => return End::Lost("interrupted".into()),
            Some(9) => return End::Over("a new start is needed".into()),
            Some(0) => {
                *seen = event["s"].clone();
                match event["t"].as_str() {
                    Some("READY") => {
                        let text = |key: &str| event["d"][key].as_str().unwrap_or_default().to_owned();
                        *sitting = Some(Sitting { id: text("session_id"), url: text("resume_gateway_url") });
                        tracing::info!("connected to Discord");
                    }
                    Some("MESSAGE_CREATE") => {
                        let mut event = event;
                        let _ = written.send(event["d"].take());
                    }
                    Some("INTERACTION_CREATE") => {
                        let mut event = event;
                        let (shared, home, asked) = (shared.clone(), home.clone(), event["d"].take());
                        // A button, or a command.
                        if commands::is_answer(&asked) {
                            tokio::spawn(commands::confirm(shared, home, asked));
                        } else if asked["type"] == 3 {
                            tokio::spawn(roles::press(shared, home, asked));
                        } else {
                            tokio::spawn(commands::answer(shared, home, asked));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            _ => continue,
        };
        if let Err(e) = socket.send(text(&answer)).await {
            return End::Lost(e.to_string());
        }
    }
}

fn text(value: &Value) -> Message {
    Message::text(value.to_string())
}
