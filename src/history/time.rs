//! Times: epoch ms of Viber as local time, local times of the options as epoch ms.

use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::Value;

use crate::base::error::{Result, fail};

/// Local time of an epoch-ms timestamp, "YYYY-MM-DD HH:MM:SS".
pub fn ts_local(ms: &Value) -> String {
    let ms = ms.as_f64().unwrap_or(0.0);
    let secs = (ms / 1000.0).floor() as i64;
    match Local.timestamp_opt(secs, 0).earliest() {
        Some(t) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => String::new(),
    }
}

/// '2026-11-01' or '2026-11-01 12:30' (local time) -> epoch ms.
pub fn parse_time(s: &str) -> Result<i64> {
    let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M"))
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| d.and_hms_opt(0, 0, 0).unwrap_or_default()));
    let Ok(naive) = naive else {
        return fail(format!("bad time '{s}', use YYYY-MM-DD[ HH:MM[:SS]]"));
    };
    // a time inside a DST gap does not exist: take the same wall time an hour later
    let local = Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest());
    match local {
        Some(t) => Ok(t.timestamp_millis()),
        None => fail(format!("bad time '{s}', use YYYY-MM-DD[ HH:MM[:SS]]")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_time_formats() {
        assert!(parse_time("2026-11-01").is_ok());
        assert_eq!(parse_time("2026-11-01 12:30").unwrap() + 15000, parse_time("2026-11-01 12:30:15").unwrap());
        assert!(parse_time("01.11.2026").is_err());
    }
}
