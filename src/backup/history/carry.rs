//! The rows of the previous history written into the new one: the maps of ids as temporary tables, the
//! tables of Viber carried over (`viber::merge::carried`) and the tables of viberdb.

use rusqlite::Connection;

use super::has_table;
use super::merge::{Fate, Fated, Picked};
use super::sides::Mapping;
use crate::base::error::Result;
use crate::viber::merge::{self as sql, Id, Table};
use crate::viber::schema::{Generation, columns};

/// A temporary table `temp.<name>(old, new)` with the pairs.
fn temp_map<'a>(con: &Connection, name: &str, pairs: impl IntoIterator<Item = (&'a i64, &'a i64)>) -> Result<()> {
    con.execute_batch(&format!(
        "drop table if exists temp.{name}; create temp table {name}(old INTEGER PRIMARY KEY, new INTEGER);"
    ))?;
    let mut st = con.prepare(&format!("insert or replace into temp.{name} values (?1, ?2)"))?;
    for (o, n) in pairs {
        st.execute([o, n])?;
    }
    Ok(())
}

/// The temporary map of ids that picks the rows of a table carried over: the contacts and chats the
/// profile does not have, the messages and reactions picked.
pub(super) fn picks(of: Id) -> &'static str {
    match of {
        Id::Contact => "vdb_kept_contacts",
        Id::Chat => "vdb_kept_chats",
        Id::Event => "vdb_events",
        Id::Reaction => "vdb_reactions",
    }
}

/// The temporary map of ids that translates a column referring to other rows.
fn translates(of: Id) -> &'static str {
    match of {
        Id::Contact => "vdb_contacts",
        Id::Chat => "vdb_chats",
        Id::Event => "vdb_events",
        Id::Reaction => "vdb_reactions",
    }
}

/// Copies the rows of `old.<table>` whose key is in its pick map into `main.<table>`, with the key set to
/// the new id and the columns referring to other rows translated through their maps; only the columns
/// both tables have.
pub(super) fn carry(con: &Connection, t: &Table, pick: &str) -> Result<usize> {
    let Table { name: table, key, refs, unique, ignore, nameless, .. } = *t;
    let theirs = columns(con, "old", table)?;
    let cols: Vec<String> = columns(con, "main", table)?.into_iter().filter(|c| theirs.contains(c)).collect();
    if cols.is_empty() {
        return Ok(0);
    }
    let mut exprs: Vec<String> = cols
        .iter()
        .map(|c| match refs.iter().find(|(col, _)| col == c) {
            _ if c == key => "p.new".to_string(),
            // a unique key the profile gives to another row (an empty Number of a contact, say) is left out
            _ if unique.contains(&c.as_str()) => format!(
                "case when o.\"{c}\" in (select \"{c}\" from main.\"{table}\" where \"{c}\" is not null) then null else o.\"{c}\" end"
            ),
            Some(&(_, id)) => {
                let map = translates(id);
                format!("coalesce((select new from temp.{map} where old = o.\"{c}\"), o.\"{c}\")")
            }
            None => format!("o.\"{c}\""),
        })
        .collect();
    let mut names: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
    if nameless {
        names.push("rowid".into());
        exprs.push(sql::nameless_rowid(table));
    }
    let sql = format!(
        "insert {}into main.\"{table}\" ({}) select {} from old.\"{table}\" o join temp.{} p on p.old = o.\"{key}\"",
        if ignore { "or ignore " } else { "" },
        names.join(", "),
        exprs.join(", "),
        pick
    );
    Ok(con.execute(&sql, [])?)
}

/// The maps of ids as temporary tables (dropped by `drop_maps`).
pub(super) fn temp_maps(con: &Connection, map: &Mapping, picked: &Picked) -> Result<()> {
    temp_map(con, "vdb_contacts", &map.contacts)?;
    temp_map(con, "vdb_chats", &map.chats)?;
    temp_map(con, "vdb_kept_contacts", &map.kept_contacts)?;
    temp_map(con, "vdb_kept_chats", &map.kept_chats)?;
    temp_map(con, "vdb_events", &picked.events)?;
    temp_map(con, "vdb_reactions", &picked.reactions)
}

