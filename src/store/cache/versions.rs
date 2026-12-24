//! `<phone>.db.pages`: the hashes of the live pages the cache was made from, for a database without nonces
//! (an open one, an encrypted one with a reserve under 12; spec 016 FR-013, research R3). 8 bytes per
//! page (the XXH64 of the live page, little-endian), in page order; zeros for a page without data. A sync
//! compares them with the hashes of the live pages, as it compares nonces otherwise.

use std::fs;
use std::io::Write;
use std::path::Path;

use super::{Cache, persist, private_temp, remove_if_there};
use crate::base::error::{IoContext, Result};
use crate::store::live::Version;

const LEN: usize = 8;

/// The hashes of `pages` pages; None when the file is missing or of another size (the cache is built anew).
pub(super) fn load(path: &Path, pages: u32) -> Option<Vec<Version>> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() != pages as usize * LEN {
        return None;
    }
    let (chunks, _) = bytes.as_chunks::<LEN>();
    Some(
        chunks
            .iter()
            .map(|c| {
                let mut v = Version::default();
                v[..LEN].copy_from_slice(c);
                v
            })
            .collect(),
    )
}

/// Writes the hashes through a new file and a rename (0600); None removes the file (a database with nonces).
pub(super) fn save(cache: &Cache, versions: Option<&[Version]>) -> Result<()> {
    let Some(versions) = versions else { return remove_if_there(&cache.hashes) };
    let mut bytes = Vec::with_capacity(versions.len() * LEN);
    for v in versions {
        bytes.extend_from_slice(&v[..LEN]);
    }
    let mut tmp = private_temp(cache, ".pages")?;
    tmp.write_all(&bytes).at(tmp.path())?;
    tmp.as_file().sync_all().at(tmp.path())?;
    persist(tmp.into_temp_path(), &cache.hashes)
}
