//! The shortcut `install` puts where the system lists programs (spec 022 FR-025, the owner's choice: on every
//! install): a `.desktop` file on Linux, an application in ~/Applications on macOS, a link in the Start menu on
//! Windows. It runs `viberdb web --idle 10`: the server of the backup service when it runs, else a server of the
//! profile that ends ten minutes after its page is closed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::base::error::{IoContext, Result, fail};
use crate::base::platform;

/// The arguments the shortcut gives viberdb.
pub const ARGS: [&str; 3] = ["web", "--idle", "10"];

/// Where the shortcut of this system goes.
pub fn location() -> PathBuf {
    if cfg!(windows) {
        let roaming =
            std::env::var_os("APPDATA").map_or_else(|| platform::home().join("AppData").join("Roaming"), PathBuf::from);
        // one component at a time: the path shows with the separators of the system
        return ["Microsoft", "Windows", "Start Menu", "Programs", "viberdb.lnk"]
            .iter()
            .fold(roaming, |p, c| p.join(c));
    }
    if cfg!(target_os = "macos") {
        return platform::home().join("Applications").join("viberdb.app");
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| platform::home().join(".local").join("share"), PathBuf::from);
    data.join("applications").join("viberdb.desktop")
}

/// A value of `Exec` of a desktop entry: quoted, with `"`, `` ` ``, `$` and `\` escaped.
fn desktop_quoted(v: &str) -> String {
    let mut q = String::from('"');
    for c in v.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            q.push('\\');
        }
        q.push(c);
    }
    q.push('"');
    q
}

/// The desktop entry (freedesktop.org) of the shortcut.
pub fn desktop_entry(exe: &Path, icon: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=viberdb\n\
         GenericName=Viber history\n\
         Comment=The history of Viber in the browser (viberdb web)\n\
         Exec={} {}\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Network;Utility;\n",
        desktop_quoted(&exe.to_string_lossy()),
        ARGS.join(" "),
        icon.display()
    )
}

/// The script inside the macOS application.
pub fn mac_script(exe: &Path) -> String {
    let quoted = format!("'{}'", exe.to_string_lossy().replace('\'', "'\\''"));
    format!("#!/bin/sh\n# written by viberdb install; viberdb uninstall removes it\nexec {quoted} {}\n", ARGS.join(" "))
}

/// The Info.plist of the macOS application.
pub fn mac_plist() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>viberdb</string>
  <key>CFBundleIdentifier</key><string>io.github.mbutov.viberdb.web</string>
  <key>CFBundleName</key><string>viberdb</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{}</string>
  <key>CFBundleIconFile</key><string>viberdb</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
"#,
        env!("CARGO_PKG_VERSION")
    )
}

/// An `.icns` icon holding `png` (512x512, the type `ic09`), as macOS reads application icons.
pub fn icns(png: &[u8]) -> Vec<u8> {
    let entry = u32::try_from(png.len() + 8).unwrap_or(u32::MAX);
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(entry.saturating_add(8)).to_be_bytes());
    out.extend_from_slice(b"ic09");
    out.extend_from_slice(&entry.to_be_bytes());
    out.extend_from_slice(png);
    out
}

/// The PowerShell lines that make the Start menu link (through the Windows Script Host, present on every
/// Windows): the target, its arguments, the icon of viberdb.exe, a minimized window.
pub fn windows_script(exe: &Path, link: &Path) -> String {
    let q = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
    format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut({link}); $s.TargetPath = {exe}; \
         $s.Arguments = '{args}'; $s.IconLocation = {exe} + ',0'; $s.WindowStyle = 7; \
         $s.Description = 'The history of Viber in the browser'; $s.Save()",
        link = q(link),
        exe = q(exe),
        args = ARGS.join(" ")
    )
}

