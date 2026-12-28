//! The window a player sees when they join, until they know `/w`.

use super::{
    Session, text,
    windows::{OpenWindow, Row, button, cell},
};
use crate::store::Write;

/// What other servers do not have, and a few commands. A click does it.
const SPECIAL: [(&str, &str); 6] = [
    ("c", "Compare your run live with any record"),
    ("secrecs", "Best time of each section"),
    ("cptms", "Checkpoint times of all records"),
    ("list", "Tracks by stars, length or your RPG rank"),
    ("stats", "Statistics of players and tracks"),
    ("w edit", "Move, resize or hide the panels"),
];
const COMMANDS: [(&str, &str); 3] =
    [("w", "Themes and settings"), ("help", "All commands"), ("welcome", "This window again")];
/// The preference of those who used `/w` once.
pub(super) const KNOWS: &str = "knows w";

impl Session {
    pub(super) fn welcome(&mut self, login: &str) {
        if self.players.get(login).is_some_and(|p| !p.knows_settings) {
            self.welcome_window(login);
        }
    }

    /// `/welcome`
    pub(super) fn welcome_window(&mut self, login: &str) {
        let row = |(command, what): (&str, &str)| -> Row { vec![button(format!("/{command}"), command), cell(what)] };
        let mut rows: Vec<Row> = vec![vec![cell("This server runs Warden, a new controller.")], vec![]];
        rows.extend(SPECIAL.into_iter().map(row));
        rows.extend([vec![], vec![cell("Click a record to compare your run with it.")], vec![]]);
        rows.extend(COMMANDS.into_iter().map(row));
        if self.players.get(login).is_some_and(|p| !p.knows_settings) {
            rows.push(vec![cell(""), cell("$cccShown until you use /w.")]);
        }
        let title = match text::plain(&self.hud.server.name) {
            name if name.trim().is_empty() => "Welcome!".to_owned(),
            name => format!("Welcome to {}!", name.trim()),
        };
        let lines = rows.len();
        let window = OpenWindow::new(title, ("Icons128x128_1", "Browse"), &[0.25, 0.75], rows);
        self.open(login, window.rows_per_page(lines));
    }

    /// The player used `/w`, in any way.
    pub(super) fn knows_settings(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login).filter(|p| !p.knows_settings) else { return };
        player.knows_settings = true;
        self.save(Write::Preference { login: login.into(), name: KNOWS.into(), value: "yes".into() });
    }
}
