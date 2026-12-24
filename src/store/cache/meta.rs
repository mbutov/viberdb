//! `<phone>.db.json`, the metadata of the cache.

use std::io::Write;

use serde_json::{Map, Value};

use super::{Cache, persist, private_temp};
use crate::base::error::{IoContext, Result};
use crate::store::live::State;
use crate::store::see::Layout;

/// `<phone>.db.json`. Written only when a sync changed the cache.
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub format: i64,
    /// viber.db the cache is a copy of
    pub source: String,
    /// the live files as of the last sync that wrote
    pub state: State,
    pub key_scheme: String,
    pub page_size: usize,
    pub reserve: usize,
    /// viber.db is encrypted (SEE), not open; caches of earlier versions are of encrypted ones
    pub encrypted: bool,
    /// local time of the last sync that wrote, and the same as a unix time
    pub synced: String,
    pub synced_unix: i64,
    /// a sync started writing and did not finish: the cache is built anew
    pub syncing: bool,
}

impl Meta {
    pub(super) fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), self.format.into());
        m.insert("source".into(), self.source.clone().into());
        m.insert("state".into(), self.state.to_json());
        m.insert("key_scheme".into(), self.key_scheme.clone().into());
        m.insert("page_size".into(), self.page_size.into());
        m.insert("reserve".into(), self.reserve.into());
        m.insert("encrypted".into(), self.encrypted.into());
        m.insert("synced".into(), self.synced.clone().into());
        m.insert("synced_unix".into(), self.synced_unix.into());
        m.insert("syncing".into(), self.syncing.into());
        Value::Object(m)
    }

    pub(super) fn from_json(v: &Value) -> Option<Meta> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let size = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
        Some(Meta {
            format: v.get("format")?.as_i64()?,
            source: text("source")?,
            state: State::from_json(v.get("state")?)?,
            key_scheme: text("key_scheme")?,
            page_size: size("page_size")?,
            reserve: size("reserve")?,
            encrypted: v.get("encrypted").and_then(Value::as_bool).unwrap_or(true),
            synced: text("synced")?,
            synced_unix: v.get("synced_unix")?.as_i64()?,
            syncing: v.get("syncing")?.as_bool()?,
        })
    }

    pub(super) fn layout(&self) -> Layout {
        Layout { page_size: self.page_size, reserve: self.reserve }
    }

    /// Written next to the cache through a new file and a rename, so it is never half there (0600).
    pub(super) fn save(&self, cache: &Cache) -> Result<()> {
        let mut tmp = private_temp(cache, ".json")?;
        tmp.write_all(crate::base::json::json_line(&self.to_json()).as_bytes()).at(tmp.path())?;
        tmp.as_file().sync_all().at(tmp.path())?;
        persist(tmp.into_temp_path(), &cache.meta)
    }
}
