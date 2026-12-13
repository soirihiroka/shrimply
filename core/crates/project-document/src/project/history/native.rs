use super::*;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use status::request_finish as request_finish_commit_status;
use status::{request_save as request_save_status_update, set_save as set_save_status};
use view::View;

const RECOVERY_FLUSH_INTERVAL: Duration = Duration::from_millis(150);
const ATTACHED_SAVE_DEBOUNCE: Duration = Duration::from_millis(20);
const ATTACHED_SAVE_RETRY: Duration = Duration::from_secs(1);

const HISTORY_SAVE_INTERVAL: Duration = Duration::from_secs(30);
static NEXT_HISTORY_STEP: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct PendingUpdates {
    content: Option<(u64, Arc<Project>)>,
    view: Option<View>,
    count: usize,
}

#[derive(Clone)]
pub(super) struct HistorySender {
    jobs: Sender<HistoryJob>,
    updates: Arc<Mutex<Option<PendingUpdates>>>,
    awaiting_publish: Arc<AtomicBool>,
    publication_conflict: Option<Arc<Mutex<Option<String>>>>,
}

impl HistorySender {
    fn send(&self, job: HistoryJob) -> Result<(), mpsc::SendError<HistoryJob>> {
        self.jobs.send(job)
    }

    fn update(&self, change: impl FnOnce(&mut PendingUpdates)) -> bool {
        let mut pending = self.updates.lock().expect("project updates lock poisoned");
        if pending.is_none() && self.jobs.send(HistoryJob::Update).is_err() {
            return false;
        }
        let pending = pending.get_or_insert_with(PendingUpdates::default);
        change(pending);
        if pending.content.is_some() {
            self.awaiting_publish.store(true, Ordering::Release);
        }
        true
    }
}

type PublishAttached = dyn FnMut(&Project, &Project, bool) -> Result<(), PublishError> + Send;

pub(super) struct Attachment {
    published: Arc<Project>,
    published_at: Instant,
    publish_before_commit: bool,
    recovery: PathBuf,
    conflict: Arc<Mutex<Option<String>>>,
    staged: Option<Arc<Project>>,
    publish: Box<PublishAttached>,
}

pub fn restore_editor_view(path: &Path, project: &mut Project) {
    match View::read(path) {
        Ok(Some(view)) => view.apply(project),
        Ok(None) => (),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "Could not restore the editor view")
        }
    }
}

pub fn activate_attached_project(
    project: &Project,
    path: &Path,
    publish_before_commit: bool,
    publish: impl FnMut(&Project, &Project, bool) -> Result<(), PublishError> + Send + 'static,
) {
    set_active_project_path(path);
    let project = Arc::new(project.clone());
    let recovery = shrimply_path_core::config_directory()
        .join("attached-recovery")
        .join(project_config_key(path))
        .join(format!("{}.shrimp", Uuid::new_v4()));
    let attachment = Attachment {
        published: project.clone(),
        published_at: Instant::now(),
        publish_before_commit,
        recovery,
        conflict: Arc::default(),
        staged: None,
        publish: Box::new(publish),
    };
    start_history_worker(
        project,
        path.to_path_buf(),
        HistoryStorage::Attached(attachment),
    );
}

pub fn activate_remote_project(path: &Path, project: &Project) {
    set_active_project_path(path);
    start_history_worker(
        Arc::new(project.clone()),
        path.to_path_buf(),
        HistoryStorage::Remote,
    );
}

pub fn checkpoint_fingerprint(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let mut hash = shrimply_resource_pipeline::fingerprint::Writer::default();
    std::io::copy(&mut file, &mut hash)
        .map_err(|error| format!("could not read project: {error}"))?;
    Ok(hash.finish())
}

impl Drop for PreparedProject {
    fn drop(&mut self) {
        if self.project.is_some() {
            release_project_lock(&self.path);
        }
    }
}

pub fn prepare_project(path: &Path) -> Result<PreparedProject, ProjectLoadError> {
    match prepare_project_with_frame_grid_repair(path)? {
        ProjectPreparation::Ready(project) => Ok(project),
        ProjectPreparation::FrameGridRepair(_) => Err(ProjectLoadError::Other(
            "project is not aligned to the project frame grid".to_string(),
        )),
    }
}

