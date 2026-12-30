//! What is worth telling outside the game. The rules only say what happened:
//! who may read it is decided elsewhere, see `discord`.

use super::{events::Action, session::Session, text};

/// All texts are plain, but come from players: whoever shows them must not
/// trust what they hold.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Joined {
        name: String,
        first_visit: bool,
    },
    /// A personal best, never a slower run.
    Record {
        name: String,
        map: String,
        time: u32,
        /// How much faster than before.
        gain: Option<u32>,
        /// `1. Local, 2. RPG`
        ranks: String,
    },
    /// What everybody could read in the game.
    Chat {
        name: String,
        text: String,
    },
    /// The same line as in `/logs`.
    Log {
        /// Empty when nobody did it.
        login: String,
        name: String,
        text: String,
        failure: String,
    },
    /// The same, when the owner has to do something.
    Alert {
        login: String,
        name: String,
        text: String,
        failure: String,
    },
}

/// Without the codes of the game.
pub(super) fn words(s: &str) -> String {
    text::plain(s).replace("$$", "$").trim().to_owned()
}

impl Session {
    pub(super) fn tell_outside(&mut self, news: impl FnOnce(&Self) -> News) {
        if self.settings.news {
            let news = news(self);
            self.act(Action::News(news));
        }
    }
}
