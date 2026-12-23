//! Digests of files as hex: md5 (files of messages, histories of a backup copy), sha256 (releases).

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use md5::Md5;
use sha2::{Digest, Sha256};

use crate::base::error::{IoContext, Result};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The digest of a file, read in pieces of 1 MiB.
fn digest<D: Digest>(path: &Path) -> io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = D::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// The md5 of a file; None when it cannot be read.
pub fn md5_file(path: &Path) -> Option<String> {
    digest::<Md5>(path).ok()
}

pub fn sha256_file(path: &Path) -> Result<String> {
    digest::<Sha256>(path).at(path)
}
