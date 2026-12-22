//! Viber libraries without an installed Viber: the .deb from the Viber CDN, only the files viberdb needs.
//!
//! The .deb is an ar archive with control.tar.* and data.tar.*; both are read as streams, and only the
//! SQLite driver and the Qt libraries are written: <cache>/viber/<version>/{lib/, plugins/sqldrivers/}
//! (the same layout as /opt/viber, so it works as --viber-dir), <cache>/viber/current -> <version>.
//! Only the latest package is kept.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, IsTerminal, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Map, Value};

use crate::error::{Error, IoContext, Result, fail};
use crate::out::json_pretty;
use crate::viber;

/// The SQLite driver inside the Linux package (relative to opt/viber).
const DRIVER: &str = "plugins/sqldrivers/libqsqlite.so";

pub const URL: &str = "https://download.cdn.viber.com/cdn/desktop/Linux/viber.deb";
/// Qt and the SEE SQLite driver are required; the other libraries Qt needs differ between builds
/// (27.3: ICU 60, double-conversion, b2; 29.7: ICU 78 only), ldd checks the result.
const REQUIRED: [&str; 2] = ["libQt6Core.so", "libQt6Sql.so"];
const OPTIONAL: [&str; 5] = ["libicui18n.so", "libicuuc.so", "libicudata.so", "libdouble-conversion.so", "libb2.so"];
const PREFIX: &str = "opt/viber/";

/// (name, offset, size) of the members of an ar archive.
fn ar_members(f: &mut File) -> Result<Vec<(String, u64, u64)>> {
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic)?;
    if &magic != b"!<arch>\n" {
        return fail("not a .deb (ar) file");
    }
    let mut out = Vec::new();
    let mut pos = 8u64;
    let mut head = [0u8; 60];
    loop {
        f.seek(SeekFrom::Start(pos))?;
        match f.read_exact(&mut head) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(out),
            Err(e) => return Err(e.into()),
        }
        let name = String::from_utf8_lossy(&head[..16]).trim().trim_end_matches('/').to_string();
        let size: u64 = String::from_utf8_lossy(&head[48..58])
            .trim()
            .parse()
            .map_err(|_| Error::Msg("broken ar header in the .deb".into()))?;
        out.push((name, pos + 60, size));
        pos += 60 + size + (size & 1);
    }
}

/// The member named `<prefix>*` (control.tar.xz, data.tar.gz, ...) as a decompressed tar stream.
fn member(deb: &Path, prefix: &str) -> Result<Box<dyn Read>> {
    let mut f = File::open(deb).at(deb)?;
    let Some((name, offset, size)) = ar_members(&mut f)?.into_iter().find(|(n, _, _)| n.starts_with(prefix)) else {
        return fail(format!("no {prefix}* in the .deb"));
    };
    f.seek(SeekFrom::Start(offset))?;
    let raw = BufReader::new(f).take(size);
    Ok(match name.rsplit('.').next() {
        Some("xz") => Box::new(liblzma::read::XzDecoder::new_multi_decoder(raw)),
        Some("gz") => Box::new(flate2::read::GzDecoder::new(raw)),
        Some("tar") => Box::new(raw),
        _ => return fail(format!("unsupported compression of {name} in the .deb")),
    })
}

fn deb_version(deb: &Path) -> Result<String> {
    let mut t = tar::Archive::new(member(deb, "control.tar")?);
    for e in t.entries()? {
        let mut e = e?;
        if e.path()?.file_name().is_some_and(|n| n == "control") {
            let mut text = String::new();
            e.read_to_string(&mut text)?;
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("Version:").map(str::trim).filter(|v| !v.is_empty()) {
                    return Ok(v.split_whitespace().next().unwrap_or(v).to_string());
                }
            }
        }
    }
    fail("no Version in the .deb control file")
}

fn wanted(rel: &str) -> bool {
    if rel == DRIVER {
        return true;
    }
    match rel.strip_prefix("lib/") {
        Some(name) => !name.contains('/') && REQUIRED.iter().chain(&OPTIONAL).any(|n| name.starts_with(n)),
        None => false,
    }
}