/// Read the saved project without acquiring an editor lock or starting autosave.
pub fn load_project_snapshot(path: &Path) -> Result<Project, String> {
    load_project_snapshot_with_fingerprint(path).map(|(project, _)| project)
}

/// Return the validated project and the identity of the very bytes decoded.
pub fn load_project_snapshot_with_fingerprint(path: &Path) -> Result<(Project, String), String> {
    let (outcome, fingerprint) = read_project_with_frame_grid_repair(path)?;
    match outcome {
        ProjectValidationOutcome::Valid(project) => Ok((project, fingerprint)),
        ProjectValidationOutcome::FrameGridRepair(_) => {
            Err("Project needs frame-grid repair. Open and save it in the editor first.".into())
        }
    }
}

/// Check for a new on-disk document without adopting a partially written checkpoint.
pub fn changed_checkpoint(
    path: &Path,
    observed_fingerprint: &str,
) -> Result<Option<(Project, String)>, String> {
    if saved_project_fingerprint().as_deref() == Some(observed_fingerprint) {
        return Ok(None);
    }
    let (project, fingerprint) = load_project_snapshot_with_fingerprint(path)?;
    if checkpoint_fingerprint(path)? != fingerprint {
        return Err("Project changed while loading. Wait for its next complete save.".into());
    }
    Ok(Some((project, fingerprint)))
}

fn read_project_with_frame_grid_repair(
    path: &Path,
) -> Result<(ProjectValidationOutcome, String), String> {
    if !is_project_path(path) {
        return Err(format!(
            "{} is not a supported project file",
            path.display()
        ));
    }
    let (project, fingerprint) = storage::read_project(path)?;
    let outcome = validate_with_frame_grid_repair(project)?;
    Ok((
        prepare_validation_outcome(outcome, path.parent().unwrap_or_else(|| Path::new("."))),
        fingerprint,
    ))
}

pub fn read_project_for_editor(path: &Path) -> Result<ProjectValidationOutcome, String> {
    read_project_with_frame_grid_repair(path).map(|(outcome, _)| outcome)
}

pub fn prepare_project_with_frame_grid_repair(
    path: &Path,
) -> Result<ProjectPreparation, ProjectLoadError> {
    if !is_project_path(path) {
        return Err(ProjectLoadError::Other(format!(
            "{} is not a supported project file",
            path.display()
        )));
    }
    acquire_project_lock(path).map_err(project_lock_error)?;
    let started = Instant::now();
    tracing::info!(path = %path.display(), "Loading project");
    let (outcome, fingerprint) = read_project_with_frame_grid_repair(path).map_err(|error| {
        release_project_lock(path);
        ProjectLoadError::Other(error)
    })?;
    let mut project = match outcome {
        ProjectValidationOutcome::Valid(project) => project,
        ProjectValidationOutcome::FrameGridRepair(project) => {
            release_project_lock(path);
            return Ok(ProjectPreparation::FrameGridRepair(project));
        }
    };
    let recovered = (|| {
        let Some(bytes) = recovery::load(&recovery::path(path), &fingerprint)? else {
            return Ok(false);
        };
        let outcome = validate_with_frame_grid_repair(decode_shrimp(&bytes)?)?;
        let directory = path.parent().unwrap_or_else(|| Path::new("."));
        match prepare_validation_outcome(outcome, directory) {
            ProjectValidationOutcome::Valid(candidate) => {
                project = candidate;
                Ok(true)
            }
            ProjectValidationOutcome::FrameGridRepair(_) => {
                Err("project recovery data needs frame-grid repair".to_string())
            }
        }
    })()
    .map_err(|error| {
        release_project_lock(path);
        ProjectLoadError::Other(error)
    })?;
    tracing::info!(
        path = %path.display(),
        elapsed_ms = started.elapsed().as_millis(),
        "Prepared project"
    );
    Ok(ProjectPreparation::Ready(PreparedProject {
        project: Some(project),
        fingerprint,
        recovered,
        path: path.to_path_buf(),
    }))
}

/// Persist a prepared API edit before advancing the in-memory undo history.
pub fn commit_edit_saved(project: &Project, message: &str) -> Result<(), String> {
    project
        .validate()
        .map_err(|error| format!("cannot commit invalid project: {error}"))?;
    let project = Arc::new(project.clone());
    save_candidate(project.clone(), message)?;
    commit_session(project, None);
    Ok(())
}

