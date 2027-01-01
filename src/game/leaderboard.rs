//! `/leaderboard`, `/topsums` and `/toprecs`: all players on one page, from
//! tmrpg.com or from the records of the server, in the order the reader wants.

use super::{
    Session,
    averages::ENOUGH_TRACKS,
    stats::Placings,
    text::{self, color::IN_WINDOW},
    windows::{OpenWindow, RECORDS_ICON, Row, Tab, cell},
};
use crate::{
    config::Ranking,
    services::ranking::{DAY, Ranked},
};
use std::cmp::Reverse;

/// On all tracks of the site, a few good ones say as little as on a server.
const ENOUGH_ON_SITE: usize = 30;
/// What the columns of a window share.
const WIDTH: f32 = 1.16;

#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// As tmrpg.com counts.
    Site(Ranking),
    /// Counted on the tracks whose ranks were read.
    Counted,
    Local,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Site(game) => game.name(),
            Self::Counted => "RPG",
            Self::Local => "Local",
        }
    }

    /// In a command.
    fn word(self) -> &'static str {
        match self {
            Self::Site(Ranking::Mini) => "mini",
            Self::Site(Ranking::Rpg) | Self::Counted => "rpg",
            Self::Local => "local",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Points,
    Average,
    Top3,
    Tracks,
    Cleared,
}

impl Order {
    const ALL: [Self; 5] = [Self::Points, Self::Average, Self::Top3, Self::Tracks, Self::Cleared];

    fn name(self) -> &'static str {
        match self {
            Self::Points => "Points",
            Self::Average => "Average",
            Self::Top3 => "Top 3",
            Self::Tracks => "Tracks",
            Self::Cleared => "Cleared",
        }
    }

    /// In a command.
    fn word(self) -> &'static str {
        match self {
            Self::Top3 => "top3",
            Self::Points => "points",
            Self::Average => "average",
            Self::Tracks => "tracks",
            Self::Cleared => "cleared",
        }
    }
}

struct Line {
    login: String,
    nickname: String,
    points: Option<i64>,
    average: f64,
    /// First, second and third places.
    medals: Option<[i64; 3]>,
    tracks: usize,
}

impl From<Ranked> for Line {
    fn from(p: Ranked) -> Self {
        Self {
            login: p.login,
            nickname: p.nickname,
            points: Some(p.points),
            average: p.average,
            medals: p.medals,
            tracks: p.finished as usize,
        }
    }
}

impl From<Placings> for Line {
    fn from(p: Placings) -> Self {
        Self {
            average: p.average(),
            login: p.login,
            nickname: p.nickname,
            points: None,
            medals: Some(p.medals.map(|n| n as i64)),
            tracks: p.ranked,
        }
    }
}

/// Whether these words choose a source or an order.
pub(super) fn is_known(arguments: &str) -> bool {
    let sources = ["rpg", "mini", "local"];
    arguments
        .split_whitespace()
        .all(|w| sources.iter().chain(&Order::ALL.map(Order::word)).any(|known| known.eq_ignore_ascii_case(w)))
}

impl Session {
    /// The rankings to choose from, the first one unless the player says so.
    fn leaderboards(&self) -> Vec<Source> {
        if !self.settings.rpg {
            return vec![Source::Local];
        }
        // A server without a ranking of its own shows those of the others.
        let mut games: Vec<Ranking> = match self.settings.ranking {
            Some(game) => vec![game],
            None => self.settings.open_servers.iter().filter_map(|(_, game)| *game).collect(),
        };
        games.sort_unstable();
        games.dedup();
        games.retain(|&game| self.store.has_ranking(game));
        let mut sources: Vec<Source> = games.into_iter().map(Source::Site).collect();
        if sources.is_empty() {
            sources.push(Source::Counted);
        }
        sources.push(Source::Local);
        sources
    }

    /// `/leaderboard [rpg|mini|local] [points|average|top3|tracks|cleared]`
    pub(super) fn leaderboard(&mut self, login: &str, arguments: &str) {
        self.ranked_players(login, arguments, Order::Points);
    }

    /// `/topsums`
    pub(super) fn top_sums(&mut self, login: &str, arguments: &str) {
        self.ranked_players(login, arguments, Order::Top3);
    }

    /// `/toprecs`
    pub(super) fn top_records(&mut self, login: &str, arguments: &str) {
        self.ranked_players(login, arguments, Order::Tracks);
    }

    /// When the ranking of tmrpg.com is read again.
    fn next_reading(&self, game: Ranking) -> String {
        let left = (self.store.ranking_asked(game) + DAY).max(self.store.site_rest()) - self.now;
        let when = if left < 60 { "soon".into() } else { format!("in {}", text::duration(left)) };
        format!("Top 3 available {when}.")
    }

