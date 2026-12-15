use super::{Execution, Limits, Request, Type, Value, quote, sql_type, validate_row_type};
use crate::{consume, validate};
use ebi_core::{Fraction, math};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use turso_core::{
    Connection, Database as Engine, MemoryIO, Numeric, OpenOptions, SqliteDialect, Value as Sql,
};
use turso_parser::{
    ast::{Cmd, Stmt},
    lexer::Lexer,
    parser::Parser,
    token::TokenType,
};

// Each snapshot owns its in-memory files and runs under exclusive access.
#[derive(Default)]
struct QueryIo(MemoryIO);

impl turso_core::io::Clock for QueryIo {
    fn current_time_monotonic(&self) -> turso_core::io::clock::MonotonicInstant {
        turso_core::io::clock::MonotonicInstant::from_nanos(0)
    }

    fn current_time_wall_clock(&self) -> turso_core::io::clock::WallClockInstant {
        turso_core::io::clock::WallClockInstant { secs: 0, micros: 0 }
    }
}

impl turso_core::IO for QueryIo {
    fn open_file(
        &self,
        path: &str,
        flags: turso_core::OpenFlags,
        direct: bool,
    ) -> turso_core::Result<Arc<dyn turso_core::File>> {
        self.0.open_file(path, flags, direct)
    }

    fn remove_file(&self, path: &str) -> turso_core::Result<()> {
        self.0.remove_file(path)
    }

    fn file_id(&self, path: &str) -> turso_core::Result<turso_core::io::FileId> {
        self.0.file_id(path)
    }
}

fn count_instructions(db: &Connection, limits: Limits) -> Arc<AtomicU64> {
    let steps = Arc::new(AtomicU64::new(0));
    let used = steps.clone();
    let max = limits.max_sql_steps;
    db.set_progress_handler(
        1,
        Some(Box::new(move || {
            used.fetch_add(1, Ordering::Relaxed) >= max
        })),
    );
    steps
}

/// Open a local SQLite snapshot with the same in-memory IO and deterministic
/// clock as Ebi queries. No host path or extension loading is needed.
pub async fn query_snapshot(
    bytes: Vec<u8>,
    sql: &str,
    mut visit: impl FnMut(&turso_core::Row) -> Result<(), String>,
    mut cooperate: impl AsyncFnMut() -> Result<(), String>,
) -> Result<(), String> {
    use turso_core::{Buffer, Completion, IO, OpenFlags};
    if !bytes.starts_with(b"SQLite format 3\0") || bytes.len() < 100 {
        return Err("Invalid SQLite snapshot".into());
    }
    let io = Arc::new(QueryIo::default());
    let path = "snapshot.sqlite";
    let file = io
        .open_file(path, OpenFlags::Create, false)
        .map_err(err_str)?;
    let write = file
        .pwrite(
            0,
            Arc::new(Buffer::new(bytes)),
            Completion::new_write(|_| {}),
        )
        .map_err(err_str)?;
    io.wait_for_completion(write).map_err(err_str)?;
    let db = Engine::open(io, path, OpenOptions::new(Arc::new(SqliteDialect)))
        .and_then(|engine| engine.connect())
        .map_err(err_str)?;
    db.set_temp_store(turso_core::TempStore::Memory);
    db.set_query_only(true);
    count_instructions(&db, Limits::default());
    let mut statement = db.prepare(sql).map_err(err_str)?;
    loop {
        use turso_core::StepResult;
        match statement.step().map_err(err_str)? {
            StepResult::Done => return Ok(()),
            StepResult::Row => visit(statement.row().expect("row step"))?,
            StepResult::IO | StepResult::Sleep { .. } | StepResult::Yield => {
                statement._io().step().map_err(err_str)?;
            }
            StepResult::Busy => return Err("SQLite snapshot busy".into()),
            StepResult::Interrupt => {
                return Err("SQLite snapshot query exceeded its instruction budget".into());
            }
        }
        cooperate().await?;
    }
}

