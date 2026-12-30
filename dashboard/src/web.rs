//! The addresses of the site, and what protects them.

use crate::{
    act::{self, Answer},
    auth::{Auth, SESSION_IDLE, form_key, same},
    characters,
    config::{Config, Warden},
    data::{self, Filter, KINDS},
    docs,
    manage::Desk,
    page::{self, Choice, VIEWS, views},
};
use axum::{
    Form, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    net::IpAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::SystemTime,
};
use tokio::sync::Semaphore;

/// `__Host-`: browsers only take it over HTTPS and for this very site.
const COOKIE: &str = "__Host-session";
/// The chat looked at last.
const ROOM: &str = "__Host-room";
/// The last message read in each chat, written by `app.js`: `1.250_2.248`.
const SEEN: &str = "seen";
/// Passwords waiting to be checked. More than that is not one person.
const WAITING: usize = 8;
/// Answers of Warden kept for the page that shows them.
const NOTES: usize = 20;

struct Site {
    auth: Auth,
    database: PathBuf,
    /// Reads of the database at the same time.
    reads: Semaphore,
    checks: Semaphore,
    waiting: Semaphore,
    warden: Option<Warden>,
    acts: Semaphore,
    /// Under a number nobody can guess.
    notes: Mutex<VecDeque<(String, act::Asked, Answer)>>,
}

