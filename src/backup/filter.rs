//! The chat filter of the backup copy (spec 021 FR-002): the kinds of chats it keeps, the chats it always
//! keeps (`include`) and those it never keeps (`exclude`). A chat is taken when `include` names it, or when
//! its kind is among `kinds` (every kind when `kinds` is absent) and `exclude` does not name it.

use std::collections::HashSet;

use crate::base::error::Result;
use crate::history::{Chat, Data};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatFilter {
    /// None: every kind
    pub kinds: Option<Vec<String>>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

/// The chats of one history the filter names: by `include` and by `exclude`.
struct Named {
    include: HashSet<i64>,
    exclude: HashSet<i64>,
}

impl ChatFilter {
    /// The filter of `[backup]` in the config.
    pub fn of_config(cfg: &crate::base::config::Config) -> ChatFilter {
        ChatFilter {
            kinds: cfg.backup_kinds.clone(),
            include: cfg.backup_include.clone(),
            exclude: cfg.backup_exclude.clone(),
        }
    }

    /// No filter: the copy keeps every chat, as before spec 021.
    pub fn is_default(&self) -> bool {
        self.kinds.is_none() && self.include.is_empty() && self.exclude.is_empty()
    }

    /// The filter as a stable text, empty for the default: the manifest remembers it, so that a history built
    /// under another filter is built again.
    pub fn describe(&self) -> String {
        if self.is_default() {
            return String::new();
        }
        let list = |v: &[String]| v.iter().map(|s| s.trim().to_string()).collect::<Vec<_>>().join("\u{1f}");
        format!(
            "kinds={};include={};exclude={}",
            self.kinds.as_deref().map_or_else(|| "*".to_string(), list),
            list(&self.include),
            list(&self.exclude)
        )
    }

    fn name(&self, data: &Data, ids: bool, mut note: impl FnMut(String)) -> Result<Named> {
        let mut named = Named { include: HashSet::new(), exclude: HashSet::new() };
        for (key, specs, into) in
            [("include", &self.include, &mut named.include), ("exclude", &self.exclude, &mut named.exclude)]
        {
            for spec in specs {
                let found = data.chats_named(spec, ids)?;
                match found.len() {
                    0 => note(format!("{key}: no chat is named '{}'", spec.trim())),
                    1 => {}
                    n => note(format!("{key}: '{}' names {n} chats; it applies to each of them", spec.trim())),
                }
                into.extend(found);
            }
        }
        Ok(named)
    }

    fn takes_named(&self, named: &Named, c: &Chat) -> bool {
        named.include.contains(&c.id)
            || (self.kinds.as_ref().is_none_or(|k| k.iter().any(|k| k == c.kind)) && !named.exclude.contains(&c.id))
    }

    /// The chats of `data` the filter does not take. `ids`: ids of the filter apply (the profile of this
    /// machine, or a copy made from it); a source of another machine is matched by kinds and names only.
    /// `note` gets a line for a name that names no chat or several.
    pub fn skipped(&self, data: &Data, ids: bool, note: impl FnMut(String)) -> Result<HashSet<i64>> {
        if self.is_default() {
            return Ok(HashSet::new());
        }
        let named = self.name(data, ids, note)?;
        Ok(data.chats()?.iter().filter(|c| !self.takes_named(&named, c)).map(|c| c.id).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(kinds: Option<&[&str]>, include: &[&str], exclude: &[&str]) -> ChatFilter {
        let own = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        ChatFilter { kinds: kinds.map(own), include: own(include), exclude: own(exclude) }
    }

    /// Alice (direct, 10), Family (group, 20), News (community, 30), a second "Family" (group, 40).
    fn data() -> (tempfile::TempDir, Data) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.db");
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(
                "create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT,
                                      MID TEXT);
                 create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER,
                                       PGType INTEGER);
                 create table ChatRelation(ChatID INTEGER, ContactID INTEGER, PGRole INTEGER);
                 create table Events(EventID INTEGER PRIMARY KEY, TimeStamp INTEGER, Direction INTEGER,
                                     ChatID INTEGER, ContactID INTEGER, Token INTEGER, MessageType INTEGER,
                                     Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
                 insert into Contact values (1, 'Me', '', '+375000000001', 'm1'), (2, 'Alice', '', '+375000000002', 'm2');
                 insert into ChatInfo values (10, '', 0, 0, 255), (20, 'Family', 1, 4, 255), (30, 'News', 2, 4, 3),
                                             (40, 'family', 3, 4, 255);
                 insert into ChatRelation values (10, 1, 1), (10, 2, 1), (20, 1, 1), (30, 1, 1), (40, 1, 1);",
            )
            .unwrap();
        let data = Data::open(&path, Some("375000000001")).unwrap();
        (dir, data)
    }

    fn skipped(f: &ChatFilter, ids: bool) -> (Vec<i64>, Vec<String>) {
        let (_dir, data) = data();
        let mut notes = Vec::new();
        let mut s: Vec<i64> = f.skipped(&data, ids, |n| notes.push(n)).unwrap().into_iter().collect();
        s.sort_unstable();
        (s, notes)
    }

    #[test]
    fn the_rule_of_the_filter() {
        assert_eq!(skipped(&ChatFilter::default(), true).0, Vec::<i64>::new(), "no filter, every chat");
        assert_eq!(skipped(&filter(Some(&["direct", "group"]), &[], &[]), true).0, [30], "no communities");
        assert_eq!(skipped(&filter(None, &[], &["Alice"]), true).0, [10], "all but Alice");
        assert_eq!(skipped(&filter(Some(&[]), &["News"], &[]), true).0, [10, 20, 40], "only News");
        assert_eq!(skipped(&filter(Some(&["direct"]), &["30"], &["30"]), true).0, [20, 40], "include wins");
        assert_eq!(skipped(&filter(None, &[], &["+375 00 000 00 02"]), true).0, [10], "a whole phone");
    }

    #[test]
    fn names_ids_and_notes() {
        let (s, notes) = skipped(&filter(None, &[], &["FAMILY", "Fam", "nobody"]), true);
        assert_eq!(s, [20, 40], "every chat of the exact name, no part of a name");
        assert_eq!(
            notes,
            [
                "exclude: 'FAMILY' names 2 chats; it applies to each of them",
                "exclude: no chat is named 'Fam'",
                "exclude: no chat is named 'nobody'"
            ]
        );
        assert_eq!(skipped(&filter(None, &[], &["20"]), false).0, Vec::<i64>::new(), "an id of another machine");
    }

    #[test]
    fn the_description_is_stable() {
        assert_eq!(ChatFilter::default().describe(), "");
        let f = filter(Some(&["direct"]), &["News"], &[" Shop "]);
        assert_eq!(f.describe(), "kinds=direct;include=News;exclude=Shop");
        assert_ne!(filter(None, &[], &[]).describe(), filter(Some(&[]), &[], &[]).describe());
    }
}
