//! Native local projects. The same object store and lineage rules back the server.
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use shrimply_project_document::project::{self, Project};
use shrimply_project_protocol::history::{self, Document, Failure, Objects, Reader};
use shrimply_rpc::db::{self, DbConnection};
use uuid::Uuid;

use crate::{ProjectTarget, ProjectVersion, text};

fn document(path: &Path, project: &Project) -> Result<Document, String> {
    let mut stored = project::project_for_storage(path, project)?;
    stored.clear_view_state();
    shrimply_rpc::decode(&shrimply_rpc::encode(&stored).map_err(text)?).map_err(text)
}

fn decode(path: &Path, document: Document) -> Result<Project, String> {
    let mut project = project::decode_shared_document(document)?;
    project.validate()?;
    project.prepare_local(path.parent().unwrap_or(Path::new(".")));
    Ok(project)
}

pub(crate) fn sidecars(path: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["-wal", "-shm", "-tshm"].into_iter().map(|suffix| {
        let mut file = path.as_os_str().to_os_string();
        file.push(suffix);
        file.into()
    })
}

pub fn check_destination(path: &Path) -> Result<(), String> {
    if !project::is_database_file(path) || path.to_str().is_none() {
        return Err("Choose a .shrimplydb file for the local project".into());
    }
    if occupied(path)? {
        return Err(format!(
            "{} or its journal already exists. Choose a new file.",
            path.display()
        ));
    }
    Ok(())
}

fn occupied(path: &Path) -> Result<bool, String> {
    for file in std::iter::once(path.to_owned()).chain(sidecars(path)) {
        if file.try_exists().map_err(text)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn suggest_destination(source: &Path) -> Result<PathBuf, String> {
    let mut file = source.with_extension(project::DATABASE_EXTENSION);
    let stem = source
        .file_stem()
        .ok_or("Missing snapshot filename")?
        .to_string_lossy();
    let mut index = 1;
    while occupied(&file)? {
        index += 1;
        file = source.with_file_name(format!("{stem} ({index}).{}", project::DATABASE_EXTENSION));
    }
    Ok(file)
}

// A canceled save must never replace another project or expose a partial database.
fn create_database(
    path: &Path,
    build: impl AsyncFnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    check_destination(path)?;
    let path = std::path::absolute(path).map_err(text)?;
    let parent = path.parent().ok_or("Missing project directory")?;
    std::fs::create_dir_all(parent).map_err(text)?;
    let staging = tempfile::tempdir_in(parent).map_err(text)?;
    let file = tempfile::TempPath::try_from_path(staging.path().join("project")).map_err(text)?;
    db::run(build(&file))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).map_err(text)?;
    }
    file.persist_noclobber(&path).map_err(text)?;
    #[cfg(target_os = "android")]
    project::publish_document(&path)?;
    Ok(())
}

pub fn create(path: &Path, project: &Project) -> Result<(), String> {
    create_database(path, async |file| {
        let doc = document(path, project)?;
        let mut conn = db::open(file).await?;
        conn.execute(
            "CREATE TABLE projects (id TEXT PRIMARY KEY, revision INTEGER NOT NULL,
            name TEXT NOT NULL, opened_at INTEGER, local_format INTEGER NOT NULL DEFAULT 1)",
            (),
        )
        .await
        .map_err(text)?;
        history::initialize(&mut conn, |_| {
            Err(Failure::storage("Unexpected legacy server project"))
        })
        .await
        .map_err(text)?;
        let (root, objects) = Objects::pack(&doc, None).await.map_err(text)?;
        if !history::create(
            &mut conn,
            Uuid::new_v4().to_string(),
            &project.name,
            root,
            objects,
        )
        .await
        .map_err(text)?
        {
            return Err("Project already exists".into());
        }
        checkpoint(&conn).await
    })
}

/// Save a consistent snapshot including concurrent branches and any committed WAL pages.
pub fn copy(source: &Path, path: &Path) -> Result<PathBuf, String> {
    let (source, target) = address(source)?.ok_or("Expected a local database")?;
    create_database(path, async |file| {
        let source_db = connect(source).await?;
        // Turso 0.8 accepts a quoted identifier here, not a bound parameter.
        let name = file
            .to_str()
            .ok_or("Invalid project directory")?
            .replace('"', "\"\"");
        source_db
            .execute(&format!("VACUUM INTO \"{name}\""), ())
            .await
            .map_err(text)?;
        let mut conn = connect(file).await?;
        history::head(&conn, target).await.map_err(text)?;
        if source.parent() != path.parent() {
            // Resolve relative media against the original directory, including
            // assets referenced only by old revisions on other branches.
            let key = target.project_id.to_string();
            let revisions = db::query_all(
                &conn,
                "SELECT revision FROM project_revisions WHERE project=?1",
                [key.as_str()],
                |row| row.get::<i64>(0).map_err(text),
            )
            .await?;
            db::write_tx(&mut conn, text, async |tx| {
                for revision in revisions {
                    let (doc, root) = history::load(tx, &key, revision).await.map_err(text)?;
                    let project = decode(source, doc.clone())?;
                    if project.assets().is_empty() {
                        continue;
                    }
                    let relocated = document(path, &project)?;
                    if doc == relocated {
                        continue;
                    }
                    let reader = Reader {
                        db: tx,
                        project: &key,
                    };
                    let (next, objects) = Objects::pack(&relocated, Some((reader, &doc, root)))
                        .await
                        .map_err(text)?;
                    objects.write(tx, &key).await.map_err(text)?;
                    tx.execute(
                        "UPDATE project_revisions SET root=?1 WHERE project=?2 AND revision=?3",
                        (&next[..], key.as_str(), revision),
                    )
                    .await
                    .map_err(text)?;
                }
                Ok(())
            })
            .await?;
        }
        checkpoint(&conn).await
    })?;
    // The editor can reopen a non-default branch, but Recents follows the default.
    if let Err(error) = load(path).and_then(|v| crate::catalog::register(path, &v.project)) {
        tracing::warn!(%error, "could not register project copy");
    }
    Ok(pinned(path, target))
}

