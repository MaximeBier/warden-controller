//! `/link`, `/unlink` and `/accounts`: several accounts of one player.
//!
//! Nothing is merged. Each time stays with the account that drove it, here and
//! on the sites, and so do ranks, bans and settings. Only what is shown of a
//! player, such as their best time or their statistics, is that of all accounts.

use super::{
    commands::{not_a_player, split},
    records::{Leaderboard, Record},
    session::Session,
    text::{self, color::*},
    windows::{OpenWindow, Row, Tab, button, cell},
};
use crate::store::{SiteRank, Write};
use std::collections::{BTreeMap, HashMap, HashSet, hash_map::Entry};

/// How the titles of `/accounts` start.
const ACCOUNTS: &str = "Accounts: ";
const CHECK: &str = "check";

/// Each other account, with the main one of the same player.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Accounts(BTreeMap<String, String>);

impl Accounts {
    pub fn new(links: impl IntoIterator<Item = (String, String)>) -> Self {
        Self(links.into_iter().collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The account that stands for this player: this one, unless it is linked.
    pub fn main<'a>(&'a self, login: &'a str) -> &'a str {
        self.0.get(login).map_or(login, String::as_str)
    }

    /// All accounts of this player, the main one first.
    pub fn of<'a>(&'a self, login: &'a str) -> Vec<&'a str> {
        let main = self.main(login);
        let others = self.0.iter().filter(|(_, of)| *of == main).map(|(other, _)| other.as_str());
        [main].into_iter().chain(others).collect()
    }

    pub fn same(&self, one: &str, other: &str) -> bool {
        self.main(one) == self.main(other)
    }
}

/// Two accounts on tmrpg.com that may be of one player: a replay on TMX can count there for another
/// account than the one that drove it, so the same run is there twice, one below the other.
#[derive(Debug, PartialEq)]
struct Twins {
    /// The one with more tracks.
    main: u32,
    other: u32,
    /// The tracks where they are one below the other, with the same time if it is known.
    beside: usize,
    /// The tracks with both.
    both: usize,
}

/// Those that look most like it come first.
fn twins(ranks: &[SiteRank]) -> Vec<Twins> {
    let mut ranks = ranks.to_vec();
    ranks.sort_unstable_by_key(|r| (r.map, r.rank, r.who));
    // Where they are beside each other, and how often the time proves it.
    let mut pairs: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    for two in ranks.windows(2) {
        let (a, b) = (two[0], two[1]);
        let proven = a.time.is_some() && a.time == b.time;
        if a.map == b.map && a.who != b.who && (proven || a.time.is_none() || b.time.is_none()) {
            let pair = pairs.entry((a.who.min(b.who), a.who.max(b.who))).or_default();
            pair.0 += 1;
            pair.1 += usize::from(proven);
        }
    }
    pairs.retain(|_, (beside, _)| *beside >= FEW);
    let mut tracks: HashMap<u32, HashSet<u32>> =
        pairs.keys().flat_map(|&(a, b)| [a, b]).map(|w| (w, HashSet::new())).collect();
    for r in &ranks {
        if let Some(tracks) = tracks.get_mut(&r.who) {
            tracks.insert(r.map);
        }
    }
    let mut found: Vec<Twins> = Vec::new();
    for ((a, b), (beside, proven)) in pairs {
        let both = tracks[&a].intersection(&tracks[&b]).count();
        // Without the times, two players of the same strength may be neighbours now and then.
        if proven < FEW && (beside < MANY || beside * 10 < both * 9) {
            continue;
        }
        let (main, other) = if tracks[&a].len() >= tracks[&b].len() { (a, b) } else { (b, a) };
        found.push(Twins { main, other, beside, both });
    }
    found.sort_by_key(|t| (std::cmp::Reverse(t.beside), t.main, t.other));
    found
}

/// Tracks with the same time that are no chance any more.
const FEW: usize = 3;
/// The same when only the ranks are known.
const MANY: usize = 5;

impl Session {
    /// Rank and record of a player, the best of their accounts.
    pub(super) fn own<'a>(&self, board: &'a Leaderboard, login: &str) -> Option<(usize, &'a Record)> {
        board.of_any(&self.accounts.of(login))
    }

    /// Numbers of accounts, added up for each player. The order stays.
    pub(super) fn by_player<T>(&self, all: Vec<(String, T)>, add: impl Fn(&mut T, T)) -> Vec<(String, T)> {
        let mut players: Vec<(String, T)> = Vec::new();
        let mut linked: HashMap<&str, usize> = HashMap::new();
        for (login, one) in all {
            let accounts = &self.accounts.0;
            // Most players have a single account.
            let Some((_, main)) = accounts.iter().find(|(other, main)| **other == login || **main == login) else {
                players.push((login, one));
                continue;
            };
            match linked.entry(main) {
                Entry::Occupied(place) => add(&mut players[*place.get()].1, one),
                Entry::Vacant(place) => {
                    place.insert(players.len());
                    players.push((main.clone(), one));
                }
            }
        }
        players
    }

    /// Whether a player is here, with any account.
    pub(super) fn is_present(&self, login: &str) -> bool {
        self.accounts.of(login).iter().any(|l| self.players.contains_key(*l))
    }

    /// Takes the links made here or on another server. By now, those made here are saved.
    pub(super) fn share_accounts(&mut self) {
        let accounts = self.store.accounts();
        if !std::mem::take(&mut self.accounts_changed) && accounts == self.accounts {
            return;
        }
        self.accounts = accounts;
        self.forget_tallies();
        // A run that just ended may not be there yet.
        let before = std::mem::replace(&mut self.local, Leaderboard::new(self.store.records(&self.map.uid)));
        for record in before.all() {
            let accounts = self.accounts.of(&record.login);
            self.local.submit_as(record.clone(), &accounts);
        }
        // The statistics too, as soon as somebody looks at them.
        self.facts_asked = 0;
        self.refresh_records_panels();
    }

    /// As it is written in the database, which has small letters only.
    fn known_login(&self, login: &str) -> Option<String> {
        let known = |l: &String| {
            !l.is_empty() && (self.players.contains_key(l) || self.store.player(l).is_some() || self.store.on_site(l))
        };
        [login.to_owned(), login.to_lowercase()].into_iter().find(known)
    }

    /// `/link <login> <main login>`
    pub(super) fn link_account(&mut self, login: &str, arguments: &str) {
        let (other, rest) = split(arguments);
        let (main, _) = split(rest);
        if main.is_empty() {
            return self.refuse(login, "Use /link <login> <main login> to link two accounts");
        }
        let Some(other) = self.known_login(other) else { return self.refuse(login, not_a_player(other)) };
        let Some(main) = self.known_login(main) else { return self.refuse(login, not_a_player(main)) };
        let main = self.accounts.main(&main).to_owned();
        if other == main {
            return self.refuse(login, format!("{main} is the main account already!"));
        }
        // Those linked to it come along.
        let moved: Vec<String> = match self.accounts.main(&other) == other {
            true => self.accounts.of(&other).into_iter().map(String::from).collect(),
            false => vec![other.clone()],
        };
        for account in moved {
            self.accounts.0.insert(account.clone(), main.clone());
            self.save(Write::Account { login: account, main: Some(main.clone()), by: login.into(), at: self.now });
        }
        self.accounts_were_changed(login);
        self.tell(login, format!("{HIGHLIGHT}{other}{MESSAGE} is linked to {HIGHLIGHT}{main}{MESSAGE}."));
    }

    /// `/unlink <login>`
    pub(super) fn unlink_account(&mut self, login: &str, arguments: &str) {
        let typed = split(arguments).0;
        let linked =
            [typed.to_owned(), typed.to_lowercase()].into_iter().find_map(|l| self.accounts.0.remove_entry(&l));
        let Some((other, main)) = linked else {
            return self.refuse(login, "This account is not linked!");
        };
        self.save(Write::Account { login: other.clone(), main: None, by: login.into(), at: self.now });
        self.accounts_were_changed(login);
        self.tell(login, format!("{HIGHLIGHT}{other}{MESSAGE} is no longer linked to {HIGHLIGHT}{main}{MESSAGE}."));
    }

    fn accounts_were_changed(&mut self, login: &str) {
        self.ranks_at = self.now;
        self.accounts_changed = true;
        self.refresh_records_panels();
        let open = self.players.get(login).and_then(|p| p.window.as_ref()).map(|w| w.title.clone());
        match open.as_deref().and_then(|title| title.strip_prefix(ACCOUNTS)) {
            Some(list) => {
                let check = list != "linked";
                self.refresh_window(login, |_| true, |s, _| s.accounts_list(check));
            }
            None => self.close_window(login),
        }
    }

    /// Those that `/unlink` may take.
    pub(super) fn linked_accounts(&self) -> impl Iterator<Item = (&String, &String)> {
        self.accounts.0.iter()
    }

    /// `/accounts`, and `/accounts check` for those that may be of one player.
    pub(super) fn accounts_window(&mut self, login: &str, arguments: &str) {
        let check = arguments == CHECK;
        if check && self.known_facts(login).is_none() {
            return;
        }
        let window = self.accounts_list(check);
        self.open(login, window);
    }

    fn accounts_list(&self, check: bool) -> OpenWindow {
        let tab = |text: &str, command: &str, selected| Tab { text: text.into(), command: command.into(), selected };
        let tabs = vec![tab("Linked", "accounts", !check), tab("To check", "accounts check", check)];
        let (widths, heading, mut rows): (&[f32], &[&str], Vec<Row>) = if check {
            (
                &[0.21, 0.21, 0.21, 0.21, 0.19, 0.11],
                &["Main login", "Player", "Other login", "Player", "Side by side", ""],
                self.likely_rows(),
            )
        } else {
            (&[0.36, 0.33, 0.33, 0.12], &["Player", "Main login", "Other login", ""], self.linked_rows())
        };
        if rows.is_empty() {
            rows.push(vec![cell(if check { "Nothing to check." } else { "No linked accounts." })]);
        }
        let title = if check { "to check" } else { "linked" };
        OpenWindow::new(format!("{ACCOUNTS}{title}"), ("Icons128x128_1", "Buddies"), widths, rows)
            .wide()
            .heading(heading)
            .tabs(tabs)
    }

    fn linked_rows(&self) -> Vec<Row> {
        let mut links: Vec<_> = self.linked_accounts().collect();
        links.sort_by_key(|(other, main)| (*main, *other));
        let row = |(other, main): (&String, &String)| -> Row {
            vec![
                Self::player_cell(&self.nickname_of(main), main),
                cell(main),
                cell(other),
                button("Unlink", format!("admin unlink {other}")),
            ]
        };
        links.into_iter().map(row).collect()
    }

    fn likely_rows(&self) -> Vec<Row> {
        let Some(facts) = &self.facts else { return Vec::new() };
        let site = &facts.site;
        let person = |who: u32| &site.people[who as usize];
        let new = |t: &Twins| !self.accounts.same(&person(t.main).0, &person(t.other).0);
        let row = |t: Twins| -> Row {
            let ((main, name), (other, other_name)) = (person(t.main), person(t.other));
            vec![
                cell(main),
                cell(text::colored(name)),
                cell(other),
                cell(text::colored(other_name)),
                cell(format!("{} of {}", t.beside, t.both)),
                button("Link", format!("admin link {other} {main}")),
            ]
        };
        twins(&site.ranks).into_iter().filter(new).map(row).collect()
    }

    pub(super) fn nickname_of(&self, login: &str) -> String {
        match self.players.get(login) {
            Some(p) => p.nickname.clone(),
            None => self.store.player(login).map_or_else(|| login.to_owned(), |p| p.nickname),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_stands_for_itself_until_it_is_linked() {
        let link = |other: &str, main: &str| (other.to_owned(), main.to_owned());
        let accounts = Accounts::new([link("ann2", "ann"), link("ann3", "ann"), link("bob2", "bob")]);
        assert_eq!((accounts.main("ann3"), accounts.main("ann"), accounts.main("cid")), ("ann", "ann", "cid"));
        for login in ["ann", "ann2", "ann3"] {
            assert_eq!(accounts.of(login), ["ann", "ann2", "ann3"]);
        }
        assert_eq!(accounts.of("cid"), ["cid"]);
        assert!(accounts.same("ann2", "ann3") && !accounts.same("ann2", "bob2"));
    }

    #[test]
    fn neighbours_are_twins_when_it_happens_too_often() {
        let rank = |map, who, rank, time| SiteRank { map, who, rank, time };
        // Without the times: 1 and 2 are always neighbours, others on half of the tracks.
        let mut ranks: Vec<SiteRank> = Vec::new();
        for map in 0..10 {
            let all = if map % 2 == 0 { [1, 2, 3, 4] } else { [3, 1, 2, 4] }.into_iter().zip(1..);
            ranks.extend(all.map(|(who, place)| rank(map, who, place, None)));
        }
        assert_eq!(twins(&ranks), [Twins { main: 1, other: 2, beside: 10, both: 10 }]);
        assert!(twins(&ranks[..4 * 4]).is_empty(), "too few tracks to tell");
        // Times that differ say no.
        for r in &mut ranks {
            r.time = Some(r.rank * 1_000);
        }
        assert!(twins(&ranks).is_empty());
    }
}