pub fn router(config: &Config, auth: Auth) -> Router {
    let site = Arc::new(Site {
        auth,
        database: config.database.clone(),
        reads: Semaphore::new(2),
        checks: Semaphore::new(1),
        waiting: Semaphore::new(WAITING),
        warden: config.warden.clone(),
        acts: Semaphore::new(4),
        notes: Mutex::default(),
    });
    let file = |kind: &'static str, content: &'static [u8]| {
        get(move || async move {
            let headers = [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=3600")];
            (headers, Bytes::from_static(content))
        })
    };
    Router::new()
        .route("/", get(home))
        .route("/sign-in", get(|| async { Redirect::to("/") }).post(sign_in))
        .route("/sign-out", post(sign_out))
        .route("/do", post(act))
        .route("/docs", get(|site, headers| read(site, headers, &docs::DOCS)))
        .route("/guide", get(|site, headers| read(site, headers, &docs::GUIDE)))
        .route("/docs.css", file("text/css; charset=utf-8", docs::STYLE.as_bytes()))
        .route("/docs.js", file("text/javascript; charset=utf-8", docs::SCRIPT.as_bytes()))
        .route("/characters", get(special))
        .route("/characters.css", file("text/css; charset=utf-8", characters::STYLE.as_bytes()))
        .route("/characters.js", file("text/javascript; charset=utf-8", characters::SCRIPT.as_bytes()))
        .route("/style.css", file("text/css; charset=utf-8", include_bytes!("../assets/style.css")))
        .route("/app.js", file("text/javascript; charset=utf-8", include_bytes!("../assets/app.js")))
        .route("/icon.svg", file("image/svg+xml", include_bytes!("../assets/icon.svg")))
        .route("/app-icon.png", file("image/png", include_bytes!("../assets/app-icon.png")))
        .route("/manifest.json", file("application/manifest+json", include_bytes!("../assets/manifest.json")))
        .route("/text.woff2", file("font/woff2", include_bytes!("../assets/text.woff2")))
        .route("/text-ext.woff2", file("font/woff2", include_bytes!("../assets/text-ext.woff2")))
        .layer(DefaultBodyLimit::max(4096))
        .layer(middleware::from_fn(protect))
        .with_state(site)
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

async fn protect(request: Request, next: Next) -> Response {
    // Another site may not send forms here in the name of the person signed in.
    let refused =
        request.method() != Method::GET && request.method() != Method::HEAD && !from_this_site(request.headers());
    let mut response = if refused { StatusCode::FORBIDDEN.into_response() } else { next.run(request).await };
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; script-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'; \
             manifest-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'",
        ),
        (header::STRICT_TRANSPORT_SECURITY, "max-age=31536000"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "same-origin"),
        (header::HeaderName::from_static("cross-origin-opener-policy"), "same-origin"),
        (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    response
}

fn text(headers: &HeaderMap, name: impl header::AsHeaderName) -> &str {
    headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

fn from_this_site(headers: &HeaderMap) -> bool {
    let origin = text(headers, header::ORIGIN);
    let host = text(headers, header::HOST);
    !host.is_empty() && origin.split_once("://").is_some_and(|(_, from)| from == host)
}

fn token(headers: &HeaderMap) -> &str {
    kept(headers, COOKIE)
}

fn kept<'a>(headers: &'a HeaderMap, cookie: &str) -> &'a str {
    let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
    cookies.filter_map(|c| c.trim().split_once('=')).find(|(name, _)| *name == cookie).map_or("", |(_, value)| value)
}

/// The web server in front writes the address of the visitor last.
fn visitor(headers: &HeaderMap) -> IpAddr {
    let last = headers.get_all("x-forwarded-for").iter().next_back().and_then(|v| v.to_str().ok());
    let address = last.and_then(|v| v.rsplit(',').next()).and_then(|v| v.trim().parse().ok());
    address.unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

fn cookie(name: &str, value: &str, seconds: i64) -> [(header::HeaderName, String); 1] {
    [(header::SET_COOKIE, format!("{name}={value}; Path=/; Max-Age={seconds}; Secure; HttpOnly; SameSite=Lax"))]
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Asked {
    view: String,
    server: String,
    r#type: String,
    player: String,
    failed: String,
    q: String,
    logs: String,
    chat: String,
    room: String,
    find: String,
    skip: String,
    note: String,
}

impl Asked {
    fn choice(self, headers: &HeaderMap, desk: Option<Desk>) -> Choice {
        let short = |s: String| s.trim().chars().take(100).collect::<String>();
        let view =
            views(desk.is_some()).iter().map(|(key, _)| *key).find(|key| *key == self.view).unwrap_or(VIEWS[0].0);
        let kinds = KINDS.iter().map(|(key, _)| *key).filter(|key| self.r#type.split(',').any(|k| k == *key)).collect();
        Choice {
            filter: Filter {
                server: short(self.server),
                kinds,
                player: short(self.player),
                failed: self.failed == "1",
                words: short(self.q),
                logs_before: self.logs.parse().unwrap_or(0),
                chat_before: self.chat.parse().unwrap_or(0),
                find: short(self.find),
                skip: self.skip.parse().unwrap_or(0),
                room: self.room.parse().or_else(|_| kept(headers, ROOM).parse()).unwrap_or(0),
                seen: kept(headers, SEEN)
                    .split('_')
                    .take(50)
                    .filter_map(|s| s.split_once('.'))
                    .filter_map(|(room, id)| Some((room.parse().ok()?, id.parse().ok()?)))
                    .collect(),
            },
            view,
            desk,
        }
    }
}

async fn home(State(site): State<Arc<Site>>, headers: HeaderMap, Query(asked): Query<Asked>) -> Response {
    let token = token(&headers);
    if token.is_empty() || !site.auth.signed_in(token, now()) {
        return (StatusCode::UNAUTHORIZED, page::sign_in(None)).into_response();
    }
    let desk = site.warden.as_ref().map(|warden| {
        let notes = site.notes.lock().unwrap();
        let note =
            notes.iter().find(|(id, ..)| *id == asked.note).map(|(_, asked, answer)| (asked.clone(), answer.clone()));
        Desk { login: warden.login.clone(), key: form_key(token), note }
    });
    let mut choice = asked.choice(&headers, desk);
    let _turn = site.reads.acquire().await.expect("never closed");
    let (path, filter, part) = (site.database.clone(), choice.filter.clone(), choice.part());
    let read = tokio::task::spawn_blocking(move || data::read(&path, &filter, part)).await;
    let content = match read.map_err(anyhow::Error::from).and_then(|r| r) {
        Ok(content) => {
            if content.servers.iter().all(|s| s.key != choice.filter.server) {
                choice.filter.server.clear();
            }
            page::main(&content, &choice, &form_key(token))
        }
        Err(e) => {
            eprintln!("{e:#}");
            return (StatusCode::SERVICE_UNAVAILABLE, page::unavailable()).into_response();
        }
    };
    // The page asks every few seconds: an unchanged one is not sent again.
    let content = content.into_string();
    let tag = format!("\"{:x}\"", Sha256::digest(&content));
    if text(&headers, header::IF_NONE_MATCH) == tag {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, tag)]).into_response();
    }
    let room = cookie(ROOM, &choice.filter.room.to_string(), SESSION_IDLE);
    (room, [(header::ETAG, tag), (header::CONTENT_TYPE, "text/html; charset=utf-8".into())], content).into_response()
}

/// What Warden can do, or how the game works. They only change with the program.
async fn read(State(site): State<Arc<Site>>, headers: HeaderMap, book: &'static docs::Book) -> Response {
    let token = token(&headers);
    if token.is_empty() || !site.auth.signed_in(token, now()) {
        return Redirect::to("/").into_response();
    }
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], book.page()).into_response()
}

