//! Tells the track of the week when a new one begins, in its channel, with who
//! won the last one. Only those who took its role are mentioned.
//!
//! Once for each week: the last one told is kept in the database, and Warden
//! looks in the channel first, in case it stopped before it could write it down.

use super::{
    LONGEST_PAUSE, PLAIN, Said,
    emojis::Emojis,
    home::{Home, Known},
    letters,
    lines::{safe, with_emojis},
    name_of, names,
    rest::Problem,
    roles::{DOORS, WEEK, WEEK_ROLE},
};
use crate::{
    config::{self, Ranking, Shown},
    game::{monday, text},
    server::{Shared, now},
    store::{Reader, Write},
};
use reqwest::Method;
use serde_json::{Value, json};
use std::{collections::HashMap, convert::Infallible, sync::Arc, time::Duration};
use tokio::time::sleep;

const DAY: i64 = 86_400;
const PERIOD: Duration = Duration::from_secs(5);
/// The setting with the last week told, by its Monday.
const TOLD: &str = "week told on Discord";
/// Messages where the one of this week is looked for.
const LATELY: usize = 50;

/// What there is to tell about a server.
#[derive(Debug, Default, PartialEq)]
struct Week {
    server: String,
    track: String,
    /// Where more is known about it.
    page: Option<String>,
    start: i64,
    /// The last minute that counts.
    end: i64,
    /// The track of the last week, and the first players with their times.
    last: Option<(String, Vec<(String, u32)>)>,
    prizes: Vec<u32>,
}

pub fn wanted(shared: &Shared) -> bool {
    shared.config.discord.as_ref().is_some_and(|d| d.track_of_the_week && d.announce_week)
}

/// The servers whose week is told: never a private one.
fn servers(shared: &Shared) -> impl Iterator<Item = (usize, &config::Server)> {
    let tells = |s: &config::Server| s.weekly_track && s.shown_on_discord() != Shown::Hidden;
    shared.config.servers.iter().enumerate().filter(move |(_, s)| tells(s))
}

fn monday_now(reader: &Reader) -> Option<i64> {
    let now = now();
    reader.local_time(now).map(|(_, offset)| monday(now + offset))
}

/// The first time, the week that runs was told by somebody already. Before
/// Discord answers, as the next week may begin meanwhile.
pub fn begin(shared: &Shared) {
    let Ok(reader) = shared.store.reader() else { return };
    let Some(week) = monday_now(&reader).filter(|_| wanted(shared)) else { return };
    for (_, server) in servers(shared) {
        if last_told(&reader, &server.key).is_none() {
            remember(shared, &server.key, week);
        }
    }
}

fn last_told(reader: &Reader, server: &str) -> Option<i64> {
    reader.setting(server, TOLD)?.parse().ok()
}

fn remember(shared: &Shared, server: &str, week: i64) {
    shared.store.write(Write::Setting { server: server.to_owned(), name: TOLD.to_owned(), value: week.to_string() });
}

/// Late rather than never, as long as the week runs.
pub async fn keep(shared: &Arc<Shared>, home: &Home) -> Infallible {
    let mut said = Said::default();
    // What was just saved cannot be read back at once.
    let mut told: HashMap<String, i64> = HashMap::new();
    let mut loud = false;
    let mut pause = PERIOD;
    loop {
        sleep(PERIOD).await;
        // Known once the channel, the role and its button are there.
        let Some(role) = home.week.lock().ok().and_then(|role| role.clone()).filter(|_| wanted(shared)) else {
            continue;
        };
        if loud {
            loud = mentionable(home, &role, false).await.is_err();
        }
        let Some((channel, doors)) = channels(shared) else { continue };
        let all = shared.clone();
        let found = tokio::task::spawn_blocking(move || new_weeks(&all)).await.unwrap_or_default();
        for (place, key, number, week) in found {
            if told.get(&key).is_some_and(|last| *last >= number) {
                continue;
            }
            let emojis = home.emojis.lock().map(|e| e.clone()).unwrap_or_default();
            let words = message(&week, &role, &doors, &emojis);
            match tell(home, &channel, &role, &format!("w{number}-{place}"), &week, &words, &mut loud).await {
                Ok(()) => {
                    remember(shared, &key, number);
                    told.insert(key, number);
                    (said, pause) = (Said::default(), PERIOD);
                }
                Err(problem) => {
                    said.warn(format!("the track of the week was not told: {problem}"));
                    sleep(if let Problem::Wait(time) = problem { time } else { pause }).await;
                    pause = (pause * 2).min(LONGEST_PAUSE);
                }
            }
        }
    }
}

/// Where it is told, and where its role is given.
fn channels(shared: &Shared) -> Option<(String, String)> {
    let known = Known::load(&Known::path(&shared.config.database)).ok()?;
    Some((known.channels.get(WEEK)?.clone(), known.channels.get(DOORS)?.clone()))
}

