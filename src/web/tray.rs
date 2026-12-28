//! The icon of the backup service in the tray of Windows (spec 022 FR-026, the owner's choice: it comes with the
//! service and `--web`): a click opens the archive in the browser; its menu opens it or stops the backup. Other
//! systems have no tray here (specs/ideas.md).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The link the icon opens: a new one-time link each time.
static LINK: OnceLock<Box<dyn Fn() -> Option<String> + Send + Sync>> = OnceLock::new();
/// Asked to go away (the process ends).
static GONE: AtomicBool = AtomicBool::new(false);

/// Shows the icon in a thread of its own; `link` gives what "Open the archive" opens.
pub fn start_tray(link: Box<dyn Fn() -> Option<String> + Send + Sync>) {
    if LINK.set(link).is_ok() {
        #[cfg(windows)]
        std::thread::spawn(win::run);
    }
}

/// Takes the icon away (the process ends): it would stay in the tray until the mouse passes over it.
pub fn stop_tray() {
    GONE.store(true, Ordering::SeqCst);
    #[cfg(windows)]
    win::wait_gone();
}

/// The texts of the menu: Russian when Windows speaks Russian.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only the tray of Windows shows them; the tests check them anywhere")
)]
fn texts(russian: bool) -> [&'static str; 3] {
    if russian {
        ["Открыть архив", "Остановить бэкап", "viberdb: резервная копия Viber"]
    } else {
        ["Open the archive", "Stop the backup", "viberdb: the backup of Viber"]
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "the tray of Windows is the Windows API: a window, its messages, Shell_NotifyIcon")]
mod win {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos,
        GetMessageW, IDI_APPLICATION, LoadIconW, MF_SEPARATOR, MF_STRING, MSG, PostQuitMessage, RegisterClassW,
        SetForegroundWindow, SetTimer, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
        WM_APP, WM_CONTEXTMENU, WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
    };

    use super::{GONE, LINK, texts};

    /// The message the icon sends to the window.
    const CALLBACK: u32 = WM_APP + 1;
    const OPEN: usize = 1;
    const STOP: usize = 2;
    /// The icon is in the tray.
    static SHOWN: AtomicBool = AtomicBool::new(false);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn russian() -> bool {
        // SAFETY: no arguments; returns the language id of the user interface
        (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 0x19
    }

    /// The icon data of `hwnd` (the icon of viberdb.exe, its resource 1).
    fn data(hwnd: HWND) -> NOTIFYICONDATAW {
        // SAFETY: a plain C struct; all-zero is its empty value
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = u32::try_from(std::mem::size_of::<NOTIFYICONDATAW>()).unwrap_or(0);
        d.hWnd = hwnd;
        d.uID = 1;
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = CALLBACK;
        // SAFETY: the module of this process; resource 1 is the icon build.rs links in, else the default icon
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            d.hIcon = LoadIconW(module, 1 as _);
            if d.hIcon.is_null() {
                d.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            }
        }
        for (i, c) in texts(russian())[2].encode_utf16().take(127).enumerate() {
            d.szTip[i] = c;
        }
        d
    }

    fn open() {
        if let Some(link) = LINK.get().and_then(|f| f()) {
            let _ = crate::setup::browser::open(&link);
        }
    }

    /// The menu at the mouse; the item chosen.
    fn menu(hwnd: HWND) {
        let [open_text, stop_text, _] = texts(russian());
        let (open_w, stop_w) = (wide(open_text), wide(stop_text));
        // SAFETY: a menu made, shown and destroyed here; the strings live until the menu is destroyed; the window
        // is ours and in the foreground so the menu closes when the user clicks elsewhere
        let chosen = unsafe {
            let m = CreatePopupMenu();
            AppendMenuW(m, MF_STRING, OPEN, open_w.as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(m, MF_STRING, STOP, stop_w.as_ptr());
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            SetForegroundWindow(hwnd);
            let id =
                TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, std::ptr::null());
            DestroyMenu(m);
            usize::try_from(id).unwrap_or(0)
        };
        match chosen {
            OPEN => open(),
            STOP => crate::base::interrupt::request_stop(),
            _ => {}
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            CALLBACK => match u32::try_from(lparam & 0xffff).unwrap_or(0) {
                WM_LBUTTONUP => open(),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                _ => {}
            },
            WM_TIMER if GONE.load(Ordering::SeqCst) || crate::base::interrupt::stop_asked() => {
                let d = data(hwnd);
                // SAFETY: the data of the icon this window added; then the loop of this thread ends
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &d);
                    PostQuitMessage(0);
                }
                SHOWN.store(false, Ordering::SeqCst);
            }
            // SAFETY: the default handling of the other messages of this window
            _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
        0
    }

    /// The window that gets the messages of the icon, the icon, and the loop of messages of this thread.
    pub fn run() {
        let class = wide("viberdb-tray");
        // SAFETY: a window class and a hidden window of this thread, an icon of that window, a timer that looks
        // for the end; the loop runs until the timer posts the quit message
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(proc);
            wc.hInstance = module;
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let title = wide("viberdb");
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }
            let d = data(hwnd);
            if Shell_NotifyIconW(NIM_ADD, &d) == 0 {
                return;
            }
            SHOWN.store(true, Ordering::SeqCst);
            SetTimer(hwnd, 1, 500, None);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// Waits (a second at most) for the icon to go.
    pub fn wait_gone() {
        let end = Instant::now() + Duration::from_secs(1);
        while SHOWN.load(Ordering::SeqCst) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_menu_in_both_languages() {
        assert_eq!(super::texts(false)[0], "Open the archive");
        assert_eq!(super::texts(true)[1], "Остановить бэкап");
    }
}