/// Copy the wanted files and their symlinks out of data.tar.*; nothing else is written.
fn extract(deb: &Path, dest: &Path) -> Result<()> {
    let mut found = BTreeSet::new();
    let mut t = tar::Archive::new(member(deb, "data.tar")?);
    for e in t.entries()? {
        let mut e = e?;
        let path = e.path()?.to_string_lossy().into_owned();
        let name = path.strip_prefix("./").unwrap_or(&path);
        let Some(rel) = name.strip_prefix(PREFIX).filter(|r| wanted(r)).map(str::to_string) else { continue };
        let out = dest.join(&rel);
        if let Some(d) = out.parent() {
            fs::create_dir_all(d).at(d)?;
        }
        let kind = e.header().entry_type();
        if kind.is_symlink() {
            let target = e.link_name()?.ok_or_else(|| Error::Msg(format!("{rel}: symlink without a target")))?;
            // only the file name: every link stays inside its own directory
            let target = target.file_name().ok_or_else(|| Error::Msg(format!("{rel}: bad symlink target")))?;
            symlink(target, &out).at(&out)?;
        } else if kind.is_file() {
            let mut f = File::create(&out).at(&out)?;
            io::copy(&mut e, &mut f)?;
            fs::set_permissions(&out, fs::Permissions::from_mode(0o755)).at(&out)?;
        } else {
            continue;
        }
        found.insert(rel);
    }
    let mut missing: Vec<String> = REQUIRED
        .iter()
        .filter(|n| !found.iter().any(|r| r.starts_with(&format!("lib/{n}"))))
        .map(|n| n.to_string())
        .collect();
    if !found.contains(DRIVER) {
        missing.push(DRIVER.to_string());
    }
    if !missing.is_empty() {
        return fail(format!("the .deb has no {}", missing.join(", ")));
    }
    Ok(())
}

