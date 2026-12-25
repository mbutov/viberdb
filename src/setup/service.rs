//! The continuous backup as a user service (spec 018 FR-005): a systemd user unit on Linux, a LaunchAgent
//! on macOS, a task at logon on Windows; each starts `viberdb backup --follow` with the session of the
//! user, without admin rights, and takes the directory and the pace from `[backup]` of config.toml. The
//! definitions are made for any platform (tests check all three anywhere); registering runs the tool of
//! the platform (`systemctl --user`, `launchctl`, `schtasks`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::base::error::{IoContext, Result, fail};
use crate::base::platform;

/// The name of the unit and of the task.
pub const NAME: &str = "viberdb-backup";
/// The label of the LaunchAgent.
pub const LABEL: &str = "io.github.mbutov.viberdb.backup";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Os {
    Linux,
    Mac,
    Windows,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

/// What the service runs and with what.
pub struct Spec {
    /// the installed viberdb
    pub exe: PathBuf,
    /// the config it reads (`VIBERDB_CONFIG`, so that the settings of the shell do not matter)
    pub config: PathBuf,
    /// the log file (macOS, Windows; on Linux the journal)
    pub log: PathBuf,
    /// `DOMAIN\user` for the task at logon (Windows)
    pub user: String,
    /// the uid of the user for `launchctl` (macOS)
    pub uid: u32,
}

/// A service definition: the file and the commands that register and start it, and that stop and
/// remove it (the file is removed by viberdb).
pub struct Service {
    pub file: PathBuf,
    /// the file as bytes (UTF-16 for the Task Scheduler)
    pub content: Vec<u8>,
    pub start: Vec<Vec<String>>,
    pub stop: Vec<Vec<String>>,
}

/// Where the definition goes on this platform.
pub fn file(os: Os) -> PathBuf {
    match os {
        Os::Linux => platform::config_base().join("systemd/user").join(format!("{NAME}.service")),
        Os::Mac => platform::home().join("Library/LaunchAgents").join(format!("{LABEL}.plist")),
        Os::Windows => platform::config_base().join("viberdb").join(format!("{NAME}.xml")),
    }
}

/// The log of the service when it is a file.
pub fn log_file(os: Os) -> Option<PathBuf> {
    match os {
        Os::Linux => None,
        Os::Mac => Some(platform::home().join("Library/Logs").join(format!("{NAME}.log"))),
        Os::Windows => Some(crate::base::paths::cache_dir().join(format!("{NAME}.log"))),
    }
}

/// The spec of this machine.
pub fn spec(exe: &Path) -> Spec {
    let os = Os::this();
    Spec {
        exe: exe.to_path_buf(),
        config: crate::base::config::path(),
        log: log_file(os).unwrap_or_default(),
        user: windows_user(),
        uid: uid(),
    }
}

fn windows_user() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    match std::env::var("USERDOMAIN") {
        Ok(d) if !d.is_empty() => format!("{d}\\{user}"),
        _ => user,
    }
}

/// The uid of the owner of the home directory (the user; no libc call needed).
fn uid() -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(platform::home()).map_or(0, |m| m.uid())
    }
    #[cfg(not(unix))]
    0
}

/// The definition for `os`.
pub fn definition(os: Os, s: &Spec) -> Service {
    let file = file(os);
    let v = |a: &[&str]| a.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
    match os {
        Os::Linux => {
            let unit = format!("{NAME}.service");
            Service {
                content: unit_text(s).into_bytes(),
                start: vec![
                    v(&["systemctl", "--user", "daemon-reload"]),
                    v(&["systemctl", "--user", "enable", &unit]),
                    v(&["systemctl", "--user", "restart", &unit]),
                ],
                stop: vec![v(&["systemctl", "--user", "disable", "--now", &unit])],
                file,
            }
        }
        Os::Mac => {
            let domain = format!("gui/{}", s.uid);
            let target = format!("{domain}/{LABEL}");
            let plist = file.to_string_lossy().into_owned();
            Service {
                content: plist_text(s).into_bytes(),
                start: vec![v(&["launchctl", "bootout", &target]), v(&["launchctl", "bootstrap", &domain, &plist])],
                stop: vec![v(&["launchctl", "bootout", &target])],
                file,
            }
        }
        Os::Windows => {
            let xml = file.to_string_lossy().into_owned();
            let mut content = vec![0xFF, 0xFE];
            content.extend(task_text(s).encode_utf16().flat_map(u16::to_le_bytes));
            Service {
                content,
                start: vec![
                    v(&["schtasks", "/End", "/TN", NAME]),
                    v(&["schtasks", "/Create", "/F", "/TN", NAME, "/XML", &xml]),
                    v(&["schtasks", "/Run", "/TN", NAME]),
                ],
                stop: vec![v(&["schtasks", "/End", "/TN", NAME]), v(&["schtasks", "/Delete", "/F", "/TN", NAME])],
                file,
            }
        }
    }
}

