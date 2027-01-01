//! The pages of the players on tmrpg.com: all their times in one request, and the world record of
//! every track. Read when a player is here, once a day at most for each. With `top_pages`, those of the
//! first players of the rankings follow slowly.

use super::{activity::bare, ranking};
use crate::{
    config::Ranking,
    log::timed,
    server::{Shared, now},
    store::{Numbered, Write},
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::time::sleep;

const DAY: i64 = 24 * 3600;
/// Between two pages.
const PAUSE: Duration = Duration::from_secs(20);
/// Before looking again whether somebody waits.
const LOOK: Duration = Duration::from_secs(1);
/// For all servers together.
const PAGES_A_DAY: usize = 100;
/// The first players of the rankings leave the rest to those who are here.
const TOP_PAGES_A_DAY: usize = 80;
/// They are read this many times slower.
const TOP_PAUSES: u32 = 3;
const WEEK: i64 = 7 * DAY;

/// A track on the page of a player.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    tmx_id: i64,
    name: String,
    record: u32,
    /// The rank and the time of the player, if they finished it.
    own: Option<(u32, u32)>,
}

pub async fn keep(shared: Arc<Shared>) {
    keep_every(shared, PAUSE).await;
}

pub async fn keep_every(shared: Arc<Shared>, pause: Duration) {
    let tmrpg = &shared.config.tmrpg;
    let Ok(store) = shared.store.reader() else { return };
    if !tmrpg.read || !tmrpg.player_pages {
        return;
    }
    let mut games: Vec<Ranking> = shared.config.servers.iter().filter_map(|s| s.ranking).collect();
    games.sort_unstable();
    games.dedup();
    let mut last_top = Instant::now();
    loop {
        // Those who are here come first.
        let Some((game, login)) = shared.next_page() else {
            sleep(LOOK.min(pause)).await;
            if tmrpg.top_pages > 0 && last_top.elapsed() >= pause * TOP_PAUSES {
                last_top = Instant::now();
                let next = store.next_top_page(&games, tmrpg.top_pages, now() - WEEK, now() - DAY);
                if let Some((game, login)) = next
                    && store.site_rest() <= now()
                    && store.pages_asked_since(now() - DAY) < TOP_PAGES_A_DAY
                {
                    keep_page(&shared, game, login).await;
                    sleep(pause).await;
                }
            }
            continue;
        };
        // Those left out are asked for again with the next track.
        if store.page_asked(game, &login) > now() - DAY || !store.on_site(&login) || store.site_rest() > now() {
            continue;
        }
        if store.pages_asked_since(now() - DAY) >= PAGES_A_DAY {
            tracing::info!("the page of {login} on tmrpg.com waits: {PAGES_A_DAY} were read in a day");
            continue;
        }
        keep_page(&shared, game, login).await;
        sleep(pause).await;
    }
}

async fn keep_page(shared: &Shared, game: Ranking, login: String) {
    shared.store.write(Write::PageAsked { game, login: login.clone(), at: now() });
    match timed("reading the page of a player on tmrpg.com".into(), read(shared, game, &login)).await {
        Ok(lines) => {
            let maps = shared.store.reader().map_or_else(|_| Vec::new(), |store| store.numbered_maps());
            let (found, unknown) = on_maps(&lines, &maps);
            let records = found.iter().map(|(uid, line)| ((*uid).to_owned(), line.record)).collect();
            let times: Vec<_> =
                found.iter().filter_map(|(uid, l)| l.own.map(|(rank, time)| ((*uid).to_owned(), rank, time))).collect();
            tracing::info!(
                "the {} page of {login} on tmrpg.com: {} times, {unknown} tracks not here",
                game.name(),
                times.len()
            );
            shared.store.write(Write::Page { game, login, at: now(), times, records });
        }
        Err(e) => tracing::warn!("the {} page of {login} on tmrpg.com is not known: {e:#}", game.name()),
    }
}

async fn read(shared: &Shared, game: Ranking, login: &str) -> Result<Vec<Line>> {
    let mut address = reqwest::Url::parse(&shared.config.tmrpg.url)?;
    address.query_pairs_mut().append_pair("game", game.key()).append_pair("player", login);
    parse(&ranking::page(shared, address.into()).await?)
}

/// The maps here that the lines are about, and how many lines are about none. Without its number on
/// TMX, a map is known by its name, when no other one has the same.
fn on_maps<'a>(lines: &'a [Line], maps: &'a [Numbered]) -> (Vec<(&'a str, &'a Line)>, usize) {
    let mut numbers: HashMap<i64, Vec<&str>> = HashMap::new();
    let mut names: HashMap<String, Vec<&str>> = HashMap::new();
    for map in maps {
        match map.tmx_id {
            Some(id) => numbers.entry(id).or_default().push(&map.uid),
            None => names.entry(bare(&map.name)).or_default().push(&map.uid),
        }
    }
    let mut alike: HashMap<String, usize> = HashMap::new();
    for line in lines.iter().filter(|l| !numbers.contains_key(&l.tmx_id)) {
        *alike.entry(bare(&line.name)).or_default() += 1;
    }
    let mut found = Vec::new();
    let mut unknown = 0;
    for line in lines {
        let name = bare(&line.name);
        match (numbers.get(&line.tmx_id), names.get(&name).map(Vec::as_slice)) {
            (Some(uids), _) => found.extend(uids.iter().map(|uid| (*uid, line))),
            (None, Some([uid])) if !name.is_empty() && alike[&name] == 1 => found.push((*uid, line)),
            _ => unknown += 1,
        }
    }
    (found, unknown)
}