fn send_worker_request(
    build: impl FnOnce(Sender<Result<(), String>>) -> HistoryJob,
    dropped_label: &str,
) -> Result<(), String> {
    let sender = ACTIVE_SESSION
        .with(|slot| slot.borrow().as_ref().map(|worker| worker.sender.clone()))
        .ok_or_else(|| "project history is unavailable".to_string())?;
    let (response_tx, response_rx) = mpsc::channel();
    sender
        .send(build(response_tx))
        .map_err(|_| "project history worker stopped unexpectedly".to_string())?;
    response_rx
        .recv()
        .map_err(|_| format!("project history worker dropped the {dropped_label} response"))?
}

pub(super) fn save_candidate(project: Arc<Project>, message: &str) -> Result<(), String> {
    begin_commit_status(message);
    let result = send_worker_request(
        |response_tx| HistoryJob::CommitSaved { project, response_tx },
        "commit",
    );
    finish_commit_status();
    if result.is_err() && requires_publication() {
        REJECTED_REMOTE_EDIT.set(true);
    }
    result
}

pub fn take_rejected_remote_edit() -> bool {
    REJECTED_REMOTE_EDIT.replace(false)
}

pub fn clear_remote_save_error() {
    if requires_publication() {
        set_save_status(SaveStatus::Saved);
    }
}

/// Adopt an already validated external save without writing over the file that
/// triggered it. Both autosave's baseline and undo history advance together.
pub fn adopt_project_snapshot(project: &Project, fingerprint: &str) -> Result<(), String> {
    adopt_snapshot(project, fingerprint, None)
}

pub fn has_unpublished_edits() -> bool {
    ACTIVE_SESSION.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|session| session.sender.awaiting_publish.load(Ordering::Acquire))
    })
}

pub fn attached_publication_conflict() -> Option<String> {
    ACTIVE_SESSION.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref()?
            .sender
            .publication_conflict
            .as_ref()?
            .lock()
            .expect("publication conflict lock poisoned")
            .clone()
    })
}

pub fn adopt_attached_snapshot(project: &Project, read_started: Instant) -> Result<(), String> {
    if has_unpublished_edits() {
        return Err("local edits are waiting to be published".into());
    }
    adopt_snapshot(project, "", Some(read_started))
}

fn adopt_snapshot(
    project: &Project,
    fingerprint: &str,
    read_started: Option<Instant>,
) -> Result<(), String> {
    project.validate()?;
    let project = Arc::new(project.clone());
    send_worker_request(
        |response_tx| HistoryJob::Adopt {
            project: project.clone(),
            fingerprint: fingerprint.to_owned(),
            read_started,
            response_tx,
        },
        "adopt",
    )?;
    if session_is_attached() {
        adopt_peer(project);
    } else {
        commit_session(project, None);
    }
    Ok(())
}

pub fn commit_peer_snapshot(project: &Project) -> Result<(), String> {
    project.validate()?;
    let project = Arc::new(project.clone());
    if !queue_project(project.clone(), "Shared project update") {
        return Err("project history worker stopped unexpectedly".into());
    }
    adopt_peer(project);
    Ok(())
}

fn adopt_peer(project: Arc<Project>) {
    ACTIVE_SESSION.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .expect("project session exists")
            .document
            .adopt_peer(project);
    });
    advance_history_revision();
}

/// Persist a history destination before moving its cursor or exposing the project.
pub fn change_history_saved(project: &mut Project, redo: bool) -> Result<bool, String> {
    let Some(mut candidate) = history_destination(redo) else {
        return Ok(false);
    };
    candidate.copy_view_state_from(project);
    save_candidate(
        Arc::new(candidate),
        if redo { "Redo edit" } else { "Undo edit" },
    )?;
    Ok(change_session_history(project, redo))
}

pub fn save() -> Result<(), String> {
    save_history(false)
}

/// Flush queued edits and view changes without rewriting an unchanged document.
pub fn flush_history() -> Result<(), String> {
    save_history(true)
}

fn save_history(only_pending: bool) -> Result<(), String> {
    send_worker_request(
        |response_tx| HistoryJob::Save {
            response_tx,
            only_pending,
        },
        "save",
    )
}

pub fn shutdown_history() -> Result<(), String> {
    if ACTIVE_SESSION.with(|slot| slot.borrow().is_none()) {
        advance_history_revision();
        return Ok(());
    }
    send_worker_request(|response_tx| HistoryJob::Shutdown { response_tx }, "shutdown")?;
    ACTIVE_SESSION.with(|slot| slot.borrow_mut().take());
    advance_history_revision();
    Ok(())
}

