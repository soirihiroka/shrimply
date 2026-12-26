//! Shared pure-Rust async Turso database opener and query helpers.
//! Uses Linux `io_uring` (falling back to syscall I/O) and Windows IOCP for disk databases.

#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::HashMap,
    future::Future,
    io,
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
static OPEN_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
#[cfg(target_os = "linux")]
static IO_URING_DISABLED: AtomicBool = AtomicBool::new(false);

fn shared_registry() -> &'static Mutex<HashMap<PathBuf, Weak<Database>>> {
    SHARED_DBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn open_lock() -> &'static tokio::sync::Mutex<()> {
    OPEN_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn cache_key(path: &Path) -> PathBuf {
    if let Ok(canon) = path.canonicalize() {
        return canon;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        && let Ok(parent) = parent.canonicalize()
    {
        return parent.join(name);
    }
    path.to_path_buf()
}

/// Run an async database future on the canonical shared Tokio runtime.
pub fn run<T>(future: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    crate::block_on(future).map_err(|error| error.to_string())?
}

async fn build_local(
    raw: &str,
    multiprocess: bool,
    io: turso::IoBackend,
) -> Result<Database, Error> {
    Builder::new_local(raw)
        .experimental_multiprocess_wal(multiprocess)
        .with_io(io)
        .build()
        .await
}

/// Open a fresh Turso `Database`, preferring Linux `io_uring` (with syscall fallback)
/// and Windows IOCP for disk databases so multiprocess WAL is supported.
pub async fn open_database(path: &Path) -> Result<Database, String> {
    let raw = path
        .to_str()
        .ok_or_else(|| "database path must be UTF-8".to_string())?;
    let multiprocess = raw != ":memory:";
    #[cfg(target_os = "linux")]
    if multiprocess && !IO_URING_DISABLED.load(Ordering::Relaxed) {
        match build_local(raw, true, turso::IoBackend::IoUring).await {
            Ok(db) => return Ok(db),
            Err(error) => {
                if let Ok(db) = build_local(raw, true, turso::IoBackend::Default).await {
                    if !IO_URING_DISABLED.swap(true, Ordering::Relaxed) {
                        eprintln!(
                            "Turso io_uring unavailable ({error}); falling back to syscall I/O"
                        );
                    }
                    return Ok(db);
                }
                return Err(error.to_string());
            }
        }
    }
    let io = if cfg!(target_os = "windows") && multiprocess {
        turso::IoBackend::IOCP
    } else {
        turso::IoBackend::Default
    };
    build_local(raw, multiprocess, io)
        .await
        .map_err(|error| error.to_string())
}

async fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if path != Path::new(":memory:")
        && let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    Ok(())
}

async fn shared_database(path: &Path) -> Result<Arc<Database>, String> {
    if path == Path::new(":memory:") {
        return Ok(Arc::new(open_database(path).await?));
    }
    let key = cache_key(path);
    if let Some(existing) = shared_registry()
        .lock()
        .expect("turso registry lock poisoned")
        .get(&key)
        .and_then(Weak::upgrade)
    {
        return Ok(existing);
    }
    let _guard = open_lock().lock().await;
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
    let final_key = cache_key(path);
    let mut registry = shared_registry()
        .lock()
        .expect("turso registry lock poisoned");
    registry.retain(|_, weak| weak.strong_count() > 0);
    registry.insert(final_key, Arc::downgrade(&opened));
    Ok(opened)
}

