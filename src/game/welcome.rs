//! The window a player sees when they join, until they know `/w`.

use super::{
    Session, text,
    windows::{OpenWindow, Row, button, cell},
};
use crate::store::Write;

/// What to know first. A click does it.
const FIRST: [(&str, &str); 4] = [
    ("w", "Move, resize or hide the panels"),
    ("list", "Tracks of this server"),
    ("c", "Compare your run with a record"),
    ("help", "All commands"),
];
/// The preference of those who used `/w` once.
pub(super) const KNOWS: &str = "knows w";

impl Session {
    pub(super) fn welcome(&mut self, login: &str) {
        if self.players.get(login).is_none_or(|p| p.knows_settings) {
            return;
        }
        let row = |(command, what): (&str, &str)| -> Row { vec![button(format!("/{command}"), command), cell(what)] };
        let mut rows: Vec<Row> = FIRST.into_iter().map(row).collect();
        rows.extend([vec![], vec![cell(""), cell("$cccShown until you use /w.")]]);
        let title = match text::plain(&self.hud.server.name) {
            name if name.trim().is_empty() => "Welcome!".to_owned(),
            name => format!("Welcome to {}!", name.trim()),
        };
        let lines = rows.len();
        let window = OpenWindow::new(title, ("Icons128x128_1", "Browse"), &[0.2, 0.8], rows);
        self.open(login, window.rows_per_page(lines));
    }

    /// The player used `/w`, in any way.
    pub(super) fn knows_settings(&mut self, login: &str) {
        let Some(player) = self.players.get_mut(login).filter(|p| !p.knows_settings) else { return };
        player.knows_settings = true;
        self.save(Write::Preference { login: login.into(), name: KNOWS.into(), value: "yes".into() });
    }
}