/// The maps of ids as temporary tables, the rows the previous content replaces deleted, then the rows of every
/// table carried over.
pub(super) fn copy_rows(con: &Connection, lay: Generation, map: &Mapping, picked: &Picked) -> Result<()> {
    temp_maps(con, map, picked)?;
    for id in &picked.replaced {
        for delete in sql::delete_message(lay) {
            con.execute(delete, [id])?;
        }
    }
    for t in sql::carried(lay) {
        carry(con, &t, picks(t.of))?;
    }
    for insert in sql::carry_metadata(con, "temp.vdb_kept_chats", "temp.vdb_contacts")? {
        con.execute(&insert, [])?;
    }
    // what only the other history knows of a contact both have (004 FR-027)
    let found = map.contacts.iter().filter(|(o, _)| !map.kept_contacts.contains_key(o));
    temp_map(con, "vdb_found_contacts", found)?;
    for update in sql::fill_contacts(con, "temp.vdb_found_contacts")? {
        con.execute(&update, [])?;
    }
    con.execute_batch("drop table temp.vdb_found_contacts")?;
    Ok(())
}

/// The side tables of the messages of `known` (id in `old`, id in the history), which the history got from a source
/// without them (004 FR-028): a message that has rows in a table keeps them.
pub(super) fn fill_sides(con: &Connection, lay: Generation, known: &[(i64, i64)]) -> Result<()> {
    for t in sql::carried(lay).iter().filter(|t| t.nameless) {
        if columns(con, "main", t.name)?.is_empty() {
            continue;
        }
        let has = super::ids(con, &format!("select \"{}\" from main.\"{}\"", t.key, t.name))?;
        temp_map(con, "vdb_known", known.iter().filter(|(_, n)| !has.contains(n)).map(|(o, n)| (o, n)))?;
        carry(con, t, "vdb_known")?;
    }
    con.execute_batch("drop table if exists temp.vdb_known")?;
    Ok(())
}

/// The marks of the messages carried over or replaced, the origin of the rows carried over and the journal
/// of members of the previous history, in the new numbering.
pub(super) fn carry_viberdb_tables(con: &Connection, fates: &[Fated], picked: &Picked) -> Result<()> {
    let mut st = con.prepare("insert or replace into main.ViberdbDeleted values (?1, ?2, ?3, ?4)")?;
    for f in fates {
        if let (Some((noticed, scope)), Some(to)) = (&f.mark, picked.events.get(&f.old_id)) {
            st.execute(rusqlite::params![to, f.token, noticed, scope])?;
        }
    }
    // the mark of a source on a row the history keeps: the earliest time it was noticed (004 FR-009)
    let mut st = con.prepare(
        "insert into main.ViberdbDeleted values (?1, ?2, ?3, ?4)
         on conflict (EventID) do update set Noticed = min(Noticed, excluded.Noticed)",
    )?;
    for f in fates {
        if let (Some((noticed, scope)), Fate::KeptMarked(to)) = (&f.mark, &f.fate) {
            st.execute(rusqlite::params![to, f.token, noticed, scope])?;
        }
    }
    if has_table(con, "old", "ViberdbOrigin")? {
        // the source of a message (spec 021) when both histories record it
        let source = crate::viber::schema::has_column(con, "old", "ViberdbOrigin", "Source")?
            && crate::viber::schema::has_column(con, "main", "ViberdbOrigin", "Source")?;
        let (col, val) = if source { (", Source", ", o.Source") } else { ("", "") };
        con.execute_batch(&format!(
            "insert or replace into main.ViberdbOrigin (EventID, Token, Schema, Profile{col})
             select p.new, o.Token, o.Schema, o.Profile{val} from old.ViberdbOrigin o
               join temp.vdb_events p on p.old = o.EventID",
        ))?;
    }
    if has_table(con, "old", "ViberdbMembers")? {
        // an event the history has already (the same member, chat, change and time) is not repeated (004 FR-025)
        con.execute_batch(
            "insert into main.ViberdbMembers (ChatID, ContactID, Change, Noticed)
             select chat, contact, change, noticed from (
               select coalesce((select new from temp.vdb_chats where old = o.ChatID), o.ChatID) chat,
                      coalesce((select new from temp.vdb_contacts where old = o.ContactID), o.ContactID) contact,
                      o.Change change, o.Noticed noticed, o.rowid r
                 from old.ViberdbMembers o) n
              where not exists (select 1 from main.ViberdbMembers m where m.ChatID = n.chat
                                and m.ContactID = n.contact and m.Change = n.change and m.Noticed = n.noticed)
              order by n.r",
        )?;
    }
    Ok(())
}

pub(super) fn drop_maps(con: &Connection) -> Result<()> {
    con.execute_batch(
        "drop table temp.vdb_contacts; drop table temp.vdb_chats; drop table temp.vdb_kept_contacts;
         drop table temp.vdb_kept_chats; drop table temp.vdb_events; drop table temp.vdb_reactions;",
    )?;
    Ok(())
}
