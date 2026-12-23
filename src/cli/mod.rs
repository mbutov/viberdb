//! The command line: argv parsed by clap, the global options, stdout and stderr, exit codes. The only
//! layer that prints.

mod source;

use std::io;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};

use crate::base::platform;
use crate::cmd::{Command, Ctx, Status};
use crate::mcp;
use crate::out::{Format, Out, Sink};
use crate::setup;
use source::Source;

#[derive(Parser)]
#[command(
    name = "viberdb",
    about = "Read-only access to the local history of Viber Desktop on Linux, macOS and Windows."
)]
#[command(disable_version_flag = true, subcommand_required = false)]
struct Cli {
    /// show program's version number and exit
    #[arg(long)]
    version: bool,
    #[command(flatten)]
    src: Source,
    /// output format (json = JSON Lines)
    #[arg(long, value_enum, default_value = "text", global = true)]
    format: Format,
    #[command(subcommand)]
    cmd: Option<Sub>,
}

/// The commands, and the MCP server that serves them as tools.
#[derive(clap::Subcommand)]
enum Sub {
    #[command(flatten)]
    Cmd(Box<Command>),
    /// serve the reading commands as tools of an MCP server on stdin and stdout, for agents
    Mcp(mcp::Params),
}

#[expect(clippy::print_stdout, reason = "the entry of the program prints --version")]
pub fn main() -> ExitCode {
    let a = match Cli::try_parse() {
        Ok(a) => a,
        // --help prints to stdout with 0; a wrong or removed argument exits with 1, as every error
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(u8::from(e.use_stderr()));
        }
    };
    setup::remove_stale_old();
    if a.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let cmd = match a.cmd {
        Some(Sub::Cmd(cmd)) => *cmd,
        Some(Sub::Mcp(_)) => return serve(a.src),
        None => {
            let e = Cli::command().error(clap::error::ErrorKind::MissingSubcommand, "a command is required");
            let _ = e.print();
            return ExitCode::from(1);
        }
    };
    let mut out = Out::new(a.format, Box::new(io::stdout()), Box::new(io::stderr()), platform::stdout_closed);
    let checked = cmd.check(a.src.plain.is_some(), a.src.backup.is_some());
    let ctx = Ctx { source: a.src.spec() };
    let r = checked.and_then(|()| cmd.run(&ctx, &mut out)).and_then(|status| {
        out.flush()?; // a closed pipe shows up here for short outputs
        Ok(status)
    });
    match r {
        Ok(Status::Ok) => ExitCode::SUCCESS,
        Ok(Status::Failed) => ExitCode::from(1),
        // the reader (head, less) has gone: stop quietly
        Err(e) if e.is_stop() => ExitCode::SUCCESS,
        Err(e) => {
            out.note(&format!("viberdb: {e}"));
            ExitCode::from(1)
        }
    }
}

/// `viberdb mcp`: the server until its client closes stdin.
#[expect(clippy::print_stderr, reason = "the entry of the program prints the error of the server")]
fn serve(src: Source) -> ExitCode {
    if src.plain.is_some() && src.backup.is_some() {
        eprintln!("viberdb: --backup and --plain cannot be used together");
        return ExitCode::from(1);
    }
    match mcp::serve(src.spec()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("viberdb mcp: {e}");
            ExitCode::from(1)
        }
    }
}
