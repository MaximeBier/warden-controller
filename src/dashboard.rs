//! The door of the dashboard: a local socket, never the network. Whoever may
//! write to its file may use it, so its folder and its group decide.
//!
//! One line of JSON comes in, one goes out, and the connection ends:
//! `{"server":"rpg","by":"boss","command":"kick bob being rude"}`, then
//! `{"ok":true,"text":["..."],"confirm":null}`. See `game::dashboard`.

use crate::{
    game::dashboard::{Origin, Reply},
    server::Shared,
};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::{
    collections::HashMap,
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot},
    time::{sleep, timeout},
};

/// Requests at the same time.
const PLACES: u32 = 8;
const LONGEST: u64 = 4096;
const READ_TIME: Duration = Duration::from_secs(5);
/// A track of TMX may take a while.
const ANSWER_TIME: Duration = Duration::from_secs(90);

pub struct Request {
    pub by: String,
    pub origin: Origin,
    pub command: String,
    pub reply: oneshot::Sender<Reply>,
}

/// Where each server connected to its game takes requests.
pub struct Desks {
    open: Mutex<HashMap<String, mpsc::UnboundedSender<Request>>>,
    places: Arc<Semaphore>,
}

impl Default for Desks {
    fn default() -> Self {
        Self { open: Mutex::default(), places: Arc::new(Semaphore::new(PLACES as usize)) }
    }
}

impl Desks {
    /// Takes the place of the one from before. It closes when the receiver goes.
    pub fn open(&self, server: &str) -> mpsc::UnboundedReceiver<Request> {
        let (desk, requests) = mpsc::unbounded_channel();
        self.open.lock().unwrap().insert(server.to_owned(), desk);
        requests
    }

    /// Has a command run on this server, and waits for how it ended.
    pub async fn ask(&self, server: &str, by: String, origin: Origin, command: String) -> Reply {
        let (reply, answer) = oneshot::channel();
        let request = Request { by, origin, command, reply };
        let desk = self.open.lock().unwrap().get(server).cloned();
        if desk.is_none_or(|desk| desk.send(request).is_err()) {
            return Reply::refused("The game server does not answer!");
        }
        match timeout(ANSWER_TIME, answer).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => {
                Reply::refused("The game server was lost meanwhile. Look at the logs to know if it was done!")
            }
            Err(_) => Reply::refused("This takes too long. Look at the logs to know if it was done!"),
        }
    }

    /// Whether this server is there to take requests.
    pub fn is_open(&self, server: &str) -> bool {
        self.open.lock().unwrap().get(server).is_some_and(|desk| !desk.is_closed())
    }

    /// Warden waits a moment for whoever has this before it stops.
    pub fn hold(&self) -> Option<OwnedSemaphorePermit> {
        self.places.clone().try_acquire_owned().ok()
    }

    /// Lets the last answers leave before Warden stops.
    pub async fn finish(&self) {
        let _ = timeout(Duration::from_secs(1), self.places.acquire_many(PLACES)).await;
    }
}

#[derive(Deserialize)]
struct Line {
    server: String,
    by: String,
    command: String,
}

/// The game goes on without it when the socket cannot be opened.
pub async fn listen(shared: Arc<Shared>) {
    let Some(config) = &shared.config.dashboard else { return };
    let listener = match open(&config.socket) {
        Ok(listener) => listener,
        Err(e) => return tracing::error!("the dashboard cannot ask for anything: {e:#}"),
    };
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let Some(place) = shared.desks.hold() else { continue };
                let shared = shared.clone();
                tokio::spawn(async move {
                    if let Err(e) = serve(&shared, stream).await {
                        tracing::warn!("a request of the dashboard failed: {e:#}");
                    }
                    drop(place);
                });
            }
            Err(e) => {
                tracing::warn!("the socket of the dashboard: {e}");
                sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

fn open(path: &Path) -> Result<UnixListener> {
    // Left there by the last run. Another kind of file is a mistake in the configuration.
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
        std::fs::remove_file(path).with_context(|| format!("cannot replace {}", path.display()))?;
    }
    let listener = UnixListener::bind(path).with_context(|| format!("cannot open {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

async fn serve(shared: &Shared, mut stream: UnixStream) -> Result<()> {
    let mut line = String::new();
    let (read, mut write) = stream.split();
    timeout(READ_TIME, BufReader::new(read.take(LONGEST)).read_line(&mut line)).await.context("nothing came")??;
    let reply = match serde_json::from_str::<Line>(&line) {
        Ok(line) => shared.desks.ask(&line.server, line.by, Origin::Dashboard, line.command).await,
        Err(_) => Reply::refused("This request is not valid!"),
    };
    let mut answer = serde_json::to_vec(&reply)?;
    answer.push(b'\n');
    timeout(READ_TIME, write.write_all(&answer)).await.context("the answer was not read")??;
    Ok(())
}
