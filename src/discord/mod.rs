//! Tells a Discord server what happens in the game. The owner of the bot runs
//! some commands from there, and members may write in the game.
//!
//! The game never waits for it: news are dropped rather than kept too long.
//! Warden makes the channels itself, and finds them again by their numbers.

mod announce;
mod commands;
mod emojis;
mod gateway;
mod home;
mod letters;
mod lines;
mod rest;
mod roles;
mod speak;

use crate::{
    config::{self, Secret, Shown},
    game::{News, text},
    server::Shared,
};
use emojis::Emojis;
use home::{Home, Trouble};
use reqwest::Method;
use rest::{Problem, Rest};
use serde_json::json;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval, sleep, timeout},
};

/// News that wait to be sorted.
const WAITING: usize = 1000;
/// Lines kept for each channel while Discord does not answer.
const KEPT: usize = 500;
/// Lines of this long are sent together.
const PERIOD: Duration = Duration::from_secs(2);
/// Until a problem that somebody has to solve is looked at again.
const LOOK_AGAIN: Duration = Duration::from_secs(60);
const LONGEST_PAUSE: Duration = Duration::from_secs(120);
/// At the end of Warden.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// What calling the owner takes in a message.
const CALL: usize = 30;

/// No page is shown below a link.
const PLAIN: u64 = 1 << 2;
/// No phone rings and no window opens: the channel only becomes unread.
const SILENT: u64 = 1 << 12;
/// Only the one who asked reads the answer.
const PRIVATE: u64 = 1 << 6;

/// The channels. Each server has its own, by its place in the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Room {
    Joins(usize),
    Records(usize),
    Chat(usize),
    /// Only the owner sees it.
    Logs,
}

impl Room {
    fn all(servers: &[config::Server]) -> Vec<Self> {
        let of = |(i, server): (usize, &config::Server)| match server.shown_on_discord() {
            Shown::All => vec![Self::Joins(i), Self::Records(i), Self::Chat(i)],
            Shown::Records => vec![Self::Records(i)],
            Shown::Hidden => vec![],
        };
        servers.iter().enumerate().flat_map(of).chain([Self::Logs]).collect()
    }

    /// The one it belongs to.
    fn server(self, servers: &[config::Server]) -> Option<&config::Server> {
        match self {
            Room::Joins(i) | Room::Records(i) | Room::Chat(i) => servers.get(i),
            Room::Logs => None,
        }
    }

    /// Of the channel when it is made. Its number is kept under this name.
    fn name(self, servers: &[config::Server]) -> String {
        let kind = match self {
            Room::Joins(_) => "joins",
            Room::Records(_) => "records",
            Room::Chat(_) => "chat",
            Room::Logs => "logs",
        };
        self.server(servers).map_or_else(|| kind.to_owned(), |s| named(kind, s))
    }

    /// `open` is whether members write in the chats.
    fn topic(self, open: bool) -> &'static str {
        match self {
            Room::Joins(_) => "Who joins the server.",
            Room::Records(_) => "New personal bests.",
            Room::Chat(_) if open => "The chat of the game. What you write here goes there too.",
            Room::Chat(_) => "The chat of the game. What the owner writes here goes there too.",
            Room::Logs => "Everything that happens. Nobody else sees this channel.",
        }
    }
}

fn named(kind: &str, server: &config::Server) -> String {
    with_key(kind, &server.key)
}

fn with_key(kind: &str, key: &str) -> String {
    format!("{kind}-{}", key.to_lowercase().replace(|c: char| !c.is_alphanumeric(), "-"))
}

enum Told {
    News {
        server: Option<String>,
        at: i64,
        news: News,
    },
    /// Warden stops: send what is left, then say so.
    Last(oneshot::Sender<()>),
}

/// Where the rest of Warden leaves its news.
pub struct Discord {
    news: Option<mpsc::Sender<Told>>,
    inbox: Mutex<Option<mpsc::Receiver<Told>>>,
    lost: AtomicU64,
}

impl Discord {
    pub fn new(on: bool) -> Self {
        let (news, inbox) = mpsc::channel(WAITING);
        Self { news: on.then_some(news), inbox: Mutex::new(Some(inbox)), lost: AtomicU64::new(0) }
    }

