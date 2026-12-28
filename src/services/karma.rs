//! Map ratings shared between servers: ManiaKarma, or any service with the same
//! protocol. Off unless configured, because the first call registers the server.

use super::{Failure, retry_delay};
use crate::{config::Karma, game::MapInfo};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use quick_xml::{Reader, events::Event};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Duration};
use tokio::{sync::Mutex, time::Instant};

/// Name of the service in the outbox.
pub const KEY: &str = "karma";
const GAME: &str = "TmForever";
/// Far above any real answer.
const LIMIT: usize = 1024 * 1024;

/// What all servers together think of a map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlobalKarma {
    /// From 0 to 100.
    pub karma: usize,
    pub votes: usize,
    /// How many times each step was chosen, from best to worst.
    pub counts: [usize; 6],
    /// Votes of the players asked for, from -3 to 3.
    pub players: HashMap<String, i64>,
}

/// A vote waiting to be sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    pub uid: String,
    name: String,
    author: String,
    environment: String,
    author_time: u32,
    checkpoints: u32,
    laps: u32,
    mood: String,
    pub login: String,
    pub vote: i64,
}

impl Delivery {
    pub fn new(map: &MapInfo, login: &str, vote: i64) -> Self {
        Self {
            uid: map.uid.clone(),
            name: map.name.clone(),
            author: map.author.clone(),
            environment: map.environment.clone(),
            author_time: map.author_time.unwrap_or(0),
            checkpoints: map.checkpoints.unwrap_or(0),
            laps: map.laps,
            mood: map.mood.clone(),
            login: login.into(),
            vote,
        }
    }
}

/// How the game server presents itself.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    pub login: String,
    pub name: String,
    pub zone: String,
}

#[derive(Clone)]
struct Account {
    url: Url,
    code: String,
}

#[derive(Default)]
struct State {
    identity: Option<Identity>,
    account: Option<Account>,
    failures: u32,
    not_before: Option<Instant>,
}

/// The link of one game server with the service.
pub struct Link {
    config: Karma,
    state: Mutex<State>,
}

impl Link {
    pub fn new(config: Karma) -> Self {
        Self { config, state: Mutex::default() }
    }

    pub async fn introduce(&self, identity: Identity) {
        self.state.lock().await.identity = Some(identity);
    }

    pub async fn is_introduced(&self) -> bool {
        self.state.lock().await.identity.is_some()
    }

    /// The code of this server, asked for once. The lock is kept meanwhile, so
    /// that two requests never register at the same time.
    async fn account(&self, http: &Client) -> Result<(String, Account), Failure> {
        let mut state = self.state.lock().await;
        let identity = state.identity.clone().ok_or_else(|| Failure::Retry("the server is not known yet".into()))?;
        if let Some(account) = &state.account {
            return Ok((identity.login, account.clone()));
        }
        if state.not_before.is_some_and(|at| Instant::now() < at) {
            return Err(Failure::Retry("waiting before the next connection".into()));
        }
        match self.authenticate(http, &identity).await {
            Ok(account) => {
                tracing::info!("connected to {}", account.url.host_str().unwrap_or("the karma service"));
                state.failures = 0;
                state.account = Some(account.clone());
                Ok((identity.login, account))
            }
            Err(e) => {
                let wait = retry_delay(state.failures);
                state.failures += 1;
                state.not_before = Some(Instant::now() + Duration::from_secs(wait.unsigned_abs()));
                Err(e)
            }
        }
    }

    async fn authenticate(&self, http: &Client, server: &Identity) -> Result<Account, Failure> {
        let url = Url::parse(&self.config.url).map_err(|_| Failure::Final("wrong address in warden.toml".into()))?;
        let name = BASE64.encode(&server.name);
        let query = [
            ("Action", "Auth"),
            ("login", &server.login),
            ("name", &name),
            ("game", GAME),
            ("zone", &server.zone),
            ("nation", &self.config.nation),
        ];
        let answer = get(http, &url, &query).await?;
        let code = answer.text.get("authcode").filter(|c| !c.is_empty());
        let code = code.ok_or_else(|| Failure::Refused("no code in the answer".into()))?.clone();
        // The service may name another address, but only one of its own.
        let own = answer.text.get("api_url").and_then(|u| Url::parse(u).ok()).filter(|u| same_site(u, &url));
        Ok(Account { url: own.unwrap_or(url), code })
    }

    /// A refusal may come from an old code: the next request asks for a new one.
    async fn forget_account(&self) {
        let mut state = self.state.lock().await;
        state.account = None;
        state.not_before = Some(Instant::now() + Duration::from_secs(60));
    }

    pub async fn read(&self, http: &Client, map: &MapInfo, players: &[String]) -> Result<GlobalKarma, Failure> {
        let (login, account) = self.account(http).await?;
        let (name, players) = (BASE64.encode(&map.name), players.join("|"));
        let query = [
            ("Action", "Get"),
            ("login", &login),
            ("authcode", &account.code),
            ("uid", &map.uid),
            ("map", &name),
            ("author", &map.author),
            ("env", &map.environment),
            ("player", &players),
        ];
        Ok(get(http, &account.url, &query).await?.karma)
    }

