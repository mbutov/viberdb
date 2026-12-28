//! The command line: argv parsed by clap, the global options, stdout and stderr, exit codes. The only
//! layer that prints.

mod log;
mod source;

use std::io;
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser};

use crate::base::platform;
use crate::cmd::{Command, Ctx, Status};
use crate::mcp;
use crate::out::{Format, Out, Sink};
use crate::setup;
use crate::web;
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
    /// show the history in the browser: a web server on this machine, with a secret link (Ctrl+C stops it)
    Web(web::Params),
    /// the background check for a new release, started by other commands (spec 017)
    #[command(name = "__check-update", hide = true)]
    CheckUpdate,
}

/// The command line with every value open to a negative number: a backup copy numbers the chats and
/// contacts the profile lacks below zero (`messages -72`, `--chat -72`, `--from -5`).
fn command() -> clap::Command {
    fn negative(c: clap::Command) -> clap::Command {
        c.mut_args(|a| if a.get_action().takes_values() { a.allow_negative_numbers(true) } else { a })
            .mut_subcommands(negative)
    }
    negative(Cli::command())
}

#[expect(clippy::print_stdout, reason = "the entry of the program prints --version")]
pub fn main() -> ExitCode {
    let a = match command().try_get_matches().and_then(|mut m| Cli::from_arg_matches_mut(&mut m)) {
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
        other => return entry(other, a.src),
    };
    let (stdout, stderr): (Box<dyn io::Write>, Box<dyn io::Write>) = match cmd.log_file() {
        None => (Box::new(io::stdout()), Box::new(io::stderr())),
        Some(f) => match log::open(f) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = io::Write::write_fmt(&mut io::stderr(), format_args!("viberdb: {e}\n"));
                return ExitCode::from(1);
            }
        },
    };
    let mut out = Out::new(a.format, stdout, stderr, platform::stdout_closed);
    // the commands that install, upgrade or print the docs neither check nor suggest (spec 017)
    if !matches!(cmd.name(), "docs" | "install" | "upgrade" | "uninstall") {
        for line in update_check(Some(cmd.name())) {
            out.note(&line);
        }
        if let Some(line) = setup::update::web_hint(io::IsTerminal::is_terminal(&io::stderr())) {
            out.note(&line);
        }
    }
    let checked = cmd.check(a.src.plain.is_some(), a.src.backup.is_some());
    if checked.is_ok() {
        start_service_web(&cmd, &mut out);
    }
    let ctx = Ctx { source: a.src.spec(), cancel: None };
    let r = checked.and_then(|()| cmd.run(&ctx, &mut out)).and_then(|status| {
        out.flush()?; // a closed pipe shows up here for short outputs
        Ok(status)
    });
    web::stop_tray();
    if web::upgraded() {
        // the service manager starts the new binary: an exit that is not a success (systemd on-failure, the
        // restart of the Windows task, launchd KeepAlive)
        out.note("viberdb: upgraded from the web interface; the service starts the new version");
        return ExitCode::from(75);
    }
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

/// The lines for stderr about the check for a new release (a config viberdb cannot read, a newer
/// release), and the check started in the background when it is due. `command` is None for the MCP
/// server, which prints nothing.
fn update_check(command: Option<&str>) -> Vec<String> {
    use setup::update::{Mark, due, notice};
    let (cfg, warning) = crate::base::config::load();
    let mark = Mark::load();
    if due(&cfg, &mark, chrono::Utc::now().timestamp()) {
        start_check();
    }
    if command.is_none() {
        return Vec::new();
    }
    warning.into_iter().chain(notice(&cfg, &mark)).collect()
}

