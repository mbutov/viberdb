//! Prepares the files the binary carries (see src/bundle.rs):
//! * the helper viber_see, when VIBERDB_BUNDLE_HELPER names a file (the release workflow downloads the
//!   released helper of helper/prebuilt.json and checks its sha256 first); otherwise nothing;
//! * llms-full.txt: the English pages of the documentation site in one file.

use std::env;
use std::fs;
use std::path::PathBuf;

/// The pages of llms-full.txt, in the order of the site.
const PAGES: [&str; 4] = ["index", "changes", "keys", "schema"];

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));

    println!("cargo:rerun-if-env-changed=VIBERDB_BUNDLE_HELPER");
    let helper = out.join("bundled_helper");
    match env::var_os("VIBERDB_BUNDLE_HELPER").filter(|p| !p.is_empty()) {
        Some(p) => {
            println!("cargo:rerun-if-changed={}", PathBuf::from(&p).display());
            fs::copy(&p, &helper).expect("VIBERDB_BUNDLE_HELPER: cannot read the helper");
        }
        None => fs::write(&helper, []).expect("OUT_DIR"),
    }

    let mut full = String::new();
    for page in PAGES {
        let path = format!("docs/en/{page}.md");
        println!("cargo:rerun-if-changed={path}");
        full += &fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        full += "\n";
    }
    fs::write(out.join("llms-full.txt"), full).expect("OUT_DIR");
}
