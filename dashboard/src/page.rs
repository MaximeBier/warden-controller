//! The pages. `maud` escapes every value, and names go through `nick`.

use crate::{
    data::{Chat, Filter, KINDS, Line, Lines, Page, Part, Server, State, UNREAD},
    manage::{self, Desk},
    nick,
};
use maud::{DOCTYPE, Markup, html};

/// The part a phone shows. A computer always shows the servers and the chat,
/// and one of the others between them. The last two are for doing something.
pub const VIEWS: [(&str, &str); 5] =
    [("servers", "Servers"), ("logs", "Logs"), ("chat", "Chat"), ("tracks", "Tracks"), ("players", "Players")];

pub fn views(acts: bool) -> &'static [(&'static str, &'static str)] {
    if acts { &VIEWS } else { &VIEWS[..3] }
}

pub struct Choice {
    pub filter: Filter,
    pub view: &'static str,
    /// `None` when the page only shows things.
    pub desk: Option<Desk>,
}

impl Choice {
    pub fn part(&self) -> Part {
        match self.view {
            "tracks" => Part::Tracks,
            "players" => Part::People,
            _ => Part::Logs,
        }
    }

    /// The address of the page with another choice.
    pub fn with(&self, change: impl FnOnce(&mut Filter)) -> String {
        let mut filter = self.filter.clone();
        change(&mut filter);
        address(&filter, self.view)
    }

    /// The same, back to the newest lines.
    fn newest(&self, change: impl FnOnce(&mut Filter)) -> String {
        self.with(|f| {
            (f.logs_before, f.chat_before) = (0, 0);
            change(f);
        })
    }

    /// Another part, from its start. What was looked for in the others is left behind.
    pub fn view(&self, view: &str, change: impl FnOnce(&mut Filter)) -> String {
        let old = &self.filter;
        let mut filter = Filter { server: old.server.clone(), room: old.room, ..Filter::default() };
        change(&mut filter);
        address(&filter, view)
    }

    /// The address of this very page, and what follows its `?`.
    pub fn here_path(&self) -> String {
        address(&self.filter, self.view)
    }

    pub fn here(&self) -> String {
        self.here_path().split_once('?').map_or(String::new(), |(_, query)| query.to_owned())
    }
}

fn address(filter: &Filter, view: &str) -> String {
    let mut parts = Vec::new();
    let mut add = |name: &str, value: &str| {
        if !value.is_empty() {
            parts.push(format!("{name}={}", encode(value)));
        }
    };
    add("view", if view == VIEWS[0].0 { "" } else { view });
    add("server", &filter.server);
    add("type", &filter.kinds.join(","));
    add("player", &filter.player);
    add("failed", if filter.failed { "1" } else { "" });
    add("q", &filter.words);
    let number = |n: i64| if n > 0 { n.to_string() } else { String::new() };
    add("logs", &number(filter.logs_before));
    add("room", &number(filter.room));
    add("chat", &number(filter.chat_before));
    add("find", &filter.find);
    add("skip", &number(filter.skip));
    if parts.is_empty() { "/".into() } else { format!("/?{}", parts.join("&")) }
}

