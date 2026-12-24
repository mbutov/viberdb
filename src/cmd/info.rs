//! `info`: the profile, its accounts, the key scheme, the cache and its sync, the schema, counts.

use serde_json::{Map, Value};

use super::ctx::Origin;
use super::{At, Ctx, Status};
use crate::backup;
use crate::base::error::{Error, Result};
use crate::base::json::plain;
use crate::base::paths::{abspath, show};
use crate::base::{platform, sqlite};
use crate::out::{Record, Sink};
use crate::store::cache;
use crate::viber::{schema, sql};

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
    let mut info = where_from(ctx)?;
    match counts(ctx, sink) {
        Ok(more) => info.extend(more),
        Err(Error::Io(e)) => return Err(Error::Io(e)),
        Err(e) => {
            info.insert("error".into(), Value::from(e.to_string()));
        }
    }
    info.insert("update".into(), update());
    info.insert("service".into(), service());
    info.insert("agents".into(), agents());
    let failed = info.contains_key("error");
    sink.object(&Info(info))?;
    Ok(if failed { Status::Failed } else { Status::Ok })
}

/// viberdb in the agents (spec 019): the skill files and the agents with the MCP server.
fn agents() -> Value {
    use crate::setup::agents::{AGENTS, registered, skill_files};
    let skill: Vec<String> = skill_files().iter().filter(|f| f.exists()).map(|f| show(f)).collect();
    let mcp: Vec<&str> = AGENTS.into_iter().filter(|a| registered(a)).collect();
    serde_json::json!({"skill": skill, "mcp": mcp})
}

/// The service of `install --service backup` (spec 018): its definition, the copy and the pace from the
/// config, whether it runs; null without one.
fn service() -> Value {
    use crate::setup::service::{Os, file, running};
    let os = Os::this();
    let f = file(os);
    if !f.exists() {
        return Value::Null;
    }
    let (cfg, _) = crate::base::config::load();
    serde_json::json!({
        "file": show(&f),
        "dir": cfg.backup_dir.as_deref().map(show),
        "every": cfg.backup_every.unwrap_or(60),
        "running": running(os),
    })
}

/// The check for a new release (spec 017 FR-003, FR-008): on or off, its period, the config, the newest
/// release the last check saw and whether it is newer than this binary.
fn update() -> Value {
    use crate::setup::update::{Mark, enabled};
    let (cfg, _) = crate::base::config::load();
    let mark = Mark::load();
    let checked = mark
        .checked
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string());
    serde_json::json!({
        "check": enabled(&cfg),
        "check_days": cfg.check_days,
        "config": show(&cfg.path),
        "checked": checked,
        "latest": mark.latest,
        "newer": mark.newer().is_some(),
    })
}

/// The backup copy, the plain copy or the profile with its accounts.
fn where_from(ctx: &Ctx) -> Result<Map<String, Value>> {
    let mut info = Map::new();
    match &ctx.source.at {
        At::Backup(dir) => return backup::info(dir),
        At::Plain(plain) => {
            info.insert("plain".into(), Value::from(show(&abspath(plain))));
            return Ok(info);
        }
        At::Live => {}
    }
    let prof = ctx.profile()?;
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

fn counts(ctx: &Ctx, sink: &mut dyn Sink) -> Result<Map<String, Value>> {
    let o = ctx.open(sink)?;
    let c = &o.data.con;
    let one = |sql: &str| -> Result<Value> { Ok(c.query_row(sql, [], |r| r.get_ref(0).map(sqlite::json))?) };
    let mut m = Map::new();
    match &o.origin {
        Origin::Live(l) => {
            m.insert("account".into(), Value::from(l.account.id.clone()));
        }
        Origin::Backup { entry, .. } => {
            m.insert("account".into(), Value::from(entry.id.clone()));
        }
        Origin::Plain => {}
    }
    m.insert("decrypted".into(), Value::from(show(&o.db)));
    if let Origin::Live(l) = &o.origin {
        let d = &l.decrypted;
        let r = &d.report;
        m.insert("key_scheme".into(), Value::from(d.key_scheme));
        // spec 016 FR-003: an open database or SEE, and its page reserve (12 for a new SEE database)
        if let Some(meta) = d.cache.load_meta() {
            m.insert("db_format".into(), Value::from(if meta.encrypted { "see" } else { "plain" }));
            m.insert("page_reserve".into(), Value::from(meta.reserve));
        }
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
    // spec 014 FR-008: the schema (the last row of Versions, e.g. 69.0.0.0 -> 69; the string of a string
    // schema such as 13.9.0.2) and the Viber that wrote last
    let schema = schema::version_text(c, "main");
    let shown = match (schema.as_deref().and_then(schema::number), &schema) {
        (Some(n), _) => Value::from(n),
        (None, Some(text)) => Value::from(text.clone()),
        (None, None) => Value::Null,
    };
    m.insert("schema_version".into(), shown);
    m.insert("schema_described".into(), Value::Bool(schema::described(schema.as_deref())));
    m.insert("viber_version".into(), schema::viber_version(c, "main").map_or(Value::Null, Value::from));
    m.insert("events".into(), one(sql::COUNT_EVENTS)?);
    m.insert("chats".into(), one(sql::COUNT_CHATS)?);
    m.insert("contacts".into(), one(sql::COUNT_CONTACTS)?);
    m.insert("last_event".into(), one(sql::LAST_EVENT_TIME)?);
    Ok(m)
}