pub fn save_as(path: &Path) -> Result<(), String> {
    if !is_project_path(path) {
        return Err("projects can only be saved as .shrimp files".into());
    }
    let current_path = active_project_path();
    let path_changed = current_path != path;
    if path_changed {
        acquire_project_lock(path).map_err(project_lock_message)?;
    }
    let result = send_worker_request(
        |response_tx| HistoryJob::SaveAs {
            path: path.to_path_buf(),
            response_tx,
        },
        "save",
    );

    if result.is_ok() && path_changed {
        ACTIVE_SESSION.with(|slot| {
            if let Some(session) = slot.borrow_mut().as_mut() {
                session.attached = false;
            }
        });
        release_project_lock(&current_path);
        set_active_project_path(path);
    } else if result.is_err() && path_changed {
        release_project_lock(path);
    }
    result
}

pub fn save_project_copy(path: &Path, project: &Project) -> Result<(), String> {
    let path = normalized_project_path(path);
    acquire_project_lock(&path).map_err(project_lock_message)?;
    let result = storage::write_project(&path, project).map(|_| ());
    release_project_lock(&path);
    result
}

pub fn save_view_state(project: &Project) {
    let sender = history_worker(|| Arc::new(project.clone()));
    if !sender.update(|pending| pending.view = Some(View::capture(project))) {
        tracing::warn!("Could not queue project view state");
        set_save_status(SaveStatus::Failed(
            "project history worker stopped unexpectedly".to_string(),
        ));
    }
}

pub(super) fn queue_project(project: Arc<Project>, action: &str) -> bool {
    let sender = history_worker(|| project.clone());
    let step = NEXT_HISTORY_STEP
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    begin_commit_status(action);
    tracing::trace!(step, action, "Queueing project snapshot");
    if sender.update(|pending| {
        pending.content = Some((step, project));
        pending.view = None;
        pending.count += 1;
    }) {
        true
    } else {
        tracing::warn!("Could not queue project snapshot");
        set_save_status(SaveStatus::Failed(
            "project history worker stopped unexpectedly".to_string(),
        ));
        finish_commit_status();
        false
    }
}

enum HistoryJob {
    Adopt {
        project: Arc<Project>,
        fingerprint: String,
        read_started: Option<Instant>,
        response_tx: Sender<Result<(), String>>,
    },
    CommitSaved {
        project: Arc<Project>,
        response_tx: Sender<Result<(), String>>,
    },
    Update,
    Save {
        response_tx: Sender<Result<(), String>>,
        only_pending: bool,
    },
    SaveAs {
        path: PathBuf,
        response_tx: Sender<Result<(), String>>,
    },
    Shutdown {
        response_tx: Sender<Result<(), String>>,
    },
}

fn history_worker(project: impl FnOnce() -> Arc<Project>) -> HistorySender {
    let sender =
        ACTIVE_SESSION.with(|slot| slot.borrow().as_ref().map(|session| session.sender.clone()));
    sender.unwrap_or_else(|| {
        start_history_worker(
            project(),
            active_project_path(),
            HistoryStorage::Local {
                fingerprint: None,
                recovered: false,
            },
        )
    })
}

pub(super) enum HistoryStorage {
    Local {
        fingerprint: Option<String>,
        recovered: bool,
    },
    Remote,
    Attached(Attachment),
}