async fn connect_configured(db: Arc<Database>, is_memory: bool) -> Result<DbConnection, String> {
    let conn = db.connect().map_err(|error| error.to_string())?;
    conn.busy_timeout(DEFAULT_BUSY_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if !is_memory {
        let _ = conn.pragma_update("journal_mode", "WAL").await;
        let _ = conn.pragma_update("synchronous", "NORMAL").await;
    }
    Ok(DbConnection { _db: db, conn })
}

/// Open a shared Turso connection at `path`, creating parent directories and configuring
/// busy timeout and WAL mode.
pub async fn open(path: &Path) -> Result<DbConnection, String> {
    ensure_parent_dir(path).await?;
    let db = shared_database(path).await?;
    connect_configured(db, path == Path::new(":memory:")).await
}

/// Return the name of any legacy `WITHOUT ROWID` table unsupported by Turso 0.8.
pub async fn without_rowid_table(conn: &Connection) -> Result<Option<String>, Error> {
    query_optional(
        conn,
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND UPPER(sql) LIKE '%WITHOUT ROWID%' LIMIT 1",
        (),
    )
    .await?
    .map(|row| row.get::<String>(0))
    .transpose()
}

/// Open a disposable cache database. If a legacy cache file contains `WITHOUT ROWID`
/// tables unsupported by Turso 0.8, the cache file is recreated cleanly.
pub async fn open_cache(path: &Path, schema: &str) -> Result<DbConnection, String> {
    let mut conn = open(path).await?;
    if without_rowid_table(&conn)
        .await
        .map_err(|error| error.to_string())?
        .is_some()
    {
        drop(conn);
        let _guard = open_lock().lock().await;
        let key = cache_key(path);
        let still_live = {
            let mut registry = shared_registry()
                .lock()
                .expect("turso registry lock poisoned");
            if registry.get(&key).is_some_and(|w| w.strong_count() > 0) {
                true
            } else {
                registry.remove(&key);
                false
            }
        };
        if !still_live {
            for suffix in ["", "-wal", "-shm", "-tshm"] {
                let mut candidate = path.as_os_str().to_os_string();
                candidate.push(suffix);
                let target = PathBuf::from(candidate);
                if let Err(error) = tokio::fs::remove_file(&target).await
                    && error.kind() != io::ErrorKind::NotFound
                {
                    return Err(format!(
                        "could not remove legacy cache {}: {error}",
                        target.display()
                    ));
                }
            }
        }
        let opened = Arc::new(open_database(path).await?);
        let final_key = cache_key(path);
        shared_registry()
            .lock()
            .expect("turso registry lock poisoned")
            .insert(final_key, Arc::downgrade(&opened));
        conn = connect_configured(opened, path == Path::new(":memory:")).await?;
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

/// Run an `IMMEDIATE` write transaction with `dangling_tx`-safe cleanup on error.
pub async fn write_tx<T, E>(
    conn: &mut Connection,
    map_err: impl Fn(Error) -> E,
    f: impl AsyncFnOnce(&Connection) -> Result<T, E>,
) -> Result<T, E> {
    let mut tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await
        .map_err(&map_err)?;
    tx.set_drop_behavior(DropBehavior::Ignore);
    match f(&tx).await {
        Ok(value) => match tx.commit().await {
            Ok(()) => Ok(value),
            Err(error) => {
                if !conn.is_autocommit().unwrap_or(true) {
                    let _ = conn.execute("ROLLBACK", ()).await;
                }
                Err(map_err(error))
            }
        },
        Err(error) => {
            if !tx.is_autocommit().unwrap_or(false) {
                let _ = tx.rollback().await;
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "shrimply-rpc-db-{label}-{}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn open_disk_database_supports_wal_and_reopen() {
        let dir = TestDir::new("disk");
        let path = dir.0.join("nested").join("project.db");

        run(async {
            let mut conn = open(&path).await?;
            conn.execute(
                "CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
                (),
            )
            .await
            .map_err(|error| error.to_string())?;
            write_tx(
                &mut conn,
                |error| error.to_string(),
                async |tx| {
                    tx.execute("INSERT INTO kv (key, value) VALUES (?1, ?2)", ["k", "v"])
                        .await
                        .map_err(|error| error.to_string())?;
                    Ok(())
                },
            )
            .await?;

            let peer = open(&path).await?;
            let row = query_optional(&peer, "SELECT value FROM kv WHERE key = ?1", ["k"])
                .await
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "missing inserted row".to_string())?;
            assert_eq!(row.get::<String>(0).unwrap(), "v");
            Ok(())
        })
        .unwrap();

        run(async {
            let conn = open(&path).await?;
            let values = query_all(&conn, "SELECT value FROM kv", (), |row| {
                row.get::<String>(0).map_err(|error| error.to_string())
            })
            .await?;
            assert_eq!(values, vec!["v".to_string()]);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn open_memory_database_works() {
        run(async {
            let conn = open(Path::new(":memory:")).await?;
            conn.execute("CREATE TABLE items (n INTEGER NOT NULL)", ())
                .await
                .map_err(|error| error.to_string())?;
            conn.execute("INSERT INTO items (n) VALUES (42)", ())
                .await
                .map_err(|error| error.to_string())?;
            let row = query_optional(&conn, "SELECT n FROM items", ())
                .await
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "missing memory row".to_string())?;
            assert_eq!(row.get::<i64>(0).unwrap(), 42);
            Ok(())
        })
        .unwrap();
    }
}
