//! The archive of the files the binary carries (src/setup/files.rs): one deflate stream of records
//! `path length (u32 LE), path, content length (u32 LE), content`, in the order of build.rs; a content is the
//! bytes of the file (texts and the PNG icon alike). build.rs packs it,
//! the program unpacks it once, on the first use of a file.

use std::io::{Read, Write};

/// The archive of `files` (path, content).
#[allow(dead_code, reason = "build.rs packs, the program only unpacks")]
pub fn pack(files: &[(String, Vec<u8>)]) -> std::io::Result<Vec<u8>> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    for (path, content) in files {
        for part in [path.as_bytes(), content.as_slice()] {
            let len = u32::try_from(part.len()).map_err(|_| std::io::Error::other("a file over 4 GB"))?;
            z.write_all(&len.to_le_bytes())?;
            z.write_all(part)?;
        }
    }
    z.finish()
}

/// The files of an archive, None when it is damaged.
#[allow(dead_code, reason = "build.rs packs, the program only unpacks")]
pub fn unpack(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(bytes).read_to_end(&mut raw).ok()?;
    let mut out = Vec::new();
    let mut at = 0;
    while at < raw.len() {
        let path = String::from_utf8(field(&raw, &mut at)?).ok()?;
        out.push((path, field(&raw, &mut at)?));
    }
    Some(out)
}

/// The bytes at `at` (their length first), and `at` moved past them.
#[allow(dead_code, reason = "build.rs packs, the program only unpacks")]
fn field(raw: &[u8], at: &mut usize) -> Option<Vec<u8>> {
    let len = u32::from_le_bytes(raw.get(*at..*at + 4)?.try_into().ok()?) as usize;
    let b = raw.get(*at + 4..*at + 4 + len)?.to_vec();
    *at += 4 + len;
    Some(b)
}