async fn checkpoint(conn: &db::Connection) -> Result<(), String> {
    let row = history::query_one(conn, "PRAGMA wal_checkpoint(TRUNCATE)", ())
        .await
        .map_err(text)?;
    if row.get::<i64>(0).map_err(text)? != 0 {
        return Err("Could not finish writing the project".into());
    }
    Ok(())
}

// Android document providers require a complete, stable file to copy. Keep
// the launcher and editor processes from checkpointing during a transfer.
#[cfg(target_os = "android")]
pub(crate) fn publication_lock() -> Result<std::fs::File, String> {
    let gate = shrimply_path_core::config_directory().join("database-publication.lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(gate)
        .map_err(text)?;
    file.lock().map_err(text)?;
    Ok(file)
}

pub(crate) async fn publish(conn: &db::Connection, _path: &Path) -> Result<(), String> {
    checkpoint(conn).await?;
    #[cfg(target_os = "android")]
    project::publish_document(_path)?;
    Ok(())
}

pub fn flush(path: &Path) -> Result<(), String> {
    let Some(file) = project::database_path(path) else {
        return Ok(());
    };
    #[cfg(target_os = "android")]
    let _lock = publication_lock()?;
    db::run(async {
        let conn = connect(file).await?;
        publish(&conn, file).await
    })
}

async fn open_file(path: &Path) -> Result<DbConnection, String> {
    if !path.is_file() {
        return Err(format!("Project does not exist: {}", path.display()));
    }
    db::open(path).await
}

pub(crate) async fn connect(path: &Path) -> Result<DbConnection, String> {
    let conn = open_file(path).await?;
    history::query_one(&conn, "SELECT 1 FROM projects WHERE local_format=1", ())
        .await
        .map_err(|e| format!("Unsupported local project {}: {e}", path.display()))?;
    Ok(conn)
}

async fn open_target(
    file: &Path,
    suffix: Option<&str>,
) -> Result<(DbConnection, ProjectTarget), String> {
    if let Some(target) = suffix {
        let target = target.parse().map_err(text)?;
        return Ok((connect(file).await?, target));
    }
    let conn = open_file(file).await?;
    let row = history::query_one(
        &conn,
        "SELECT p.id, b.id, b.fork FROM projects p JOIN project_branches b
         ON b.project=p.id AND b.id=p.default_branch WHERE p.local_format=1",
        (),
    )
    .await
    .map_err(|e| format!("Unsupported local project {}: {e}", file.display()))?;
    let target = ProjectTarget {
        project_id: row.get::<String>(0).map_err(text)?.parse().map_err(text)?,
        branch_id: row.get::<String>(1).map_err(text)?.parse().map_err(text)?,
        fork: row.get(2).map_err(text)?,
    };
    Ok((conn, target))
}

pub(crate) fn address(path: &Path) -> Result<Option<(&Path, ProjectTarget)>, String> {
    let Some((file, suffix)) = project::database_address(path) else {
        return Ok(None);
    };
    let target = match suffix {
        Some(target) => target.parse().map_err(text)?,
        None => db::run(open_target(file, None))?.1,
    };
    Ok(Some((file, target)))
}

pub(crate) fn pinned(file: &Path, target: ProjectTarget) -> PathBuf {
    let mut name = project::normalized_project_path(file).into_os_string();
    name.push(format!("#{target}"));
    name.into()
}

/// Resolve the default once. Changing it must not retarget an open editor.
pub fn session_path(path: &Path) -> Result<PathBuf, String> {
    if project::is_database_file(path) && !path.try_exists().map_err(text)? {
        return Ok(path.to_owned());
    }
    Ok(match address(path)? {
        Some((file, target)) => pinned(file, target),
        None => path.to_owned(),
    })
}

pub(crate) async fn version(
    conn: &db::Connection,
    file: &Path,
    target: ProjectTarget,
    revision: u64,
) -> Result<ProjectVersion, String> {
    let (doc, _) = history::load(
        conn,
        &target.project_id.to_string(),
        history::sql_revision(revision).map_err(text)?,
    )
    .await
    .map_err(text)?;
    Ok(ProjectVersion {
        revision,
        project: Arc::new(decode(file, doc)?),
    })
}

pub fn load(path: &Path) -> Result<ProjectVersion, String> {
    let (file, writer) = Writer::open(path, None)?;
    Ok(ProjectVersion {
        revision: writer.head.load(Ordering::Acquire),
        project: Arc::new(decode(file, writer.before)?),
    })
}

pub fn branch_label(path: &Path) -> Result<Option<String>, String> {
    let Some((file, suffix)) = project::database_address(path) else {
        return Ok(None);
    };
    db::run(async {
        let (conn, target) = open_target(file, suffix).await?;
        let (head, name) = history::head(&conn, target).await.map_err(text)?;
        Ok(Some(name.unwrap_or_else(|| {
            format!("r{head} · New branch on edit")
        })))
    })
}

struct Writer {
    conn: DbConnection,
    target: ProjectTarget,
    before: Document,
    root: history::Digest,
    head: Arc<AtomicU64>,
}

impl Writer {
    fn open(path: &Path, fork: Option<u64>) -> Result<(&Path, Self), String> {
        let (file, suffix) = project::database_address(path).ok_or("Expected a local database")?;
        db::run(async {
            let (conn, mut target) = open_target(file, suffix).await?;
            if let Some(base) = fork {
                target = target.checkout(base);
            }
            let revision = history::head(&conn, target).await.map_err(text)?.0;
            let (before, root) = history::load(
                &conn,
                &target.project_id.to_string(),
                history::sql_revision(revision).map_err(text)?,
            )
            .await
            .map_err(text)?;
            Ok((
                file,
                Self {
                    conn,
                    target,
                    before,
                    root,
                    head: Arc::new(AtomicU64::new(revision)),
                },
            ))
        })
    }
    fn save(&mut self, file: &Path, after: &Project, label: &str) -> Result<bool, String> {
        let doc = document(file, after)?;
        #[cfg(target_os = "android")]
        let _lock = publication_lock()?;
        let target = self.target;
        db::run(async {
            let key = target.project_id.to_string();
            let previous = (
                Reader {
                    db: &self.conn,
                    project: &key,
                },
                &self.before,
                self.root,
            );
            let (next, objects) = Objects::pack(&doc, Some(previous)).await.map_err(text)?;
            if next == self.root {
                return Ok(false);
            }
            let edit = history::Edit {
                base_revision: self.head.load(Ordering::Acquire),
                receipt: None,
                changed: true,
                root: next,
                objects: Some(objects),
                label,
                name: &after.name,
            };
            let (saved, _) = history::write_tx(&mut self.conn, async |tx| {
                history::append(tx, target, edit).await
            })
            .await
            .map_err(text)?;
            self.head.store(saved, Ordering::Release);
            self.root = next;
            self.before = doc;
            Ok(true)
        })
    }
}

pub fn save_fork(path: &Path, base: u64, draft: &Project) -> Result<Option<PathBuf>, String> {
    let (file, mut writer) = Writer::open(path, Some(base))?;
    if !writer.save(file, draft, "Save conflicting edits")? {
        return Ok(None);
    }
    flush(path)?;
    Ok(Some(pinned(file, writer.target)))
}

/// Called only by the IPC owner while it holds the branch lock.
pub fn activate(path: &Path) -> Result<Project, String> {
    let (file, mut writer) = Writer::open(path, None)?;
    let mut project = decode(file, writer.before.clone())?;
    #[cfg(target_os = "android")]
    flush(path)?;
    project.shared_revision = Some(writer.head.clone());
    project::restore_editor_view(path, &mut project);
    let file = file.to_owned();
    project::activate_attached_project(&project, path, false, move |_, after, label, _| {
        writer
            .save(&file, after, label)
            .map(drop)
            .map_err(project::PublishError::Retry)
    });
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use project::{DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, creation::NewProject};

    #[test]
    fn local_project_opens_and_reopens_after_save() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(text)?;
        let path = dir.path().join("New Project.shrimplydb");
        let project =
            NewProject::from_settings("First cut", DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, &[])?
                .into_document();
        create(&path, &project)?;

        let session = session_path(&path)?;
        let opened = load(&session)?;
        assert_eq!(opened.revision, 0);
        assert_eq!(opened.project.name, project.name);
        assert_eq!(
            opened.project.video_tracks[0].id,
            project.video_tracks[0].id
        );

        let mut edited = Arc::unwrap_or_clone(opened.project);
        edited.name = "Final cut".into();
        let (file, mut writer) = Writer::open(&session, None)?;
        assert!(writer.save(file, &edited, "Rename project")?);
        drop(writer);

        let reopened = load(&path)?;
        assert_eq!(reopened.revision, 1);
        assert_eq!(reopened.project.name, edited.name);
        assert_eq!(
            reopened.project.audio_tracks[0].id,
            project.audio_tracks[0].id
        );
        Ok(())
    }

    #[test]
    fn opening_a_missing_project_does_not_create_a_database() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(text)?;
        let path = dir.path().join("missing.shrimplydb");
        assert!(load(&path).is_err());
        assert!(!occupied(&path)?);
        Ok(())
    }
}
