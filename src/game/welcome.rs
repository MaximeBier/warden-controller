//! The window a player sees on their first visit.

use super::{
    Session, text,
    windows::{OpenWindow, Row, button, cell},
};

/// What to know first. A click does it.
const FIRST: [(&str, &str); 6] = [
    ("list", "Tracks of this server"),
    ("compare", "Compare your run with a record"),
    ("secrecs", "Best time of each section"),
    ("top100", "Best players"),
    ("w", "Move or hide the panels"),
    ("help", "All commands"),
];

impl Session {
    pub(super) fn welcome(&mut self, login: &str) {
        let row = |(command, what): (&str, &str)| -> Row { vec![button(format!("/{command}"), command), cell(what)] };
        let rows: Vec<Row> = FIRST.into_iter().map(row).collect();
        let title = match text::plain(&self.hud.server.name) {
            name if name.trim().is_empty() => "Welcome!".to_owned(),
            name => format!("Welcome to {}!", name.trim()),
        };
        let window = OpenWindow::new(title, ("Icons128x128_1", "Browse"), &[0.3, 0.7], rows);
        self.open(login, window.rows_per_page(FIRST.len()));
    }
}