/// A value for a systemd unit: in quotes, `%` doubled (specifiers), `\` and `"` escaped.
fn systemd_quoted(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%"))
}

fn unit_text(s: &Spec) -> String {
    let env = format!("VIBERDB_CONFIG={}", s.config.display());
    format!(
        "# written by viberdb install --service; viberdb uninstall --service removes it\n\
         [Unit]\n\
         Description=viberdb: keep the backup copy of the Viber history up to date\n\
         \n\
         [Service]\n\
         ExecStart={} backup --follow\n\
         Environment={}\n\
         Restart=on-failure\n\
         RestartSec=60\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        systemd_quoted(&s.exe.to_string_lossy()),
        systemd_quoted(&env),
    )
}

/// Text for XML: `&`, `<`, `>`, `"` as entities.
fn xml(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn plist_text(s: &Spec) -> String {
    let (exe, config, log) =
        (xml(&s.exe.to_string_lossy()), xml(&s.config.to_string_lossy()), xml(&s.log.to_string_lossy()));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- written by viberdb install (the option service); viberdb uninstall removes it -->
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array><string>{exe}</string><string>backup</string><string>--follow</string><string>--log</string><string>{log}</string></array>
  <key>EnvironmentVariables</key>
  <dict><key>VIBERDB_CONFIG</key><string>{config}</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ThrottleInterval</key><integer>60</integer>
  <key>ProcessType</key><string>Background</string>
</dict>
</plist>
"#
    )
}

/// An argument of a Windows command line in quotes (paths with spaces).
fn win_quoted(v: &str) -> String {
    format!("\"{}\"", v.replace('"', "\\\""))
}

fn task_text(s: &Spec) -> String {
    let user = xml(&s.user);
    let exe = xml(&s.exe.to_string_lossy());
    let args = xml(&format!("backup --follow --log {}", win_quoted(&s.log.to_string_lossy())));
    // the config of a task at logon is %APPDATA%\viberdb\config.toml of the same user: no variable needed
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<!-- written by viberdb install (the option service); viberdb uninstall removes it -->
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>viberdb: keep the backup copy of the Viber history up to date</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure><Interval>PT1M</Interval><Count>999</Count></RestartOnFailure>
    <Hidden>true</Hidden>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{args}</Arguments></Exec></Actions>
</Task>
"#
    )
}

/// Runs a command of the platform; its output when it failed.
fn run(cmd: &[String]) -> std::result::Result<(), String> {
    let out = Command::new(&cmd[0]).args(&cmd[1..]).output().map_err(|e| format!("{}: {e}", cmd[0]))?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(format!("`{}` failed: {text}", cmd.join(" ")))
}

/// Writes the definition and starts the service. The first command of `start` may fail (nothing to stop
/// yet on macOS and Windows); the others must not.
pub fn register(svc: &Service, os: Os) -> Result<()> {
    if let Some(dir) = svc.file.parent() {
        fs::create_dir_all(dir).at(dir)?;
    }
    fs::write(&svc.file, &svc.content).at(&svc.file)?;
    let may_fail = usize::from(os != Os::Linux);
    for (i, cmd) in svc.start.iter().enumerate() {
        if let Err(e) = run(cmd)
            && i >= may_fail
        {
            return fail(e);
        }
    }
    Ok(())
}

