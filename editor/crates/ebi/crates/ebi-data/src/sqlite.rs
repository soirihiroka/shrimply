//! Actual SQLite in-memory queries. No files, extensions, mutation, or ambient inputs.
use crate::Limits;
pub(crate) use ebi_core::sql::quote_identifier as quote;
use ebi_core::{Type, Value};

fn sql_type(ty: &Type) -> Result<&'static str, String> {
    if Type::String.accepts(ty) {
        return Ok("TEXT");
    }
    Ok(match ty {
        Type::Bool => "INTEGER",
        Type::String | Type::Fraction => "TEXT",
        Type::Numeric(_) | Type::RefinedNumeric(_) => "ANY",
        Type::Option(inner) => return sql_type(inner),
        Type::Union(_) => {
            return Err(format!(
                "SQL scalar columns need one concrete type, found union {ty}; project alternatives into separate columns or query unstructured Dict rows"
            ));
        }
        _ => return Err(format!("SQL columns require scalar data; found {ty}")),
    })
}
/// The language checker and SQLite registration use the same supported row schemas.
pub fn validate_row_type(ty: &Type) -> Result<(), String> {
    match ty {
        Type::Record(fields) => {
            if fields.is_empty() { return Err("SQL record rows require at least one scalar column".into()); }
            for (name, ty) in fields { sql_type(ty).map_err(|error| format!("SQL column '{name}': {error}"))?; }
            Ok(())
        }
        Type::Dict => Ok(()),
        Type::Unknown => Err("SQL input needs a known element schema; annotate an empty list as List<Row>, for example let rows:List<Sample>=[]; an empty list still has length zero".into()),
        _ => sql_type(ty).map(|_| ()),
    }
}
/// Borrowed request shared by SQL and the DataFrame compiler.
pub struct Request<'a> {
    pub sql: &'a str,
    pub tables: &'a Value,
    pub parameters: Option<&'a Value>,
    pub result: &'a Type,
    pub limits: Limits,
}

#[derive(Debug)]
pub struct Execution {
    pub value: Value,
    pub reused_database: bool,
    /// Instructions actually executed for this request, including imports only
    /// when its database was new. The per-query hard budget still charges input.
    pub instructions: u64,
}

mod engine;
pub use engine::{Database, Databases, query, query_snapshot};
