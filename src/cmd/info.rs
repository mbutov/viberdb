//! `info`: the profile, its accounts, the key scheme, the cache and its sync, the schema, counts.

use serde_json::{Map, Value};

use super::{Ctx, Source, Status};
use crate::base::error::{Error, Result};
use crate::base::json::plain;
use crate::base::paths::{abspath, show};
use crate::base::{platform, sqlite};
use crate::out::{Record, Sink};
use crate::store::{backup, cache};

/// Schemas of the account database described in docs/en/schema.md.
const DESCRIBED_SCHEMAS: [i64; 3] = [69, 83, 85];

/// What `info` found: one object.
struct Info(Map<String, Value>);

impl Record for Info {
    fn json(&self) -> Map<String, Value> {
        self.0.clone()
    }

    fn text(&self) -> String {
        let mut lines = Vec::new();
        for (k, v) in &self.0 {
            if k == "accounts" {
                lines.extend(v.as_array().into_iter().flatten().map(account_line));
            } else {
                lines.push(format!("{k:12}: {}", plain(v)));
            }
        }
        lines.join("\n")
    }
}

/// An account of the profile or of a backup copy as a line of text.
fn account_line(acc: &Value) -> String {
    let tail = match acc.get("has_db") {
        Some(v) => format!("viber.db={}", plain(v)),
        None => format!(
            "in_profile={} schema={} messages={} state={}",
            plain(&acc["in_profile"]),
            plain(&acc["schema_version"]),
            plain(&acc["messages"]),
            plain(&acc["state"])
        ),
    };
    format!("account     : {} {} default={} {tail}", plain(&acc["id"]), plain(&acc["nick"]), plain(&acc["default"]))
}

pub fn run(ctx: &Ctx, sink: &mut dyn Sink) -> Result<Status> {
    let s = &ctx.source;
    let mut info = where_from(s)?;
    match counts(s, sink) {
        Ok(more) => info.extend(more),
        Err(Error::Io(e)) => return Err(Error::Io(e)),
        Err(e) => {
            info.insert("error".into(), Value::from(e.to_string()));
        }
    }
    let failed = info.contains_key("error");
    sink.object(&Info(info))?;
    Ok(if failed { Status::Failed } else { Status::Ok })
}

/// The backup copy, the plain copy or the profile with its accounts.
fn where_from(s: &Source) -> Result<Map<String, Value>> {
    if let Some(dir) = s.backup_dir()? {
        return backup::info(&dir);
    }
    let mut info = Map::new();
    if let Some(plain) = &s.plain {
        info.insert("plain".into(), Value::from(show(&abspath(plain))));
        return Ok(info);
    }
    let prof = s.profile()?;
    let source = if prof.machine_id_given() {
        "given"
    } else if prof.is_copy() {
        "profile/machine-id"
    } else {
        platform::MACHINE_ID_SOURCE
    };
    let accounts: Vec<Value> = prof.accounts()?.iter().map(|acc| Value::Object(acc.to_json())).collect();
    info.insert("profile".into(), Value::from(show(&prof.path)));
    info.insert("copy".into(), Value::Bool(prof.is_copy()));
    info.insert("owner".into(), Value::from(prof.owner()));
    info.insert("machine_id_source".into(), Value::from(source));
    info.insert("downloads".into(), prof.downloads_dirs().iter().map(|d| Value::from(show(d))).collect());
    info.insert("accounts".into(), Value::Array(accounts));
    Ok(info)
}

fn counts(s: &Source, sink: &mut dyn Sink) -> Result<Map<String, Value>> {
    let o = s.open(sink)?;
    let c = &o.data.con;
    let one = |sql: &str| -> Result<Value> { Ok(c.query_row(sql, [], |r| r.get_ref(0).map(sqlite::json))?) };
    let mut m = Map::new();
    if let Some(acc) = &o.account {
        m.insert("account".into(), Value::from(acc.id.clone()));
    }
    if let Some((_, entry)) = &o.backup {
        m.insert("account".into(), Value::from(entry.id.clone()));
    }
    m.insert("decrypted".into(), Value::from(show(&o.path)));
    if let Some(d) = &o.decrypted {
        let r = &d.report;
        m.insert("key_scheme".into(), Value::from(d.key_scheme));
        m.insert("cache".into(), Value::from(show(d.path())));
        m.insert("cached".into(), Value::Bool(r.sync != cache::Sync::Fresh));
        m.insert("synced".into(), Value::from(r.synced.clone()));
        m.insert("sync".into(), Value::from(r.sync.as_str()));
        let report = serde_json::json!({
            "rebuilt": r.rebuilt, "pages": r.pages, "rewritten": r.rewritten, "added": r.added, "cut": r.cut,
            "wal_frames": r.wal_frames, "attempts": r.attempts, "deleted": r.deleted,
        });
        m.insert("sync_report".into(), report);
    }
    // spec 014 FR-008: the schema (the last row of Versions, e.g. 69.0.0.0 -> 69) and the Viber that wrote last
    let schema = c
        .query_row("select VersionNumber from Versions order by rowid desc limit 1", [], |r| {
            r.get_ref(0).map(sqlite::text)
        })
        .ok()
        .and_then(|v| v.split('.').next().and_then(|n| n.trim().parse::<i64>().ok()));
    m.insert("schema_version".into(), schema.map_or(Value::Null, Value::from));
    m.insert("schema_described".into(), Value::Bool(schema.is_some_and(|v| DESCRIBED_SCHEMAS.contains(&v))));
    let viber_version =
        c.query_row("select Value from Settings where Title = 'ViberVersion'", [], |r| r.get_ref(0).map(sqlite::text));
    m.insert("viber_version".into(), viber_version.ok().map_or(Value::Null, Value::from));
    m.insert("events".into(), one("select count(*) from Events")?);
    m.insert("chats".into(), one("select count(*) from ChatInfo")?);
    m.insert("contacts".into(), one("select count(*) from Contact")?);
    m.insert("last_event".into(), one("select datetime(max(TimeStamp)/1000,'unixepoch','localtime') from Events")?);
    Ok(m)
}
