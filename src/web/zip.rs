//! A ZIP archive of files, each read where it is, written as it goes (spec 022 research R8): stored entries (the files of an export
//! are mostly media, already compressed), CRC-32 computed here, ZIP64 records when an entry, an offset or the count
//! passes the limits of the classic format.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The CRC-32 (IEEE) table.
const TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

/// The CRC-32 of `data` continued from `crc` (0 to start).
fn crc32(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in data {
        c = TABLE[((c ^ u32::from(b)) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

/// The files under `dir` with their names in the archive (`/`-separated, relative).
pub fn files(dir: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let path = e.path();
            if e.file_type()?.is_dir() {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(dir) {
                let name = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                out.push((name, path));
            }
        }
    }
    Ok(out)
}

/// The CRC-32 and the size of a file (a first reading).
fn crc_of(path: &Path) -> io::Result<(u32, u64)> {
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];
    let (mut crc, mut size) = (0u32, 0u64);
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok((crc, size));
        }
        crc = crc32(crc, &buf[..n]);
        size += n as u64;
    }
}

/// A writer that counts what went through it.
struct Counted<'a> {
    w: &'a mut dyn Write,
    n: u64,
}

impl Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.w.write(buf)?;
        self.n += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

/// What the central directory needs of an entry.
struct Entry {
    name: String,
    crc: u32,
    size: u64,
    offset: u64,
}

const MAX32: u64 = 0xFFFF_FFFF;

fn le16(w: &mut impl Write, v: u16) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn le32(w: &mut impl Write, v: u32) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn le64(w: &mut impl Write, v: u64) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

/// A value of a classic field: itself, or 0xFFFFFFFF when ZIP64 holds it.
fn field(v: u64) -> u32 {
    u32::try_from(v).ok().filter(|&x| u64::from(x) < MAX32).unwrap_or(u32::MAX)
}

fn name_len(name: &str) -> io::Result<u16> {
    u16::try_from(name.len()).map_err(|_| io::Error::other("a file name over 64 KB"))
}

/// The error of a file of the archive, with its name.
fn of_file(name: &str, e: &io::Error) -> io::Error {
    // never the kind: one of a network drive would look like the end of the connection
    io::Error::other(format!("{name}: {e}"))
}

/// Writes the archive of `files` (the name in it and where the file is) to `out`, sorted by name; `each` hears how
/// many files are written.
pub fn write(mut files: Vec<(String, PathBuf)>, out: &mut dyn Write, each: &mut dyn FnMut(usize)) -> io::Result<()> {
    files.sort();
    let mut w = Counted { w: out, n: 0 };
    let mut entries = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    for (name, path) in files {
        let (crc, size) = crc_of(&path).map_err(|e| of_file(&name, &e))?;
        let offset = w.n;
        let big = size >= MAX32;
        // the local header: UTF-8 names (bit 11), stored, the time of 1980-01-01
        le32(&mut w, 0x0403_4b50)?;
        le16(&mut w, if big { 45 } else { 20 })?;
        le16(&mut w, 0x0800)?;
        le16(&mut w, 0)?;
        le32(&mut w, 0x0021_0000)?;
        le32(&mut w, crc)?;
        le32(&mut w, field(size))?;
        le32(&mut w, field(size))?;
        le16(&mut w, name_len(&name)?)?;
        le16(&mut w, if big { 20 } else { 0 })?;
        w.write_all(name.as_bytes())?;
        if big {
            le16(&mut w, 1)?;
            le16(&mut w, 16)?;
            le64(&mut w, size)?;
            le64(&mut w, size)?;
        }
        let mut f = File::open(&path).map_err(|e| of_file(&name, &e))?;
        let (mut left, mut written) = (size, 0u32);
        while left > 0 {
            let n = f.read(&mut buf).map_err(|e| of_file(&name, &e))?;
            if n == 0 {
                return Err(io::Error::other(format!("{name} got shorter while it was written")));
            }
            let n = n.min(usize::try_from(left).unwrap_or(usize::MAX));
            written = crc32(written, &buf[..n]);
            w.write_all(&buf[..n])?;
            left -= n as u64;
        }
        // the files are those of the history, not copies: one may change between its two readings
        if written != crc {
            return Err(io::Error::other(format!("{name} changed while it was written")));
        }
        entries.push(Entry { name, crc, size, offset });
        each(entries.len());
    }
    central(&mut w, &entries)
}

/// The ZIP64 end of the central directory and its locator: `count` entries, the directory of `size` at `start`.
fn end64(w: &mut Counted<'_>, count: u64, size: u64, start: u64) -> io::Result<()> {
    let at = w.n;
    le32(w, 0x0606_4b50)?;
    le64(w, 44)?;
    le16(w, 45)?;
    le16(w, 45)?;
    le32(w, 0)?;
    le32(w, 0)?;
    le64(w, count)?;
    le64(w, count)?;
    le64(w, size)?;
    le64(w, start)?;
    le32(w, 0x0706_4b50)?;
    le32(w, 0)?;
    le64(w, at)?;
    le32(w, 1)?;
    Ok(())
}