/// Makes the shortcut of `exe` (the installed binary); `data` is the data directory of `install` (the icon of
/// Linux goes there). Its path.
pub fn create(exe: &Path, data: &Path) -> Result<PathBuf> {
    let at = location();
    if let Some(dir) = at.parent() {
        fs::create_dir_all(dir).at(dir)?;
    }
    if cfg!(windows) {
        // a link made a moment ago may still be held (the search indexer, Explorer): Save() fails, a second
        // later it works (seen on Windows 11 with install run twice)
        let mut tries = 0;
        loop {
            let out = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &windows_script(exe, &at)])
                .output()?;
            tries += 1;
            if out.status.success() {
                break;
            }
            if tries == 3 {
                let said = String::from_utf8_lossy(&out.stderr);
                return fail(format!("the Start menu link was not made: {}", said.trim()));
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    } else if cfg!(target_os = "macos") {
        let macos = at.join("Contents/MacOS");
        fs::create_dir_all(&macos).at(&macos)?;
        fs::write(at.join("Contents/Info.plist"), mac_plist()).at(&at)?;
        if let Some(png) = super::files::bytes("mcpb/icon.png") {
            let resources = at.join("Contents/Resources");
            fs::create_dir_all(&resources).at(&resources)?;
            fs::write(resources.join("viberdb.icns"), icns(png)).at(&resources)?;
        }
        let script = macos.join("viberdb");
        fs::write(&script, mac_script(exe)).at(&script)?;
        crate::base::paths::chmod(&script, 0o755).at(&script)?;
    } else {
        let icon = data.join("viberdb.svg");
        if let Some(svg) = super::files::text("docs/en/assets/icon.svg") {
            fs::write(&icon, svg.as_bytes()).at(&icon)?;
        }
        fs::write(&at, desktop_entry(exe, &icon)).at(&at)?;
    }
    Ok(at)
}

/// Removes the shortcut (and the icon of Linux in `data`); its path when there was one.
pub fn remove(data: &Path) -> Result<Option<PathBuf>> {
    let at = location();
    let _ = fs::remove_file(data.join("viberdb.svg"));
    if at.is_dir() {
        fs::remove_dir_all(&at).at(&at)?;
    } else if at.exists() {
        fs::remove_file(&at).at(&at)?;
    } else {
        return Ok(None);
    }
    Ok(Some(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_of_each_system() {
        let exe = Path::new("/home/me/my bin/vi$ber\"db");
        let entry = desktop_entry(exe, Path::new("/home/me/.local/share/viberdb/viberdb.svg"));
        assert!(entry.contains("Exec=\"/home/me/my bin/vi\\$ber\\\"db\" web --idle 10\n"), "{entry}");
        assert!(
            entry.contains("Terminal=false\n") && entry.contains("Icon=/home/me/.local/share/viberdb/viberdb.svg\n")
        );
        let script = mac_script(Path::new("/Users/me/it's/viberdb"));
        assert!(script.ends_with("exec '/Users/me/it'\\''s/viberdb' web --idle 10\n"), "{script}");
        assert!(mac_plist().contains("<key>CFBundleExecutable</key><string>viberdb</string>"));
        assert!(mac_plist().contains("<key>CFBundleIconFile</key><string>viberdb</string>"));
        let icon = icns(b"PNGDATA");
        assert_eq!(&icon[..4], b"icns");
        assert_eq!(u32::from_be_bytes([icon[4], icon[5], icon[6], icon[7]]) as usize, icon.len());
        assert_eq!(&icon[8..12], b"ic09");
        let ps = windows_script(Path::new(r"C:\Users\o'neil\viberdb.exe"), Path::new(r"C:\Start\viberdb.lnk"));
        assert!(ps.contains(r"$s.TargetPath = 'C:\Users\o''neil\viberdb.exe'"), "{ps}");
        assert!(ps.contains("$s.Arguments = 'web --idle 10'") && ps.contains("$s.WindowStyle = 7"), "{ps}");
    }
}
