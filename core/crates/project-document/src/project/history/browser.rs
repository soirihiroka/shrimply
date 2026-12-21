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
    view: Option<view::View>,
    view_changed: Option<Instant>,
    stored_media: std::collections::HashSet<PathBuf>,
    writer: Arc<futures_util::lock::Mutex<()>>,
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
    if !is_snapshot_path(&path) {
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
) -> Result<Vec<u8>, String> {
    file_path(handle)?;
    let project = project.indexed_assets()?;
    project.validate()?;
    let bytes = encode_shrimp(&project)?;
    if let Some(expected) = checkpoint {
        let disk = read_file(handle).await?;
        if disk == bytes {
            return Ok(bytes);
        }
        if digest(&disk) != expected {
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
    Ok(bytes)
}

pub async fn create_project_file(
    handle: FileSystemFileHandle,
    project: Project,
) -> Result<PreparedProject, String> {
    let path = file_path(&handle)?;
    let fingerprint = digest(&write(&handle, &project, None).await?);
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
            view: None,
            view_changed: None,
            stored_media: Default::default(),
            writer: Default::default(),
            failed: false,
        },
    }));
    advance_history_revision();
    status::set_save(SaveStatus::Saved);
}

pub(super) fn queue_project(
    project: Arc<Project>,
    message: &str,
    _coalesce: Option<(u64, &str)>,
) -> bool {
    begin_commit_status(message);
    ACTIVE_SESSION.with_borrow_mut(|slot| {
        let file = &mut slot.as_mut().expect("no active project").file;
        file.pending = Some((Instant::now(), project));
        file.view = None;
        file.view_changed = None;
    });
    status::set_save(SaveStatus::Pending);
    finish_commit_status();
    true
}

pub fn discard_history() {
    ACTIVE_SESSION.with(|slot| slot.borrow_mut().take());
    advance_history_revision();
    status::set_save(SaveStatus::Saved);
}

pub fn save_view_state(project: &Project) {
    // Playback updates the cursor every frame. Keep only the view here so
    // moving the playhead never clones the project or postpones a real edit.
    ACTIVE_SESSION.with_borrow_mut(|slot| {
        let file = &mut slot.as_mut().expect("no active project").file;
        file.view = Some(view::View::capture(project));
        file.view_changed = Some(Instant::now());
    });
}

pub fn has_unpublished_edits() -> bool {
    ACTIVE_SESSION.with_borrow(|slot| {
        slot.as_ref().is_some_and(|s| {
            s.file.pending.is_some()
                || s.file.view_changed.is_some()
                || s.file.writer.try_lock().is_none()
        })
    })
}

// A file-backed document only contains paths. Browser-created media must be
// durable before publishing a snapshot that refers to it.
pub fn media_stored(path: &Path) {
    ACTIVE_SESSION.with_borrow_mut(|slot| {
        let file = &mut slot.as_mut().expect("no active project").file;
        file.stored_media.insert(path.to_owned());
    });
}

impl FileSession {
    fn media_ready(&self, project: &Project) -> bool {
        project
            .asset_files
            .values()
            .all(|asset| !asset.has_bound_reader() || self.stored_media.contains(asset.path()))
    }
}

pub fn poll_autosave() {
    if ACTIVE_SESSION.with_borrow(|slot| {
        slot.as_ref().is_some_and(|s| {
            let file = &s.file;
            let pending = file.pending.as_ref();
            file.writer.try_lock().is_some()
                && !file.failed
                && pending
                    .map(|(at, _)| *at)
                    .or(file.view_changed)
                    .is_some_and(|at| at.elapsed() >= HISTORY_SAVE_DEBOUNCE)
                && file.media_ready(pending.map_or_else(|| s.document.current(), |(_, doc)| doc))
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
    save_to(None, async |_, _| Ok(())).await
}

// Keep the current session and its history until both the file and any
// associated browser media handles are durable.
pub async fn save_to<T>(
    destination: Option<FileSystemFileHandle>,
    persist: impl AsyncFnOnce(&FileSystemFileHandle, &Project) -> Result<T, String>,
) -> Result<T, String> {
    // A manual save or project switch can overlap autosave. Take the
    // latest snapshot only after the previous write has updated its receipt.
    let writer = ACTIVE_SESSION.with_borrow(|slot| {
        slot.as_ref()
            .map(|s| s.file.writer.clone())
            .ok_or("No open project")
    })?;
    let _write = writer.lock().await;
    let (handle, project, receipt) = ACTIVE_SESSION.with_borrow_mut(|slot| {
        let session = slot
            .as_mut()
            .filter(|s| Arc::ptr_eq(&writer, &s.file.writer))
            .ok_or("The active project changed before saving")?;
        let file = &mut session.file;
        let doc = file
            .pending
            .as_ref()
            .map(|(_, p)| p)
            .unwrap_or_else(|| session.document.current());
        if !file.media_ready(doc) {
            return Err("Audio has not been stored yet. Retry Save before closing the project.");
        }
        let mut project = doc.clone();
        if let Some(view) = &file.view {
            view.clone().apply(Arc::make_mut(&mut project));
        } else {
            // Undo/redo applies the live view to the queued document without
            // mutating the retained history entry. Keep it for later Save As.
            file.view = Some(view::View::capture(&project));
        }
        file.view_changed = None;
        file.pending = None;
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
        let bytes = write(target, &project, checkpoint.as_deref()).await?;
        let fingerprint = digest(&bytes);
        let metadata = persist(target, &project).await?;
        // The file has committed even if updating the recovery copy fails.
        *receipt.lock().expect("project receipt lock poisoned") = Some(fingerprint);
        if same
            && let Ok(snapshot) = js_sys::Reflect::get(target, &"shrimplySnapshot".into())
            && let Some(save) = snapshot.dyn_ref::<js_sys::Function>()
        {
            let result = save
                .call1(target, &Uint8Array::from(bytes.as_slice()))
                .map_err(file_error)?;
            JsFuture::from(js_sys::Promise::resolve(&result))
                .await
                .map_err(file_error)?;
        }
        Ok::<_, String>(metadata)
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
        file.failed = result.is_err();
        Some(match &result {
            Ok(_) => {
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
    result
}

impl PreparedProject {
    pub fn document_mut(&mut self) -> &mut Project {
        self.project.as_mut().expect("prepared project exists")
    }
}