fn encode(s: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-_.~,".contains(&b);
    s.bytes().map(|b| if safe(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// A name with its colours. `font` is old, but unlike `style` it needs no
/// exception in the security policy of the page.
pub fn name(s: &str) -> Markup {
    let parts = html! {
        @for part in nick::parts(s) {
            @let class = match (part.style.bold, part.style.italic) {
                (true, true) => Some("b i"),
                (true, false) => Some("b"),
                (false, true) => Some("i"),
                _ => None,
            };
            @match part.style.color {
                Some([r, g, b]) => { font color=(format!("#{r:02x}{g:02x}{b:02x}")) class=[class] { (part.text) } }
                None => { span class=[class] { (part.text) } }
            }
        }
    };
    html! { @if nick::is_drawn(s) { bdo dir="ltr" { (parts) } } @else { bdi { (parts) } } }
}

fn duration(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    match (minutes / 1440, minutes / 60 % 24, minutes % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m:02}"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

fn document(title: &str, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="robots" content="noindex, nofollow";
                meta name="theme-color" content="#1b1c1e";
                title { (title) }
                link rel="stylesheet" href="/style.css";
                link rel="icon" href="/icon.svg";
                link rel="apple-touch-icon" href="/app-icon.png";
                link rel="manifest" href="/manifest.json";
                script src="/app.js" defer {}
            }
            (body)
        }
    }
}

/// Beside the name of Warden, which says the same.
pub fn logo() -> Markup {
    html! { img.logo src="/icon.svg" alt="" width="64" height="64"; }
}

pub fn sign_in(problem: Option<&str>) -> Markup {
    document(
        "Warden",
        html! {
            body.sign-in {
                form method="post" action="/sign-in" {
                    h1 { (logo()) "Warden" }
                    // For password managers.
                    input type="text" name="username" value="warden" autocomplete="username" hidden;
                    label for="password" { "Password" }
                    input #password type="password" name="password" autocomplete="current-password" required autofocus;
                    @if let Some(problem) = problem { p.failed role="alert" { (problem) } }
                    button { "Sign in" }
                }
            }
        },
    )
}

pub fn unavailable() -> Markup {
    document(
        "Warden",
        html! {
            body.sign-in {
                main {
                    h1 { (logo()) "Warden" }
                    p { "The database of Warden cannot be read right now. The game servers are not affected." }
                    p { a href="/" { "Try again" } }
                }
            }
        },
    )
}

pub fn main(page: &Page, choice: &Choice, form_key: &str) -> Markup {
    document(
        "Warden",
        html! {
            body data-view=(choice.view) data-acts[choice.desk.is_some()] {
                header {
                    h1 { a href="/" { (logo()) span { "Warden" } } }
                    nav #views aria-label="Parts of the page" {
                        @for &(key, title) in views(choice.desk.is_some()) {
                            a href=(tab(choice, key)) data-to=(key) aria-current=[(key == choice.view).then_some("page")] {
                                (title)
                                @if let Some(chat) = page.chat.as_ref().filter(|_| key == "chat") {
                                    (unread(chat.rooms.iter().map(|r| r.unread).sum()))
                                }
                            }
                        }
                    }
                    p #news role="status" {}
                    a.docs href="/docs" lang="fr" { "Docs" }
                    a.docs href="/guide" { "Guide" }
                    (sign_out(form_key))
                }
                (manage::note(choice))
                (manage::prizes(&page.prizes, choice))
                (manage::commands(choice))
                main {
                    section #servers aria-label="Servers" {
                        @if page.servers.is_empty() { p.empty { "Warden has not looked after a server yet." } }
                        @for server in &page.servers { (one_server(server, choice)) }
                        @if choice.desk.is_some() { div.last { (manage::relaunch(page, choice)) (sign_out(form_key)) } }
                    }
                    @match choice.part() {
                        Part::Logs => {
                            (filters(page, choice))
                            section #logs {
                                h2 { "Logs" }
                                (logs(&page.logs, page, choice))
                            }
                        }
                        Part::Tracks => section #tracks { (manage::tracks(page, choice)) },
                        Part::People => section #players { (manage::players(page, choice)) },
                    }
                    section #chat {
                        h2 { "Chat" }
                        @match &page.chat {
                            Some(chat) => (talk(chat, page, choice)),
                            None => p.empty { "This version of Warden does not keep the chat." },
                        }
                    }
                }
            }
        },
    )
}

fn sign_out(form_key: &str) -> Markup {
    html! {
        form.sign-out method="post" action="/sign-out" {
            input type="hidden" name="key" value=(form_key);
            button.plain { "Sign out" }
        }
    }
}

/// Logs and chat share their filters. The other parts have their own.
fn tab(choice: &Choice, view: &str) -> String {
    match (choice.part(), view) {
        (Part::Logs, "servers" | "logs" | "chat") => address(&choice.filter, view),
        _ => choice.view(view, |_| {}),
    }
}

