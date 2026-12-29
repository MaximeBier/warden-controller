//! `/chars film`: every character there is, page after page, for a video. The
//! master admin films the screen, and a program reads which ones the game drew.

use super::{characters, session::Session};
use crate::ui::{Film, Slot, View};

/// The page to start from next time.
const SETTING: &str = "film_from";
/// Seconds of each page.
const PERIOD: i64 = 1;
/// Without its first cell, which stays empty: the program compares with it.
const PER_PAGE: usize = Film::CELLS - 1;

/// Some that the game shows, then some that it does not.
const KNOWN: &str = "C0-FF,410-447,16A0-16F0,13A0-13B1,9748,7063,9B83,9B81,B000-B007,C600-C607";
/// Those nobody knows about, the most likely first: a line for each part.
/// Without those that are invisible or turn the text around: they may break a page.
const UNKNOWN: &str = include_str!("film.txt");

/// Where a player is in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Showing {
    /// From 0.
    page: usize,
    since: i64,
    paused: bool,
}

pub(super) fn pages() -> Vec<Vec<char>> {
    let all: Vec<char> = UNKNOWN.lines().flat_map(characters::read).collect();
    let known = characters::read(KNOWN).into_iter().collect();
    std::iter::once(known).chain(all.chunks(PER_PAGE).map(<[char]>::to_vec)).collect()
}

impl Showing {
    pub fn rolls(self) -> bool {
        !self.paused
    }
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
        player.film = Some(Showing { page: page - 1, since, paused: true });
        tracing::info!("film of the characters from page {page} of {count}");
        self.show_film(login);
    }

    /// The game only hides its chat once they clicked on the first page: they see it.
    pub(super) fn pause_film(&mut self, login: &str) {
        let now = self.now;
        if let Some(film) = self.players.get_mut(login).and_then(|p| p.film.as_mut()) {
            (film.paused, film.since) = (!film.paused, now);
            self.show_game(login);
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
            if film.page + 1 == self.film_pages().len() {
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
        let (count, characters) = (pages.len(), pages[film.page].clone());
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
        assert!(pages.iter().all(|p| p.len() <= PER_PAGE) && pages.len() < Film::MOST_PAGES);
        let mut all: Vec<char> = pages[1..].concat();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        assert!(count > 20_000);
    }

    /// `FILM=file cargo test film_for_the_program` gives the program its pages.
    #[test]
    fn film_for_the_program() {
        let Ok(file) = std::env::var("FILM") else { return };
        let codes: Vec<Vec<u32>> = pages().iter().map(|p| p.iter().map(|&c| c as u32).collect()).collect();
        std::fs::write(file, serde_json::to_string(&codes).unwrap()).unwrap();
    }
}
