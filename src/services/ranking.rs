//! The rankings of tmrpg.com, from the page that shows them. Read once a day,
//! with the agreement of its owner: all players are on one page.

use super::tmrpg;
use crate::{
    config::Ranking,
    game::text,
    log::timed,
    server::{Shared, now},
    store::Write,
};
use anyhow::{Context, Result, ensure};
use std::{sync::Arc, time::Duration};
use tokio::time::sleep;

pub const DAY: i64 = 24 * 3600;
/// Between the two pages, and before looking whether a day is over.
const PAUSE: Duration = Duration::from_secs(60);
const MAX_PAGE: usize = 32 * 1024 * 1024;

/// A player on a ranking of the site.
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub login: String,
    pub nickname: String,
    pub points: i64,
    /// Of the tracks they finished.
    pub average: f64,
    pub finished: i64,
    /// First, second and third places.
    pub medals: Option<[i64; 3]>,
}

/// Reads the rankings that the servers show, one a day at most, also after a failure.
pub async fn keep(shared: Arc<Shared>) {
    let mut wanted: Vec<Ranking> = shared.config.servers.iter().filter_map(|s| s.ranking).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let Ok(store) = shared.store.reader() else { return };
    if wanted.is_empty() || !shared.config.tmrpg.read {
        return;
    }
    // The players come first.
    sleep(Duration::from_secs(2)).await;
    loop {
        for &game in &wanted {
            if now() - store.ranking_asked(game) < DAY || store.site_rest() > now() {
                continue;
            }
            shared.store.write(Write::RankingAsked { game, at: now() });
            match timed("reading a ranking of tmrpg.com".into(), read(&shared, game)).await {
                Ok(players) => {
                    tracing::info!("{} players on the {} ranking of tmrpg.com", players.len(), game.name());
                    shared.store.write(Write::Ranking { game, players });
                }
                Err(e) => tracing::warn!("the {} ranking of tmrpg.com stays as it was: {e:#}", game.name()),
            }
            sleep(PAUSE).await;
        }
        sleep(PAUSE).await;
    }
}

async fn read(shared: &Shared, game: Ranking) -> Result<Vec<Ranked>> {
    parse(&page(shared, format!("{}/?game={}", shared.config.tmrpg.url, game.key())).await?)
}

/// The text of a page of the site.
pub(super) async fn page(shared: &Shared, address: String) -> Result<String> {
    let mut response = tmrpg::get(shared, address).await?.error_for_status()?;
    let mut page = Vec::new();
    while let Some(part) = response.chunk().await? {
        page.extend_from_slice(&part);
        ensure!(page.len() <= MAX_PAGE, "the page is too large");
    }
    Ok(String::from_utf8_lossy(&page).into_owned())
}

/// The text of a part of the page, without its tags.
pub(super) fn words(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    plain(&text)
}

/// Without the codes of a page, nor spaces around.
pub(super) fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let code = rest[1..].find(';').filter(|&end| end <= 8).map(|end| &rest[1..=end]);
        let number = code.and_then(|c| c.strip_prefix('#')).and_then(|n| match n.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => n.parse().ok(),
        });
        let letter = match code {
            Some("lt") => Some('<'),
            Some("gt") => Some('>'),
            Some("amp") => Some('&'),
            Some("quot") => Some('"'),
            Some("apos") => Some('\''),
            Some("nbsp") => Some(' '),
            _ => number.and_then(char::from_u32),
        };
        match (letter, code) {
            (Some(letter), Some(code)) => {
                out.push(letter);
                rest = &rest[code.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// What an attribute holds, in the first tag that has it.
pub(super) fn attribute<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let start = html.find(&format!("{name}=\""))? + name.len() + 2;
    html[start..].split('"').next()
}

/// The cells of a row, each with its own tag.
pub(super) fn cells<'a>(row: &'a str, tag: &str) -> Vec<&'a str> {
    row.split(tag).skip(1).collect()
}

/// A name with its colours, as the game writes them. Nothing when it has none to show.
fn nickname(cell: &str) -> String {
    let start = cell.find("player_name").map_or(cell, |at| &cell[at..]);
    let inside = start.split_once('>').map_or("", |(_, rest)| rest.split("</div").next().unwrap_or_default());
    let mut name = String::new();
    for (i, part) in inside.split("<span").enumerate() {
        let (tag, rest) = if i == 0 { ("", part) } else { part.split_once('>').unwrap_or_default() };
        let (own, after) = rest.split_once("</span").unwrap_or((rest, ""));
        let colour = attribute(tag, "style").and_then(|style| {
            let hex = style.split("color:").nth(1)?.trim_start().strip_prefix('#')?;
            let digits = [hex.get(0..1)?, hex.get(2..3)?, hex.get(4..5)?].concat();
            digits.chars().all(|c| c.is_ascii_hexdigit()).then_some(digits)
        });
        let after = after.split_once('>').map_or("", |(_, rest)| rest);
        for (code, words) in [(colour.map_or("$g".into(), |c| format!("${c}")), own), ("$g".into(), after)] {
            // Spaces between two colours count, not the lines of the page.
            let bare = if words.contains('\n') { words.trim() } else { words };
            let bare = plain(&format!("|{bare}|"));
            let bare = &bare[1..bare.len() - 1];
            if !bare.is_empty() {
                name += &format!("{code}{}", bare.replace('$', "$$"));
            }
        }
    }
    let name = name.trim();
    if text::plain(name).trim().is_empty() { String::new() } else { name.strip_prefix("$g").unwrap_or(name).into() }
}

