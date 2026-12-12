//! File System Access handles are capabilities and stay on the browser thread.
use super::*;
use js_sys::Uint8Array;
use shrimply_resource_pipeline::fingerprint::digest;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{File, FileSystemFileHandle, FileSystemWritableFileStream};
use web_time::Instant;

pub(super) struct FileSession {
    handle: FileSystemFileHandle,
    pending: Option<(Instant, Arc<Project>)>,
    writing: bool,
    failed: bool,
}

fn file_error(error: JsValue) -> String {
    format!("Project file access failed: {error:?}")
}

pub async fn read_file(handle: &FileSystemFileHandle) -> Result<Vec<u8>, String> {
    let file: File = JsFuture::from(handle.get_file())
        .await
        .map_err(file_error)?
        .unchecked_into();
    let buffer = JsFuture::from(file.array_buffer())
        .await
        .map_err(file_error)?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

fn file_path(handle: &FileSystemFileHandle) -> Result<PathBuf, String> {
    let path = Path::new("/").join(handle.name());
    if !is_project_path(&path) {
        return Err("Choose a .shrimp project file".into());
    }
    Ok(path)
}

pub async fn prepare_project(handle: FileSystemFileHandle) -> Result<ProjectPreparation, String> {
    let path = file_path(&handle)?;
    let bytes = read_file(&handle).await?;
    match validate_with_frame_grid_repair(decode_shrimp(&bytes)?)? {
        ProjectValidationOutcome::Valid(mut project) => {
            project.ensure_ids();
            project.normalize_media_relative_transforms();
            Ok(ProjectPreparation::Ready(PreparedProject {
                project: Some(project),
                path,
                handle,
                fingerprint: digest(&bytes),
            }))
        }
        ProjectValidationOutcome::FrameGridRepair(project) => {
            Ok(ProjectPreparation::FrameGridRepair(project))
        }
    }
}

async fn write(
    handle: &FileSystemFileHandle,
    project: &Project,
    checkpoint: Option<&str>,
) -> Result<String, String> {
    file_path(handle)?;
    let project = project.indexed_assets()?;
    project.validate()?;
    let bytes = encode_shrimp(&project)?;
    if let Some(expected) = checkpoint {
        let disk = read_file(handle).await?;
        if disk != bytes && digest(&disk) != expected {
            return Err("The project changed on disk. Use Save As to keep both versions.".into());
        }
    }
    let stream: FileSystemWritableFileStream = JsFuture::from(handle.create_writable())
        .await
        .map_err(file_error)?
        .unchecked_into();
    let result = async {
        JsFuture::from(stream.write_with_u8_array(&bytes)?).await?;
        JsFuture::from(stream.close()).await
    }
    .await;
    if let Err(error) = result {
        let _ = JsFuture::from(stream.abort()).await;
        return Err(file_error(error));
    }
    Ok(digest(&bytes))
}

pub async fn create_project_file(
    handle: FileSystemFileHandle,
    project: Project,
) -> Result<PreparedProject, String> {
    let path = file_path(&handle)?;
    let fingerprint = write(&handle, &project, None).await?;
    Ok(PreparedProject {
        project: Some(project),
        path,
        handle,
        fingerprint,
    })
}

pub(super) fn start(project: &Project, handle: FileSystemFileHandle, fingerprint: String) {
    ACTIVE_SESSION.set(Some(ActiveSession {
        document: ProjectSession::new(Arc::new(project.clone())),
        attached: false,
        fingerprint: Arc::new(Mutex::new(Some(fingerprint))),
        file: FileSession {
            handle,
            pending: None,
            writing: false,
            failed: false,
        },
    }));
    advance_history_revision();
    status::set_save(SaveStatus::Saved);
}

pub(super) fn queue_project(project: Arc<Project>, message: &str) {
    begin_commit_status(message);
    ACTIVE_SESSION.with_borrow_mut(|slot| {
        let file = &mut slot.as_mut().expect("no active project").file;
        file.pending = Some((Instant::now(), project));
    });
    status::set_save(SaveStatus::Pending);
    finish_commit_status();
}

pub fn save_view_state(project: &Project) {
    queue_project(Arc::new(project.clone()), "Save view");
}

pub fn has_unpublished_edits() -> bool {
    ACTIVE_SESSION.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|s| s.file.pending.is_some() || s.file.writing)
    })
}

pub fn poll_autosave() {
    if ACTIVE_SESSION.with_borrow(|slot| {
        slot.as_ref().is_some_and(|s| {
            !s.file.writing
                && !s.file.failed
                && s.file
                    .pending
                    .as_ref()
                    .is_some_and(|(at, _)| at.elapsed() >= HISTORY_SAVE_DEBOUNCE)
        })
    }) {
        spawn_local(async {
            if let Err(error) = save().await {
                tracing::error!(%error,"Autosave failed");
            }
        });
    }
}

pub async fn save() -> Result<(), String> {
    save_to(None).await
}

pub async fn save_as(handle: FileSystemFileHandle) -> Result<(), String> {
    save_to(Some(handle)).await
}

async fn save_to(destination: Option<FileSystemFileHandle>) -> Result<(), String> {
    let (handle, project, receipt) = ACTIVE_SESSION.with_borrow_mut(|slot| {
        let session = slot.as_mut().ok_or("No open project")?;
        let file = &mut session.file;
        if file.writing {
            return Err("A project save is already in progress");
        }
        file.writing = true;
        let project = file
            .pending
            .take()
            .map(|(_, p)| p)
            .unwrap_or_else(|| session.document.current().clone());
        Ok((file.handle.clone(), project, session.fingerprint.clone()))
    })?;
    status::set_save(SaveStatus::Saving);
    let target = destination.as_ref().unwrap_or(&handle);
    let result = async {
        let same = destination.is_none()
            || JsFuture::from(handle.is_same_entry(target))
                .await
                .map_err(file_error)?
                .is_truthy();
        let checkpoint = same.then(saved_project_fingerprint).flatten();
        write(target, &project, checkpoint.as_deref()).await
    }
    .await;
    let state = ACTIVE_SESSION.with_borrow_mut(|slot| {
        let Some(session) = slot
            .as_mut()
            .filter(|s| Arc::ptr_eq(&receipt, &s.fingerprint))
        else {
            return None;
        };
        let file = &mut session.file;
        file.writing = false;
        file.failed = result.is_err();
        Some(match &result {
            Ok(fingerprint) => {
                *receipt.lock().expect("project receipt lock poisoned") = Some(fingerprint.clone());
                if let Some(handle) = destination {
                    set_active_project_path(&file_path(&handle).expect("validated project path"));
                    file.handle = handle;
                }
                if file.pending.is_some() {
                    SaveStatus::Pending
                } else {
                    SaveStatus::Saved
                }
            }
            Err(error) => {
                file.pending.get_or_insert((Instant::now(), project));
                SaveStatus::Failed(error.clone())
            }
        })
    });
    if let Some(state) = state {
        status::set_save(state)
    }
    result.map(|_| ())
}

impl PreparedProject {
    pub fn document_mut(&mut self) -> &mut Project {
        self.project.as_mut().expect("prepared project exists")
    }
}
