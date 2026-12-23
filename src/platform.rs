//! What differs between the platforms: where the Viber profile and the cache are, where the machine
//! id comes from, the names of release files.

#[cfg(windows)]
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::paths::home;

/// The platform part of release file names: viberdb-<target>.
pub const TARGET: Option<&str> = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x86_64")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("macos-arm64")
} else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
    Some("windows-x86_64")
} else {
    None
};

/// The suffix of executables: ".exe" on Windows.
pub const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

#[cfg(target_os = "macos")]
mod os {
    /// Under the home directory.
    pub const PROFILE: &str = "Library/Application Support/ViberPC";
    pub const CACHE: &str = "Library/Caches";
    pub const MACHINE_ID_SOURCE: &str = "IOPlatformUUID";
}

#[cfg(windows)]
mod os {
    // the profile and the cache are under %APPDATA% and %LOCALAPPDATA%, see below
    pub const MACHINE_ID_SOURCE: &str = "MachineGuid";
}

#[cfg(all(unix, not(target_os = "macos")))]
mod os {
    pub const PROFILE: &str = ".ViberPC";
    pub const CACHE: &str = ".cache";
    pub const MACHINE_ID_SOURCE: &str = "/etc/machine-id";
}

pub use os::MACHINE_ID_SOURCE;

/// A directory from the environment (%APPDATA%, %LOCALAPPDATA%), else `fallback` under the home directory.
#[cfg(windows)]
fn env_dir(name: &str, fallback: &str) -> PathBuf {
    env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(fallback))
}

/// The Viber profile of the current user.
pub fn default_profile() -> PathBuf {
    #[cfg(windows)]
    return env_dir("APPDATA", "AppData/Roaming").join("ViberPC");
    #[cfg(not(windows))]
    return home().join(os::PROFILE);
}

/// Where the cache directory goes: ~/.cache, ~/Library/Caches, %LOCALAPPDATA%.
pub fn cache_base() -> PathBuf {
    #[cfg(windows)]
    return env_dir("LOCALAPPDATA", "AppData/Local");
    #[cfg(not(windows))]
    return home().join(os::CACHE);
}

/// The machine id of this machine as Viber uses it in the key.
pub fn machine_id() -> String {
    if cfg!(windows) {
        let out =
            Command::new("reg").args(["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"]).output();
        out.ok().and_then(|o| machine_guid(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
    } else if cfg!(target_os = "macos") {
        let out = Command::new("/usr/sbin/ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output();
        out.ok().and_then(|o| ioreg_uuid(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
    } else {
        fs::read_to_string("/etc/machine-id").map(|s| s.trim().to_string()).unwrap_or_default()
    }
}

/// IOPlatformUUID from `ioreg -rd1 -c IOPlatformExpertDevice`, as printed (upper case, dashes).
pub fn ioreg_uuid(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    (!value.is_empty()).then(|| value.to_string())
}

/// MachineGuid from `reg query HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid`, the way Viber
/// uses it: without the dashes, lower case.
pub fn machine_guid(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.trim_start().starts_with("MachineGuid"))?;
    let value = line.split_whitespace().last()?;
    let id: String = value.chars().filter(|c| *c != '-').collect::<String>().to_lowercase();
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit())).then_some(id)
}

/// The reader of stdout has gone (a closed pipe), seen without writing: `watch` stops instead of waiting
/// for the next event to fail. Unix: poll(2) reports POLLERR or POLLHUP; elsewhere only a write tells.
#[cfg(unix)]
pub fn stdout_closed() -> bool {
    let mut fd = libc::pollfd { fd: libc::STDOUT_FILENO, events: 0, revents: 0 };
    // SAFETY: one valid pollfd, a zero timeout
    let n = unsafe { libc::poll(&mut fd, 1, 0) };
    n > 0 && fd.revents & (libc::POLLERR | libc::POLLHUP) != 0
}

#[cfg(not(unix))]
pub fn stdout_closed() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_from_ioreg() {
        let text = "+-o J274AP  <class IOPlatformExpertDevice, id 0x100000202>\n    {\n      \"IOPlatformSerialNumber\" = \"XYZ\"\n      \"IOPlatformUUID\" = \"0123ABCD-4567-89EF-0123-456789ABCDEF\"\n    }\n";
        assert_eq!(ioreg_uuid(text).as_deref(), Some("0123ABCD-4567-89EF-0123-456789ABCDEF"));
        assert_eq!(ioreg_uuid("nothing"), None);
    }

    #[test]
    fn guid_from_reg_query() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Cryptography\r\n    MachineGuid    REG_SZ    5A3C1F0E-1b2C-4d5e-8F90-0123456789ab\r\n\r\n";
        assert_eq!(machine_guid(text).as_deref(), Some("5a3c1f0e1b2c4d5e8f900123456789ab"));
        assert_eq!(machine_guid("ERROR: not found"), None);
    }
}
