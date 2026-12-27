//! viberdb command line. Run `viberdb --help` or `viberdb <command> --help`.

mod backup;
mod base;
mod cli;
mod cmd;
mod export;
mod history;
mod mcp;
mod out;
/// Synthetic SEE databases and WAL journals for the tests, shared with the tests in tests/.
#[cfg(test)]
#[path = "../tests/support/sample.rs"]
mod sample;
mod setup;
mod store;
mod viber;
mod web;

fn main() -> std::process::ExitCode {
    cli::main()
}