fn input(value: &Value) -> Result<Sql, String> {
    Ok(match value {
        Value::None => Sql::Null,
        Value::Some(value) => return input(value),
        Value::Bool(value) => Sql::from_i64(i64::from(*value)),
        Value::String(value) => Sql::from_text(value.to_string()),
        Value::Number(value) => {
            if value.value.fract() == Fraction::from(0) {
                use num_traits::ToPrimitive;
                if let Some(integer) = value.value.to_i64() {
                    return Ok(Sql::from_i64(integer));
                }
            }
            Sql::from_f64(math::to_f64(value.value)?)
        }
        Value::Fraction(value) => Sql::from_text(value.to_string()),
        Value::Data(value) => return json_input(value),
        _ => return Err(format!("{} cannot be bound to SQL", value.ty())),
    })
}
fn json_input(value: &serde_json::Value) -> Result<Sql, String> {
    Ok(match value {
        serde_json::Value::Null => Sql::Null,
        serde_json::Value::Bool(value) => Sql::from_i64(i64::from(*value)),
        serde_json::Value::String(value) => Sql::from_text(value.clone()),
        serde_json::Value::Number(value) => {
            if let Some(integer) = value.as_i64() {
                Sql::from_i64(integer)
            } else {
                Sql::from_f64(value.as_f64().filter(|value| value.is_finite()).ok_or("SQL numeric parameter must be finite")?)
            }
        }
        _ => return Err("SQL values must be scalar data; nested objects and arrays require an explicit scalar projection".into()),
    })
}

