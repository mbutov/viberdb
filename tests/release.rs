//! What a release publishes carries the version of the crate (spec 019 FR-008): a version bumped in
//! Cargo.toml and forgotten elsewhere fails here, before the tag.

use std::fs;

fn crate_version() -> String {
    let toml = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    toml.lines().find_map(|l| l.strip_prefix("version = \"")).unwrap().trim_end_matches('"').to_string()
}

fn json(rel: &str) -> serde_json::Value {
    let path = format!("{}/{rel}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap()
}

#[test]
fn the_npm_package_has_the_version_of_the_crate() {
    let v = crate_version();
    assert_eq!(v, env!("CARGO_PKG_VERSION"));
    let p = json("npm/viberdb/package.json");
    assert_eq!(p["version"], v.as_str(), "npm/viberdb/package.json");
    let deps = p["optionalDependencies"].as_object().unwrap();
    let names: Vec<&str> = deps.keys().map(String::as_str).collect();
    assert_eq!(names, ["@viberdb/darwin-arm64", "@viberdb/linux-x64", "@viberdb/win32-x64"]);
    for (name, dep) in deps {
        assert_eq!(dep, v.as_str(), "{name}");
    }
}
