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

/// '2026-11-01' or '2026-11-01 12:30' (local time) -> epoch ms; '@1765000300000' is the epoch ms itself (the
/// `ts` of a record: exact, for going page by page without losing the messages of one second).
pub fn parse_time(s: &str) -> Result<i64> {
    if let Some(ms) = s.strip_prefix('@') {
        return match ms.parse::<i64>() {
            Ok(ms) if ms > 0 => Ok(ms),
            _ => fail(format!("bad time '{s}', use YYYY-MM-DD[ HH:MM[:SS]] or @MS")),
        };
    }
    let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M"))
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| d.and_hms_opt(0, 0, 0).unwrap_or_default()));
    let Ok(naive) = naive else {
        return fail(format!("bad time '{s}', use YYYY-MM-DD[ HH:MM[:SS]]"));
    };
    // an hour that comes twice (the clocks go back): the first of the two. chrono does not always name it
    // `earliest`, and takes the end of the hour for a part of it, so what it found is converted back; a time inside a DST gap does not exist: the same wall time an hour later
    let first = |t: &NaiveDateTime| {
        let found = Local.from_local_datetime(t);
        let same = |l: &chrono::DateTime<Local>| Local.from_utc_datetime(&l.naive_utc()).naive_local() == *t;
        found.earliest().into_iter().chain(found.latest()).filter(same).min()
    };
    let local = first(&naive).or_else(|| first(&(naive + chrono::Duration::hours(1))));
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
        assert_eq!(parse_time("@1765000300123").unwrap(), 1_765_000_300_123);
        assert!(parse_time("@").is_err() && parse_time("@-5").is_err() && parse_time("@12x").is_err());
    }
}