fn columns(
    name: &str,
    items: &ebi_core::List,
) -> Result<Vec<(String, &'static str, bool)>, String> {
    validate_row_type(&items.element_type)
        .map_err(|error| format!("SQL input '{name}': {error}"))?;
    match items.element_type.as_ref() {
        Type::Record(fields) => fields.iter().map(|(name, ty)| Ok((name.clone(), sql_type(ty)?, matches!(ty, Type::Option(_))))).collect(),
        Type::Dict => {
            let mut names = BTreeSet::new();
            for (index, row) in items.iter().enumerate() {
                let Value::Dict(fields) = row else { return Err(format!("SQL input '{name}' row {index}: expected Dict, found {}", row.ty())); };
                names.extend(fields.keys().cloned());
            }
            if names.is_empty() {
                return Err(format!("SQL input '{name}' has no column schema: an empty List<Dict> or dictionaries without keys cannot declare SQL columns. Use List<Row> with a record type, or provide dictionary rows with scalar fields; len(...) remains valid for an empty list."));
            }
            Ok(names.into_iter().map(|name| (name, "ANY", true)).collect())
        }
        scalar => Ok(vec![("value".into(), sql_type(scalar).map_err(|_| format!("SQL input '{name}' requires scalar items, record rows or Dict rows; found List<{scalar}>. Project nested values into scalar columns first."))?, matches!(scalar, Type::Option(_)))]),
    }
}
fn row_values(
    name: &str,
    index: usize,
    item: &Value,
    ty: &Type,
    columns: &[(String, &'static str, bool)],
) -> Result<Vec<Sql>, String> {
    match (ty, item) {
        (Type::Record(_), Value::Record(fields)) => columns
            .iter()
            .map(|(col, _, _)| {
                let val = fields.get(col).ok_or_else(|| {
                    format!("SQL input '{name}' row {index}: missing column '{col}'")
                })?;
                input(val)
            })
            .collect(),
        (Type::Dict, Value::Dict(fields)) => columns
            .iter()
            .map(|(col, _, _)| {
                fields
                    .get(col)
                    .map_or(Ok(Sql::Null), |v| json_input(v))
                    .map_err(|e| format!("SQL input '{name}' row {index}, column '{col}': {e}"))
            })
            .collect(),
        (Type::Record(_) | Type::Dict, _) => Err(format!(
            "SQL input '{name}' row {index}: expected {ty}, found {}",
            item.ty()
        )),
        _ => {
            Ok(vec![input(item).map_err(|e| {
                format!("SQL input '{name}' item {index}: {e}")
            })?])
        }
    }
}

fn output(value: &Sql, ty: &Type, limits: Limits) -> Result<Value, String> {
    if let Type::Option(inner) = ty {
        return if matches!(value, Sql::Null) {
            Ok(Value::None)
        } else {
            output(value, inner, limits).map(Value::some)
        };
    }
    match (ty, value) {
        (_, Sql::Null) => Err(format!(
            "SQL returned NULL for {ty}; use Option<{ty}> for nullable columns"
        )),
        (Type::Bool, Sql::Numeric(Numeric::Integer(v @ (0 | 1)))) => Ok(Value::Bool(*v == 1)),
        (ty, Sql::Text(v)) if Type::String.accepts(ty) => {
            let value = Value::String(v.as_str().into());
            ebi_core::validate_value(ty, &value)?;
            Ok(value)
        }
        (ty, Sql::Numeric(n)) if let Some(unit) = ty.numeric_unit() => {
            let frac = match n {
                Numeric::Integer(v) => Fraction::from(*v),
                Numeric::Float(v) => math::from_f64(f64::from(*v))?,
            };
            let value = Value::num(frac, unit);
            ebi_core::validate_value(ty, &value)?;
            Ok(value)
        }
        (Type::Fraction, Sql::Text(v)) => {
            validate(&serde_json::Value::String(v.as_str().into()), ty, limits)
        }
        _ => Err(format!(
            "SQL value {value:?} does not match {ty}; use CAST in SQL or change the result schema"
        )),
    }
}
fn dynamic(value: &Sql) -> Result<serde_json::Value, String> {
    Ok(match value {
        Sql::Null => serde_json::Value::Null,
        Sql::Numeric(Numeric::Integer(v)) => (*v).into(),
        Sql::Numeric(Numeric::Float(v)) => serde_json::Number::from_f64(f64::from(*v))
            .map(serde_json::Value::Number)
            .ok_or("SQL result must be finite")?,
        Sql::Text(v) => serde_json::Value::String(v.as_str().into()),
        Sql::Blob(_) => {
            return Err("SQL BLOB results are not supported; CAST to TEXT explicitly".into());
        }
    })
}

fn read_only(sql: &str, limits: Limits) -> Result<Cmd, String> {
    use TokenType::*;
    let mut previous: Option<&[u8]> = None;
    let mut depth = 0;
    for token in Lexer::new(sql.as_bytes()) {
        let token = token.map_err(err_str)?;
        match token.token_type {
            TK_NONE => continue,
            TK_CTIME_KW => return Err("SQL cannot read the current date or time".into()),
            TK_LP => {
                depth += 1;
                if depth > limits.max_depth {
                    return Err("SQL expression depth budget exceeded".into());
                }
                if let Some(name) = previous {
                    let name = if matches!(name.first(), Some(b'"' | b'\'' | b'`' | b'[')) {
                        &name[1..name.len() - 1]
                    } else {
                        name
                    };
                    let name = String::from_utf8_lossy(name).to_ascii_lowercase();
                    const FORBIDDEN: &[&str] = &[
                        "random",
                        "randomblob",
                        "load_extension",
                        "date",
                        "time",
                        "datetime",
                        "julianday",
                        "unixepoch",
                        "strftime",
                        "timediff",
                        "uuid",
                        "uuid4",
                        "uuid4_str",
                        "uuid7",
                        "uuid7_str",
                        "gen_random_uuid",
                        "attach",
                        "detach",
                        "zeroblob",
                        "printf",
                        "format",
                    ];
                    if name.starts_with("pragma_") || FORBIDDEN.contains(&name.as_str()) {
                        return Err(format!(
                            "SQL function '{name}' is unavailable in read-only queries"
                        ));
                    }
                }
            }
            TK_RP => depth = depth.saturating_sub(1),
            _ => {}
        }
        previous = Some(token.value);
    }
    let mut parser = Parser::new(sql.as_bytes());
    let cmd = parser.next_cmd().map_err(err_str)?;
    if parser.next_cmd().map_err(err_str)?.is_some() {
        return Err("SQL queries do not accept multiple statements".into());
    }
    match cmd {
        Some(cmd @ Cmd::Stmt(Stmt::Select(_))) => Ok(cmd),
        _ => Err("query requires one read-only SELECT or WITH statement".into()),
    }
}

fn check_columns(
    count: usize,
    limits: Limits,
    message: impl FnOnce() -> String,
) -> Result<(), String> {
    (count <= limits.max_values.min(2000))
        .then_some(())
        .ok_or_else(message)
}

fn bind_map(parameters: Option<&Value>) -> Result<BTreeMap<String, Sql>, String> {
    match parameters {
        Some(Value::Record(fields)) => fields
            .iter()
            .map(|(k, v)| Ok((k.clone(), input(v)?)))
            .collect(),
        Some(Value::Dict(fields)) => fields
            .iter()
            .map(|(k, v)| Ok((k.clone(), json_input(v)?)))
            .collect(),
        None => Ok(BTreeMap::new()),
        _ => Err("SQL params require Dict or a named record".into()),
    }
}

fn budget_error(error: String, limits: Limits, instructions_exceeded: bool) -> String {
    if instructions_exceeded || error.contains("interrupted") {
        format!(
            "SQL instruction budget {} exceeded; simplify the query, filter earlier, or increase max_sql_steps",
            limits.max_sql_steps
        )
    } else if error.contains("database or disk is full") {
        format!(
            "SQLite in-memory page budget {} bytes exceeded; reduce input data or increase max_bytes",
            limits.max_bytes
        )
    } else {
        error
    }
}

/// An immutable in-memory snapshot of input tables, reusable by read-only queries.
pub struct Database {
    db: Arc<Connection>,
    limits: Limits,
    remaining_cells: usize,
    steps: Arc<AtomicU64>,
    import_steps: u64,
    pub bytes: usize,
}
impl Database {
    pub fn new(tables: &Value, limits: Limits) -> Result<Self, String> {
        Self::load(tables, limits).map_err(|error| budget_error(error, limits, false))
    }
    fn load(tables: &Value, limits: Limits) -> Result<Self, String> {
        let Value::Record(tables) = tables else {
            return Err("SQL tables require named table bindings".into());
        };
        let db = Engine::open(
            Arc::new(QueryIo::default()),
            ":memory:",
            OpenOptions::new(Arc::new(SqliteDialect)),
        )
        .and_then(|engine| engine.connect())
        .map_err(err_str)?;
        db.set_dqs_dml(false);
        db.set_temp_store(turso_core::TempStore::Memory);
        let run = |sql: &str| db.execute(sql).map_err(|error| format!("SQLite: {error}"));
        const PAGE_BYTES: usize = 4096;
        run(&format!("PRAGMA page_size={PAGE_BYTES}"))?;
        run(&format!(
            "PRAGMA max_page_count={}",
            (limits.max_bytes / PAGE_BYTES).max(1)
        ))?;
        let steps = count_instructions(&db, limits);
        let mut cells = limits.max_values;
        run("BEGIN")?;
        for (name, table) in tables {
            if name.to_ascii_lowercase().starts_with("sqlite_") || name.contains('\0') {
                return Err(format!("invalid SQL table name {name:?}"));
            }
            let Value::List(items) = table else {
                return Err(format!(
                    "SQL input '{name}' must be a List, found {}",
                    table.ty()
                ));
            };
            let columns = columns(name, items)?;
            check_columns(columns.len(), limits, || {
                format!("SQL input '{name}' exceeds column budget")
            })?;
            let definitions = columns
                .iter()
                .map(|(name, storage, nullable)| {
                    format!(
                        "{} {storage}{}",
                        quote(name),
                        if *nullable { "" } else { " NOT NULL" }
                    )
                })
                .collect::<Vec<_>>();
            run(&format!(
                "CREATE TABLE {} ({}) STRICT",
                quote(name),
                definitions.join(",")
            ))?;
            let insert = format!(
                "INSERT INTO {} VALUES ({})",
                quote(name),
                vec!["?"; columns.len()].join(",")
            );
            let mut statement = db.prepare(&insert).map_err(err_str)?;
            for (index, row) in items.iter().enumerate() {
                consume(
                    &mut cells,
                    columns.len() + 1,
                    "SQL input value budget exceeded",
                )?;
                let values = row_values(name, index, row, &items.element_type, &columns)?;
                for (index, value) in (1..).zip(values) {
                    statement
                        .bind_at(NonZeroUsize::new(index).unwrap(), value)
                        .map_err(err_str)?;
                }
                statement
                    .run_ignore_rows()
                    .and_then(|()| statement.reset())
                    .map_err(|error| format!("SQL input '{name}' row {index}: {error}"))?;
            }
        }
        run("COMMIT")?;
        let mut page_count = db.prepare("PRAGMA page_count").map_err(err_str)?;
        let pages = page_count
            .run_one_step_blocking(|| Ok(()), || Ok(()))
            .map_err(err_str)?
            .ok_or("SQLite did not report a page count")?
            .get::<i64>(0)
            .map_err(err_str)?;
        let bytes = usize::try_from(pages)
            .unwrap_or(usize::MAX)
            .saturating_mul(PAGE_BYTES);
        if bytes > limits.max_bytes {
            return Err(format!(
                "SQLite in-memory page budget {} bytes exceeded",
                limits.max_bytes
            ));
        }
        db.set_query_only(true);
        let import_steps = steps.load(Ordering::Relaxed);
        Ok(Self {
            db,
            limits,
            remaining_cells: cells,
            steps,
            import_steps,
            bytes,
        })
    }
    pub fn query(
        &mut self,
        sql: &str,
        parameters: Option<&Value>,
        result: &Type,
    ) -> Result<Value, String> {
        let Type::List(row_type, _) = result else {
            return Err(
                "SQL result requires List<Row>, List<Dict>, or a list of scalar values".into(),
            );
        };
        validate_row_type(row_type)?;
        let limits = self.limits;
        if sql.len() > limits.max_bytes {
            return Err("SQL statement exceeds byte budget".into());
        }
        // Reusing imported tables must obey the same deterministic instruction
        // and cell budgets as executing the query against a fresh database.
        self.steps.store(self.import_steps, Ordering::Relaxed);
        let mut cells = self.remaining_cells;
        let db = &self.db;
        let steps = &self.steps;
        let prepared = (|| -> Result<Value, String> {
            let template_parameters = matches!(parameters,Some(Value::Record(fields)) if fields.keys().any(|name|name.starts_with(ebi_core::sql::PARAMETER_PREFIX)));
            let query = read_only(sql, limits)
                .and_then(|cmd| db.prepare_translated_cmd(cmd, sql).map_err(err_str));
            let mut statement = query.map_err(|error|if template_parameters{format!("SQL: {error}. Interpolation holes bind scalar values; use SqlIdent(name) for table/column names, and place value holes outside SQL quotes and comments")}else{format!("SQL: {error}")})?;
            check_columns(statement.num_columns(), limits, || {
                "SQL result column budget exceeded".into()
            })?;
            let columns = (0..statement.num_columns())
                .map(|index| statement.get_column_name(index).into_owned())
                .collect::<Vec<_>>();
            let unique = columns.iter().collect::<BTreeSet<_>>();
            if unique.len() != columns.len() {
                return Err(
                    "SQL result has duplicate column names; give each expression a unique AS alias"
                        .into(),
                );
            }
            if let Type::Record(fields) = row_type.as_ref()
                && fields.keys().collect::<BTreeSet<_>>() != unique
            {
                return Err(format!(
                    "SQL columns {columns:?} do not match result fields {:?}; use AS aliases",
                    fields.keys().collect::<Vec<_>>()
                ));
            }
            if !matches!(row_type.as_ref(), Type::Record(_) | Type::Dict) && columns.len() != 1 {
                return Err(format!(
                    "SQL result {result} requires exactly one scalar column, found {}; use List<Dict> or a record row type for multiple columns",
                    columns.len()
                ));
            }
            let parameters = bind_map(parameters)?;
            let mut bound = BTreeSet::new();
            for index in 1..=statement.parameters_count() {
                let index = NonZeroUsize::new(index).unwrap();
                let name = statement
                    .parameters()
                    .name(index)
                    .and_then(|name| name.strip_prefix(':').map(str::to_owned))
                    .ok_or("SQL parameters must use :name, not positional ? parameters")?;
                let value = parameters.get(&name).ok_or_else(|| format!("missing SQL parameter :{name}; use {{value}} interpolation in a Template instead of a separate params argument"))?;
                statement.bind_at(index, value.clone()).map_err(err_str)?;
                bound.insert(name);
            }
            if parameters.keys().any(|k| !bound.contains(k)) {
                return Err(
                    "an SQL interpolation is not a parameter position (it may be inside quotes or a comment); write column={value} without SQL quotes, and use SqlIdent(name) for identifiers".into(),
                );
            }
            let mut rows = vec![];
            let mut remaining_bytes = limits.max_bytes;
            while let Some(row) = statement
                .run_one_step_blocking(|| Ok(()), || Ok(()))
                .map_err(|e| format!("SQL execution: {e}"))?
            {
                consume(
                    &mut cells,
                    columns.len() + 1,
                    "SQL result value budget exceeded",
                )?;
                for (i, name) in columns.iter().enumerate() {
                    let length = match row.get_value(i) {
                        Sql::Text(v) => v.as_str().len(),
                        Sql::Blob(v) => v.len(),
                        _ => std::mem::size_of::<f64>(),
                    };
                    consume(
                        &mut remaining_bytes,
                        length.saturating_add(name.len()),
                        "SQL result byte budget exceeded",
                    )?;
                }
                let row_index = rows.len();
                let item = match row_type.as_ref() {
                    Type::Dict => Value::Dict(
                        columns
                            .iter()
                            .enumerate()
                            .map(|(i, name)| {
                                Ok((name.clone(), Arc::new(dynamic(row.get_value(i))?)))
                            })
                            .collect::<Result<_, String>>()?,
                    ),
                    Type::Record(types) => Value::record(
                        columns
                            .iter()
                            .enumerate()
                            .map(|(i, name)| {
                                output(row.get_value(i), &types[name], limits)
                                    .map(|v| (name.clone(), v))
                                    .map_err(|e| {
                                        format!("SQL row {row_index}, column '{name}': {e}")
                                    })
                            })
                            .collect::<Result<Vec<_>, String>>()?,
                    ),
                    ty => output(row.get_value(0), ty, limits).map_err(|e| {
                        format!("SQL row {row_index}, column '{}': {e}", columns[0])
                    })?,
                };
                rows.push(item);
            }
            if let Type::List(_, length) = result
                && !length.allows(rows.len())
            {
                return Err(format!(
                    "expected SQL result {result}, found List with {} items",
                    rows.len()
                ));
            }
            Ok(Value::List(ebi_core::List::typed(
                row_type.as_ref().clone(),
                rows,
            )))
        })();
        prepared.map_err(|error| {
            budget_error(
                error,
                limits,
                steps.load(Ordering::Relaxed) > limits.max_sql_steps,
            )
        })
    }
}
pub fn query(
    sql: &str,
    tables: &Value,
    parameters: Option<&Value>,
    result: &Type,
    limits: Limits,
) -> Result<Value, String> {
    Database::new(tables, limits)?.query(sql, parameters, result)
}

/// Imported SQLite snapshots use the same bounded LRU as other editor caches.
#[derive(Default)]
pub struct Databases {
    entries: ebi_core::cache::Cache<String, std::sync::Mutex<Database>>,
}
impl Databases {
    pub fn configure(&mut self, bytes: usize, entries: usize) {
        self.entries.configure(bytes, entries);
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
    /// input_key identifies table names, immutable row contents, and exact limits.
    pub fn query(&mut self, input_key: String, request: Request<'_>) -> Result<Execution, String> {
        let previous = self.entries.get(&input_key);
        let reused = previous.is_some();
        let database = if let Some(database) = previous {
            database
        } else {
            let database = Database::new(request.tables, request.limits)?;
            let bytes = database.bytes.saturating_add(input_key.len());
            let database = Arc::new(std::sync::Mutex::new(database));
            self.entries.insert(input_key, database.clone(), bytes);
            database
        };
        let mut database = database.lock().expect("SQLite database cache poisoned");
        if database.limits != request.limits {
            return Err("SQLite input cache key reused with different execution limits".into());
        }
        let value = database.query(request.sql, request.parameters, request.result)?;
        let instructions = database
            .steps
            .load(Ordering::Relaxed)
            .saturating_sub(if reused { database.import_steps } else { 0 });
        Ok(Execution {
            value,
            reused_database: reused,
            instructions,
        })
    }
}

fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
}
