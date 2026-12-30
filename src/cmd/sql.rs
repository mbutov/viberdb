//! `sql QUERY`: one reading statement on the decrypted copy.

use clap::Args;
use serde_json::{Map, Value};

use super::{Ctx, Status};
use crate::base::error::{Error, Result};
use crate::base::json::plain;
use crate::base::sqlite;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    // a query may begin with a comment (`-- ...`)
    #[arg(allow_hyphen_values = true)]
    pub query: String,
}

/// Pragmas `sql` may run with a table or index name as their argument.
const READ_PRAGMAS_WITH_ARGUMENT: [&str; 10] = [
    "table_info",
    "table_xinfo",
    "table_list",
    "index_list",
    "index_info",
    "index_xinfo",
    "foreign_key_list",
    "foreign_key_check",
    "integrity_check",
    "quick_check",
];
/// Pragmas `sql` may run without a value (with one they would change a setting).
const READ_PRAGMAS: [&str; 12] = [
    "user_version",
    "application_id",
    "schema_version",
    "page_size",
    "page_count",
    "freelist_count",
    "encoding",
    "compile_options",
    "database_list",
    "collation_list",
    "function_list",
    "pragma_list",
];

/// `sql` only reads (#81): the connection is read-only already, but VACUUM INTO, ATTACH, temporary tables
/// and setting pragmas would still work - VACUUM INTO writes a decrypted copy to any path. Allowed: reads,
/// SELECT, functions except load_extension, recursive CTEs, the reading pragmas listed above.
fn read_only_sql(con: &mut rusqlite::Connection) -> Result<()> {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use rusqlite::limits::Limit;
    con.execute_batch("pragma query_only = on")?;
    con.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?; // no ATTACH, and so no VACUUM INTO either
    con.authorizer(Some(|ctx: AuthContext<'_>| match ctx.action {
        AuthAction::Read { .. } | AuthAction::Select | AuthAction::Recursive => Authorization::Allow,
        AuthAction::Function { function_name } if !function_name.eq_ignore_ascii_case("load_extension") => {
            Authorization::Allow
        }
        // pragmas that only read; a value is allowed where it is an argument (a table or index name)
        AuthAction::Pragma { pragma_name, pragma_value } => {
            let name = pragma_name.to_ascii_lowercase();
            let with_argument = READ_PRAGMAS_WITH_ARGUMENT.contains(&name.as_str());
            if with_argument || (pragma_value.is_none() && READ_PRAGMAS.contains(&name.as_str())) {
                Authorization::Allow
            } else {
                Authorization::Deny
            }
        }
        _ => Authorization::Deny,
    }))?;
    Ok(())
}

/// A refused statement of `sql` explained; other errors as they are.
fn sql_error(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::AuthorizationForStatementDenied => {
            Error::Msg("sql only reads: this statement would write or change the connection".into())
        }
        other => Error::from(other),
    }
}

/// The names of the columns of a result, each its own: a repeated one gets `:1`, `:2` (as SQLite names the columns
/// of a subquery); a record has one value of a name.
fn distinct(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    for n in names {
        let mut name = n.clone();
        for i in 1.. {
            if !out.contains(&name) {
                break;
            }
            name = format!("{n}:{i}");
        }
        out.push(name);
    }
    out
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let mut o = ctx.open(sink)?;
    read_only_sql(&mut o.data.con)?;
    let mut st = o.data.con.prepare(&p.query).map_err(sql_error)?;
    let cols = distinct(&st.column_names().map(str::to_string).collect::<Vec<_>>());
    if !cols.is_empty() {
        sink.header(&cols.join("|"))?;
    }
    let mut rows = st.query([]).map_err(sql_error)?;
    while let Some(r) = rows.next().map_err(sql_error)? {
        let vals: Vec<Value> =
            (0..cols.len()).map(|i| r.get_ref(i).map(sqlite::json)).collect::<rusqlite::Result<_>>()?;
        let mut d = Map::new();
        for (c, v) in cols.iter().zip(&vals) {
            d.insert(c.clone(), v.clone());
        }
        let text: Vec<String> = vals.iter().map(|v| if v.is_null() { String::new() } else { plain(v) }).collect();
        sink.record(&Row { json: d, text: text.join("|") })?;
    }
    Ok(Status::Ok)
}