    /// Never waits. `server` is the key of the game server, if it is about one.
    pub fn tell(&self, server: Option<&str>, at: i64, news: News) {
        if let Some(to) = &self.news
            && to.try_send(Told::News { server: server.map(str::to_owned), at, news }).is_err()
        {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Lets the last lines leave before Warden stops.
    pub async fn finish(&self) {
        let Some(to) = &self.news else { return };
        let (done, sent) = oneshot::channel();
        if to.try_send(Told::Last(done)).is_ok() {
            let _ = timeout(LAST_WORDS, sent).await;
        }
    }
}

/// The names of the servers, for people. Those without any yet are left out.
fn names(shared: &Shared) -> HashMap<String, String> {
    let theirs = shared.store.reader().map(|r| r.server_names()).unwrap_or_default();
    let name = |s: &config::Server| {
        let name = s.plain_name.clone().or_else(|| Some(text::plain(theirs.get(&s.key)?).replace("$$", "$")))?;
        Some(name.trim().to_owned()).filter(|n| !n.is_empty())
    };
    shared.config.servers.iter().filter_map(|s| Some((s.key.clone(), name(s)?))).collect()
}

fn name_of(names: &HashMap<String, String>, key: &str) -> String {
    names.get(key).cloned().unwrap_or_else(|| key.to_owned())
}

/// Until Warden stops. Does nothing without `[discord]`.
pub async fn run(shared: Arc<Shared>) {
    let Some(config) = shared.config.discord.clone() else { return };
    let Some(inbox) = shared.discord.inbox.lock().ok().and_then(|mut i| i.take()) else { return };
    let http = match rest::client() {
        Ok(http) => http,
        Err(e) => return tracing::error!("Discord cannot be used: {e:#}"),
    };
    announce::begin(&shared);
    let (home, at_home) = watch::channel(None);
    tokio::join!(settle(&shared, &config, &http, &home), post(&shared, inbox, at_home));
}

// ---- being there ----------------------------------------------------------

/// Says a problem once, not each time it is still there.
#[derive(Default)]
struct Said(String);

impl Said {
    fn warn(&mut self, what: String) {
        if self.0 != what {
            tracing::warn!("Discord: {what}");
            self.0 = what;
        }
    }
}

async fn read_token(file: &Path) -> Result<Secret, String> {
    let token = tokio::fs::read_to_string(file).await.map_err(|e| format!("no token in {}: {e}", file.display()))?;
    let token = token.trim().trim_start_matches("Bot ");
    // Anything else would not fit in a request.
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(format!("{} holds no token", file.display()));
    }
    Ok(Secret(token.to_owned()))
}

/// Finds its place with the token, then listens to commands.
async fn settle(
    shared: &Arc<Shared>,
    config: &config::Discord,
    http: &reqwest::Client,
    at_home: &watch::Sender<Option<Arc<Home>>>,
) {
    let mut said = Said::default();
    let mut refused: Option<Secret> = None;
    let mut pause = PERIOD;
    loop {
        let token = match read_token(&config.token_file).await {
            Ok(token) => token,
            Err(why) => {
                said.warn(why);
                sleep(LOOK_AGAIN).await;
                continue;
            }
        };
        // Asking again with the same one would get this machine banned.
        if refused.as_ref() == Some(&token) {
            sleep(LOOK_AGAIN).await;
            continue;
        }
        let rest = Rest::new(http.clone(), &config.api, token.clone());
        let wait = match home::find(shared, config, rest).await {
            Ok(home) => {
                let home = Arc::new(home);
                pause = PERIOD;
                said = Said::default();
                at_home.send_replace(Some(home.clone()));
                let why = tokio::select! {
                    why = gateway::run(shared, &home) => why,
                    never = commands::keep(shared, &home) => match never {},
                    never = roles::keep(shared, &home) => match never {},
                    never = emojis::keep(&home) => match never {},
                    never = announce::keep(shared, &home) => match never {},
                };
                at_home.send_replace(None);
                said.warn(format!("the token was refused, {why}"));
                refused = Some(token);
                continue;
            }
            Err(Trouble::NotInvited(page)) => {
                said.warn(format!("the bot is in no server of its owner. Add it with {page}"));
                LOOK_AGAIN
            }
            Err(Trouble::Setup(why)) => {
                said.warn(why);
                LOOK_AGAIN
            }
            Err(Trouble::Problem(Problem::Token)) => {
                said.warn("the token is not valid".into());
                refused = Some(token);
                continue;
            }
            Err(Trouble::Problem(Problem::Wait(time))) => time,
            Err(Trouble::Problem(e @ Problem::Refused(..))) => {
                said.warn(format!("the channels or the commands were not made, {e}"));
                LOOK_AGAIN
            }
            Err(Trouble::Problem(e @ Problem::Down(_))) => {
                said.warn(e.to_string());
                pause = (pause * 2).min(LONGEST_PAUSE);
                pause
            }
        };
        sleep(wait).await;
    }
}

// ---- telling --------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
struct Line {
    text: String,
    /// The owner has to see it.
    calls: bool,
}

/// The lines for one channel.
struct Queue {
    lines: VecDeque<Line>,
    dropped: u64,
    /// The message being sent, with a number so that Discord takes it once only.
    message: Option<(Line, String)>,
    not_before: Instant,
}

impl Queue {
    fn new() -> Self {
        Self { lines: VecDeque::new(), dropped: 0, message: None, not_before: Instant::now() }
    }