pub(super) fn start_history_worker(
    project: Arc<Project>,
    path: PathBuf,
    storage: HistoryStorage,
) -> HistorySender {
    let in_memory = matches!(&storage, HistoryStorage::Remote);
    let (initial_fingerprint, recovered, attachment) = match storage {
        HistoryStorage::Local {
            fingerprint,
            recovered,
        } => (fingerprint, recovered, None),
        HistoryStorage::Remote => (None, false, None),
        HistoryStorage::Attached(attachment) => (None, false, Some(attachment)),
    };
    let (jobs, receiver) = mpsc::channel();
    let updates = Arc::new(Mutex::new(None::<PendingUpdates>));
    let awaiting_publish = Arc::new(AtomicBool::new(false));
    let sender = HistorySender {
        jobs,
        updates: updates.clone(),
        awaiting_publish: awaiting_publish.clone(),
        publication_conflict: attachment
            .as_ref()
            .filter(|attachment| attachment.publish_before_commit)
            .map(|attachment| attachment.conflict.clone()),
    };
    let publish_before_commit = attachment
        .as_ref()
        .is_some_and(|attachment| attachment.publish_before_commit);
    let fingerprint = Arc::new(Mutex::new(initial_fingerprint));
    let observed_fingerprint = fingerprint.clone();
    let attached = attachment.is_some();
    let document = if attached || in_memory {
        ProjectSession::at_revision(project.clone(), 0, session::SHARED_HISTORY_LIMIT)
    } else {
        ProjectSession::new(project.clone())
    };
    let mut worker = HistoryWorker {
        project,
        recovery_path: recovery::path(&path),
        path,
        observed_fingerprint,
        attachment,
        in_memory,
        updates,
        awaiting_publish,
        pending_save: recovered,
        pending_content: recovered,
        last_update: Instant::now(),
        last_snapshot: Instant::now(),
        recovery_due: None,
        save_failed: false,
    };
    thread::spawn(move || worker.run(receiver));
    ACTIVE_SESSION.with(|slot| {
        *slot.borrow_mut() = Some(ActiveSession {
            attached,
            publish_before_commit,
            document,
            sender: sender.clone(),
            fingerprint,
        })
    });
    advance_history_revision();
    sender
}

#[derive(Clone, Copy)]
enum SaveMode {
    Queued,
    Immediate,
}

struct HistoryWorker {
    project: Arc<Project>,
    path: PathBuf,
    recovery_path: PathBuf,
    observed_fingerprint: Arc<Mutex<Option<String>>>,
    attachment: Option<Attachment>,
    in_memory: bool,
    updates: Arc<Mutex<Option<PendingUpdates>>>,
    awaiting_publish: Arc<AtomicBool>,
    pending_save: bool,
    pending_content: bool,
    last_update: Instant,
    last_snapshot: Instant,
    recovery_due: Option<Instant>,
    save_failed: bool,
}

impl HistoryWorker {
    fn finish_publish(&self) {
        let pending = self.updates.lock().expect("project updates lock poisoned");
        if pending.as_ref().is_none_or(|p| p.content.is_none()) {
            self.awaiting_publish.store(false, Ordering::Release);
        }
    }

    fn save_current(&mut self, mode: SaveMode) -> Result<(), String> {
        let project = self.project.clone();
        self.save_doc(&project, mode)
    }

    fn save_doc(&mut self, project: &Arc<Project>, mode: SaveMode) -> Result<(), String> {
        save_project(
            &self.path,
            project,
            &self.observed_fingerprint,
            self.attachment.as_mut(),
            self.in_memory,
            mode,
        )
    }

    fn flush_pending(&mut self, only_pending: bool) -> Result<(), String> {
        if only_pending && !self.pending_save {
            return Ok(());
        }
        if only_pending && !self.pending_content {
            save_view_state_project(
                &self.path,
                &self.project,
                &self.observed_fingerprint,
                self.attachment.is_some() || self.in_memory,
            )
        } else {
            self.save_current(SaveMode::Queued)
        }
    }

    fn apply_save_result(&mut self, result: &Result<(), String>) {
        self.pending_save = result.is_err();
        self.save_failed = self.pending_save;
        if result.is_ok() {
            self.finish_publish();
            self.pending_content = false;
            self.recovery_due = None;
        }
        if self.pending_save {
            self.last_update = Instant::now();
        }
    }

