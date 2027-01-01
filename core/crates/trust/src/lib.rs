#![cfg_attr(windows, feature(windows_process_extensions_raw_attribute))]

mod process;
pub use process::Child;

use shrimply_rpc::db::{self, DbConnection, params};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock, mpsc};
use tokio::sync::Mutex;

pub const EXPLANATION: &str = "Blender and Manim files can run code with your account's permissions, including code they import. Only trust sources you control or whose authors you trust. File trust includes future edits and replacements. Folder trust includes all current and future files and subfolders.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Kind {
    File = 0,
    Folder = 1,
}

impl TryFrom<i64> for Kind {
    type Error = String;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::File),
            1 => Ok(Self::Folder),
            other => Err(format!("invalid trusted source kind {other}")),
        }
    }
}

impl Kind {
    pub fn icon_and_label(self) -> (&'static str, &'static str) {
        match self {
            Self::File => ("text-x-generic-symbolic", "File"),
            Self::Folder => ("folder-symbolic", "Folder"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: Kind,
}

pub struct EntryPresentation {
    pub title: String,
    pub body: String,
    pub close_label: String,
}

impl Entry {
    pub fn presentation(&self) -> EntryPresentation {
        let scope = shrimply_i18n::text(match self.kind {
            Kind::File => "File trust includes future edits and replacements.",
            Kind::Folder => "Folder trust includes all current and future files and subfolders.",
        });
        EntryPresentation {
            title: shrimply_i18n::text("Trusted source").into_owned(),
            body: format!(
                "{}\n\n{scope}\n\n{}",
                self.path.display(),
                shrimply_i18n::text("Removing trust stops affected workers.")
            ),
            close_label: shrimply_i18n::text("Close").into_owned(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Review {
    pub files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
}

static STORE: LazyLock<Result<Mutex<DbConnection>, String>> = LazyLock::new(|| {
    db::run(async {
        let path = shrimply_paths::config_directory().join("settings.sqlite");
        let conn = db::open(&path)
            .await
            .map_err(|error| format!("Could not open trust database: {error}"))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS trusted_sources (
                path BLOB NOT NULL,
                folder INTEGER NOT NULL CHECK (folder IN (0, 1)),
                PRIMARY KEY (path, folder)
            );",
        )
        .await
        .map_err(|error| format!("Could not initialize trust database: {error}"))?;
        Ok(Mutex::new(conn))
    })
});

pub fn entries() -> Result<Vec<Entry>, String> {
    let store = STORE.as_ref().map_err(Clone::clone)?;
    db::run(async move {
        let conn = store.lock().await;
        db::query_all(
            &conn,
            "SELECT path, folder FROM trusted_sources ORDER BY path, folder",
            (),
            |row| {
                let path: Vec<u8> = row.get(0).map_err(|error| error.to_string())?;
                let kind = Kind::try_from(row.get::<i64>(1).map_err(|error| error.to_string())?)?;
                Ok(Entry {
                    path: bytes_to_path(path)?,
                    kind,
                })
            },
        )
        .await
        .map_err(|error| format!("Could not read trusted locations: {error}"))
    })
}

fn covers(entries: &[Entry], path: &Path) -> bool {
    entries.iter().any(|entry| match entry.kind {
        Kind::File => path == entry.path,
        Kind::Folder => path.starts_with(&entry.path),
    })
}

pub fn require(path: &Path) -> Result<PathBuf, String> {
    let resolved = path.canonicalize().map_err(|error| {
        format!(
            "Could not resolve executable source {}: {error}",
            path.display()
        )
    })?;
    if !resolved.is_file() {
        return Err(format!(
            "Executable source is not a file: {}",
            resolved.display()
        ));
    }
    if !covers(&entries()?, &resolved) {
        return Err(format!(
            "Trust required to execute {}. Open the project or import the source in Shrimply to approve it.",
            resolved.display()
        ));
    }
    Ok(resolved)
}

impl Review {
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Result<Self, String> {
        let paths: Vec<_> = paths.into_iter().collect();
        if paths.is_empty() {
            return Ok(Self::default());
        }
        let entries = entries()?;
        let mut files = BTreeSet::new();
        for path in paths {
            let path = path.canonicalize().map_err(|error| {
                format!(
                    "Could not resolve executable source {}: {error}",
                    path.display()
                )
            })?;
            if !path.is_file() {
                return Err(format!(
                    "Executable source is not a file: {}",
                    path.display()
                ));
            }
            if !covers(&entries, &path) {
                files.insert(path);
            }
        }
        let mut folders = Vec::<PathBuf>::new();
        for parent in files
            .iter()
            .filter_map(|path| path.parent())
            .collect::<BTreeSet<_>>()
        {
            if !folders.iter().any(|folder| parent.starts_with(folder)) {
                folders.push(parent.to_path_buf());
            }
        }
        Ok(Self {
            files: files.into_iter().collect(),
            folders,
        })
    }

    pub fn details(&self) -> String {
        format!(
            "{}\n{}\n\n{}\n{}",
            shrimply_i18n::text("Files:"),
            self.files
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join("\n"),
            shrimply_i18n::text("Folders (including subfolders):"),
            self.folders
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        )
    }

    pub fn approve(&self, kind: Kind) -> Result<(), String> {
        // Approve exactly the paths shown, never a changed symlink target.
        for file in &self.files {
            if file.canonicalize().ok().as_ref() != Some(file) || !file.is_file() {
                return Err(format!(
                    "Source changed while awaiting trust: {}",
                    file.display()
                ));
            }
        }
        let paths = match kind {
            Kind::File => &self.files,
            Kind::Folder => &self.folders,
        };
        if kind == Kind::Folder {
            for folder in paths {
                if folder.canonicalize().ok().as_ref() != Some(folder) || !folder.is_dir() {
                    return Err(format!(
                        "Source folder changed while awaiting trust: {}",
                        folder.display()
                    ));
                }
            }
        }
        let store = STORE.as_ref().map_err(Clone::clone)?;
        let encoded: Vec<Vec<u8>> = paths.iter().map(|path| path_to_bytes(path)).collect();
        db::run(async move {
            let mut conn = store.lock().await;
            db::write_tx(&mut conn, db::Error::from, async |tx| {
                for bytes in encoded {
                    tx.execute(
                        "INSERT OR IGNORE INTO trusted_sources (path, folder) VALUES (?1, ?2)",
                        params![bytes, kind as i64],
                    )
                    .await?;
                }
                Ok::<(), db::Error>(())
            })
            .await
            .map_err(|error| format!("Could not save trust: {error}"))
        })
    }
}

pub fn approve_source(path: &Path, kind: Kind) -> Result<(), String> {
    let path = path.canonicalize().map_err(|error| error.to_string())?;
    let mut review = Review::default();
    match kind {
        Kind::File => review.files.push(path),
        Kind::Folder => review.folders.push(path),
    }
    review.approve(kind)
}

pub fn remove(entry: &Entry) -> Result<(), String> {
    let store = STORE.as_ref().map_err(Clone::clone)?;
    let bytes = path_to_bytes(&entry.path);
    let kind = entry.kind as i64;
    db::run(async move {
        let conn = store.lock().await;
        conn.execute(
            "DELETE FROM trusted_sources WHERE path = ?1 AND folder = ?2",
            params![bytes, kind],
        )
        .await
        .map_err(|error| format!("Could not remove trust: {error}"))?;
        Ok(())
    })
}

#[cfg(unix)]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn bytes_to_path(bytes: Vec<u8>) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStringExt;
    Ok(std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(windows)]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(windows)]
fn bytes_to_path(bytes: Vec<u8>) -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStringExt;
    if !bytes.len().is_multiple_of(2) {
        return Err("invalid UTF-16 trusted path".into());
    }
    let wide = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect::<Vec<_>>();
    Ok(std::ffi::OsString::from_wide(&wide).into())
}

pub struct Request {
    pub review: Review,
    pub response: mpsc::Sender<Result<(), String>>,
}

static INTERACTIVE: OnceLock<mpsc::Sender<Request>> = OnceLock::new();

type PendingEdit = (
    mpsc::Receiver<Result<(), String>>,
    Box<dyn FnOnce() -> Result<(), String>>,
);
thread_local! {
    static PENDING_EDITS: std::cell::RefCell<Vec<PendingEdit>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Preserve a native editor action while its source approval is pending.
pub fn defer_edit(
    review: Review,
    apply: impl FnOnce() -> Result<(), String> + 'static,
) -> Result<(), String> {
    let sender = INTERACTIVE
        .get()
        .ok_or("Trust approval requires a native editor")?;
    let (response, result) = mpsc::channel();
    sender
        .send(Request { review, response })
        .map_err(|_| "Trust dialog is unavailable")?;
    PENDING_EDITS.with_borrow_mut(|pending| pending.push((result, Box::new(apply))));
    Ok(())
}

pub fn poll_edits() -> Vec<String> {
    let mut errors = Vec::new();
    let edits = PENDING_EDITS.with_borrow_mut(std::mem::take);
    for (receiver, apply) in edits {
        let result = match receiver.try_recv() {
            Ok(Ok(())) => apply(),
            Ok(Err(error)) => Err(error),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Trust dialog closed before the edit was approved".into())
            }
            Err(mpsc::TryRecvError::Empty) => {
                PENDING_EDITS.with_borrow_mut(|pending| pending.push((receiver, apply)));
                continue;
            }
        };
        if let Err(error) = result
            && error != "Trust approval was canceled"
        {
            errors.push(error);
        }
    }
    errors
}

/// Installed only by native editors. Execution backends never call this API.
pub fn interactive_requests() -> mpsc::Receiver<Request> {
    let (sender, receiver) = mpsc::channel();
    INTERACTIVE
        .set(sender)
        .unwrap_or_else(|_| panic!("trust request handler already installed"));
    receiver
}

/// Called by an explicit import worker, never by preview, export, or the editing API.
pub fn approve_import(paths: Vec<PathBuf>) -> Result<(), String> {
    let review = Review::new(paths)?;
    if review.files.is_empty() {
        return Ok(());
    }
    let sender = INTERACTIVE
        .get()
        .ok_or_else(|| format!("Trust required:\n{}", review.details()))?;
    let (response, result) = mpsc::channel();
    sender
        .send(Request { review, response })
        .map_err(|_| "Trust dialog is unavailable")?;
    result.recv().map_err(|_| "Trust approval was canceled")?
}
