//! The archive of the files the binary carries (src/setup/files.rs): one deflate stream of records
//! `path length (u32 LE), path, text length (u32 LE), text`, in the order of build.rs. build.rs packs it,
//! the program unpacks it once, on the first use of a file.

use std::io::{Read, Write};

/// The archive of `files` (path, text).
#[allow(dead_code, reason = "build.rs packs, the program only unpacks")]
pub fn pack(files: &[(String, String)]) -> std::io::Result<Vec<u8>> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    for (path, text) in files {
        for part in [path.as_bytes(), text.as_bytes()] {
            let len = u32::try_from(part.len()).map_err(|_| std::io::Error::other("a file over 4 GB"))?;
            z.write_all(&len.to_le_bytes())?;
            z.write_all(part)?;
        }
    }
    z.finish()
}

/// The files of an archive, None when it is damaged.
#[allow(dead_code, reason = "build.rs packs, the program only unpacks")]
pub fn unpack(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(bytes).read_to_end(&mut raw).ok()?;
    let mut out = Vec::new();
    let mut at = 0;
    while at < raw.len() {
        let path = field(&raw, &mut at)?;
        out.push((path, field(&raw, &mut at)?));
    }
    Some(out)
}

/// The string at `at` (its length first), and `at` moved past it.
#[allow(dead_code, reason = "build.rs packs, the program only unpacks")]
fn field(raw: &[u8], at: &mut usize) -> Option<String> {
    let len = u32::from_le_bytes(raw.get(*at..*at + 4)?.try_into().ok()?) as usize;
    let s = String::from_utf8(raw.get(*at + 4..*at + 4 + len)?.to_vec()).ok()?;
    *at += 4 + len;
    Some(s)
}