    pub async fn send(&self, http: &Client, d: &Delivery) -> Result<(), Failure> {
        let (login, account) = self.account(http).await?;
        let vote = format!("{}={}", d.login, d.vote);
        let numbers = [d.author_time, d.laps, d.checkpoints].map(|n| n.to_string());
        let name = BASE64.encode(&d.name);
        let query = [
            ("Action", "Vote"),
            ("login", &login),
            ("authcode", &account.code),
            ("uid", &d.uid),
            ("map", &name),
            ("author", &d.author),
            ("atime", &numbers[0]),
            ("ascore", "0"),
            ("nblaps", &numbers[1]),
            ("nbchecks", &numbers[2]),
            ("mood", &d.mood),
            ("env", &d.environment),
            ("tmx", ""),
            ("votes", &vote),
        ];
        let result = get(http, &account.url, &query).await;
        if matches!(result, Err(Failure::Refused(_))) {
            self.forget_account().await;
        }
        result.map(|_| ())
    }
}

fn same_site(a: &Url, b: &Url) -> bool {
    let site = |u: &Url| {
        let host = u.host_str()?.to_owned();
        Some(host.rsplitn(3, '.').take(2).map(str::to_owned).collect::<Vec<_>>())
    };
    matches!(a.scheme(), "http" | "https") && site(a).is_some() && site(a) == site(b)
}

async fn get(http: &Client, url: &Url, query: &[(&str, &str)]) -> Result<Answer, Failure> {
    let mut response =
        http.get(url.clone()).query(query).timeout(Duration::from_secs(20)).send().await?.error_for_status()?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > LIMIT {
            return Err(Failure::Retry("the answer is too long".into()));
        }
    }
    let answer = parse(&String::from_utf8_lossy(&body)).ok_or_else(|| Failure::Retry("unreadable answer".into()))?;
    match answer.text.get("status").map(String::as_str) {
        Some("200") => Ok(answer),
        Some(status) => Err(Failure::Refused(format!("answer {status}"))),
        None => Err(Failure::Retry("unreadable answer".into())),
    }
}

#[derive(Debug, Default)]
struct Answer {
    /// Text of the elements, by name.
    text: HashMap<String, String>,
    karma: GlobalKarma,
}

fn parse(xml: &str) -> Option<Answer> {
    const STEPS: [&str; 6] = ["fantastic", "beautiful", "good", "bad", "poor", "waste"];
    let mut reader = Reader::from_str(xml);
    let mut answer = Answer::default();
    let mut inside = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) => {
                inside = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let attribute = |name: &str| {
                    let found = e.try_get_attribute(name).ok().flatten()?;
                    Some(found.unescape_value().ok()?.into_owned())
                };
                if let Some(step) = STEPS.iter().position(|s| *s == inside) {
                    let count = attribute("count").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
                    answer.karma.counts[step] = count;
                    answer.karma.votes += count;
                } else if inside == "player"
                    && let (Some(login), Some(vote)) = (attribute("login"), attribute("vote"))
                    && let Some(vote) = vote.parse().ok().filter(|v| (-3..=3).contains(v) && *v != 0)
                {
                    answer.karma.players.insert(login, vote);
                }
            }
            Event::Text(t) => answer.text.entry(inside.clone()).or_default().push_str(t.unescape().ok()?.trim()),
            Event::CData(t) => {
                answer.text.entry(inside.clone()).or_default().push_str(String::from_utf8_lossy(&t).trim());
            }
            Event::End(_) => inside.clear(),
            Event::Eof => break,
            _ => {}
        }
    }
    let karma = answer.text.get("karma").and_then(|k| k.parse::<f64>().ok()).unwrap_or(0.0);
    answer.karma.karma = karma.round().clamp(0.0, 100.0) as usize;
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read() {
        let answer = parse(
            r#"<?xml version="1.0"?><result><status>200</status><votes><karma>76</karma>
            <fantastic percent="50" count="5"/><waste percent="50" count="2"></waste></votes>
            <players><player login="a&amp;b" vote="3" previous="0"/><player login="c" vote="0"/></players></result>"#,
        )
        .unwrap();
        assert_eq!(answer.text["status"], "200");
        let players = HashMap::from([("a&b".to_owned(), 3)]);
        assert_eq!(answer.karma, GlobalKarma { karma: 76, votes: 7, counts: [5, 0, 0, 0, 0, 2], players });
        assert!(parse("<html><p></html>").is_none());
    }

    #[test]
    fn the_code_stays_on_the_site() {
        let url = |u: &str| Url::parse(u).unwrap();
        let main = url("http://worldwide.example.com/api");
        assert!(same_site(&url("http://node2.example.com/api"), &main));
        assert!(!same_site(&url("http://example.org/api"), &main));
        assert!(!same_site(&url("ftp://example.com/api"), &main));
    }
}