/// Every library of the driver is found in dest/lib or in the system.
fn check_deps(dest: &Path) -> Result<()> {
    let r = Command::new("ldd")
        .arg(dest.join(DRIVER))
        .env("LD_LIBRARY_PATH", dest.join("lib"))
        .output()
        .map_err(|e| Error::Msg(format!("cannot run ldd: {e}")))?;
    let text = String::from_utf8_lossy(&r.stdout);
    let absent: BTreeSet<&str> =
        text.lines().filter(|l| l.contains("not found")).filter_map(|l| l.split_whitespace().next()).collect();
    if !absent.is_empty() {
        return fail(format!(
            "libraries not found for the Viber driver: {}",
            absent.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(())
}

fn header(resp: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

/// Download the .deb with a progress line on a terminal; the metadata to keep in viber.json.
fn download(path: &Path) -> Result<Map<String, Value>> {
    let resp = crate::net::agent().get(URL).call().map_err(|e| Error::Msg(format!("cannot download {URL}: {e}")))?;
    let last_modified = header(&resp, "last-modified");
    let total: u64 = header(&resp, "content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = resp.into_body();
    let mut r = body.as_reader();
    let mut f = File::create(path).at(path)?;
    let tty = io::stderr().is_terminal() && total > 0;
    let (mut done, mut shown) = (0u64, 0u64);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])?;
        done += n as u64;
        if tty && done - shown >= 8 << 20 {
            shown = done;
            eprint!("\r{} / {} MB", done >> 20, total >> 20);
        }
    }
    f.flush()?;
    if tty {
        crate::note!();
    }
    let mut meta = Map::new();
    meta.insert("url".into(), Value::from(URL));
    meta.insert("last_modified".into(), last_modified.map(Value::from).unwrap_or(Value::Null));
    meta.insert("size".into(), Value::from(done));
    Ok(meta)
}

/// Last-Modified and Content-Length of the package on the CDN.
fn remote_state() -> Result<(Value, Value)> {
    let resp = crate::net::agent().head(URL).call().map_err(|e| Error::Msg(e.to_string()))?;
    let lm = header(&resp, "last-modified").map(Value::from).unwrap_or(Value::Null);
    let size = header(&resp, "content-length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    Ok((lm, Value::from(size)))
}

pub struct Got {
    pub dir: PathBuf,
    pub version: String,
    pub downloaded: bool,
}

/// Download the latest Viber .deb unless it is already here.
pub fn get_viber(force: bool) -> Result<Got> {
    if !cfg!(target_os = "linux") {
        return fail("get-viber downloads the Linux package of Viber; install Viber Desktop from viber.com here");
    }
    let cache = viber::viber_cache();
    let current = viber::current();
    if !force && viber::has_driver(&current) {
        let dir = fs::canonicalize(&current).at(&current)?;
        let meta: Value = serde_json::from_str(&fs::read_to_string(dir.join("viber.json")).unwrap_or_default())
            .unwrap_or(Value::Null);
        let version = meta["version"].as_str().unwrap_or("").to_string();
        match remote_state() {
            Ok((lm, size)) if meta["last_modified"] == lm && meta["size"] == size => {
                return Ok(Got { dir, version, downloaded: false });
            }
            Ok(_) => {}
            Err(e) => {
                crate::note!("viberdb: cannot check for a newer Viber ({e}); using {version}");
                return Ok(Got { dir, version, downloaded: false });
            }
        }
    }
    fs::create_dir_all(&cache).at(&cache)?;
    let part = cache.join("viber.deb.part");
    crate::note!("downloading {URL}");
    let result = install(&cache, &part);
    let _ = fs::remove_file(&part);
    let got = result?;
    remove_old_versions(&cache, &got.version);
    Ok(got)
}

fn install(cache: &Path, part: &Path) -> Result<Got> {
    let mut meta = download(part)?;
    let version = deb_version(part)?;
    if version.contains('/') || version.starts_with('.') {
        return fail(format!("strange version {version:?} in the .deb"));
    }
    let dest = cache.join(&version);
    let work = cache.join(format!("{version}.part"));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).at(&work)?;
    extract(part, &work)?;
    check_deps(&work)?;
    fs::rename(part, work.join("viber.deb")).at(&work)?;
    meta.insert("version".into(), Value::from(version.clone()));
    meta.insert("downloaded".into(), Value::from(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()));
    fs::write(work.join("viber.json"), json_pretty(&Value::Object(meta)))?;
    let _ = fs::remove_dir_all(&dest);
    fs::rename(&work, &dest).at(&dest)?;
    let tmp_link = cache.join("current.part");
    if tmp_link.symlink_metadata().is_ok() {
        fs::remove_file(&tmp_link)?;
    }
    symlink(&version, &tmp_link).at(&tmp_link)?;
    fs::rename(&tmp_link, viber::current()).at(&tmp_link)?;
    Ok(Got { dir: dest, version, downloaded: true })
}

/// Only the latest package is kept: other version directories and leftovers of failed runs go.
fn remove_old_versions(cache: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(cache) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == keep || name == "current" {
            continue;
        }
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(&p);
        } else if name.ends_with(".part") {
            let _ = fs::remove_file(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_bytes(members: &[(&str, &[u8], Option<&str>)]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, data, link) in members {
            let mut h = tar::Header::new_gnu();
            h.set_mode(0o644);
            match link {
                Some(target) => {
                    h.set_entry_type(tar::EntryType::Symlink);
                    h.set_size(0);
                    b.append_link(&mut h, name, target).unwrap();
                }
                None => {
                    h.set_size(data.len() as u64);
                    b.append_data(&mut h, name, *data).unwrap();
                }
            }
        }
        b.into_inner().unwrap()
    }

    fn ar_bytes(members: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = b"!<arch>\n".to_vec();
        for (name, data) in members {
            let head = format!("{:16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", format!("{name}/"), 0, 0, 0, 100644, data.len());
            out.extend_from_slice(head.as_bytes());
            out.extend_from_slice(data);
            if data.len() % 2 == 1 {
                out.push(b'\n');
            }
        }
        out
    }

    fn fake_deb(path: &Path) {
        let control = tar_bytes(&[("./control", b"Package: viber\nVersion: 29.7.0.15\n", None)]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&control).unwrap();
        let data = tar_bytes(&[
            ("./opt/viber/lib/libQt6Core.so.6", b"core", None),
            ("./opt/viber/lib/libQt6Sql.so.6", b"sql", None),
            ("./opt/viber/lib/libQt6Sql.so", b"", Some("/opt/viber/lib/libQt6Sql.so.6")),
            ("./opt/viber/lib/libQt6Gui.so.6", b"gui", None),
            ("./opt/viber/plugins/sqldrivers/libqsqlite.so", b"driver", None),
            ("./opt/viber/Viber", b"app", None),
        ]);
        let mut xz = liblzma::write::XzEncoder::new(Vec::new(), 1);
        xz.write_all(&data).unwrap();
        let deb = ar_bytes(&[
            ("debian-binary", b"2.0\n".to_vec()),
            ("control.tar.gz", gz.finish().unwrap()),
            ("data.tar.xz", xz.finish().unwrap()),
        ]);
        fs::write(path, deb).unwrap();
    }

    fn files(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(root: &Path, d: &Path, out: &mut Vec<String>) {
            for e in fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if e.file_type().unwrap().is_dir() {
                    walk(root, &p, out);
                } else {
                    out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
                }
            }
        }
        walk(root, root, &mut out);
        out.sort();
        out
    }

    #[test]
    fn version_and_only_needed_files() {
        let d = tempfile::tempdir().unwrap();
        let deb = d.path().join("viber.deb");
        fake_deb(&deb);
        assert_eq!(deb_version(&deb).unwrap(), "29.7.0.15");
        let out = d.path().join("out");
        extract(&deb, &out).unwrap();
        assert_eq!(
            files(&out),
            ["lib/libQt6Core.so.6", "lib/libQt6Sql.so", "lib/libQt6Sql.so.6", "plugins/sqldrivers/libqsqlite.so"]
        );
        assert_eq!(fs::read_link(out.join("lib/libQt6Sql.so")).unwrap(), PathBuf::from("libQt6Sql.so.6"));
    }

    #[test]
    fn only_the_latest_version_is_kept() {
        let d = tempfile::tempdir().unwrap();
        for dir in ["27.3.0.1", "29.7.0.15", "29.7.0.15.part"] {
            fs::create_dir(d.path().join(dir)).unwrap();
        }
        fs::write(d.path().join("viber.deb.part"), "x").unwrap();
        symlink("29.7.0.15", d.path().join("current")).unwrap();
        remove_old_versions(d.path(), "29.7.0.15");
        let mut names: Vec<_> = fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["29.7.0.15", "current"]);
    }
}