/// The special characters ticked in the game.
async fn special(State(site): State<Arc<Site>>, headers: HeaderMap) -> Response {
    let token = token(&headers);
    if token.is_empty() || !site.auth.signed_in(token, now()) {
        return Redirect::to("/").into_response();
    }
    let _turn = site.reads.acquire().await.expect("never closed");
    let path = site.database.clone();
    let read = tokio::task::spawn_blocking(move || data::characters(&path)).await;
    match read.map_err(anyhow::Error::from).and_then(|r| r) {
        Ok(good) => characters::page(&good).into_response(),
        Err(e) => {
            eprintln!("{e:#}");
            (StatusCode::SERVICE_UNAVAILABLE, page::unavailable()).into_response()
        }
    }
}

#[derive(Deserialize)]
struct Password {
    password: String,
}

async fn sign_in(State(site): State<Arc<Site>>, headers: HeaderMap, Form(form): Form<Password>) -> Response {
    let refuse = |status, why: &str| (status, page::sign_in(Some(why))).into_response();
    let Ok(_place) = site.waiting.try_acquire() else {
        return refuse(StatusCode::SERVICE_UNAVAILABLE, "Too many people are trying. Try again in a moment.");
    };
    let from = visitor(&headers);
    if let Err(wait) = site.auth.start_try(from, now()) {
        let wait = if wait < 60 { format!("{wait} s") } else { format!("{} min", (wait + 59) / 60) };
        return refuse(StatusCode::TOO_MANY_REQUESTS, &format!("Too many wrong passwords. Try again in {wait}."));
    }
    let _turn = site.checks.acquire().await.expect("never closed");
    let checking = site.clone();
    let right = tokio::task::spawn_blocking(move || checking.auth.check(&form.password)).await.unwrap_or(false);
    if !right {
        eprintln!("wrong password from {from}");
        return refuse(StatusCode::UNAUTHORIZED, "Wrong password.");
    }
    match site.auth.sign_in(from, now()) {
        Ok(token) => (cookie(COOKIE, &token, SESSION_IDLE), Redirect::to("/")).into_response(),
        Err(e) => {
            eprintln!("{e:#}");
            refuse(StatusCode::INTERNAL_SERVER_ERROR, "The session could not be saved.")
        }
    }
}

#[derive(Deserialize)]
struct Key {
    key: String,
}

async fn sign_out(State(site): State<Arc<Site>>, headers: HeaderMap, Form(form): Form<Key>) -> Response {
    let token = token(&headers);
    if !same(&form.key, &form_key(token)) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Err(e) = site.auth.sign_out(token) {
        eprintln!("{e:#}");
    }
    (cookie(COOKIE, "", 0), Redirect::to("/")).into_response()
}

#[derive(Deserialize)]
struct Back {
    key: String,
    /// The part of an address after its `?`.
    #[serde(default)]
    back: String,
}

/// Asks something of Warden, then goes back to the page, which shows the answer.
async fn act(State(site): State<Arc<Site>>, headers: HeaderMap, body: Bytes) -> Response {
    let token = token(&headers);
    if token.is_empty() || !site.auth.signed_in(token, now()) {
        return Redirect::to("/").into_response();
    }
    let forms = (serde_urlencoded::from_bytes::<Back>(&body), serde_urlencoded::from_bytes::<act::Asked>(&body));
    let (Ok(back), Ok(asked)) = forms else { return StatusCode::BAD_REQUEST.into_response() };
    if !same(&back.key, &form_key(token)) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(warden) = &site.warden else { return StatusCode::NOT_FOUND.into_response() };
    let answer = match site.acts.try_acquire() {
        Ok(_place) => asked.send(warden).await,
        Err(_) => Answer::failed("Warden is still busy with the last requests. Try again in a moment."),
    };
    let mut id = [0; 16];
    if getrandom::fill(&mut id).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let id = id.iter().map(|b| format!("{b:02x}")).collect::<String>();
    // Only an address of this very page comes back.
    let back = back.back.bytes().filter(|b| b.is_ascii_alphanumeric() || b"-_.~,%=&".contains(b)).map(char::from);
    let back: String = back.collect();
    let address = if back.is_empty() { format!("/?note={id}") } else { format!("/?{back}&note={id}") };
    let mut notes = site.notes.lock().unwrap();
    notes.push_back((id, asked, answer));
    if notes.len() > NOTES {
        notes.pop_front();
    }
    Redirect::to(&address).into_response()
}