/// Place, key, Monday and words of the servers whose week was not told yet.
fn new_weeks(shared: &Shared) -> Vec<(usize, String, i64, Week)> {
    let Ok(reader) = shared.store.reader() else { return Vec::new() };
    let Some(monday) = monday_now(&reader) else { return Vec::new() };
    let new = servers(shared).filter(|(_, s)| last_told(&reader, &s.key).is_some_and(|last| last < monday));
    let of = |(place, server): (usize, &config::Server)| {
        Some((place, server.key.clone(), monday, week(shared, &reader, server, monday)?))
    };
    new.filter_map(of).collect()
}

/// None before the game server has begun this week, or without any track.
fn week(shared: &Shared, reader: &Reader, server: &config::Server, monday: i64) -> Option<Week> {
    let plain = |s: &str| text::plain(s).replace("$$", "$").trim().to_owned();
    let tracks = reader.weekly_tracks(&server.key, 2);
    let now = tracks.first().filter(|t| t.week == monday)?;
    let last = tracks.get(1).filter(|t| t.week == monday - 7).map(|t| {
        let places = reader.weekly_places(&server.key, t.week);
        (plain(&t.name), places.into_iter().take(2).map(|(name, time)| (plain(&name), time)).collect())
    });
    // The clock of this machine may change in between.
    let end = (monday + 7) * DAY - 60;
    let moment = |local: i64| Some(local - reader.local_time(local)?.1);
    let prizes = server.weekly_prizes.as_ref().map(|p| p.coppers.clone()).unwrap_or_default();
    Some(Week {
        server: name_of(&names(shared), &server.key),
        track: plain(&now.name),
        page: reader.numbers(&now.uid).map(|(number, known, part)| {
            // As in the game, until the site said which ranking it is.
            let part = part.or(server.ranking).unwrap_or(Ranking::Rpg);
            match known {
                true => format!("https://tmrpg.com/maps?game={}&map={number}", part.key()),
                false => format!("https://tmnf.exchange/trackshow/{number}"),
            }
        }),
        start: moment(monday * DAY)?,
        end: moment(end)?,
        last,
        prizes,
    })
}

fn place(n: usize) -> String {
    match n {
        1 => "1st".to_owned(),
        2 => "2nd".to_owned(),
        3 => "3rd".to_owned(),
        n => format!("{n}th"),
    }
}

/// The line that tells which server it is about.
fn title(week: &Week) -> String {
    format!("**{WEEK_ROLE} on {}**", safe(&week.server))
}

/// Each reader sees them in their own time zone.
fn dates(week: &Week) -> String {
    format!("**Start**: <t:{}:F>\n**End**: <t:{}:F>", week.start, week.end)
}

/// A bracket ends the words of a link, unless it goes by pairs.
fn link(words: &str, page: &str, emojis: &Emojis) -> String {
    let mut open = false;
    let pairs = words.chars().all(|c| match c {
        '[' => !std::mem::replace(&mut open, true),
        ']' => std::mem::replace(&mut open, false),
        _ => true,
    });
    if pairs && !open && !words.contains("](") {
        let shown = with_emojis(words, emojis).replace("\\[", "[").replace("\\]", "]");
        return format!("[{shown}]({page})");
    }
    format!("[{}]({page})", with_emojis(&words.replace('[', "(").replace(']', ")"), emojis))
}

/// `doors` is the channel where the role is given.
fn message(week: &Week, role: &str, doors: &str, emojis: &Emojis) -> String {
    let shown = |name: &str| if name.is_empty() { "?".to_owned() } else { with_emojis(name, emojis) };
    let mut parts = vec![format!("<@&{role}>"), title(week)];
    if let Some((track, places)) = &week.last {
        let line = |(i, (name, time)): (usize, &(String, u32))| {
            let (name, time) = (letters::line(shown(name)), text::time(*time));
            match i {
                0 => format!("**Last week**: {name} won on {} in {time}. GG!", shown(track)),
                _ => format!("**{}**: {name} in {time}", place(i + 1)),
            }
        };
        parts.push(places.iter().enumerate().map(line).collect::<Vec<_>>().join("\n"));
    }
    let track = match &week.page {
        Some(page) if !week.track.is_empty() => link(&week.track, page, emojis),
        _ => shown(&week.track),
    };
    parts.push(format!("**This week**: {track}\n{} (<t:{}:R>)", dates(week), week.end));
    let prizes = week.prizes.iter().enumerate().filter(|(_, coppers)| **coppers > 0);
    let prizes: Vec<String> = prizes.map(|(i, coppers)| format!("{}: {coppers} coppers", place(i + 1))).collect();
    parts.push(prizes.join("\n"));
    parts.push(format!(
        "Only times driven on {} this week count. Type /week in the game to see the ranking.",
        safe(&week.server)
    ));
    parts.push(format!("Get pinged every week: take the {WEEK_ROLE} role in <#{doors}>."));
    parts.retain(|part| !part.is_empty());
    parts.join("\n\n")
}

