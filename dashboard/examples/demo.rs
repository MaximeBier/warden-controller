//! Makes a database with invented players, to look at the page:
//! `cargo run --example demo -- FILE [SOCKET]`. With a socket, it stays there
//! and answers in place of Warden, without doing anything.

#[allow(dead_code)]
#[path = "../tests/support/mod.rs"]
mod support;

use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("the file to create");
    let db = support::newest(Path::new(&file));
    support::fill(&db);
    support::owe(&db);
    if let Some(socket) = args.next() {
        support::pretend(Path::new(&socket), |asked| println!("{asked}"));
        loop {
            std::thread::park();
        }
    }
}
