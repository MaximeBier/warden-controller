//! `/chars film`: every character there is, page after page, for a video. The
//! master admin films the screen, and a program reads which ones the game drew.

use super::session::Session;
use crate::ui::{Film, Slot, View};

/// The page to start from next time.
const SETTING: &str = "film_page";
/// Seconds of each page.
const PERIOD: i64 = 2;
/// Without its first cell, which stays empty: the program compares with it.
const PER_PAGE: usize = Film::CELLS - 1;

/// Some that the game shows, then some that it does not.
const KNOWN: &[(u32, u32)] = &[
    (0xc0, 0xff),
    (0x410, 0x447),
    (0x16a0, 0x16f0),
    (0x13a0, 0x13b1),
    (0xb000, 0xb007),
    (0xc600, 0xc607),
    (0x9748, 0x9748),
    (0x7063, 0x7063),
    (0x9b83, 0x9b83),
    (0x9b81, 0x9b81),
];
const REST: &[(u32, u32)] = &[(0xa1, 0x4dff), (0x9fa6, 0xabff), (0xd7a4, 0xfdcf), (0xfdf0, 0xfffd)];
/// Known from the pictures of the font. After the end, for those who go on.
const LARGE: &[(u32, u32)] = &[(0xac00, 0xd7a3), (0x4e00, 0x9fa5)];

/// Where a player is in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Showing {
    /// From 0.
    page: usize,
    since: i64,
    paused: bool,
}

fn characters(ranges: &[(u32, u32)]) -> Vec<char> {
    ranges.iter().flat_map(|&(first, last)| first..=last).filter_map(char::from_u32).collect()
}

pub(super) fn pages() -> Vec<Vec<char>> {
    let (rest, large) = (characters(REST), characters(LARGE));
    let after = rest.chunks(PER_PAGE).chain(large.chunks(PER_PAGE)).map(<[char]>::to_vec);
    std::iter::once(characters(KNOWN)).chain(after).collect()
}

/// How many pages before the large ones.
fn film_end() -> usize {
    1 + characters(REST).len().div_ceil(PER_PAGE)
}

impl Session {
    /// From the page where it stopped, or from the one they write.
    pub(super) fn film(&mut self, login: &str, page: &str) {
        let count = self.film_pages().len();
        let page = match page.trim() {
            "" => self.choice(SETTING).and_then(|p| p.parse().ok()).filter(|p| (1..count).contains(p)).unwrap_or(1),
            page => match page.parse() {
                Ok(page) if (1..=count).contains(&page) => page,
                _ => return self.refuse(login, format!("You must include a page from 1 to {count}!")),
            },
        };
        self.close_window(login);
        let since = self.now;
        let Some(player) = self.players.get_mut(login) else { return };
        player.film = Some(Showing { page: page - 1, since, paused: false });
        tracing::info!("film of the characters from page {page} of {count}");
        self.show_game(login);
        self.show_film(login);
    }

    pub(super) fn pause_film(&mut self, login: &str) {
        let now = self.now;
        if let Some(film) = self.players.get_mut(login).and_then(|p| p.film.as_mut()) {
            (film.paused, film.since) = (!film.paused, now);
            self.show_film(login);
        }
    }

    pub(super) fn stop_film(&mut self, login: &str) {
        let Some(film) = self.players.get_mut(login).and_then(|p| p.film.take()) else { return };
        tracing::info!("film of the characters stopped at page {}", film.page + 1);
        self.choose(SETTING, (film.page + 1).to_string());
        self.hide(login, Slot::Film);
        self.show_game(login);
    }

    pub(super) fn roll_films(&mut self) {
        let showing = |(login, p): (&String, &super::session::Player)| Some((login.clone(), p.film?));
        for (login, film) in self.players.iter().filter_map(showing).collect::<Vec<_>>() {
            if film.paused || self.now - film.since < PERIOD {
                continue;
            }
            if [film_end(), self.film_pages().len()].contains(&(film.page + 1)) {
                self.stop_film(&login);
                self.choose(SETTING, "1".into());
                self.tell(&login, "End of the film.");
                continue;
            }
            // Not the time of the last page: two pages would never share a second.
            let next = Showing { page: film.page + 1, since: self.now, paused: false };
            if let Some(player) = self.players.get_mut(&login) {
                player.film = Some(next);
            }
            self.show_film(&login);
        }
    }

    fn show_film(&mut self, login: &str) {
        let Some(film) = self.players.get(login).and_then(|p| p.film) else { return };
        let pages = self.film_pages();
        let count = if film.page < film_end() { film_end() } else { pages.len() };
        let characters = pages[film.page].clone();
        self.show(login, View::Film(Film { page: film.page, pages: count, characters, paused: film.paused }));
    }

    fn film_pages(&mut self) -> &[Vec<char>] {
        self.film_pages.get_or_insert_with(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_is_there_once() {
        let pages = pages();
        assert_eq!(pages[film_end()][0], '가');
        assert!(pages.iter().all(|p| p.len() <= PER_PAGE) && pages.len() < Film::MOST_PAGES);
        let mut all: Vec<char> = pages[1..].concat();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        // Without halves of characters, and codes that are none.
        assert_eq!(count, 0x10000 - 0xa1 - 0x800 - 32 - 2);
    }

    /// `FILM=file cargo test film_for_the_program` gives the program its pages.
    #[test]
    fn film_for_the_program() {
        let Ok(file) = std::env::var("FILM") else { return };
        let codes: Vec<Vec<u32>> = pages().iter().map(|p| p.iter().map(|&c| c as u32).collect()).collect();
        std::fs::write(file, serde_json::to_string(&codes).unwrap()).unwrap();
    }
}
