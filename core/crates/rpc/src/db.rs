//! Shared pure-Rust async Turso database opener and query helpers.
//! Uses Linux `io_uring` automatically when available, falling back to syscall I/O.

use std::{
    collections::HashMap,
    future::Future,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Duration,
};

pub use turso::{
    self, Builder, Connection, Database, Error, IntoParams, Row, Value, params,
    transaction::{DropBehavior, TransactionBehavior},
};

pub const DEFAULT_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Live Turso connection that keeps its shared `Database` registered while open.
/// When the last `DbConnection` for a path drops, the registry entry is evicted
/// so disposable caches release file descriptors cleanly.
pub struct DbConnection {
    _db: Arc<Database>,
    conn: Connection,
}

impl Deref for DbConnection {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        &self.conn
    }
}

impl DerefMut for DbConnection {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.conn
    }
}

static SHARED_DBS: OnceLock<Mutex<HashMap<PathBuf, Weak<Database>>>> = OnceLock::new();

fn shared_registry() -> &'static Mutex<HashMap<PathBuf, Weak<Database>>> {
    SHARED_DBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Run an async database future on the canonical shared Tokio runtime.
pub fn run<T>(future: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    crate::block_on(future).map_err(|error| error.to_string())?
}

/// Open a fresh Turso `Database`, preferring Linux `io_uring` with automatic fallback.
pub async fn open_database(path: &Path) -> Result<Database, String> {
    let raw = path
        .to_str()
        .ok_or_else(|| "database path must be UTF-8".to_string())?;
    #[cfg(target_os = "linux")]
    if raw != ":memory:" {
        match Builder::new_local(raw)
            .with_io(turso::IoBackend::IoUring)
            .build()
            .await
        {
            Ok(db) => return Ok(db),
            Err(error) => {
                eprintln!("Turso io_uring unavailable ({error}); falling back to syscall I/O");
            }
        }
    }
    Builder::new_local(raw)
        .build()
        .await
        .map_err(|error| error.to_string())
}

async fn shared_database(path: &Path) -> Result<Arc<Database>, String> {
    let key = cache_key(path);
    if let Some(existing) = shared_registry()
        .lock()
        .expect("turso registry lock poisoned")
        .get(&key)
        .and_then(Weak::upgrade)
    {
        return Ok(existing);
    }
    let opened = Arc::new(open_database(path).await?);
    let mut registry = shared_registry()
        .lock()
        .expect("turso registry lock poisoned");
    registry.retain(|_, weak| weak.strong_count() > 0);
    if let Some(existing) = registry.get(&key).and_then(Weak::upgrade) {
        return Ok(existing);
    }
    registry.insert(key, Arc::downgrade(&opened));
    Ok(opened)
}

/// Open a shared Turso connection at `path`, creating parent directories and configuring
/// busy timeout and WAL mode.
pub async fn open(path: &Path) -> Result<DbConnection, String> {
    if path != Path::new(":memory:")
        && let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let db = shared_database(path).await?;
    let conn = db.connect().map_err(|error| error.to_string())?;
    conn.busy_timeout(DEFAULT_BUSY_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if path != Path::new(":memory:") {
        let _ = conn.pragma_update("journal_mode", "WAL").await;
        let _ = conn.pragma_update("synchronous", "NORMAL").await;
    }
    Ok(DbConnection { _db: db, conn })
}

/// Open a disposable cache database. If a legacy `rusqlite`-created cache file contains
/// `WITHOUT ROWID` tables unsupported by Turso 0.8, the cache file is recreated cleanly.
pub async fn open_cache(path: &Path, wal: bool, schema: &str) -> Result<DbConnection, String> {
    let mut conn = open(path).await?;
    let has_without_rowid = query_optional(
        &conn,
        "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND UPPER(sql) LIKE '%WITHOUT ROWID%' LIMIT 1",
        (),
    )
    .await
    .map_err(|error| error.to_string())?
    .is_some();
    if has_without_rowid {
        drop(conn);
        let key = cache_key(path);
        shared_registry()
            .lock()
            .expect("turso registry lock poisoned")
            .remove(&key);
        for suffix in ["", "-wal", "-shm"] {
            let mut candidate = path.as_os_str().to_os_string();
            candidate.push(suffix);
            let _ = tokio::fs::remove_file(PathBuf::from(candidate)).await;
        }
        conn = open(path).await?;
    }
    if wal {
        let _ = conn.pragma_update("journal_mode", "WAL").await;
        let _ = conn.pragma_update("synchronous", "NORMAL").await;
    }
    if !schema.is_empty() {
        conn.execute_batch(schema)
            .await
            .map_err(|error| format!("initialize cache schema: {error}"))?;
    }
    Ok(conn)
}

/// Execute a query and return the first row, draining any remaining rows per Turso semantics.
pub async fn query_optional(
    conn: &Connection,
    sql: &str,
    params: impl IntoParams,
) -> Result<Option<Row>, Error> {
    let mut rows = conn.query(sql, params).await?;
    let row = rows.next().await?;
    if row.is_some() {
        while rows.next().await?.is_some() {}
    }
    Ok(row)
}

/// Execute a query and map every row into a `Vec`.
pub async fn query_all<T>(
    conn: &Connection,
    sql: &str,
    params: impl IntoParams,
    mut map: impl FnMut(&Row) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let mut rows = conn
        .query(sql, params)
        .await
        .map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.map_err(|error| error.to_string())? {
        out.push(map(&row)?);
    }
    Ok(out)
}

/// Run an `IMMEDIATE` write transaction with `dangling_tx`-safe rollback on error.
pub async fn write_tx<T, E>(
    conn: &mut Connection,
    map_err: impl Fn(Error) -> E,
    f: impl AsyncFnOnce(&Connection) -> Result<T, E>,
) -> Result<T, E> {
    let mut tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await
        .map_err(&map_err)?;
    match f(&tx).await {
        Ok(value) => {
            tx.commit().await.map_err(&map_err)?;
            Ok(value)
        }
        Err(error) => {
            if tx.is_autocommit().unwrap_or(false) {
                tx.set_drop_behavior(DropBehavior::Ignore);
            } else {
                let _ = tx.rollback().await;
            }
            Err(error)
        }
    }
}
