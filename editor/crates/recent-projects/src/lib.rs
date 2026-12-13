use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const KEY: &str = "recent_projects";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RecentProject {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub path: PathBuf,
    pub opened_at: u64,
}

pub fn settings_db_path() -> PathBuf {
    shrimply_path_core::config_directory().join("settings.sqlite")
}

pub fn load() -> Result<Vec<RecentProject>, String> {
    let mut projects = load_from(&open()?)?;
    projects.retain(|p| p.path.is_file());
    projects.sort_by_key(|p| std::cmp::Reverse(p.opened_at));
    Ok(projects)
}

pub fn touch(path: &Path, name: &str, tags: &[String]) -> Result<(), String> {
    let mut conn = open()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let mut projects = load_from(&tx)?;
    let path = path
        .canonicalize()
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf());
    projects.retain(|p| p.path != path);
    projects.insert(
        0,
        RecentProject {
            name: name.to_owned(),
            tags: tags.to_vec(),
            path,
            opened_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        },
    );
    let value = serde_json::to_string(&projects)
        .map_err(|e| format!("could not serialize recent projects: {e}"))?;
    tx.execute(
        "INSERT INTO key_values (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = CURRENT_TIMESTAMP",
        params![KEY, value],
    )
    .map_err(|e| format!("could not save recent projects: {e}"))?;
    tx.commit().map_err(|e| e.to_string())
}

fn open() -> Result<Connection, String> {
    let path = settings_db_path();
    let dir = path.parent().expect("settings database parent directory");
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let conn =
        Connection::open(&path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS key_values (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
        [],
    )
    .map_err(|e| format!("could not initialize settings: {e}"))?;
    Ok(conn)
}

fn load_from(conn: &Connection) -> Result<Vec<RecentProject>, String> {
    let value = conn
        .query_row(
            "SELECT value FROM key_values WHERE key = ?1",
            [KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| format!("could not read recent projects: {e}"))?;
    Ok(value
        .as_deref()
        .and_then(|s| {
            serde_json::from_str(s)
                .inspect_err(|e| tracing::warn!("Could not parse recent projects: {e}"))
                .ok()
        })
        .unwrap_or_default())
}
