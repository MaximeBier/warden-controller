//! `docs/` must tell about everything there is: a new command, setting or
//! statistic that is missing there makes a test fail.

use super::{
    commands::{ADMIN_COMMANDS, Group, PLAYER_COMMANDS},
    rank::{Rank, Right},
    stat_pages::PAGES,
};
use crate::ui::{self, GapLook, Panel};
use std::collections::{BTreeMap, BTreeSet};

const COMMANDS: &str = include_str!("../../docs/commandes.md");
const SETTINGS: &str = include_str!("../../docs/reglages.md");
const SCREEN: &str = include_str!("../../docs/ecran.md");
const RECORDS: &str = include_str!("../../docs/records.md");
const STATISTICS: &str = include_str!("../../docs/statistiques.md");
const VERSIONS: &str = include_str!("../../docs/versions.md");

/// The cells of each line of the tables.
fn lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().filter_map(|l| l.strip_prefix('|')?.strip_suffix('|')).map(|l| l.split('|').map(str::trim).collect())
}

/// What stands between backquotes.
fn quoted(text: &str) -> BTreeSet<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

/// The lowest rank that has a right.
fn rank(right: Option<Right>) -> &'static str {
    let ranks = [Rank::Friend, Rank::Moderator, Rank::MasterAdmin];
    right.and_then(|r| ranks.into_iter().find(|rank| rank.can(r))).map_or("", Rank::title)
}

/// Names of a command, all of them, with the rank it needs.
fn commands(groups: &'static [Group]) -> BTreeMap<BTreeSet<String>, &'static str> {
    let names = |names: &[&str]| names.iter().map(|n| format!("/{n}")).collect();
    groups.iter().flat_map(|g| g.commands).map(|c| (names(c.names), rank(c.right))).collect()
}

fn told(text: &'static str, columns: usize) -> BTreeMap<BTreeSet<String>, &'static str> {
    let command = |line: &Vec<&'static str>| line.len() == columns && line[0].starts_with("`/");
    let names = |line: &[&str]| line[..2].iter().flat_map(|c| quoted(c)).map(str::to_owned).collect();
    let rank = |line: &[&'static str]| if columns == 5 { line[3] } else { "" };
    lines(text).filter(command).map(|line| (names(&line), rank(&line))).collect()
}

#[test]
fn every_command_is_told() {
    let hint = "write it in docs/commandes.md, with all its names, its rank and the version";
    for (groups, columns) in [(PLAYER_COMMANDS, 4), (ADMIN_COMMANDS, 5)] {
        let (there, told) = (commands(groups), told(COMMANDS, columns));
        for (names, rank) in &there {
            assert_eq!(told.get(names), Some(rank), "{names:?}: {hint}");
        }
        for names in told.keys() {
            assert!(there.contains_key(names), "{names:?} is in docs/commandes.md, but is not a command");
        }
    }
}

#[test]
fn every_setting_is_told() {
    let told = quoted(SETTINGS);
    for line in include_str!("../../warden.example.toml").lines() {
        let line = line.trim_start_matches('#').trim();
        let key = line.split_once(" = ").map(|(key, _)| key);
        if let Some(key) = key.filter(|k| k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')) {
            assert!(told.contains(key), "{key} is missing in docs/reglages.md");
        }
    }
}

#[test]
fn every_page_panel_and_look_is_told() {
    let known = |text: &'static str| lines(text).map(|l| l[0]).collect::<BTreeSet<_>>();
    let pages = known(STATISTICS);
    for page in PAGES.iter().flat_map(|(_, pages)| *pages) {
        assert!(pages.contains(page.name), "{} is missing in docs/statistiques.md", page.name);
    }
    let screen = known(SCREEN);
    for name in Panel::ALL.map(Panel::title).into_iter().chain(ui::themes(true).map(|t| t.name())) {
        assert!(screen.contains(name), "{name} is missing in docs/ecran.md");
    }
    for look in GapLook::ALL {
        assert!(known(RECORDS).contains(look.title()), "{} is missing in docs/records.md", look.title());
    }
}

#[test]
fn this_version_is_told() {
    let version = env!("CARGO_PKG_VERSION");
    assert!(VERSIONS.contains(&format!("\n## {version}\n")), "{version} is missing in docs/versions.md");
}