    fn add(&mut self, line: Line) {
        if self.lines.len() == KEPT {
            self.lines.pop_front();
            self.dropped += 1;
        }
        self.lines.push_back(line);
    }

    /// As many lines as one message takes.
    fn next_message(&mut self, number: impl FnOnce() -> String) -> Option<&(Line, String)> {
        if self.message.is_none() {
            let mut text = match std::mem::take(&mut self.dropped) {
                0 => String::new(),
                n => format!("*{n} older lines were lost.*"),
            };
            let mut calls = false;
            while let Some(line) = self.lines.front() {
                if !text.is_empty() && lines::size(&text) + 1 + lines::size(&line.text) > 2000 - CALL {
                    break;
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&line.text);
                calls |= line.calls;
                self.lines.pop_front();
            }
            self.message = (!text.is_empty()).then(|| (Line { text, calls }, number()));
        }
        self.message.as_ref()
    }

    fn is_empty(&self) -> bool {
        self.message.is_none() && self.lines.is_empty()
    }
}

struct Post<'a> {
    shared: &'a Shared,
    queues: BTreeMap<Room, Queue>,
    names: HashMap<String, String>,
    names_at: Option<Instant>,
    /// Wait longer each time Discord does not answer.
    pause: Duration,
    numbers: u64,
}

async fn post(shared: &Shared, mut inbox: mpsc::Receiver<Told>, at_home: watch::Receiver<Option<Arc<Home>>>) {
    let mut post = Post {
        shared,
        queues: Room::all(&shared.config.servers).into_iter().map(|r| (r, Queue::new())).collect(),
        names: HashMap::new(),
        names_at: None,
        pause: PERIOD,
        // Numbers of another run of Warden never come back.
        numbers: crate::server::now().unsigned_abs() << 20,
    };
    let mut tick = interval(PERIOD);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            told = inbox.recv() => match told {
                Some(Told::News { server, at, news }) => {
                    let emojis = at_home.borrow().as_ref().and_then(|home| Some(home.emojis.lock().ok()?.clone()));
                    post.sort(server.as_deref(), at, &news, &emojis.unwrap_or_default());
                }
                Some(Told::Last(done)) => {
                    let home = at_home.borrow().clone();
                    if let Some(home) = home {
                        post.send_all(&home).await;
                    }
                    let _ = done.send(());
                    return;
                }
                None => return,
            },
            _ = tick.tick() => {
                let home = at_home.borrow().clone();
                if let Some(home) = home {
                    post.send_some(&home).await;
                }
            }
        }
    }
}

