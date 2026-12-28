//! Makes a database with invented players, to look at the page:
//! `cargo run --example demo -- FILE`

#[allow(dead_code)]
#[path = "../tests/support/mod.rs"]
mod support;

fn main() {
    let file = std::env::args().nth(1).expect("the file to create");
    support::fill(&support::with_live(std::path::Path::new(&file)));
}
