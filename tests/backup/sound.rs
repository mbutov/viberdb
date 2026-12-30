//! A backup that is not made as it was asked says so (#333): a config that cannot be read, a damaged history, a
//! file that cannot be read, a target inside the profile of Viber.

use super::*;

fn backup_fails(v: &Viber, more: &[&str]) -> String {
    let (rc, _, err) = v.run(&[&["backup", v.backup_dir().to_str().unwrap()], more].concat());
    assert_eq!(rc, 1, "{err}");
    err
}

#[test]
fn a_config_that_cannot_be_read_stops_what_writes_by_it() {
    let v = Viber::new();
    v.config("[backup]\nexclude = [\"Family\"\n");
    let err = backup_fails(&v, &[]);
    assert!(err.contains("an array without its closing ]") && err.contains("fix the config first"), "{err}");
    assert!(!v.backup_dir().join("viberdb-backup.json").exists(), "nothing was written");
    let export = v.dir.path().join("export");
    let (rc, _, err) = v.run(&["export", "10", "-o", export.to_str().unwrap()]);
    assert!(rc == 1 && err.contains("fix the config first"), "{err}");
    let (rc, _, err) = v.run(&["chats"]);
    assert!(rc == 0 && err.contains("its settings are not used"), "a command that only reads goes on: {err}");
    // the same list as TOML lets it be written
    v.config("[backup]\nexclude = [\n  'Family', # not this one\n]\n");
    v.backup(&[]);
    assert_eq!(v.copy_chats(), [10, 30], "without Family");
}

#[test]
fn empty_values_are_refused() {
    let v = Viber::new();
    for (args, name) in [(["--exclude", ""], "--exclude"), (["--include", " "], "--include"), (["--add", ""], "--add")]
    {
        let err = backup_fails(&v, &args);
        assert!(err.contains(&format!("{name} is empty")), "{err}");
    }
    let (rc, _, err) = v.run(&["backup", ""]);
    assert!(rc == 1 && err.contains("DIR is empty"), "{err}");
}

#[test]
fn a_history_cut_short_is_noticed_without_a_change_in_viber() {
    let v = Viber::new();
    v.backup(&[]);
    let (history, whole) = (v.history(), fs::read(v.history()).unwrap());
    for damaged in [&whole[..0], &whole[..whole.len() - 4096]] {
        fs::write(&history, damaged).unwrap();
        let err = backup_fails(&v, &[]);
        assert!(err.contains("is damaged. Put a whole file back"), "{err}");
        assert_eq!(fs::read(&history).unwrap().len(), damaged.len(), "it stays as it is");
    }
    fs::write(&history, &whole).unwrap();
    assert_eq!(v.backup(&[])[0]["messages"], 4);
}

#[test]
fn a_new_history_is_started_when_nothing_of_the_damaged_one_can_be_read() {
    let v = Viber::new();
    v.backup(&[]);
    let history = v.history();
    for damaged in [&b""[..], &b"not a database, whatever its name says"[..]] {
        let history = v.history();
        fs::write(&history, damaged).unwrap();
        let (rc, _, err) = v.run(&["backup", v.backup_dir().to_str().unwrap(), "--force"]);
        assert!(rc == 0 && err.contains("a new history is started"), "{err}");
        assert_eq!(fs::read(history.with_extension("db.damaged")).unwrap(), damaged, "the damaged file is kept");
        assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 3);
    }
    assert_ne!(v.history(), history);
}

#[test]
#[cfg(unix)]
fn a_file_that_cannot_be_read_is_told_and_copied_by_a_later_run() {
    use std::os::unix::fs::PermissionsExt;
    let v = with_files();
    let all = v.backup(&[])[0]["files"].as_i64().unwrap();
    let photo = v.profile.join("ViberDownloads").join("photo.jpg");
    let mode = |m| fs::set_permissions(&photo, fs::Permissions::from_mode(m)).unwrap();
    fs::remove_dir_all(v.backup_dir()).unwrap();
    fs::create_dir(v.backup_dir()).unwrap();
    mode(0o000);
    if fs::File::open(&photo).is_ok() {
        return; // root reads everything
    }
    let err = backup_fails(&v, &[]);
    assert!(err.contains("files that cannot be read are not in the copy: 1 (the first is "), "{err}");
    assert!(!v.on_copy(&["--format", "json", "messages", "Alice"]).is_empty(), "the rest is in the copy");
    mode(0o600);
    let row = &v.backup(&[])[0];
    assert!(row["files"].as_i64().unwrap() > 0 && row["missing_files"].as_i64() < Some(all), "{row}");
    assert_eq!(manifest_files(&v).len(), usize::try_from(all).unwrap(), "every file is there now");
}

#[test]
fn nothing_is_written_into_the_profile_viber_uses() {
    let v = Viber::new();
    let home = v.dir.path().join("home");
    let own = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/ViberPC")
    } else if cfg!(windows) {
        home.join("ViberPC")
    } else {
        home.join(".ViberPC")
    };
    fs::create_dir_all(own.join("backup")).unwrap();
    let inside = |name: &str| own.join(name).to_str().unwrap().to_string();
    let plain = v.plain.to_str().unwrap();
    let profile = v.profile.to_str().unwrap();
    for args in [
        vec!["--profile", profile, "backup", &inside("backup")],
        vec!["--profile", profile, "decrypt", "-o", &inside("viber.db")],
        vec!["--profile", profile, "export", "10", "-o", &inside("new/export")],
        vec!["--plain", plain, "contacts", "-o", &inside("contacts.csv")],
        vec!["--profile", profile, "attachments", "--copy-to", &inside("files")],
    ] {
        let r = Command::new(BIN)
            .args(&args)
            .env("HOME", &home)
            .env("APPDATA", &home)
            .env("XDG_CACHE_HOME", v.cache())
            .env("VIBERDB_CONFIG", v.dir.path().join("config.toml"))
            .output()
            .unwrap();
        let err = String::from_utf8(r.stderr).unwrap();
        assert!(!r.status.success() && err.contains("inside the Viber profile"), "{args:?}: {err}");
    }
    assert_eq!(snapshot(&own).len(), 0, "no file was made");
}

#[test]
fn a_manifest_that_leads_out_of_the_copy_is_refused() {
    let v = Viber::new();
    v.backup(&[]);
    let path = v.backup_dir().join("viberdb-backup.json");
    let good = v.manifest();
    for (key, value) in [("history", "../plain.db"), ("history", "/etc/hosts"), ("id", "..")] {
        let mut m = good.clone();
        m["accounts"][0][key] = value.into();
        fs::write(&path, m.to_string()).unwrap();
        let err = backup_fails(&v, &[]);
        assert!(err.contains("is not a path inside the backup"), "{err}");
    }
}

#[test]
fn an_added_source_does_not_hide_the_deletions() {
    let mut v = Viber::new();
    v.backup(&[]);
    let source = v.dir.path().join("source");
    copy_tree(&v.backup_dir(), &source);
    v.writes("delete from Events where EventID = 2");
    let row = &v.backup(&["--add", source.to_str().unwrap()])[0];
    assert_eq!((&row["messages"], &row["deleted"]), (&4.into(), &1.into()));
}