/// Stops the service and removes its definition; false when there was none.
pub fn unregister(os: Os) -> Result<bool> {
    let f = file(os);
    if !f.exists() {
        return Ok(false);
    }
    // a task or a unit that does not run fails to stop: not a reason to keep the definition
    for cmd in &definition(os, &spec(Path::new("viberdb"))).stop {
        let _ = run(cmd);
    }
    // launchd stops the job after `bootout` returns; the service writes what it holds before it exits, and
    // a full uninstall deletes the cache right after this: wait for the end (at most STOP_WAIT)
    let started = std::time::Instant::now();
    while ends_later(os) && started.elapsed() < STOP_WAIT {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    fs::remove_file(&f).at(&f)?;
    if os == Os::Linux {
        let _ = run(&["systemctl".into(), "--user".into(), "daemon-reload".into()]);
    }
    Ok(true)
}

/// How long `unregister` waits for the service to end after it was told to stop.
const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Whether the service runs now (None: no service, or the platform tool did not answer).
pub fn running(os: Os) -> Option<bool> {
    if !file(os).exists() {
        return None;
    }
    let (cmd, args) = query(os);
    let out = Command::new(cmd).args(&args).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    Some(match os {
        Os::Linux => text.trim() == "active",
        Os::Mac => text.contains("state = running"),
        Os::Windows => text.contains("Running"),
    })
}

/// Whether the stopped service has not ended yet: the unit still active or deactivating, the launchd job
/// still loaded (until its process exits), the task still running; false when the tool does not answer.
fn ends_later(os: Os) -> bool {
    let (cmd, args) = query(os);
    let Ok(out) = Command::new(cmd).args(&args).output() else { return false };
    let text = String::from_utf8_lossy(&out.stdout);
    match os {
        Os::Linux => matches!(text.trim(), "active" | "deactivating"),
        Os::Mac => out.status.success(),
        Os::Windows => text.contains("Running"),
    }
}

/// The command that asks the platform about the service.
fn query(os: Os) -> (&'static str, Vec<String>) {
    let (cmd, args): (&str, Vec<String>) = match os {
        Os::Linux => ("systemctl", vec!["--user".into(), "is-active".into(), format!("{NAME}.service")]),
        Os::Mac => ("launchctl", vec!["print".into(), format!("gui/{}/{LABEL}", uid())]),
        Os::Windows => ("schtasks", ["/Query", "/TN", NAME, "/FO", "CSV", "/NH"].map(String::from).to_vec()),
    };
    (cmd, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec_for_tests() -> Spec {
        Spec {
            exe: PathBuf::from("/home/me/my bin/viberdb"),
            config: PathBuf::from("/home/me/.config/viberdb/config.toml"),
            log: PathBuf::from("/home/me/Library/Logs/viberdb-backup.log"),
            user: "PC\\me".into(),
            uid: 501,
        }
    }

    /// XML forbids `--` inside a comment: the Task Scheduler refuses such a task ("incorrect comment
    /// syntax"), and so may launchd.
    #[test]
    fn the_xml_comments_are_valid() {
        let s = spec_for_tests();
        let task = definition(Os::Windows, &s).content;
        let units: Vec<u16> = task[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        for text in [String::from_utf16(&units).unwrap(), String::from_utf8(definition(Os::Mac, &s).content).unwrap()] {
            for comment in text.split("<!--").skip(1) {
                let body = comment.split("-->").next().unwrap();
                assert!(!body.contains("--") && !body.ends_with('-'), "{body}");
            }
        }
    }

    #[test]
    fn a_systemd_user_unit_started_at_logon() {
        let s = spec_for_tests();
        let svc = definition(Os::Linux, &s);
        let text = String::from_utf8(svc.content).unwrap();
        assert!(text.contains("ExecStart=\"/home/me/my bin/viberdb\" backup --follow\n"), "{text}");
        assert!(text.contains("Environment=\"VIBERDB_CONFIG=/home/me/.config/viberdb/config.toml\"\n"));
        assert!(text.contains("WantedBy=default.target\n") && text.contains("Restart=on-failure\n"));
        assert_eq!(svc.start[1], ["systemctl", "--user", "enable", "viberdb-backup.service"]);
        assert_eq!(svc.stop[0], ["systemctl", "--user", "disable", "--now", "viberdb-backup.service"]);
        assert!(svc.file.ends_with("systemd/user/viberdb-backup.service"));
        assert_eq!(systemd_quoted("50%\\\"x\""), "\"50%%\\\\\\\"x\\\"\"");
    }

    #[test]
    fn a_launch_agent() {
        let s = Spec { exe: PathBuf::from("/Users/me/bin/viber&db"), ..spec_for_tests() };
        let svc = definition(Os::Mac, &s);
        let text = String::from_utf8(svc.content).unwrap();
        assert!(text.contains("<string>/Users/me/bin/viber&amp;db</string><string>backup</string><string>--follow</string><string>--log</string><string>/home/me/Library/Logs/viberdb-backup.log</string>"), "{text}");
        assert!(text.contains("<key>RunAtLoad</key><true/>"));
        assert_eq!(svc.start[1], ["launchctl", "bootstrap", "gui/501", &svc.file.to_string_lossy()]);
        assert_eq!(svc.stop[0], ["launchctl", "bootout", "gui/501/io.github.mbutov.viberdb.backup"]);
    }

    #[test]
    fn a_task_at_logon_of_the_user() {
        let s = Spec {
            exe: PathBuf::from(r"C:\Users\me\AppData\Local\Programs\viberdb\viberdb.exe"),
            log: PathBuf::from(r"C:\Users\me\AppData\Local\viberdb\viberdb-backup.log"),
            ..spec_for_tests()
        };
        let svc = definition(Os::Windows, &s);
        assert_eq!(&svc.content[..2], &[0xFF, 0xFE], "UTF-16 with its mark");
        let units: Vec<u16> = svc.content[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let text = String::from_utf16(&units).unwrap();
        assert!(text.contains("<LogonTrigger><Enabled>true</Enabled><UserId>PC\\me</UserId></LogonTrigger>"));
        assert!(text.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(text.contains(
            r"<Arguments>backup --follow --log &quot;C:\Users\me\AppData\Local\viberdb\viberdb-backup.log&quot;</Arguments>"
        ), "{text}");
        assert_eq!(svc.start[1][..5], ["schtasks", "/Create", "/F", "/TN", "viberdb-backup"]);
        assert_eq!(svc.stop[1], ["schtasks", "/Delete", "/F", "/TN", "viberdb-backup"]);
    }
}
