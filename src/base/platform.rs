//! What differs between the platforms: where the Viber profile and the cache are, where the machine
//! id comes from, the names of release files.
#![allow(
    unsafe_code,
    reason = "the host name, free space, a closed stdout and the SID of the user come from the C library and the Windows API"
)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
    env::var_os(name).filter(|v| !v.is_empty()).map_or_else(|| home().join(fallback), PathBuf::from)
}

/// The home directory of the user ($HOME, on Windows %USERPROFILE%); / when it is not set.
pub fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(var).filter(|v| !v.is_empty()).map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// The Viber profile of the current user.
pub fn default_profile() -> PathBuf {
    #[cfg(windows)]
    return env_dir("APPDATA", "AppData/Roaming").join("ViberPC");
    #[cfg(not(windows))]
    return home().join(os::PROFILE);
}

/// Where the settings of the user go: $XDG_CONFIG_HOME or ~/.config, ~/Library/Application Support,
/// %APPDATA%.
pub fn config_base() -> PathBuf {
    #[cfg(windows)]
    return env_dir("APPDATA", "AppData/Roaming");
    #[cfg(target_os = "macos")]
    return home().join("Library/Application Support");
    #[cfg(all(unix, not(target_os = "macos")))]
    return env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home().join(".config"), PathBuf::from);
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

/// The platform as a name: the part of release file names, else `<os>-<arch>`.
pub fn name() -> String {
    TARGET.map_or_else(|| format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH), str::to_string)
}

/// The name of this machine ("" when unknown), for the manifest of a backup copy.
pub fn hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0 as libc::c_char; 256];
        // SAFETY: gethostname writes at most buf.len() bytes into buf; the last byte stays 0, so the
        // result is NUL-terminated even when the name was cut.
        if unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len() - 1) } == 0 {
            // SAFETY: a NUL-terminated string inside buf (see above)
            let name = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
            return name.to_string_lossy().into_owned();
        }
        String::new()
    }
    #[cfg(windows)]
    {
        env::var("COMPUTERNAME").unwrap_or_default()
    }
}

/// Bytes this user may still write on the file system of `dir`; None when it cannot be told.
#[cfg(unix)]
#[allow(clippy::unnecessary_cast, reason = "the field types differ between Linux and macOS")]
pub fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs fills the zeroed struct for a NUL-terminated path; nothing is kept after the call
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some((st.f_bavail as u64).saturating_mul(st.f_frsize as u64))
}

/// Bytes this user may still write on the file system of `dir`; None when it cannot be told.
#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: a NUL-terminated wide path and one out pointer; the other two may be null
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

/// The SID of the user this process runs as, in its string form (`S-1-5-21-...`): the input of the key of
/// Windows Viber 21.6-26.0 profiles (spec 016 FR-010). None outside Windows or when it cannot be read.
#[cfg(windows)]
pub fn user_sid() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle of this process and one out pointer for the token
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    // TOKEN_USER is a pointer to the SID followed by the SID itself: ask for the size first
    let mut len = 0u32;
    // SAFETY: a size query with a null buffer; it fails with the needed length in `len`
    unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: a buffer of at least `len` bytes, aligned for TOKEN_USER
    let ok = unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) };
    let mut out = None;
    if ok != 0 {
        // SAFETY: the call filled the buffer with a TOKEN_USER
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut text: *mut u16 = std::ptr::null_mut();
        // SAFETY: a SID from the token and one out pointer; the string is freed with LocalFree below
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } != 0 && !text.is_null() {
            // SAFETY: a NUL-terminated wide string from the call
            let n = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
            out = Some(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, n) }));
            unsafe { LocalFree(text.cast()) };
        }
    }
    // SAFETY: the token handle opened above
    unsafe { CloseHandle(token) };
    out
}

#[cfg(not(windows))]
pub fn user_sid() -> Option<String> {
    None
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

/// Windows: the console window is this process's alone, as when viberdb.exe is started by a double click (not
/// from a terminal, not by a program that gave it none). Elsewhere false: a double click there gives a
/// terminal or nothing to tell it by, and programs (agents) run viberdb without a terminal too.
#[allow(unsafe_code, reason = "calls into the Windows console API")]
pub fn own_console() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::GetConsoleProcessList;
        let mut ids = [0u32; 2];
        // SAFETY: the buffer holds 2 ids and its length is passed
        unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) == 1 }
    }
    #[cfg(not(windows))]
    false
}

/// Windows: lets go of a console window that only this process uses (a task at logon runs viberdb in a
/// new console; `backup --follow --log` needs none). Elsewhere, or in a console of a terminal, nothing.
#[allow(unsafe_code, reason = "calls into the Windows console API")]
pub fn detach_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
        let mut ids = [0u32; 2];
        // SAFETY: the buffer holds 2 ids and its length is passed; FreeConsole takes no arguments
        unsafe {
            if GetConsoleProcessList(ids.as_mut_ptr(), 2) == 1 {
                FreeConsole();
            }
        }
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

    #[test]
    fn guid_from_reg_query() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Cryptography\r\n    MachineGuid    REG_SZ    5A3C1F0E-1b2C-4d5e-8F90-0123456789ab\r\n\r\n";
        assert_eq!(machine_guid(text).as_deref(), Some("5a3c1f0e1b2c4d5e8f900123456789ab"));
        assert_eq!(machine_guid("ERROR: not found"), None);
    }

    #[test]
    fn free_space_and_names() {
        let d = tempfile::tempdir().unwrap();
        assert!(free_space(d.path()).is_some_and(|n| n > 0));
        assert!(!name().is_empty());
        let _ = hostname();
    }
}
