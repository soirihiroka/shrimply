#[cfg(not(target_arch = "wasm32"))]
pub(super) fn project_config_key(project: &Path) -> String {
    shrimply_resource_pipeline::fingerprint::digest(
        normalized_project_path(project)
            .as_os_str()
            .as_encoded_bytes(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
mod recovery;
mod status;
#[cfg(not(target_arch = "wasm32"))]
mod storage;
mod view;

pub use status::{CommitStatus, connect_commit_status, poll as poll_commit_status};
#[cfg(not(target_arch = "wasm32"))]
pub use storage::{create_new_project_file, create_project_file, project_for_storage};

#[cfg(target_os = "android")]
pub static DOCUMENT_PUBLISHER: std::sync::OnceLock<fn(&Path) -> Result<(), String>> =
    std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn publish_document(path: &Path) -> Result<(), String> {
    DOCUMENT_PUBLISHER
        .get()
        .ok_or("Android file bridge is unavailable")?(path)
}

use super::*;

use super::gesture::PROVISIONAL_EDIT;
use status::{SaveStatus, begin as begin_commit_status, finish as finish_commit_status};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
const HISTORY_SAVE_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
thread_local! {
    static ACTIVE_SESSION: RefCell<Option<ActiveSession>> = const { RefCell::new(None) };
    static HISTORY_REVISION: Cell<u64> = const { Cell::new(0) };
    #[cfg(not(target_arch = "wasm32"))]
    static REJECTED_REMOTE_EDIT: Cell<bool> = const { Cell::new(false) };
    static COALESCE_GENERATION: Cell<u64> = const { Cell::new(1) };
}

struct ActiveSession {
    #[cfg(target_arch = "wasm32")]
    file: browser::FileSession,
    attached: bool,
    #[cfg(not(target_arch = "wasm32"))]
    remote: bool,
    document: ProjectSession,
    #[cfg(not(target_arch = "wasm32"))]
    sender: HistorySender,
    fingerprint: Arc<Mutex<Option<String>>>,
}

pub enum PublishError {
    Retry(String),
    Conflict(String),
}

fn with_session<R>(f: impl FnOnce(&ActiveSession) -> R) -> Option<R> {
    ACTIVE_SESSION.with(|slot| slot.borrow().as_ref().map(f))
}

fn with_session_mut<R>(f: impl FnOnce(&mut ActiveSession) -> R) -> Option<R> {
    ACTIVE_SESSION.with(|slot| slot.borrow_mut().as_mut().map(f))
}

pub fn session_is_attached() -> bool {
    with_session(|s| s.attached).unwrap_or(false)
}

/// An editor invalidation token that also changes when a session is replaced.
pub fn history_revision() -> u64 {
    HISTORY_REVISION.get()
}

fn advance_history_revision() {
    HISTORY_REVISION.set(
        HISTORY_REVISION
            .get()
            .checked_add(1)
            .expect("project history revision overflow"),
    );
}

pub fn committed_project() -> Option<Arc<Project>> {
    with_session(|s| s.document.current().clone())
}

pub fn history_destination(redo: bool) -> Option<Project> {
    with_session(|s| s.document.history_destination(redo).map(|p| (**p).clone())).flatten()
}

fn commit_session(project: Arc<Project>, coalesce_group: Option<&str>) {
    with_session_mut(|s| s.document.commit(project, coalesce_group))
        .expect("project history is unavailable");
    advance_history_revision();
}

fn change_session_history(project: &mut Project, redo: bool) -> bool {
    let changed = with_session_mut(|s| s.document.change_history(project, redo)).unwrap_or(false);
    if changed {
        advance_history_revision();
    }
    changed
}

/// Exact bytes last read or durably written for the current document.
/// The receipt belongs to this history owner and is released with it.
pub fn saved_project_fingerprint() -> Option<String> {
    with_session(|s| {
        s.fingerprint
            .lock()
            .expect("project receipt lock poisoned")
            .clone()
    })
    .flatten()
}

pub struct PreparedProject {
    project: Option<Project>,
    fingerprint: String,
    #[cfg(target_arch = "wasm32")]
    handle: web_sys::FileSystemFileHandle,
    #[cfg(not(target_arch = "wasm32"))]
    recovered: bool,
    path: PathBuf,
}

pub enum ProjectPreparation {
    Ready(PreparedProject),
    FrameGridRepair(Project),
}

pub fn activate_project(mut prepared: PreparedProject) -> Project {
    let project = prepared.project.take().expect("prepared project exists");
    set_active_project_path(&prepared.path);
    #[cfg(not(target_arch = "wasm32"))]
    start_history_worker(
        Arc::new(project.clone()),
        prepared.path.clone(),
        HistoryStorage::Local {
            fingerprint: Some(prepared.fingerprint.clone()),
            recovered: prepared.recovered,
        },
    );
    #[cfg(target_arch = "wasm32")]
    browser::start(&project, prepared.handle, prepared.fingerprint);
    tracing::info!(path = %prepared.path.display(), "Activated project");
    project
}

pub fn commit_edit(project: &Project, message: &str) -> bool {
    commit_unchecked(project, message, None)
}

pub fn commit_coalesced_edit(project: &Project, group: &str) -> bool {
    commit_unchecked(project, group, Some(group))
}

pub fn commit_edit_checked(project: &Project, message: &str) -> Result<(), String> {
    commit_checked(project, message, None)
}

pub fn commit_coalesced_edit_checked(project: &Project, group: &str) -> Result<(), String> {
    commit_checked(project, group, Some(group))
}

fn commit_unchecked(project: &Project, message: &str, coalesce_group: Option<&str>) -> bool {
    project
        .validate()
        .unwrap_or_else(|error| panic!("cannot commit invalid project: {error}"));
    match commit_validated(project, message, coalesce_group) {
        Ok(()) => true,
        Err(_error) => {
            #[cfg(not(target_arch = "wasm32"))]
            if is_remote() {
                status::set_save(SaveStatus::Failed(_error));
                REJECTED_REMOTE_EDIT.set(true);
            }
            false
        }
    }
}

fn commit_checked(
    project: &Project,
    message: &str,
    coalesce_group: Option<&str>,
) -> Result<(), String> {
    project
        .validate()
        .map_err(|error| format!("cannot commit invalid project: {error}"))?;
    commit_validated(project, message, coalesce_group)
}

#[cfg(not(target_arch = "wasm32"))]
fn is_remote() -> bool {
    with_session(|s| s.remote).unwrap_or(false)
}

fn bump_coalesce_generation() {
    COALESCE_GENERATION.set(COALESCE_GENERATION.get().wrapping_add(1));
}

fn commit_validated(
    project: &Project,
    message: &str,
    coalesce_group: Option<&str>,
) -> Result<(), String> {
    if PROVISIONAL_EDIT.get() {
        return Ok(());
    }
    #[cfg(not(target_arch = "wasm32"))]
    if is_remote() {
        project.validate_shared()?;
    }
    let project = Arc::new(project.main_snapshot());
    let coalesce = match coalesce_group {
        Some(group) => Some((COALESCE_GENERATION.get(), group)),
        None => {
            bump_coalesce_generation();
            None
        }
    };
    if !queue_project(project.clone(), message, coalesce) {
        return Err("project history worker rejected the edit".into());
    }
    commit_session(project, coalesce_group);
    Ok(())
}

pub fn finish_coalesced_edit() {
    with_session_mut(|s| s.document.finish_coalesced_edit());
    bump_coalesce_generation();
}

pub fn can_undo() -> bool {
    with_session(|s| s.document.history_destination(false).is_some()).unwrap_or(false)
}

pub fn can_redo() -> bool {
    with_session(|s| s.document.history_destination(true).is_some()).unwrap_or(false)
}

pub fn undo(project: &mut Project) -> bool {
    queue_history_change(project, false, "Undo edit")
}

pub fn redo(project: &mut Project) -> bool {
    queue_history_change(project, true, "Redo edit")
}

fn queue_history_change(project: &mut Project, redo: bool, action: &str) -> bool {
    if !change_session_history(project, redo) {
        return false;
    }
    queue_project(
        Arc::new(project.main_snapshot()),
        action,
        Some((COALESCE_GENERATION.get(), "history")),
    );
    true
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(not(target_arch = "wasm32"))]
use native::{HistorySender, HistoryStorage, queue_project, start_history_worker};
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
use browser::queue_project;
#[cfg(target_arch = "wasm32")]
pub use browser::*;