/// `viberdb __check-update` as a detached process: no console, no output, not in the process group of the
/// terminal (Ctrl+C on the command does not stop it). Nobody waits for it but a thread of this process.
fn start_check() {
    use std::process::{Command, Stdio};
    let Ok(exe) = std::env::current_exe() else { return };
    let mut c = Command::new(exe);
    c.arg("__check-update").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    if let Ok(mut child) = c.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// The entries that are not commands: the servers, the background check, no command at all.
fn entry(sub: Option<Sub>, src: Source) -> ExitCode {
    match sub {
        Some(Sub::Cmd(_)) => unreachable!("commands run in main"),
        Some(Sub::Mcp(_)) => {
            let _ = update_check(None);
            serve(src)
        }
        Some(Sub::Web(p)) => {
            let _ = update_check(None);
            serve_web(src, &p)
        }
        Some(Sub::CheckUpdate) => {
            let _ = setup::update::check(chrono::Utc::now().timestamp());
            ExitCode::SUCCESS
        }
        // a double click on viberdb.exe (a console of its own): what the shortcut of `install` does
        None if platform::own_console() => {
            let args = std::iter::once("viberdb").chain(setup::shortcut::ARGS);
            match Cli::try_parse_from(args).map(|c| c.cmd) {
                Ok(Some(Sub::Web(p))) => {
                    let _ = update_check(None);
                    serve_web(src, &p)
                }
                _ => unreachable!("the arguments of the shortcut are those of `web`"),
            }
        }
        None => no_command(),
    }
}

/// No command in a terminal (or a script): the error, and the way to the browser first.
#[expect(clippy::print_stderr, reason = "the entry of the program prints the error")]
fn no_command() -> ExitCode {
    eprintln!(
        "error: a command is required\n\n\
         Usage: viberdb [OPTIONS] [COMMAND]\n\n\
         To look through the history in the browser: viberdb web\n\
         Every command: viberdb --help; the documentation: https://mbutov.github.io/viberdb/"
    );
    ExitCode::from(1)
}

/// `viberdb web`: the server until Ctrl+C; the link on stderr, the browser opened on it.
#[expect(clippy::print_stderr, reason = "the entry of the program prints the link and the error of the server")]
fn serve_web(src: Source, params: &web::Params) -> ExitCode {
    if src.plain.is_some() && src.backup.is_some() {
        eprintln!("viberdb: --backup and --plain cannot be used together");
        return ExitCode::from(1);
    }
    let open = !params.no_open;
    let network = web::is_network(params);
    let ready = |link: &str, started: web::Started, once: Option<&str>| {
        match started {
            web::Started::New => {
                if network {
                    eprintln!(
                        "viberdb: WARNING: the history is reachable from the network, with the password, and the \
                         connection is not encrypted; from outside the home use a VPN or an ssh tunnel, not an open port"
                    );
                }
                eprintln!("viberdb: the history is at {link} (Ctrl+C stops)");
            }
            web::Started::Running => eprintln!("viberdb: the history is already open at {link} (another viberdb web)"),
        }
        // the browser gets a link that opens one session: its command line is seen by other users
        match once.map(setup::browser::open) {
            _ if !open => {}
            Some(Ok(())) => {}
            Some(Err(e)) => eprintln!("viberdb: the browser was not opened ({e}); open the link by hand"),
            None => eprintln!("viberdb: the server gave no one-time link for the browser; open the link by hand"),
        }
    };
    if params.link || params.new_secret {
        return web_link(params.new_secret);
    }
    let default_source = src.is_default();
    match web::serve(src.spec(), params, default_source, ready) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("viberdb web: {e}");
            ExitCode::from(1)
        }
    }
}

/// `viberdb web --link` / `--new-secret`: the link of the service's web interface on stdout.
#[expect(clippy::print_stdout, clippy::print_stderr, reason = "the entry of the program prints the link")]
fn web_link(renew: bool) -> ExitCode {
    match web::service_link(renew) {
        Ok((link, running)) => {
            println!("{link}");
            if !running {
                eprintln!(
                    "viberdb: the backup service does not serve the web interface now (viberdb install --service backup DIR --web)"
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("viberdb web: {e}");
            ExitCode::from(1)
        }
    }
}

/// `backup --follow` with `--web` or `[backup] web`: the web interface of the copy in a thread (spec 022 US8);
/// a port that cannot be bound is a note, the backup goes on.
fn start_service_web(cmd: &Command, out: &mut Out) {
    let Command::Backup(p) = cmd else { return };
    let (cfg, _) = crate::base::config::load();
    if !p.follow || !(p.web || cfg.backup_web) {
        return;
    }
    let started = crate::cmd::follow_dir(p).and_then(|dir| web::start_service(dir, p.web_port));
    match started {
        Ok(addr) => out
            .note(&format!("viberdb: the web interface of the copy is at {addr} (viberdb web --link prints the link)")),
        Err(e) => out.note(&format!("viberdb: no web interface: {e}")),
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
