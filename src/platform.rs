//! What differs between the platforms: where Viber and its profile are, where the machine id
//! comes from, how the helper finds the Qt of Viber, the names of release files.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::home;

/// The platform part of release file names: viberdb-<target>, viber_see-<target>.
pub const TARGET: Option<&str> = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x86_64")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("macos-arm64")
} else {
    None
};

#[cfg(target_os = "macos")]
mod os {
    /// Under the home directory.
    pub const PROFILE: &str = "Library/Application Support/ViberPC";
    pub const CACHE: &str = "Library/Caches";
    pub const INSTALLED: &str = "/Applications/Viber.app";
    /// Inside the Viber installation.
    pub const DRIVER: &str = "Contents/PlugIns/sqldrivers/libqsqlite.dylib";
    pub const PLUGINS: &str = "Contents/PlugIns";
    pub const MACHINE_ID_SOURCE: &str = "IOPlatformUUID";
}

#[cfg(not(target_os = "macos"))]
mod os {
    pub const PROFILE: &str = ".ViberPC";
    pub const CACHE: &str = ".cache";
    pub const INSTALLED: &str = "/opt/viber";
    pub const DRIVER: &str = "plugins/sqldrivers/libqsqlite.so";
    pub const PLUGINS: &str = "plugins";
    pub const MACHINE_ID_SOURCE: &str = "/etc/machine-id";
}

pub use os::MACHINE_ID_SOURCE;

/// The Viber profile of the current user.
pub fn default_profile() -> PathBuf {
    home().join(os::PROFILE)
}

/// Where the cache directory goes: ~/.cache, ~/Library/Caches.
pub fn cache_base() -> PathBuf {
    home().join(os::CACHE)
}

/// Where an installed Viber is.
pub fn installed() -> PathBuf {
    PathBuf::from(os::INSTALLED)
}

/// The SQLite (SEE) driver of a Viber installation.
pub fn driver(viber_dir: &Path) -> PathBuf {
    viber_dir.join(os::DRIVER)
}

/// The machine id of this machine as Viber uses it in the key.
pub fn machine_id() -> String {
    if cfg!(target_os = "macos") {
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

/// Environment for the helper: where it finds the Qt libraries and plugins of Viber.
pub fn helper_env(cmd: &mut Command, viber_dir: &Path) {
    cmd.env("QT_PLUGIN_PATH", viber_dir.join(os::PLUGINS)).env("QT_QPA_PLATFORM", "offscreen");
    if cfg!(target_os = "macos") {
        // the same frameworks the driver loads, so that one QtCore is in the process
        cmd.env("DYLD_FRAMEWORK_PATH", viber_dir.join("Contents/Frameworks"));
    } else {
        let lib = viber_dir.join("lib").to_string_lossy().into_owned(); // the released helper has no rpath
        let ld = match env::var("LD_LIBRARY_PATH") {
            Ok(old) if !old.is_empty() => format!("{lib}:{old}"),
            _ => lib,
        };
        cmd.env("LD_LIBRARY_PATH", ld);
    }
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
}
