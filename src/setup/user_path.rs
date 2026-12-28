//! The user PATH of Windows (`HKCU\Environment`, value `Path`): `install` adds its default directory to it,
//! `uninstall` takes the entry out, the way rustup does. The system PATH is never touched.
//!
//! The editing of the value is plain text and runs (and is tested) everywhere; reading and writing the
//! registry and telling the other programs is Windows only.

use std::path::Path;

use crate::base::error::Result;

/// The value of an environment variable by its name, for `%NAME%` in an entry.
type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// `s` with each `%NAME%` replaced by the variable; unknown names stay as they are (as Windows does).
fn expand(s: &str, var: Lookup) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let Some(len) = after.find('%') else { break };
        out.push_str(&rest[..start]);
        let name = &after[..len];
        match var(name).filter(|_| !name.is_empty()) {
            Some(value) => {
                out.push_str(&value);
                rest = &after[len + 1..];
            }
            // the closing % may open the next name
            None => {
                out.push('%');
                out.push_str(name);
                rest = &after[len..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// An entry as compared: variables expanded, without quotes and trailing backslashes, `/` as `\`, lower case.
fn key(entry: &str, var: Lookup) -> String {
    let e = expand(entry.trim(), var).replace('/', "\\");
    e.trim_matches('"').trim_end_matches('\\').to_lowercase()
}

/// Whether `dir` is one of the entries of the PATH value.
fn contains(value: &str, dir: &str, var: Lookup) -> bool {
    let want = key(dir, var);
    value.split(';').any(|e| !e.trim().is_empty() && key(e, var) == want)
}

/// The value with `dir` appended at the end, the other entries as they were; None when it is there already.
pub fn added(value: &str, dir: &str, var: Lookup) -> Option<String> {
    if contains(value, dir, var) {
        return None;
    }
    if value.is_empty() {
        return Some(dir.to_string());
    }
    let sep = if value.ends_with(';') { "" } else { ";" };
    Some(format!("{value}{sep}{dir}"))
}

/// The value without the entries that are `dir`, the others in their order; None when there is none.
pub fn removed(value: &str, dir: &str, var: Lookup) -> Option<String> {
    if !contains(value, dir, var) {
        return None;
    }
    let want = key(dir, var);
    let kept: Vec<&str> = value.split(';').filter(|e| e.trim().is_empty() || key(e, var) != want).collect();
    Some(kept.join(";"))
}

/// Whether `bin` is the directory `install` uses without `--dir` (compared as PATH entries are): only that
/// one goes into the user PATH, so `upgrade` of a binary run from elsewhere (Downloads) adds nothing.
pub fn is_default(bin: &Path) -> bool {
    let var = |name: &str| std::env::var(name).ok();
    key(&bin.to_string_lossy(), &var) == key(&super::bin_dir(None).to_string_lossy(), &var)
}

/// Adds `dir` to the user PATH; true when it was not there and is now. Only on Windows.
pub fn add(dir: &Path) -> Result<bool> {
    change(dir, added)
}

/// Removes the entries of `dir` from the user PATH; true when there was one. Only on Windows.
pub fn remove(dir: &Path) -> Result<bool> {
    change(dir, removed)
}

#[cfg(not(windows))]
fn change(_: &Path, _: fn(&str, &str, Lookup) -> Option<String>) -> Result<bool> {
    Ok(false)
}

#[cfg(windows)]
fn change(dir: &Path, edit: fn(&str, &str, Lookup) -> Option<String>) -> Result<bool> {
    let var = |name: &str| std::env::var(name).ok();
    let env = registry::Environment::open()?;
    let (value, kind) = env.path()?;
    let Some(new) = edit(&value, &dir.to_string_lossy(), &var) else { return Ok(false) };
    env.set_path(&new, kind)?;
    drop(env);
    registry::broadcast();
    Ok(true)
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "the registry and the broadcast of WM_SETTINGCHANGE are the Windows API")]
mod registry {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WIN32_ERROR};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };

    use crate::base::error::{Result, fail};

    /// A text as UTF-16 with the closing 0.
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn check(rc: WIN32_ERROR, what: &str) -> Result<()> {
        if rc == ERROR_SUCCESS {
            return Ok(());
        }
        let e = std::io::Error::from_raw_os_error(i32::try_from(rc).unwrap_or(i32::MAX));
        fail(format!("the user PATH (HKCU\\Environment): {what}: {e}"))
    }

    /// The open key `HKCU\Environment`, closed when dropped.
    pub struct Environment(HKEY);

    impl Environment {
        pub fn open() -> Result<Environment> {
            let mut key: HKEY = std::ptr::null_mut();
            let name = wide("Environment");
            // SAFETY: the name is a 0-terminated UTF-16 string that lives over the call; key receives the handle
            let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, name.as_ptr(), 0, KEY_READ | KEY_WRITE, &mut key) };
            check(rc, "open")?;
            Ok(Environment(key))
        }

        /// The value `Path` and its type; an empty REG_EXPAND_SZ when there is none.
        pub fn path(&self) -> Result<(String, REG_VALUE_TYPE)> {
            let name = wide("Path");
            let (mut kind, mut len) = (0, 0);
            // SAFETY: a null data pointer asks only for the type and the size in bytes
            let rc = unsafe {
                RegQueryValueExW(self.0, name.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut len)
            };
            if rc == ERROR_FILE_NOT_FOUND {
                return Ok((String::new(), REG_EXPAND_SZ));
            }
            check(rc, "read")?;
            if kind != REG_SZ && kind != REG_EXPAND_SZ {
                return fail(format!("the user PATH (HKCU\\Environment) is of type {kind}, not a string: left as is"));
            }
            let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
            let mut size = u32::try_from(buf.len() * 2).unwrap_or(u32::MAX);
            // SAFETY: buf holds size bytes; the call writes at most that many
            let rc = unsafe {
                RegQueryValueExW(self.0, name.as_ptr(), std::ptr::null(), &mut kind, buf.as_mut_ptr().cast(), &mut size)
            };
            check(rc, "read")?;
            buf.truncate(size as usize / 2);
            let text = String::from_utf16_lossy(&buf);
            Ok((text.trim_end_matches('\0').to_string(), kind))
        }

        /// Writes the value `Path` with its type; an empty value is deleted.
        pub fn set_path(&self, value: &str, kind: REG_VALUE_TYPE) -> Result<()> {
            let name = wide("Path");
            if value.is_empty() {
                // SAFETY: the name is a 0-terminated UTF-16 string that lives over the call
                return check(unsafe { RegDeleteValueW(self.0, name.as_ptr()) }, "write");
            }
            let data = wide(value);
            let bytes = u32::try_from(data.len() * 2).unwrap_or(u32::MAX);
            // SAFETY: data holds bytes bytes, the closing 0 included, as REG_SZ and REG_EXPAND_SZ want
            let rc = unsafe { RegSetValueExW(self.0, name.as_ptr(), 0, kind, data.as_ptr().cast(), bytes) };
            check(rc, "write")
        }
    }

    impl Drop for Environment {
        fn drop(&mut self) {
            // SAFETY: the handle came from RegOpenKeyExW and is closed once
            unsafe { RegCloseKey(self.0) };
        }
    }

    /// Tells Explorer and the other windows that the environment changed: terminals started from now on see it.
    pub fn broadcast() {
        let what = wide("Environment");
        let mut result = 0usize;
        // SAFETY: lparam points to a 0-terminated UTF-16 string that lives over the call; a hung window is
        // skipped and the whole call waits at most the timeout per window
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                what.as_ptr() as LPARAM,
                SMTO_ABORTIFHUNG,
                1000,
                &mut result,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(name: &str) -> Option<String> {
        match name.to_lowercase().as_str() {
            "localappdata" => Some(r"C:\Users\me\AppData\Local".to_string()),
            "userprofile" => Some(r"C:\Users\me".to_string()),
            _ => None,
        }
    }

    const DIR: &str = r"C:\Users\me\AppData\Local\Programs\viberdb";

    #[test]
    fn variables_are_expanded_and_unknown_ones_kept() {
        assert_eq!(expand(r"%LOCALAPPDATA%\Programs", &vars), r"C:\Users\me\AppData\Local\Programs");
        assert_eq!(expand(r"%NOPE%\x;%userprofile%", &vars), r"%NOPE%\x;C:\Users\me");
        assert_eq!(expand("50%", &vars), "50%");
        assert_eq!(expand("%%a", &vars), "%%a");
        assert_eq!(expand("%a%USERPROFILE%", &vars), r"%aC:\Users\me");
    }

    #[test]
    fn the_directory_is_appended_once() {
        assert_eq!(added("", DIR, &vars).as_deref(), Some(DIR));
        let before = r"%USERPROFILE%\.cargo\bin;;C:\tools";
        let after = format!("{before};{DIR}");
        assert_eq!(added(before, DIR, &vars), Some(after.clone()));
        assert_eq!(added(&format!("{before};"), DIR, &vars), Some(after.clone()));
        // upgrade runs install again: nothing doubles
        assert_eq!(added(&after, DIR, &vars), None);
    }

    #[test]
    fn the_same_directory_written_otherwise_is_found() {
        for there in [
            r"c:\users\ME\appdata\local\programs\VIBERDB",
            r"C:\Users\me\AppData\Local\Programs\viberdb\",
            r"%LOCALAPPDATA%\Programs\viberdb",
            r"%localappdata%\Programs\viberdb\\",
            r#""C:\Users\me\AppData\Local\Programs\viberdb""#,
            "C:/Users/me/AppData/Local/Programs/viberdb",
        ] {
            assert_eq!(added(&format!(r"C:\x;{there};C:\y"), DIR, &vars), None, "{there}");
        }
        assert!(added(r"C:\Users\me\AppData\Local\Programs\viberdb2", DIR, &vars).is_some());
        assert!(added(r"%NOPE%\Programs\viberdb", DIR, &vars).is_some());
    }

    #[test]
    fn only_the_directory_is_removed() {
        let value = format!(r"%USERPROFILE%\bin;{DIR};;C:\tools;%LOCALAPPDATA%\Programs\viberdb\");
        assert_eq!(removed(&value, DIR, &vars).as_deref(), Some(r"%USERPROFILE%\bin;;C:\tools"));
        assert_eq!(removed(DIR, DIR, &vars).as_deref(), Some(""));
        assert_eq!(removed(&format!("{DIR};"), DIR, &vars).as_deref(), Some(""));
        assert_eq!(removed(r"C:\tools;C:\Users\me\AppData\Local\Programs\viberdb2", DIR, &vars), None);
        assert_eq!(removed("", DIR, &vars), None);
    }

    #[test]
    fn added_then_removed_is_the_value_before() {
        for before in ["", r"C:\a", r"C:\a;", r"C:\a;;%USERPROFILE%\b"] {
            let with = added(before, DIR, &vars).unwrap();
            let back = removed(&with, DIR, &vars).unwrap();
            assert_eq!(back.trim_end_matches(';'), before.trim_end_matches(';'), "{before:?}");
        }
    }
}