/// A table has the tracks the player finished, another one those that are left. Columns are known by
/// their titles.
fn parse(page: &str) -> Result<Vec<Line>> {
    let mut lines = Vec::new();
    for table in page.split("<table").skip(1) {
        let table = table.split("</table").next().unwrap_or_default();
        let mut rows = table.split("<tr").skip(1).map(|row| row.split("</tr").next().unwrap_or_default());
        let titles: Vec<String> = ranking::cells(rows.next().unwrap_or_default(), "<th")
            .iter()
            .map(|c| ranking::words(c.split_once('>').map_or("", |(_, rest)| rest)))
            .collect();
        let column = |name: &str| titles.iter().position(|t| t == name);
        let Some(map) = column("Map") else { continue };
        let finished = match column("Delta") {
            Some(delta) => Some((column("Place").context("no places")?, column("Time").context("no times")?, delta)),
            None => None,
        };
        let record = column("WR Time");
        for row in rows {
            let cells = ranking::cells(row, "<td");
            if cells.len() != titles.len() {
                continue;
            }
            let count = |column: usize| -> Result<u32> {
                let raw = ranking::attribute(cells[column], "data-raw").context("a cell without its value")?;
                ranking::plain(raw).parse().context("unreadable number")
            };
            let link = ranking::attribute(cells[map], "href").map(ranking::plain).context("a track without a link")?;
            let tmx_id = link.split(['?', '&']).find_map(|p| p.strip_prefix("map=")).context("a link without a map")?;
            let name = cells[map].split("player_name").nth(1).and_then(|n| n.split_once('>')).map_or("", |(_, n)| n);
            let (record, own) = match finished {
                Some((place, time, delta)) => {
                    let (rank, time) = (count(place)?, count(time)?);
                    (time.checked_sub(count(delta)?).context("a time better than the record")?, Some((rank, time)))
                }
                None => (count(record.context("no world records")?)?, None),
            };
            ensure!(record > 0 && own.is_none_or(|(rank, _)| rank > 0), "a track without a record");
            lines.push(Line {
                tmx_id: tmx_id.parse().context("unreadable number of a track")?,
                name: ranking::words(name.split("</div").next().unwrap_or_default()),
                record,
                own,
            });
        }
    }
    ensure!(!lines.is_empty(), "no track on the page");
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(titles: &[&str], rows: &str) -> String {
        let titles: String = titles.iter().map(|t| format!("<th>{t} <img src=\"/sort.png\"></th>")).collect();
        format!("<table class=\"x\"><thead><tr>{titles}</tr></thead><tbody>{rows}</tbody></table>")
    }

    const DONE: [&str; 9] = ["#", "Map", "Stars", "Pts.", "Place", "Time", "Delta", "% of max", ""];
    const LEFT: [&str; 6] = ["#", "Map", "Stars", "Finishers", "WR Time", ""];

    fn page() -> String {
        let map = |id: u32, name: &str| {
            format!("<a href=\"/maps?game=tmnf&map={id}\" preload> <div class=\"player_name a\">{name}</div> </a>")
        };
        let done = format!(
            "<tr> <td>1</td> <td data-raw=\"7\"><span>x</span>{}</td><td data-raw=\"7\">x7</td><td data-raw=\"40\">40</td>
             <td data-raw=\"10\">10</td><td data-raw=\"180020\">03:00.020</td><td data-raw=\"9650\">+09.650</td>
             <td data-raw=\"94.6\">94.64%</td><td></td></tr>",
            map(7, "A &amp; B [RPG]")
        );
        let left = format!(
            "<tr><td>1</td><td>{}</td><td data-raw=\"3\">x3</td><td data-raw=\"69\">69</td>
             <td data-raw=\"359650\">05:59.650</td><td></td></tr>",
            map(8, "Two")
        );
        table(&DONE, &done) + &table(&LEFT, &left)
    }

    #[test]
    fn a_page_has_the_times_of_the_player_and_all_world_records() {
        let line = |tmx_id, name: &str, record, own| Line { tmx_id, name: name.into(), record, own };
        let lines = [line(7, "A & B [RPG]", 170_370, Some((10, 180_020))), line(8, "Two", 359_650, None)];
        assert_eq!(parse(&page()).unwrap(), lines);
    }

    #[test]
    fn a_page_that_changed_is_refused() {
        let changes =
            [("Delta", "Gap"), ("WR Time", "Best"), ("Place", "Rank"), ("map=7", "track=7"), ("\"9650\"", "\"\"")];
        for (from, to) in changes {
            assert!(parse(&page().replace(from, to)).is_err(), "{from}");
        }
        assert!(parse("<html>").is_err());
    }

    #[test]
    fn a_map_without_its_number_is_known_by_its_name_when_it_is_the_only_one() {
        let line = |tmx_id, name: &str| Line { tmx_id, name: name.into(), record: 1, own: None };
        let map = |uid: &str, name: &str, tmx_id| Numbered { uid: uid.into(), name: name.into(), tmx_id };
        let lines = [line(1, "One"), line(2, "Two [RPG]"), line(3, "Same"), line(4, "Same"), line(5, "Else")];
        let maps = [map("a", "Other", Some(1)), map("b", "$f00Two", None), map("c", "Same", None)];
        let (found, unknown) = on_maps(&lines, &maps);
        let found: Vec<(&str, i64)> = found.into_iter().map(|(uid, line)| (uid, line.tmx_id)).collect();
        assert_eq!((found, unknown), (vec![("a", 1), ("b", 2)], 3));
    }
}