    fn run(&mut self, receiver: mpsc::Receiver<HistoryJob>) {
        loop {
            let now = Instant::now();
            if self.recovery_due.is_some_and(|due| due <= now) {
                self.recovery_due = None;
                let receipt = self
                    .observed_fingerprint
                    .lock()
                    .expect("project receipt lock poisoned");
                if let Some(checkpoint) = receipt.as_deref()
                    && let Err(error) = storage::encode_project(&self.path, &self.project)
                        .and_then(|bytes| recovery::write(&self.recovery_path, checkpoint, &bytes))
                {
                    request_save_status_update(SaveStatus::Failed(error));
                }
            }
            let job = if self.pending_save {
                let debounce = if self.attachment.is_some() && self.pending_content {
                    if self.save_failed {
                        ATTACHED_SAVE_RETRY
                    } else {
                        ATTACHED_SAVE_DEBOUNCE
                    }
                } else {
                    HISTORY_SAVE_DEBOUNCE
                };
                let idle_wait = debounce.saturating_sub(now.duration_since(self.last_update));
                let periodic_wait =
                    HISTORY_SAVE_INTERVAL.saturating_sub(now.duration_since(self.last_snapshot));
                let wait = if self.pending_content && self.attachment.is_none() {
                    idle_wait.min(periodic_wait)
                } else {
                    idle_wait
                };
                let wait = self.recovery_due.map_or(wait, |due| wait.min(due.duration_since(now)));
                match receiver.recv_timeout(wait) {
                    Ok(job) => job,
                    Err(mpsc::RecvTimeoutError::Timeout)
                        if self.recovery_due.is_some_and(|due| due <= Instant::now()) =>
                    {
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let saving_content = self.pending_content;
                        let result = self.flush_pending(true);
                        self.apply_save_result(&result);
                        if saving_content
                            && self.attachment.is_none()
                            && !self.in_memory
                            && self.last_snapshot.elapsed() >= HISTORY_SAVE_INTERVAL
                        {
                            save_snapshot(&self.path, &self.project);
                            self.last_snapshot = Instant::now();
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        let _ = self.flush_pending(true);
                        break;
                    }
                }
            } else {
                match receiver.recv() {
                    Ok(job) => job,
                    Err(_) => break,
                }
            };

            match job {
                HistoryJob::Adopt {
                    project: updated,
                    fingerprint: loaded_fingerprint,
                    read_started,
                    response_tx,
                } => {
                    if let Some(attachment) = &self.attachment
                        && read_started.is_some_and(|started| started < attachment.published_at)
                    {
                        let _ = response_tx.send(Err("a newer local edit was published".into()));
                        continue;
                    }
                    if self.pending_content {
                        let _ = response_tx.send(Err(
                            "project changed outside Shrimply while it had unsaved edits".into(),
                        ));
                        continue;
                    }
                    self.project = updated;
                    if let Some(attachment) = &mut self.attachment {
                        attachment.published = self.project.clone();
                    }
                    if read_started.is_none() {
                        *self
                            .observed_fingerprint
                            .lock()
                            .expect("project receipt lock poisoned") = Some(loaded_fingerprint);
                    }
                    recovery::discard(&self.recovery_path);
                    self.pending_save &= self.attachment.is_some();
                    self.pending_content = false;
                    let had_conflict = self.attachment.as_ref().is_some_and(|attachment| {
                        let mut conflict = attachment
                            .conflict
                            .lock()
                            .expect("publication conflict lock poisoned");
                        if attachment.publish_before_commit {
                            conflict.take().is_some()
                        } else {
                            conflict.is_some()
                        }
                    });
                    if !had_conflict {
                        request_save_status_update(SaveStatus::Saved);
                    }
                    let _ = response_tx.send(Ok(()));
                }
                HistoryJob::CommitSaved { project: updated, response_tx } => {
                    if self.pending_content {
                        if let Err(error) = self.save_current(SaveMode::Queued) {
                            let _ = response_tx.send(Err(error));
                            continue;
                        }
                        self.finish_publish();
                        self.pending_content = false;
                        self.pending_save = false;
                        self.recovery_due = None;
                    }
                    let result = self.save_doc(&updated, SaveMode::Immediate);
                    if result.is_ok() {
                        self.finish_publish();
                        self.project = updated;
                        self.pending_save = false;
                        self.pending_content = false;
                    }
                    let _ = response_tx.send(result);
                }
                HistoryJob::Update => {
                    let pending = self
                        .updates
                        .lock()
                        .expect("project updates lock poisoned")
                        .take()
                        .expect("an update signal has pending edits or view state");
                    if let Some((step, updated)) = pending.content {
                        self.project = updated;
                        self.pending_content = true;
                        self.save_failed = false;
                        if self.attachment.is_none() {
                            self.recovery_due
                                .get_or_insert(Instant::now() + RECOVERY_FLUSH_INTERVAL);
                        }
                        request_save_status_update(SaveStatus::Pending);
                        tracing::debug!(step, "Updated pending project snapshot");
                        for _ in 0..pending.count {
                            request_finish_commit_status();
                        }
                    }
                    if let Some(view) = pending.view {
                        view.apply(Arc::make_mut(&mut self.project));
                    }
                    self.pending_save = true;
                    self.last_update = Instant::now();
                }
                HistoryJob::Save { response_tx, only_pending } => {
                    let result = self.flush_pending(only_pending);
                    self.apply_save_result(&result);
                    let _ = response_tx.send(result);
                }
                HistoryJob::SaveAs { path: new_path, response_tx } => {
                    if self.attachment.is_some() {
                        let result = self.save_current(SaveMode::Queued);
                        if result.is_err() || new_path == self.path {
                            let _ = response_tx.send(result);
                            continue;
                        }
                    }
                    let previous_path = std::mem::replace(&mut self.path, new_path);
                    let result = write_project(
                        &self.path,
                        &self.project,
                        &self.observed_fingerprint,
                        self.path == previous_path,
                    );
                    if result.is_err() {
                        self.path = previous_path;
                    } else {
                        recovery::discard(&self.recovery_path);
                        self.recovery_path = recovery::path(&self.path);
                        self.attachment = None;
                        self.recovery_due = None;
                        self.pending_save = false;
                        self.pending_content = false;
                    }
                    let _ = response_tx.send(result);
                }
                HistoryJob::Shutdown { response_tx } => {
                    let result = self.flush_pending(true);
                    let saved = result.is_ok();
                    let _ = response_tx.send(result);
                    if saved {
                        break;
                    }
                    // Failed shutdown retains its owner, pending document and
                    // undo history so the host can repair storage and retry.
                    self.last_update = Instant::now();
                }
            }
        }
    }
}

fn save_project(
    path: &Path,
    project: &Arc<Project>,
    fingerprint: &Mutex<Option<String>>,
    attachment: Option<&mut Attachment>,
    in_memory: bool,
    mode: SaveMode,
) -> Result<(), String> {
    let result = if let Some(attachment) = attachment {
        let result = publish_attached(path, project, attachment, mode);
        request_save_status_update(match &result {
            Ok(()) => attachment
                .conflict
                .lock()
                .expect("publication conflict lock poisoned")
                .clone()
                .map_or(SaveStatus::Saved, SaveStatus::Failed),
            Err(error) => SaveStatus::Failed(error.clone()),
        });
        result
    } else if in_memory {
        View::capture(project).write(path)
    } else {
        write_project(path, project, fingerprint, true)
    };
    if let Err(error) = &result {
        tracing::warn!(path = %path.display(), "Could not save project: {error}");
    }
    result
}

fn publish_attached(
    path: &Path,
    project: &Arc<Project>,
    attachment: &mut Attachment,
    mode: SaveMode,
) -> Result<(), String> {
    let preserve = !attachment.publish_before_commit || matches!(mode, SaveMode::Queued);
    if !preserve
        && let Some(conflict) = attachment
            .conflict
            .lock()
            .expect("publication conflict lock poisoned")
            .clone()
    {
        return Err(conflict);
    }
    if !Arc::ptr_eq(&attachment.published, project) {
        let backup = &attachment.recovery;
        if preserve
            && attachment
                .staged
                .as_ref()
                .is_none_or(|staged| !Arc::ptr_eq(staged, project))
        {
            fs::create_dir_all(backup.parent().expect("recovery path has a parent"))
                .map_err(|error| error.to_string())
                .and_then(|()| storage::write_project(backup, project))
                .map_err(|error| format!("Could not preserve the pending edit: {error}"))?;
            attachment.staged = Some(project.clone());
        }
        match (attachment.publish)(&attachment.published, project, preserve) {
            Ok(()) => {
                if preserve {
                    recovery::discard(backup);
                }
            }
            Err(PublishError::Retry(error)) if preserve => {
                return Err(format!(
                    "{error}. Unpublished edits have been saved at {}",
                    backup.display()
                ));
            }
            Err(PublishError::Conflict(error)) if preserve => {
                let conflict = backup.with_file_name(format!("{}.shrimp", Uuid::new_v4()));
                fs::rename(backup, &conflict).map_err(|rename_error| {
                    format!(
                        "{error}. Pending edits remain at {} ({rename_error})",
                        backup.display()
                    )
                })?;
                *attachment
                    .conflict
                    .lock()
                    .expect("publication conflict lock poisoned") = Some(format!(
                    "{error}. Conflicting edits were preserved in {}",
                    conflict.display()
                ));
            }
            Err(PublishError::Retry(error) | PublishError::Conflict(error)) => return Err(error),
        }
        attachment.published = project.clone();
        attachment.published_at = Instant::now();
        attachment.staged = None;
    }
    if let Err(error) = View::capture(project).write(path) {
        tracing::warn!(path = %path.display(), %error, "Could not save the editor view");
    }
    Ok(())
}

fn save_view_state_project(
    path: &Path,
    project: &Project,
    fingerprint: &Mutex<Option<String>>,
    attached: bool,
) -> Result<(), String> {
    if attached {
        return View::capture(project).write(path);
    }
    let started = Instant::now();
    let result = {
        let mut receipt = fingerprint.lock().expect("project receipt lock poisoned");
        write_local_checkpoint(path, project, &mut receipt, true)
    };
    tracing::info!(
        elapsed_us = started.elapsed().as_micros(),
        success = result.is_ok(),
        "View-state disk write completed"
    );
    if let Err(error) = &result {
        tracing::warn!(path = %path.display(), "Could not save project view state: {error}");
    }
    result
}

fn save_snapshot(path: &Path, project: &Project) {
    let started = Instant::now();
    match storage::write_snapshot(path, project) {
        Ok(snapshot) => tracing::info!(
            path = %snapshot.display(),
            elapsed_ms = started.elapsed().as_millis(),
            "Saved periodic project snapshot"
        ),
        Err(error) => tracing::warn!(
            path = %path.display(),
            "Could not save periodic project snapshot: {error}"
        ),
    }
}

fn write_project(
    path: &Path,
    project: &Project,
    fingerprint: &Mutex<Option<String>>,
    compare_checkpoint: bool,
) -> Result<(), String> {
    request_save_status_update(SaveStatus::Saving);
    let started = Instant::now();
    tracing::info!(path = %path.display(), "Saving project");
    let result = {
        // A watcher must not observe our replacement file with the previous receipt.
        let mut receipt = fingerprint.lock().expect("project receipt lock poisoned");
        write_local_checkpoint(path, project, &mut receipt, compare_checkpoint)
    };
    request_save_status_update(match &result {
        Ok(()) => SaveStatus::Saved,
        Err(error) => SaveStatus::Failed(error.clone()),
    });
    if result.is_ok() {
        tracing::info!(
            path = %path.display(),
            elapsed_ms = started.elapsed().as_millis(),
            "Saved project"
        );
    }
    result
}

fn write_local_checkpoint(
    path: &Path,
    project: &Project,
    receipt: &mut Option<String>,
    compare_checkpoint: bool,
) -> Result<(), String> {
    let bytes = storage::encode_project(path, project)?;
    let recovery_path = recovery::path(path);
    if compare_checkpoint && let Some(checkpoint) = receipt.as_deref() {
        let disk = fs::read(path)
            .map_err(|error| format!("could not check project file {}: {error}", path.display()))?;
        if disk != bytes && shrimply_resource_pipeline::fingerprint::digest(&disk) != checkpoint {
            return Err(format!(
                "project file changed outside Shrimply: {}",
                path.display()
            ));
        }
        if recovery_path.is_file() {
            recovery::write(&recovery_path, checkpoint, &bytes)?;
        }
    }
    *receipt = Some(storage::write_checkpoint(path, &bytes)?);
    if compare_checkpoint {
        recovery::discard(&recovery_path);
    }
    Ok(())
}

fn project_lock_error(error: ProjectLockError) -> ProjectLoadError {
    match error {
        ProjectLockError::AlreadyLockedByThisInstance => {
            ProjectLoadError::Other("project is already open in this instance".to_string())
        }
        ProjectLockError::AlreadyLockedByOtherInstance { owner } => {
            ProjectLoadError::LockedByOtherInstance { owner }
        }
        ProjectLockError::CouldNotInspect(error) => ProjectLoadError::Other(error),
        ProjectLockError::CouldNotCreate(error) => ProjectLoadError::Other(error),
        ProjectLockError::RegistryUnavailable => {
            ProjectLoadError::Other("could not acquire the project lock registry".to_string())
        }
    }
}

fn project_lock_message(error: ProjectLockError) -> String {
    match project_lock_error(error) {
        ProjectLoadError::LockedByOtherInstance { owner } => {
            format!("project is open by process {}", owner.pid())
        }
        ProjectLoadError::Other(error) => error,
    }
}