fn one_server(server: &Server, choice: &Choice) -> Markup {
    let chosen = choice.filter.server == server.key;
    let other = if chosen { String::new() } else { server.key.clone() };
    html! {
        article {
            h2 {
                a href=(choice.newest(|f| (f.server, f.room) = (other, server.id))) aria-current=[chosen.then_some("true")] { (name(&server.name)) }
                @match &server.state {
                    State::Online => span.count { (server.players.len()) " / " (server.max_players) },
                    State::Unknown => {}
                    _ => span.failed { "Offline" },
                }
            }
            @match &server.state {
                State::Unreachable => p.failed { "The game server does not answer." },
                State::Silent(since) => p.failed { "No news from Warden since " (since) "." },
                State::Unknown => p.quiet { "This version of Warden does not tell who is there." },
                State::Online => {
                    @if let Some(track) = &server.track {
                        p.track {
                            @if let Some(page) = &track.page {
                                a.link href=(page) target="_blank" rel="noopener noreferrer" { (name(&track.name)) }
                            } @else { (name(&track.name)) }
                            span.quiet { " by " (nick::plain(&track.author)) ", for " (duration(server.track_for)) }
                            @if let Some(left) = server.time_left { span.left { (duration(left + 59)) " left" } }
                        }
                    }
                    @if server.players.is_empty() { p.quiet { "Nobody is there." } }
                    @else {
                        table {
                            thead { tr { th { "Player" } th { "Checkpoint" } th { "Here for" } } }
                            tbody {
                                @for player in &server.players {
                                    tr {
                                        td { (player_here(&player.login, &player.nickname, choice)) }
                                        td {
                                            @if player.spectator { span.quiet { "Spectator" } }
                                            @else {
                                                (player.checkpoint)
                                                @if let Some(all) = server.track.as_ref().and_then(|t| t.checkpoints) { " / " (all) }
                                            }
                                        }
                                        td { (duration(player.here_for)) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            @if !server.queue.is_empty() {
                h3 { "Queue" }
                ol {
                    @for next in &server.queue {
                        li {
                            span { (name(&next.track)) span.quiet { " by " (name(&next.by)) } }
                            (manage::dropped(server, &next.uid, choice))
                        }
                    }
                }
            }
            (manage::on_server(server, choice))
        }
    }
}

fn player_link(login: &str, nickname: &str, choice: &Choice) -> Markup {
    link(login, nickname, choice.newest(|f| f.player = login.to_owned()))
}

/// Of somebody who is there: to what can be done, if anything.
fn player_here(login: &str, nickname: &str, choice: &Choice) -> Markup {
    match choice.desk {
        Some(_) => link(login, nickname, choice.view("players", |f| f.player = login.to_owned())),
        None => player_link(login, nickname, choice),
    }
}

fn link(login: &str, nickname: &str, address: String) -> Markup {
    let shown = if nickname.is_empty() { login } else { nickname };
    html! { a.player href=(address) title=(login) { (name(shown)) } }
}

fn filters(page: &Page, choice: &Choice) -> Markup {
    let filter = &choice.filter;
    let server = page.servers.iter().find(|s| s.key == filter.server);
    html! {
        section #filters aria-label="Filters" {
            div.group {
                a href=(choice.newest(|f| f.kinds.clear())) aria-current=[filter.kinds.is_empty().then_some("true")] { "All" }
                @for (key, title) in KINDS {
                    @let on = filter.kinds.contains(&key);
                    a href=(choice.newest(|f| if on { f.kinds.retain(|k| *k != key) } else { f.kinds.push(key) }))
                        aria-current=[on.then_some("true")] { (title) }
                }
            }
            div.group.single {
                a href=(choice.newest(|f| f.failed = !f.failed)) aria-current=[filter.failed.then_some("true")] { "Failed" }
            }
            form method="get" action="/" role="search" {
                input type="hidden" name="view" value=(if choice.view == "servers" { "logs" } else { choice.view });
                @for (key, value) in [
                    ("server", filter.server.clone()),
                    ("type", filter.kinds.join(",")),
                    ("player", filter.player.clone()),
                    ("failed", if filter.failed { "1".into() } else { String::new() }),
                    ("room", if filter.room > 0 { filter.room.to_string() } else { String::new() }),
                ] {
                    @if !value.is_empty() { input type="hidden" name=(key) value=(value); }
                }
                input #q type="search" name="q" value=(filter.words) placeholder="Text or player" aria-label="Search";
                button { "Search" }
            }
            @if server.is_some() || !filter.player.is_empty() || !filter.words.is_empty() {
                p.chosen {
                    "Only "
                    @if let Some(server) = server {
                        a href=(choice.newest(|f| f.server.clear())) aria-label="Remove the server" { (name(&server.name)) span.cross { "×" } }
                    }
                    @if !filter.player.is_empty() {
                        a href=(choice.newest(|f| f.player.clear())) aria-label="Remove the player" { (name(&page.player)) span.cross { "×" } }
                        @if choice.desk.is_some() {
                            a.link href=(choice.view("players", |f| f.player = filter.player.clone())) { "Open the player" }
                        }
                    }
                    @if !filter.words.is_empty() {
                        a href=(choice.newest(|f| f.words.clear())) aria-label="Remove the search" { "“" (filter.words) "”" span.cross { "×" } }
                    }
                }
            }
        }
    }
}

fn logs(lines: &Lines, page: &Page, choice: &Choice) -> Markup {
    let filter = &choice.filter;
    // With one server there is nothing to tell apart.
    let tell = filter.server.is_empty() && page.servers.len() > 1;
    let title = |key: &str| page.servers.iter().find(|s| s.key == key).map_or(key.to_owned(), |s| nick::plain(&s.name));
    html! {
        @if filter.logs_before > 0 { p.more { a href=(choice.with(|f| f.logs_before = 0)) { "Back to the newest" } } }
        @if lines.lines.is_empty() { p.empty { "Nothing found." } }
        @for day in lines.lines.chunk_by(|a, b| a.day == b.day) {
            h3 { (day[0].day) }
            ul.lines.with-server[tell] {
                @for line in day {
                    li.bad[!line.failure.is_empty()] {
                        time { (line.time) }
                        @if tell { span.server { (title(&line.server)) } }
                        (who(line, choice))
                        span.what {
                            (nick::plain(&line.text))
                            @if !line.failure.is_empty() { " - " (nick::plain(&line.failure)) }
                        }
                    }
                }
            }
        }
        @if let Some(last) = lines.lines.last().filter(|_| lines.more) {
            p.more { a href=(choice.with(|f| f.logs_before = last.id)) { "Older" } }
        }
    }
}

fn who(line: &Line, choice: &Choice) -> Markup {
    html! { span.who { @if !line.login.is_empty() { (player_link(&line.login, &line.nickname, choice)) } } }
}

fn unread(count: i64) -> Markup {
    html! {
        @if count > 0 {
            " "
            span.unread { @if count >= UNREAD { (UNREAD - 1) "+" } @else { (count) } }
        }
    }
}

/// One chat at a time, the newest message at the bottom like in the game.
fn talk(chat: &Chat, page: &Page, choice: &Choice) -> Markup {
    let filter = &choice.filter;
    let lines = &chat.lines;
    // Only the end of the whole chat counts as read.
    let whole = filter.player.is_empty() && filter.words.is_empty() && filter.chat_before == 0;
    html! {
        nav #rooms.group aria-label="Chat of a server" {
            @for (room, server) in chat.rooms.iter().zip(&page.servers) {
                a href=(choice.with(|f| (f.room, f.chat_before) = (room.server, 0))) data-room=(room.server) data-newest=(room.newest)
                    aria-current=[(room.server == chat.room).then_some("true")] {
                    span { (nick::plain(&server.name)) }
                    (unread(room.unread))
                }
            }
        }
        div #talk data-room=(chat.room) data-whole[whole] data-newest=(lines.lines.last().map_or(0, |l| l.id)) tabindex="0" {
            div {
                @if let Some(first) = lines.lines.first().filter(|_| lines.more) {
                    p.more { a.older href=(choice.with(|f| f.chat_before = first.id)) { "Older" } }
                }
                @if lines.lines.is_empty() { p.empty { "Nothing found." } }
                @for day in lines.lines.chunk_by(|a, b| a.day == b.day) {
                    h3 { (day[0].day) }
                    ul { @for line in day { li { time { (line.time) } " " (who(line, choice)) " " span.what { (name(&line.text)) } } } }
                }
                @if filter.chat_before > 0 {
                    p.more { a href=(choice.with(|f| f.chat_before = 0)) { "Back to the newest" } }
                }
            }
        }
        button #below type="button" hidden { "New messages" }
        (manage::say(page.servers.iter().find(|s| s.id == chat.room), choice))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_add_to_the_page() {
        let shown = name("$f00<script>$o\"&'").into_string();
        assert!(!shown.contains("<script"), "{shown}");
        assert!(shown.starts_with("<bdi><font color=\"#ff"), "{shown}");
        assert!(name("הab").into_string().starts_with("<bdo dir=\"ltr\"><span>"));
        let filter = Filter { player: "a&b=<é".into(), words: "x\"y".into(), ..Filter::default() };
        assert_eq!(address(&filter, "logs"), "/?view=logs&player=a%26b%3D%3C%C3%A9&q=x%22y");
        assert_eq!(address(&Filter::default(), "servers"), "/");
    }

    #[test]
    fn durations() {
        assert_eq!([59, 3600, 90_000].map(duration), ["0 min", "1 h 00", "1 d 1 h"]);
    }
}