    fn ranked_players(&mut self, login: &str, arguments: &str, order: Order) {
        let said = |word: &str| arguments.split_whitespace().any(|w| w.eq_ignore_ascii_case(word));
        let sources = self.leaderboards();
        let source = sources.iter().copied().find(|s| said(s.word())).unwrap_or(sources[0]);
        let wanted = Order::ALL.into_iter().find(|o| said(o.word())).unwrap_or(order);
        let all = self.wants_all(login);
        let mut lines: Vec<Line> = match source {
            Source::Site(game) => self.store.ranking(game).into_iter().map(Line::from).collect(),
            Source::Counted => self.site_placings(all).into_iter().map(Line::from).collect(),
            Source::Local => self.local_placings(all, usize::MAX).into_iter().map(Line::from).collect(),
        };
        // Only the site gives points, and only its times clear a track.
        let site = matches!(source, Source::Site(_));
        let orders = Order::ALL.into_iter().filter(|&o| match o {
            Order::Points => site,
            Order::Cleared => source != Source::Local,
            _ => true,
        });
        let orders: Vec<Order> = orders.collect();
        // Another source may still have what the player wanted.
        let order = if orders.contains(&wanted) { wanted } else { orders[0] };

        let enough = if site { ENOUGH_ON_SITE } else { ENOUGH_TRACKS };
        let few = |l: &Line| order == Order::Average && l.tracks < enough;
        lines.sort_by(|a, b| a.login.cmp(&b.login));
        match order {
            Order::Points => lines.sort_by_key(|l| Reverse(l.points)),
            Order::Average => lines.sort_by(|a, b| {
                few(a).cmp(&few(b)).then(a.average.total_cmp(&b.average)).then(b.tracks.cmp(&a.tracks))
            }),
            Order::Top3 => {
                lines.retain(|l| l.medals != Some([0; 3]));
                lines.sort_by_key(|l| Reverse(l.medals));
            }
            Order::Tracks => lines.sort_by_key(|l| Reverse((l.tracks, l.medals))),
            // It has its own list.
            Order::Cleared => lines.clear(),
        }

        let mut columns = vec![("Rank", 0.09), ("Player", 0.0)];
        columns.extend(site.then_some(("Points", 0.14)));
        columns.push(("Average", 0.14));
        columns.extend([("1st", 0.09), ("2nd", 0.09), ("3rd", 0.09)]);
        columns.push(("Tracks", 0.12));
        columns[1].1 = WIDTH - columns.iter().map(|c| c.1).sum::<f32>();
        let (mut heading, mut widths): (Vec<&str>, Vec<f32>) = columns.into_iter().unzip();

        let rows = lines.iter().enumerate().map(|(i, l)| {
            let m = if self.accounts.same(&l.login, login) { IN_WINDOW } else { "" };
            let rank = if few(l) { "-".into() } else { format!("{}.", i + 1) };
            let mut row: Row = vec![cell(format!("{m}{rank}")), Self::player_cell(&l.nickname, &l.login)];
            row.extend(l.points.map(|n| cell(format!("{m}{n}"))));
            row.push(cell(if site { format!("{m}{:.2}", l.average) } else { format!("{m}{:.1}", l.average) }));
            let medals = l.medals.map_or(["-"; 3].map(String::from), |medals| medals.map(|n| n.to_string()));
            row.extend(medals.map(|n| cell(format!("{m}{n}"))));
            row.push(cell(format!("{m}{}", l.tracks)));
            (l.login.clone(), row)
        });
        let (mut rows, mut own) = self.top(login, rows.collect());
        // An older version did not keep the medals: they come with the next reading.
        let unread = lines.iter().any(|l| l.medals.is_none());
        let mut part = if source == Source::Counted { self.tracks_counted(login) } else { String::new() };
        if order == Order::Cleared {
            let game = if let Source::Site(game) = source { Some(game) } else { None };
            let counts = self.cleared_counts(game);
            let list = counts.players.iter().zip(1..).map(|(p, rank)| {
                let m = if self.accounts.same(&p.login, login) { IN_WINDOW } else { "" };
                let row = vec![
                    cell(format!("{m}{rank}.")),
                    Self::player_cell(&p.nickname, &p.login),
                    cell(format!("{m}{}/{}", p.cleared, counts.tracks)),
                    cell(format!("{m}{}%", p.cleared * 100 / counts.tracks.max(1))),
                ];
                (p.login.clone(), row)
            });
            (rows, own) = self.top(login, list.collect());
            (heading, widths) = (vec!["Rank", "Player", "Cleared", ""], vec![0.09, 0.77, 0.18, 0.12]);
            part = if let Some(players) = counts.chosen {
                format!(" (players loaded: {players})")
            } else if counts.known < counts.tracks {
                format!(" ({} of {} tracks)", counts.known, counts.tracks)
            } else {
                String::new()
            };
        }
        if let Source::Site(game) = source
            && order == Order::Top3
            && unread
        {
            (heading, widths, own) = (Vec::new(), vec![WIDTH], None);
            rows = vec![vec![cell(self.next_reading(game))]];
        } else if rows.is_empty() {
            rows.push(vec![cell(""), cell("No records yet.")]);
        }

        let tab = |text: &str, source: Source, order: Order, selected| Tab {
            text: text.into(),
            command: format!("leaderboard {} {}", source.word(), order.word()),
            selected,
        };
        let choices = sources.iter().filter(|_| sources.len() > 1);
        let choices = choices.map(|&s| tab(s.name(), s, wanted, s == source)).collect();
        let orders = orders.iter().map(|&o| tab(o.name(), source, o, o == order)).collect();
        tracing::debug!("{login} reads the leaderboard: {}, {}, {} rows", source.name(), order.name(), rows.len());
        self.read_facts();
        let mut about = Vec::new();
        if order == Order::Cleared {
            about.push(Tab { text: "What is a cleared track?".into(), command: "cleared".into(), selected: false });
        }
        let window = OpenWindow::new(format!("Leaderboard: {}{part}", source.name()), RECORDS_ICON, &widths, rows)
            .wide()
            .heading(&heading)
            .tabs(choices)
            .tabs(orders)
            .below(about)
            .last_row(own);
        self.open(login, window);
    }
}
