//! The parts of the page that do something: forms, tracks and players.

use crate::{
    act::{Answer, Asked, COMMANDS, LENGTHS},
    data::{Listed, Page, Person, Prize, SHOWN, Server, State, Tracks},
    nick,
    page::{Choice, name},
};
use maud::{Markup, html};

/// Who asks, and the key that their forms need.
pub struct Desk {
    pub login: String,
    pub key: String,
    /// What came of the last form.
    pub note: Option<(Asked, Answer)>,
}

/// A form that goes to Warden. `inside` holds its button.
fn form(choice: &Choice, server: &str, r#do: &str, what: &str, inside: Markup) -> Markup {
    let Some(desk) = &choice.desk else { return html! {} };
    html! {
        form method="post" action="/do" class=(format!("do-{do}", do = r#do)) {
            input type="hidden" name="key" value=(desk.key);
            input type="hidden" name="back" value=(choice.here());
            input type="hidden" name="server" value=(server);
            input type="hidden" name="do" value=(r#do);
            @if !what.is_empty() { input type="hidden" name="what" value=(what); }
            (inside)
        }
    }
}

fn button(choice: &Choice, server: &str, r#do: &str, what: &str, title: &str) -> Markup {
    form(choice, server, r#do, what, html! { button { (title) } })
}

/// The same, asked twice: the first press only opens the form.
fn careful(choice: &Choice, server: &str, r#do: &str, what: &str, title: &str, inside: Markup) -> Markup {
    html! {
        details name="act" {
            summary { (title) }
            (form(choice, server, r#do, what, inside))
        }
    }
}

fn reason() -> Markup {
    html! { label { "Reason" input type="text" name="text" maxlength="100" placeholder="Optional" autocomplete="off"; } }
}

pub fn note(choice: &Choice) -> Markup {
    let Some((asked, answer)) = choice.desk.as_ref().and_then(|d| d.note.as_ref()) else { return html! {} };
    if answer.text.is_empty() && answer.confirm.is_none() {
        return html! {};
    }
    html! {
        section #note role="status" class=[(!answer.ok && answer.confirm.is_none()).then_some("bad")] {
            @if !answer.text.is_empty() { div { @for line in &answer.text { p { (nick::plain(line)) } } } }
            @if let Some(question) = &answer.confirm {
                p {
                    (nick::plain(&question.question)) "?"
                    @if !question.warning.is_empty() { " " strong { (nick::plain(&question.warning)) } }
                }
                (form(choice, &asked.server, "run", "", html! {
                    input type="hidden" name="text" value=(question.command);
                    button.main { (question.yes) }
                }))
            }
            a.close href=(choice.here_path()) { @if answer.confirm.is_some() { "Cancel" } @else { "Close" } }
        }
    }
}

/// What the owner has to pay by hand. The section stays there, empty, so that
/// the page can fill it later.
pub fn prizes(prizes: &[Prize], choice: &Choice) -> Markup {
    html! {
        section #prizes aria-label="Weekly prizes to pay" aria-live="polite" {
            @for prize in prizes {
                div {
                    p {
                        strong { @if prize.unclear { "Perhaps not paid: " } @else { "To pay by hand: " } }
                        (prize.coppers) " coppers to "
                        @if prize.nickname.is_empty() { (prize.login) } @else { (name(&prize.nickname)) " (" (prize.login) ")" }
                        ", place " (prize.place) " of the week of " (prize.week) " on " (nick::plain(&prize.server)) "."
                    }
                    p.why {
                        "Why: " (nick::plain(&prize.why)) "."
                        @if prize.unclear { " Ask the player before you pay." }
                    }
                    (button(choice, &prize.key, "prize", &prize.what, "Paid"))
                }
            }
        }
    }
}

/// Below the track of a server.
pub fn on_server(server: &Server, choice: &Choice) -> Markup {
    html! {
        @if choice.desk.is_some() && server.state == State::Online {
            div.acts {
                (button(choice, &server.key, "extend", "", "Extend"))
                (careful(choice, &server.key, "timeleft", "", "Time left", html! {
                    label { "This track ends in"
                        input type="text" name="text" maxlength="20" required placeholder="45, 1h30 or 90s" autocomplete="off" autocapitalize="none";
                    }
                    button.main { "Change" }
                }))
                (careful(choice, &server.key, "next", "", "Skip", html! {
                    p { "Everybody on the track will lose their run." }
                    button.main { "Skip this track" }
                }))
                (careful(choice, &server.key, "restart", "", "Restart", html! {
                    p { "Everybody on the track will lose their run." }
                    button.main { "Restart this track" }
                }))
            }
            div.acts {
                a.act href=(choice.view("chat", |f| f.room = server.id)) { "Message" }
                a.act href=(choice.view("tracks", |f| f.room = server.id)) { "Add a track" }
            }
            @let title = format!("Command for {}", nick::plain(&server.name));
            (form(choice, &server.key, "run", "", html! {
                input.line type="text" name="text" maxlength="200" required placeholder="/command" aria-label=(title) list="commands"
                    autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" enterkeyhint="send";
                button { "Run" }
            }))
            // Filled by the page itself, which keeps the last answers.
            ul.answers data-server=(server.key) aria-live="polite" {}
        }
    }
}

/// For the command lines of all servers.
pub fn commands(choice: &Choice) -> Markup {
    html! {
        @if choice.desk.is_some() {
            datalist #commands { @for (name, help) in COMMANDS { option value=(name) { (help) } } }
        }
    }
}

pub fn dropped(server: &Server, uid: &str, choice: &Choice) -> Markup {
    html! {
        @if server.state == State::Online {
            (form(choice, &server.key, "drop", uid, html! {
                button.cross aria-label="Remove from the queue" title="Remove from the queue" { "×" }
            }))
        }
    }
}

pub fn relaunch(page: &Page, choice: &Choice) -> Markup {
    html! {
        @if let Some(server) = online(page).filter(|_| choice.desk.is_some()) {
            (careful(choice, &server.key, "relaunch", "", "Relaunch Warden", html! {
                p { "The game goes on, and the runs in progress are kept. The panels come back after a few seconds." }
                button.main { "Relaunch" }
            }))
        }
    }
}

fn online(page: &Page) -> Option<&Server> {
    page.servers.iter().find(|s| s.state == State::Online)
}

/// The field below the chat.
pub fn say(server: Option<&Server>, choice: &Choice) -> Markup {
    let Some(server) = server.filter(|s| choice.desk.is_some() && s.state == State::Online) else { return html! {} };
    let title = format!("Write in {}", nick::plain(&server.name));
    form(
        choice,
        &server.key,
        "say",
        "",
        html! {
            input type="text" name="text" maxlength="200" required placeholder=(title) aria-label=(title) autocomplete="off" enterkeyhint="send";
            button { "Send" }
        },
    )
}

fn search(choice: &Choice, view: &str, title: &str) -> Markup {
    html! {
        form method="get" action="/" role="search" {
            input type="hidden" name="view" value=(view);
            @if choice.filter.room > 0 { input type="hidden" name="room" value=(choice.filter.room); }
            input type="search" name="find" value=(choice.filter.find) placeholder=(title) aria-label=(title);
            button { "Search" }
        }
    }
}

pub fn tracks(page: &Page, choice: &Choice) -> Markup {
    let Some(tracks) = &page.tracks else {
        return html! { p.empty { "This version of Warden does not share its tracks." } };
    };
    let server = page.servers.iter().find(|s| s.id == tracks.room);
    let on = server.filter(|s| s.state == State::Online);
    html! {
        nav.group aria-label="Tracks of a server" {
            @for server in &page.servers {
                a href=(choice.with(|f| (f.room, f.skip) = (server.id, 0))) aria-current=[(server.id == tracks.room).then_some("true")] {
                    (nick::plain(&server.name))
                }
            }
        }
        div.tools {
            @if let Some(server) = on {
                (form(choice, &server.key, "add", "", html! {
                    input type="text" name="what" maxlength="100" required placeholder="TMX number or link" aria-label="TMX number or link"
                        autocomplete="off" autocapitalize="none";
                    button { "Add" }
                }))
            } @else { p.failed { "This server is offline: its tracks cannot be changed." } }
            (search(choice, "tracks", "Track or author"))
        }
        div #list { (list(tracks, on, choice)) }
    }
}

fn list(tracks: &Tracks, server: Option<&Server>, choice: &Choice) -> Markup {
    let skip = choice.filter.skip;
    let shown = tracks.tracks.len() as i64;
    let step = SHOWN as i64;
    html! {
        p.total {
            @if tracks.count == 0 { "Nothing found." }
            @else if shown == tracks.count { (tracks.count) @if shown == 1 { " track" } @else { " tracks" } }
            @else { (skip + 1) " to " (skip + shown) " of " (tracks.count) " tracks" }
        }
        ul.rows { @for track in &tracks.tracks { li { (one_track(track, server, choice)) } } }
        p.more {
            @if skip > 0 { a href=(choice.with(|f| f.skip = (skip - step).max(0))) { "Previous" } " " }
            @if skip + shown < tracks.count { a href=(choice.with(|f| f.skip = skip + step)) { "Next" } }
        }
    }
}

fn one_track(track: &Listed, server: Option<&Server>, choice: &Choice) -> Markup {
    html! {
        div {
            (name(&track.name))
            span.quiet { " by " (nick::plain(&track.author)) }
        }
        div.acts {
            @if track.now { span.quiet { "Now playing" } }
            @else if track.queued { span.quiet { "In the queue" } }
            @else if let Some(server) = server { (button(choice, &server.key, "juke", &track.uid, "Juke")) }
            // Warden asks before, and tells when tmrpg.com knows the track.
            @if let Some(server) = server { (button(choice, &server.key, "remove", &track.uid, "Remove")) }
        }
    }
}

pub fn players(page: &Page, choice: &Choice) -> Markup {
    let Some(people) = &page.people else { return html! {} };
    let looking = !choice.filter.find.is_empty();
    let seen = |p: &Person| html! { @if !p.last_seen.is_empty() { "Seen " (p.last_seen) } };
    let banned = |p: &Person| ban(p).unwrap_or_default();
    let muted = |p: &Person| format!("By {}", p.muted.as_deref().unwrap_or("?"));
    html! {
        div.tools { (search(choice, "players", "Nickname or login")) }
        div #list {
            @if let Some(person) = &people.chosen { (card(person, page, choice)) }
            @else if !choice.filter.player.is_empty() { p.empty { "There is no player with this login." } }
            @else if looking { (group("Found", &people.found, choice, seen)) }
            @else {
                (group("Banned", &people.banned, choice, |p| html! { (banned(p)) }))
                (group("Muted", &people.muted, choice, |p| html! { (muted(p)) }))
                (group("Moderators", &people.moderators, choice, seen))
                (group("Friends", &people.friends, choice, seen))
                (group("Last seen", &people.found, choice, seen))
            }
        }
    }
}

fn group(title: &str, persons: &[Person], choice: &Choice, about: impl Fn(&Person) -> Markup) -> Markup {
    html! {
        h3 { (title) }
        @if persons.is_empty() { p.empty { "Nobody." } }
        ul.rows {
            @for p in persons {
                li {
                    a href=(choice.with(|f| f.player = p.login.clone())) {
                        span { (shown(p)) @if nick::plain(&p.nickname) != p.login { span.quiet { " " (p.login) } } }
                        span.quiet { (about(p)) }
                    }
                }
            }
        }
    }
}

fn shown(p: &Person) -> Markup {
    name(if p.nickname.is_empty() { &p.login } else { &p.nickname })
}

fn ban(p: &Person) -> Option<String> {
    let ban = p.ban.as_ref()?;
    let until = ban.until.as_ref().map_or("Forever".to_owned(), |until| format!("Until {until}"));
    let reason = nick::plain(&ban.reason);
    let reason = if reason.is_empty() { reason } else { format!(": {reason}") };
    Some(format!("{until}, by {}{reason}", ban.by))
}

fn card(p: &Person, page: &Page, choice: &Choice) -> Markup {
    let here = page.servers.iter().find(|s| s.players.iter().any(|x| x.login == p.login));
    let own = choice.desk.as_ref().is_some_and(|d| d.login == p.login);
    html! {
        article.card {
            h2 { (shown(p)) }
            dl {
                dt { "Login" } dd { (p.login) }
                @if p.rank > 0 { dt { "Rank" } dd { @if p.rank == 2 { "Moderator" } @else { "Friend" } } }
                @if let Some(server) = here { dt { "Now" } dd { "On " (nick::plain(&server.name)) } }
                @else if !p.last_seen.is_empty() { dt { "Last seen" } dd { (p.last_seen) } }
                @if !p.first_seen.is_empty() { dt { "First seen" } dd { (p.first_seen) } }
                @for (name, there) in &p.points {
                    dt { (name) }
                    dd { @if let Some((place, points)) = there { (points) " (rank " (place) ")" } @else { "-" } }
                }
                @if let Some(ban) = ban(p) { dt { "Banned" } dd.failed { (ban) } }
                @if let Some(by) = &p.muted { dt { "Muted" } dd.failed { "By " (by) } }
            }
            // Warden acts from one server for all of them, but it only throws
            // somebody out of the server it acts from.
            @if own { p.quiet { "This is you." } }
            @else if let Some(server) = here.or(online(page)) { (acts(p, here.is_some(), &server.key, choice)) }
            @else { p.failed { "No server is online: nothing can be done." } }
            p.more {
                a href=(choice.view("logs", |f| f.player = p.login.clone())) { "Logs" } " "
                a href=(choice.view("chat", |f| f.player = p.login.clone())) { "Chat" } " "
                a href=(choice.with(|f| f.player.clear())) { "All players" }
            }
        }
    }
}

fn acts(p: &Person, here: bool, server: &str, choice: &Choice) -> Markup {
    let login = p.login.as_str();
    let simple = |r#do: &str, title: &str| button(choice, server, r#do, login, title);
    let sure = |r#do: &str, title: &str, yes: &str| {
        careful(choice, server, r#do, login, title, html! { button.main { (yes) } })
    };
    html! {
        div.acts {
            @if here {
                (sure("warn", "Warn", "Send a warning"))
                (careful(choice, server, "kick", login, "Kick", html! { (reason()) button.main { "Kick" } }))
            }
            @if p.muted.is_some() { (simple("unmute", "Unmute")) }
            @else if here { (sure("mute", "Mute", "Mute this player")) }
            @if p.ban.is_some() { (simple("unban", "Lift the ban")) }
            @else {
                (careful(choice, server, "ban", login, "Ban", html! {
                    label { "For" select name="length" { @for (value, title) in LENGTHS { option value=(value) { (title) } } } }
                    (reason())
                    button.main { "Ban" }
                }))
            }
        }
        div.acts {
            @match p.rank {
                2 => (sure("unmod", "Remove moderator", "Remove this rank")),
                1 => {
                    (sure("unfriend", "Remove friend", "Remove this rank"))
                    (sure("mod", "Make moderator", "Give this rank"))
                }
                _ => {
                    (simple("friend", "Make friend"))
                    (sure("mod", "Make moderator", "Give this rank"))
                }
            }
        }
    }
}
