//! An interruption (Ctrl+C; on Unix also SIGTERM and SIGHUP) while viberdb writes a file with the history
//! outside its cache (`decrypt -o`): the half-written temporary file is deleted before the process ends.
//! A process that runs until stopped (`backup --follow`) asks for a gentle stop instead: the first
//! interruption only sets a flag it looks at between two updates; a second one ends the process at once.
#![allow(unsafe_code, reason = "signal and console handlers are calls into the C library and the Windows API")]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// While it lives, an interruption deletes the file at the path.
pub struct RemoveOnInterrupt(());

impl RemoveOnInterrupt {
    pub fn new(path: &Path) -> RemoveOnInterrupt {
        os::set(Some(path));
        RemoveOnInterrupt(())
    }
}

impl Drop for RemoveOnInterrupt {
    fn drop(&mut self) {
        os::set(None);
    }
}

/// Whether the first interruption only asks to stop (set once by `gentle_stop`, for the rest of the process).
static GENTLE: AtomicBool = AtomicBool::new(false);
/// An interruption came while stops were gentle.
static STOP: AtomicBool = AtomicBool::new(false);

/// From now on the first interruption only asks to stop (`stop_asked`); a second one ends the process.
pub fn gentle_stop() {
    GENTLE.store(true, Ordering::SeqCst);
    os::set(None);
}

/// Asks the process to stop as a first interruption would (the web interface after an upgrade, spec 022).
pub fn request_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Whether an interruption asked to stop (after `gentle_stop`).
pub fn stop_asked() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// In the handler: true when the interruption is only a request to stop (the first one while gentle).
fn asks_only() -> bool {
    GENTLE.load(Ordering::SeqCst) && !STOP.swap(true, Ordering::SeqCst)
}

#[cfg(unix)]
mod os {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;
    use std::sync::Once;
    use std::sync::atomic::{AtomicPtr, Ordering};

    /// The file to delete, owned (CString::into_raw); null for none.
    static PATH: AtomicPtr<libc::c_char> = AtomicPtr::new(null_mut());
    static INSTALL: Once = Once::new();

    extern "C" fn on_signal(sig: libc::c_int) {
        // atomics only: async-signal-safe
        if super::asks_only() {
            return;
        }
        let p = PATH.swap(null_mut(), Ordering::SeqCst);
        // SAFETY: unlink, signal and raise are async-signal-safe; `p` is a NUL-terminated string that nobody
        // frees once it is out of PATH. The default action then ends the process as the signal would have.
        unsafe {
            if !p.is_null() {
                libc::unlink(p);
            }
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
    }

    pub fn set(path: Option<&Path>) {
        INSTALL.call_once(|| {
            let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                // SAFETY: installs a handler that only calls async-signal-safe functions
                unsafe { libc::signal(sig, handler) };
            }
        });
        let new = path.and_then(|p| CString::new(p.as_os_str().as_bytes()).ok()).map_or(null_mut(), CString::into_raw);
        let old = PATH.swap(new, Ordering::SeqCst);
        if !old.is_null() {
            // SAFETY: `old` came from CString::into_raw above and is no longer reachable by the handler
            drop(unsafe { CString::from_raw(old) });
        }
    }
}

#[cfg(windows)]
mod os {
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, Once};

    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

    static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
    static INSTALL: Once = Once::new();

    /// Runs in a thread of its own; returning 0 lets the default handler end the process.
    unsafe extern "system" fn on_ctrl(_kind: u32) -> windows_sys::core::BOOL {
        if super::asks_only() {
            return 1;
        }
        if let Ok(mut p) = PATH.lock()
            && let Some(p) = p.take()
        {
            let _ = std::fs::remove_file(p);
        }
        0
    }

    pub fn set(path: Option<&Path>) {
        // SAFETY: registers a handler routine with the signature the system expects
        INSTALL.call_once(|| unsafe {
            SetConsoleCtrlHandler(Some(on_ctrl), 1);
        });
        if let Ok(mut p) = PATH.lock() {
            *p = path.map(Path::to_path_buf);
        }
    }
}

#[cfg(not(any(unix, windows)))]
mod os {
    pub fn set(_: Option<&std::path::Path>) {}
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A child process (this test binary itself) with a guard over a file gets SIGINT: the file is gone.
    #[test]
    fn an_interrupt_deletes_the_file() {
        if let Some(path) = std::env::var_os("VIBERDB_TEST_INTERRUPT") {
            let _guard = RemoveOnInterrupt::new(Path::new(&path));
            // SAFETY: sends SIGINT to this process
            unsafe { libc::raise(libc::SIGINT) };
            std::thread::sleep(std::time::Duration::from_secs(5));
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let part = d.path().join(".viberdb-x.part");
        std::fs::write(&part, b"half a history").unwrap();
        let exe = std::env::current_exe().unwrap();
        let st = std::process::Command::new(exe)
            .args(["--exact", "base::interrupt::tests::an_interrupt_deletes_the_file", "--nocapture"])
            .env("VIBERDB_TEST_INTERRUPT", &part)
            .output()
            .unwrap();
        assert!(!st.status.success(), "ended by the signal");
        assert!(!part.exists());
        // a guard that was dropped deletes nothing
        std::fs::write(&part, b"kept").unwrap();
        drop(RemoveOnInterrupt::new(&part));
        assert!(part.exists());
    }
}
