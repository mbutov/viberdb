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

#[test]
fn the_catalog_files_have_the_version_of_the_crate() {
    let v = crate_version();
    let server = json("server.json");
    assert_eq!(
        (server["version"].as_str(), server["packages"][0]["version"].as_str()),
        (Some(v.as_str()), Some(v.as_str()))
    );
    assert_eq!(server["name"], "io.github.mbutov/viberdb");
    assert_eq!(json("npm/viberdb/package.json")["mcpName"], server["name"], "the MCP Registry checks it");
    for f in [".claude-plugin/plugin.json", "gemini-extension.json", "mcpb/manifest.json"] {
        assert_eq!(json(f)["version"], v.as_str(), "{f}");
    }
    let skill = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/skills/viberdb/SKILL.md")).unwrap();
    assert!(skill.contains(&format!("\n  version: \"{v}\"\n")), "skills/viberdb/SKILL.md");
}
