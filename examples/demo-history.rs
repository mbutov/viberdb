//! Writes the synthetic history of the tests (tests/support/history.rs, schema 83) to the file given as the
//! argument, for checks by hand of `viberdb --plain FILE web` (spec 022 quickstart.md).
#![allow(
    clippy::unwrap_used,
    clippy::print_stderr,
    clippy::exit,
    reason = "a tool for checks by hand, not the program"
)]

#[path = "../tests/support/history.rs"]
mod history;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: cargo run --example demo-history -- FILE");
        std::process::exit(1);
    };
    history::write(std::path::Path::new(&path), history::Schema::S83);
}