/// Whether the channel has it already.
async fn is_there(home: &Home, channel: &str, week: &Week) -> Result<bool, Problem> {
    let messages = home.rest.get(&format!("/channels/{channel}/messages?limit={LATELY}")).await?;
    let (title, dates) = (title(week), dates(week));
    let same = |m: &Value| {
        let content = m["content"].as_str().unwrap_or_default();
        m["author"]["id"] == home.bot.as_str() && content.contains(&title) && content.contains(&dates)
    };
    Ok(messages.as_array().is_some_and(|all| all.iter().any(same)))
}

/// A role is only mentioned by who has the right to mention them all, which the
/// bot does not ask for, or when everybody may: so everybody may for a moment.
async fn mentionable(home: &Home, role: &str, yes: bool) -> Result<(), Problem> {
    let path = format!("/guilds/{}/roles/{role}", home.guild);
    home.rest.call(Method::PATCH, &path, Some(&json!({ "mentionable": yes }))).await.map(|_| ())
}

/// `loud` stays when everybody may still mention the role.
async fn tell(
    home: &Home,
    channel: &str,
    role: &str,
    number: &str,
    week: &Week,
    words: &str,
    loud: &mut bool,
) -> Result<(), Problem> {
    if is_there(home, channel, week).await? {
        return Ok(());
    }
    let body = json!({
        "content": words,
        "nonce": number,
        "enforce_nonce": true,
        // Nobody else, whatever a name holds.
        "allowed_mentions": { "parse": [], "roles": [role] },
        "flags": PLAIN,
    });
    *loud = true;
    if let Err(e) = mentionable(home, role, true).await {
        tracing::warn!("Discord: the role {WEEK_ROLE} may not be mentioned: {e}");
    }
    let sent = home.rest.call(Method::POST, &format!("/channels/{channel}/messages"), Some(&body)).await;
    *loud = mentionable(home, role, false).await.is_err();
    sent?;
    tracing::info!("the track of the week of {} is told on Discord", week.server);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://tmrpg.com/maps?game=tmnf&map=12";

    fn some() -> Week {
        Week {
            server: "Long RPG".into(),
            track: "[RPG] New *one*".into(),
            page: Some(PAGE.into()),
            start: 1_799_020_800,
            end: 1_799_625_540,
            last: Some(("Old".into(), vec![("@everyone".into(), 61_230), ("<@&5>".into(), 62_000)])),
            prizes: vec![1500, 0, 20],
        }
    }

    #[test]
    fn a_week_in_words() {
        let now = format!(
            "**This week**: [[RPG] New \\*one\\*]({PAGE})\n\
             **Start**: <t:1799020800:F>\n**End**: <t:1799625540:F> (<t:1799625540:R>)\n\n"
        );
        let end = "Only times driven on Long RPG this week count. Type /week in the game to see the ranking.\n\n\
                   Get pinged every week: take the Track of the Week role in <#8>.";
        let all = format!(
            "<@&5>\n\n**Track of the Week on Long RPG**\n\n\
             **Last week**: @\u{200b}everyone won on Old in 1:01.23. GG!\n\
             **2nd**: \\<@\u{200b}&5\\> in 1:02.00\n\n{now}1st: 1500 coppers\n3rd: 20 coppers\n\n{end}"
        );
        let words = |week: &Week| message(week, "5", "8", &Emojis::new());
        assert_eq!(words(&some()), all);

        let mut alone = some();
        alone.last.as_mut().unwrap().1.pop();
        assert!(words(&alone).contains("**Last week**") && !words(&alone).contains("**2nd**"));
        // Nobody drove it, and there is nothing to win.
        alone.last.as_mut().unwrap().1.clear();
        let nobody = Week { prizes: vec![], ..alone };
        let short = format!("<@&5>\n\n**Track of the Week on Long RPG**\n\n{now}{end}");
        assert_eq!(words(&nobody), short);
        assert_eq!(words(&Week { last: None, ..nobody }), short);
        assert!(words(&Week { page: None, ..some() }).contains("**This week**: \\[RPG\\] New \\*one\\*\n"));
    }

    #[test]
    fn a_track_never_breaks_its_link() {
        let of = |name: &str| link(name, "p", &Emojis::new());
        assert_eq!(of("[RPG] Big [2]"), "[[RPG] Big [2]](p)");
        for (name, shown) in [
            ("a ] b", "[a ) b](p)"),
            ("a [ b", "[a ( b](p)"),
            ("[[a]]", "[((a))](p)"),
            ("]a[", "[)a(](p)"),
            ("[a](http://b)", "[(a)(http\\://b)](p)"),
        ] {
            assert_eq!(of(name), shown);
        }
    }
}