/// The central directory and its end (with the ZIP64 end when needed).
fn central(w: &mut Counted<'_>, entries: &[Entry]) -> io::Result<()> {
    let start = w.n;
    for e in entries {
        let (big_size, big_off) = (e.size >= MAX32, e.offset >= MAX32);
        let extra: u16 =
            if big_size || big_off { 4 + if big_size { 16 } else { 0 } + if big_off { 8 } else { 0 } } else { 0 };
        le32(w, 0x0201_4b50)?;
        le16(w, 0x0300 | 45)?;
        le16(w, if extra > 0 { 45 } else { 20 })?;
        le16(w, 0x0800)?;
        le16(w, 0)?;
        le32(w, 0x0021_0000)?;
        le32(w, e.crc)?;
        le32(w, field(e.size))?;
        le32(w, field(e.size))?;
        le16(w, name_len(&e.name)?)?;
        le16(w, extra)?;
        le16(w, 0)?;
        le16(w, 0)?;
        le16(w, 0)?;
        // a plain file readable by its owner: the external attributes of unix (0o100600)
        le32(w, 0o100_600 << 16)?;
        le32(w, field(e.offset))?;
        w.write_all(e.name.as_bytes())?;
        if extra > 0 {
            le16(w, 1)?;
            le16(w, extra - 4)?;
            if big_size {
                le64(w, e.size)?;
                le64(w, e.size)?;
            }
            if big_off {
                le64(w, e.offset)?;
            }
        }
    }
    let (size, count) = (w.n - start, entries.len() as u64);
    if start >= MAX32 || size >= MAX32 || count >= 0xFFFF {
        end64(w, count, size, start)?;
    }
    let count16 = u16::try_from(count).ok().filter(|&c| c < 0xFFFF).unwrap_or(0xFFFF);
    le32(w, 0x0605_4b50)?;
    le16(w, 0)?;
    le16(w, 0)?;
    le16(w, count16)?;
    le16(w, count16)?;
    le32(w, field(size))?;
    le32(w, field(start))?;
    le16(w, 0)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(b: &[u8], at: usize) -> usize {
        usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    /// (name, data) of the entries, read through the central directory as an unzip tool does.
    fn read(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
        let end = zip.len() - 22;
        assert_eq!(u32_at(zip, end), 0x0605_4b50);
        let (count, mut at) = (u16_at(zip, end + 10), u32_at(zip, end + 16) as usize);
        let mut out = Vec::new();
        for _ in 0..count {
            assert_eq!(u32_at(zip, at), 0x0201_4b50);
            let (crc, size) = (u32_at(zip, at + 16), u32_at(zip, at + 20) as usize);
            let (n, extra) = (u16_at(zip, at + 28), u16_at(zip, at + 30));
            let name = String::from_utf8(zip[at + 46..at + 46 + n].to_vec()).unwrap();
            let local = u32_at(zip, at + 42) as usize;
            assert_eq!(u32_at(zip, local), 0x0403_4b50);
            let data_at = local + 30 + u16_at(zip, local + 26) + u16_at(zip, local + 28);
            let data = zip[data_at..data_at + size].to_vec();
            assert_eq!(crc32(0, &data), crc, "{name}");
            out.push((name, data));
            at += 46 + n + extra;
        }
        out
    }

    #[test]
    fn crc_of_the_check_string() {
        assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(crc32(0, b"12345"), b"6789"), 0xCBF4_3926, "continued");
    }

    #[test]
    fn a_directory_and_a_file_from_elsewhere_read_back_whole() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("chat/files")).unwrap();
        std::fs::write(d.path().join("index.html"), "<html>").unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let photo = elsewhere.path().join("photo.jpg");
        std::fs::write(&photo, vec![7u8; 100_000]).unwrap();
        std::fs::write(d.path().join("chat/empty.txt"), "").unwrap();
        let mut list = files(d.path()).unwrap();
        list.push(("chat/files/фото.jpg".into(), photo));
        let (mut zip, mut counts) = (Vec::new(), Vec::new());
        write(list, &mut zip, &mut |n| counts.push(n)).unwrap();
        assert_eq!(counts, [1, 2, 3]);
        let got = read(&zip);
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["chat/empty.txt", "chat/files/фото.jpg", "index.html"]);
        assert_eq!(got[1].1.len(), 100_000);
        assert_eq!(got[2].1, b"<html>");
    }

    #[test]
    fn a_file_that_went_away_is_named() {
        let list = vec![("chat/a.jpg".to_string(), PathBuf::from("/nonexistent/a.jpg"))];
        let e = write(list, &mut Vec::new(), &mut |_| {}).unwrap_err();
        assert!(e.to_string().starts_with("chat/a.jpg: "), "{e}");
    }

    #[test]
    fn the_limits_of_the_classic_fields() {
        assert_eq!(field(5), 5);
        assert_eq!(field(MAX32), u32::MAX);
        assert_eq!(field(MAX32 + 10), u32::MAX);
    }
}
