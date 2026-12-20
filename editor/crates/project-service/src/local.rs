//! Native local projects. The same object store and lineage rules back the server.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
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

pub fn suggest_destination(source: &Path) -> Result<PathBuf, String> {
    let mut file = source.with_extension(project::DATABASE_EXTENSION);
    let stem = source
        .file_stem()
        .ok_or("Missing snapshot filename")?
        .to_string_lossy();
    let mut index = 1;
    while file.try_exists().map_err(text)? {
        index += 1;
        file = source.with_file_name(format!("{stem} ({index}).{}", project::DATABASE_EXTENSION));
    }
    Ok(file)
}

pub fn create(path: &Path, project: &Project) -> Result<(), String> {
    if !project::is_database_file(path) {
        return Err("Choose a .shrimplydb file for the local project".into());
    }
    let path = std::path::absolute(path).map_err(text)?;
    if path.try_exists().map_err(text)? {
        return Err(format!(
            "{} already exists. Choose a new file.",
            path.display()
        ));
    }
    for suffix in ["-wal", "-shm", "-tshm"] {
        if Path::new(&format!("{}{suffix}", path.display()))
            .try_exists()
            .map_err(text)?
        {
            return Err("A database journal still exists here. Choose a new file.".into());
        }
    }
    let doc = document(&path, project)?;
    // Publish only a complete, checkpointed database. A canceled import can
    // neither replace an existing project nor leave a half-created one.
    let parent = path.parent().ok_or("Missing project directory")?;
    std::fs::create_dir_all(parent).map_err(text)?;
    let staging = tempfile::tempdir_in(parent).map_err(text)?;
    let file = tempfile::NamedTempFile::new_in(staging.path()).map_err(text)?;
    db::run(async {
        let mut conn = db::open(file.path()).await?;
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
        let checkpoint = history::query_one(&conn, "PRAGMA wal_checkpoint(TRUNCATE)", ())
            .await
            .map_err(text)?;
        if checkpoint.get::<i64>(0).map_err(text)? != 0 {
            return Err("Could not finish writing the project".into());
        }
        Ok(())
    })?;
    file.persist_noclobber(path).map_err(text)?;
    Ok(())
}

pub(crate) async fn connect(path: &Path) -> Result<DbConnection, String> {
    if !path.is_file() {
        return Err(format!("Project does not exist: {}", path.display()));
    }
    db::open(path).await
}

pub(crate) fn address(path: &Path) -> Result<Option<(&Path, ProjectTarget)>, String> {
    let Some(file) = project::database_path(path) else {
        return Ok(None);
    };
    let target = if file != path {
        path.to_str()
            .and_then(|p| p.rsplit_once('#'))
            .ok_or("Invalid project session")?
            .1
            .parse()
            .map_err(text)?
    } else {
        db::run(async {
            let conn = connect(file).await?;
            let row = history::query_one(
                &conn,
                "SELECT p.id, b.id, b.fork FROM projects p JOIN project_branches b
                ON b.project=p.id AND b.id=p.default_branch WHERE p.local_format=1",
                (),
            )
            .await
            .map_err(|e| format!("Unsupported local project {}: {e}", file.display()))?;
            Ok(ProjectTarget {
                project_id: row.get::<String>(0).map_err(text)?.parse().map_err(text)?,
                branch_id: row.get::<String>(1).map_err(text)?.parse().map_err(text)?,
                fork: row.get(2).map_err(text)?,
            })
        })?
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

pub fn load(path: &Path) -> Result<Project, String> {
    let (file, target) = address(path)?.ok_or("Expected a local database")?;
    db::run(async {
        let conn = connect(file).await?;
        let revision = history::head(&conn, target).await.map_err(text)?.0;
        Ok(Arc::unwrap_or_clone(
            version(&conn, file, target, revision).await?.project,
        ))
    })
}

/// Called only by the IPC owner while it holds the branch lock.
pub fn activate(path: &Path) -> Result<Project, String> {
    let (file, target) = address(path)?.ok_or("Expected a local database")?;
    let key = target.project_id.to_string();
    let (mut conn, mut revision, mut before, mut root) = db::run(async {
        let conn = connect(file).await?;
        let revision = history::head(&conn, target).await.map_err(text)?.0;
        let (doc, root) =
            history::load(&conn, &key, history::sql_revision(revision).map_err(text)?)
                .await
                .map_err(text)?;
        Ok((conn, revision, doc, root))
    })?;
    let mut project = decode(file, before.clone())?;
    project::restore_editor_view(path, &mut project);
    let file = file.to_owned();
    project::activate_attached_project(&project, path, false, move |_, after, label, _| {
        db::run(async {
            let doc = document(&file, after)?;
            let previous = (
                Reader {
                    db: &conn,
                    project: &key,
                },
                &before,
                root,
            );
            let (next, objects) = Objects::pack(&doc, Some(previous)).await.map_err(text)?;
            if next == root {
                return Ok(());
            }
            let edit = history::Edit {
                base_revision: revision,
                receipt: None,
                changed: true,
                root: next,
                objects: Some(objects),
                label,
                name: &after.name,
            };
            let (saved, _) = history::write_tx(&mut conn, async |tx| {
                history::append(tx, target, edit).await
            })
            .await
            .map_err(text)?;
            revision = saved;
            root = next;
            before = doc;
            Ok(())
        })
        .map_err(project::PublishError::Retry)
    });
    Ok(project)
}