impl Post<'_> {
    fn sort(&mut self, server: Option<&str>, at: i64, news: &News, emojis: &Emojis) {
        let servers = &self.shared.config.servers;
        let place = servers.iter().position(|s| Some(s.key.as_str()) == server);
        let shown = place.map_or(Shown::Hidden, |i| servers[i].shown_on_discord());
        // They change rarely, and are not known before the first connection.
        let unknown = server.is_some_and(|s| !self.names.contains_key(s));
        if unknown || self.names_at.is_none_or(|at| at.elapsed() > LOOK_AGAIN) {
            self.names = names(self.shared);
            self.names_at = Some(Instant::now());
        }
        let tag = lines::Tag { server: place.unwrap_or(0), named: servers.len() > 1 };
        let name = server.map_or_else(String::new, |key| name_of(&self.names, key));
        let calls = matches!(news, News::Alert { .. });
        if let Some((room, text)) = lines::line(shown, &name, tag, at, news, emojis)
            && let Some(queue) = self.queues.get_mut(&room)
        {
            queue.add(Line { text, calls });
        }
    }

    fn rooms(&self) -> Vec<Room> {
        self.queues.keys().copied().collect()
    }

    /// One message for each channel that has something to say.
    async fn send_some(&mut self, home: &Home) {
        let lost = self.shared.discord.lost.swap(0, Ordering::Relaxed);
        if let Some(logs) = self.queues.get_mut(&Room::Logs) {
            logs.dropped += lost;
        }
        for room in self.rooms() {
            if self.queues[&room].not_before <= Instant::now() && !self.send(home, room).await {
                return;
            }
        }
    }

    /// Whatever the pauses: Warden stops, and somebody else counts the time.
    async fn send_all(&mut self, home: &Home) {
        // The hidden one tells most about the end.
        for room in self.rooms().into_iter().rev() {
            while !self.queues[&room].is_empty() && self.queues[&room].not_before <= Instant::now() {
                if !self.send(home, room).await {
                    return;
                }
            }
        }
    }

    /// Whether Discord answers. The message stays when it did not come through.
    async fn send(&mut self, home: &Home, room: Room) -> bool {
        let (Some(queue), Some(channel)) = (self.queues.get_mut(&room), home.rooms.get(&room)) else { return true };
        let numbers = &mut self.numbers;
        let number = || {
            *numbers += 1;
            numbers.to_string()
        };
        let Some((Line { text, calls }, number)) = queue.next_message(number) else { return true };
        let content = if *calls { format!("<@{}> {text}", home.owner) } else { text.clone() };
        // Nobody else is ever called, whatever players write.
        let called = if *calls { json!({ "parse": [], "users": [home.owner] }) } else { json!({ "parse": [] }) };
        let silent = room != Room::Logs && self.shared.config.discord.as_ref().is_some_and(|d| d.silent);
        let body = json!({
            "content": content,
            "nonce": number,
            "enforce_nonce": true,
            "allowed_mentions": called,
            "flags": if silent { PLAIN | SILENT } else { PLAIN },
        });
        let sent = home.rest.call(Method::POST, &format!("/channels/{channel}/messages"), Some(&body)).await;
        let now = Instant::now();
        match sent {
            Ok((_, wait)) => {
                queue.message = None;
                queue.not_before = now + wait.unwrap_or_default();
                self.pause = PERIOD;
                true
            }
            Err(Problem::Wait(time)) => {
                queue.not_before = now + time;
                true
            }
            Err(Problem::Refused(status, why)) => {
                let name = room.name(&self.shared.config.servers);
                tracing::warn!("Discord: #{name} refused a message ({status}): {why}");
                // Not allowed there, or no such channel. Otherwise, the message itself is wrong.
                if matches!(status, 403 | 404) {
                    queue.not_before = now + LOOK_AGAIN * 60;
                }
                queue.message = None;
                true
            }
            Err(e) => {
                tracing::info!("Discord: {e}, again in {} s", self.pause.as_secs());
                let wait = now + self.pause;
                self.queues.values_mut().for_each(|q| q.not_before = q.not_before.max(wait));
                self.pause = (self.pause * 2).min(LONGEST_PAUSE);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_discord_costs_no_memory() {
        let mut queue = Queue::new();
        for i in 0..5000 {
            queue.add(Line { text: format!("line {i} {}", "x".repeat(100)), calls: i == 4999 });
        }
        assert_eq!(queue.lines.len(), KEPT);
        let (first, number) = queue.next_message(|| "1".into()).unwrap().clone();
        assert!(first.text.starts_with("*4500 older lines were lost.*\nline 4500 "));
        assert!(lines::size(&first.text) <= 2000 - CALL && !first.calls);
        // The same one again until it came through.
        queue.add(Line { text: "new".into(), calls: false });
        assert_eq!(*queue.next_message(|| "2".into()).unwrap(), (first, number));
        queue.message = None;
        assert_eq!(queue.next_message(|| "2".into()).unwrap().1, "2");
    }

    #[test]
    fn telling_never_waits() {
        let discord = Discord::new(true);
        let news = News::Chat { name: "ann".into(), text: "hi".into() };
        for _ in 0..WAITING + 7 {
            discord.tell(Some("a"), 0, news.clone());
        }
        assert_eq!(discord.lost.load(Ordering::Relaxed), 7);
        Discord::new(false).tell(None, 0, news);
    }
}