/// Columns are known by their titles. A page without all of them is refused.
fn parse(page: &str) -> Result<Vec<Ranked>> {
    // The names of some columns look like tags, and may be written so.
    let page = &page.replace("<Place>", "&lt;Place&gt;");
    let rows = || page.split("<tr").skip(1).map(|row| row.split("</tr").next().unwrap_or_default());
    let titles: Vec<String> = rows()
        .map(|row| cells(row, "<th").iter().map(|c| words(c.split_once('>').map_or("", |(_, rest)| rest))).collect())
        .find(|titles: &Vec<String>| titles.iter().any(|t| t == "Points"))
        .context("no ranking on the page")?;
    let column = |name: &str| titles.iter().position(|t| t == name).with_context(|| format!("no column {name}"));
    let (name, points, average, finished) =
        (column("Name")?, column("Points")?, column("<Place>")?, column("Finished")?);
    let medals = [column("1st")?, column("2nd")?, column("3rd")?];
    let mut players = Vec::new();
    for row in rows() {
        let cells = cells(row, "<td");
        if cells.len() != titles.len() {
            continue;
        }
        let raw = |column: usize| attribute(cells[column], "data-raw").map(plain).context("a cell without its value");
        let count = |column: usize| raw(column)?.parse::<i64>().context("unreadable number of places");
        let link = attribute(cells[name], "href").map(plain).context("a player without a link")?;
        let login = link.split(['?', '&']).find_map(|p| p.strip_prefix("player=")).context("a link without a login")?;
        let nickname = Some(nickname(cells[name])).filter(|n| !n.is_empty()).unwrap_or_else(|| login.into());
        players.push(Ranked {
            login: login.to_owned(),
            nickname,
            points: raw(points)?.parse().context("unreadable points")?,
            average: raw(average)?.parse().context("unreadable average")?,
            finished: raw(finished)?.parse().context("unreadable number of tracks")?,
            medals: Some([count(medals[0])?, count(medals[1])?, count(medals[2])?]),
        });
    }
    ensure!(!players.is_empty(), "nobody on the ranking");
    // Already so on the page.
    players.sort_by_key(|p| std::cmp::Reverse(p.points));
    Ok(players)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, row: &str) -> String {
        let titles = ["#", "Name", title, "&lt;Pts.&gt;", "1st", "2nd", "3rd", "&lt;Place&gt;", "Finished"];
        let titles: String =
            titles.iter().map(|t| format!("<th title=\"x\">{t} <img src=\"/s.png\">\n</th>")).collect();
        format!("<table><tr><td>else</td></tr></table><table><thead><tr>{titles}</tr></thead><tbody>{row}</tbody>")
    }

    const ROW: &str = r##"<tr class="a">
        <td>2</td>
        <td><a href="/?game=tmnf-mini&player=an.n_1" preload><div class="player_name">
            <span style="color: #ff8800;">A&amp;n </span><span style="color: #000000;">n$</span></div></a></td>
        <td data-raw="5162">5162</td><td data-raw="&nbsp;51.11">&nbsp;51.11</td>
        <td data-raw="91">91</td><td data-raw="3">3</td><td data-raw="6">6</td>
        <td data-raw="&nbsp;&nbsp;1.18">1.18</td>
        <td data-raw="101"><div><span>101</span><span>32%</span></div></td></tr>"##;

    #[test]
    fn players_are_read_from_the_page() {
        let players = parse(&page("Points", ROW)).unwrap();
        let ann = Ranked {
            login: "an.n_1".into(),
            nickname: "$f80A&n $000n$$".into(),
            points: 5162,
            average: 1.18,
            finished: 101,
            medals: Some([91, 3, 6]),
        };
        assert_eq!(players, [ann]);
        // Spaces may also be the character itself.
        let other = ROW.replace("&nbsp;", "\u{a0}").replace("&player", "&amp;player");
        assert_eq!(parse(&page("Points", &other)).unwrap(), players);
    }

    #[test]
    fn names_keep_their_colours() {
        let name =
            |inside: &str| nickname(&format!("<a href=\"x\">\n<div class=\"player_name\n \">{inside}</div></a>"));
        assert_eq!(name("V"), "V");
        assert_eq!(name(" "), "");
        assert_eq!(
            name("<span style=\"font-style: italic;\">a &lt;</span><span style=\"color: #00ff00;\">b</span> c"),
            "a <$0f0b$g c"
        );
    }

    #[test]
    fn a_page_that_changed_is_refused() {
        for page in [
            page("Score", ROW),
            page("Points", ""),
            page("Points", &ROW.replace("data-raw=\"101\"", "")),
            page("Points", &ROW.replace("5162", "many")),
            page("Points", &ROW.replace("\"91\"", "\"\"")),
            "<html>".into(),
        ] {
            assert!(parse(&page).is_err(), "{page}");
        }
    }
}
