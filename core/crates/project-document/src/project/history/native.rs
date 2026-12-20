use super::*;
use std::collections::VecDeque;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use status::{StatusEvent, StatusSender, set_save as set_save_status};
use view::View;

const RECOVERY_FLUSH_INTERVAL: Duration = Duration::from_millis(150);
const ATTACHED_SAVE_DEBOUNCE: Duration = Duration::from_millis(20);
const ATTACHED_COALESCE_DEBOUNCE: Duration = Duration::from_millis(200);
const ATTACHED_COALESCE_MAX_WAIT: Duration = Duration::from_secs(1);
const ATTACHED_SAVE_RETRY: Duration = Duration::from_secs(1);

const HISTORY_SAVE_INTERVAL: Duration = Duration::from_secs(30);
static NEXT_HISTORY_STEP: AtomicU64 = AtomicU64::new(0);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().expect("project history lock poisoned")
}

#[derive(Clone)]
struct QueuedAction {
    step: u64,
    project: Arc<Project>,
    label: Arc<str>,
    coalesce: Option<(u64, Box<str>)>,
    first_at: Instant,
    updated_at: Instant,
}

#[derive(Default)]
struct PendingUpdates {
    actions: VecDeque<QueuedAction>,
    view: Option<View>,
    count: usize,
}

fn push_action(queue: &mut VecDeque<QueuedAction>, action: QueuedAction) {
    if action.coalesce.is_some()
        && let Some(tail) = queue.back_mut()
        && tail.coalesce == action.coalesce
    {
        tail.step = action.step;
        tail.project = action.project;
        tail.label = action.label;
        tail.updated_at = action.updated_at;
        return;
    }
    queue.push_back(action);
}

#[derive(Clone)]
pub(super) struct HistorySender {
    jobs: Sender<HistoryJob>,
    updates: Arc<Mutex<Option<PendingUpdates>>>,
    awaiting_publish: Arc<AtomicBool>,
    publication_conflict: Option<Arc<Mutex<Option<String>>>>,
}

impl HistorySender {
    fn update(&self, change: impl FnOnce(&mut PendingUpdates)) -> bool {
        let mut pending = lock(&self.updates);
        if pending.is_none() && self.jobs.send(HistoryJob::Update).is_err() {
            return false;
        }
        let pending = pending.get_or_insert_with(PendingUpdates::default);
        change(pending);
        if !pending.actions.is_empty() {
            self.awaiting_publish.store(true, Ordering::Release);
        }
        true
    }
}

type PublishAttached = dyn FnMut(&Project, &Project, &str, bool) -> Result<(), PublishError> + Send;

pub(super) struct Attachment {
    published: Arc<Project>,
    published_at: Instant,
    remote: bool,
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
    remote: bool,
    publish: impl FnMut(&Project, &Project, &str, bool) -> Result<(), PublishError> + Send + 'static,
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
        remote,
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
    match read_project_with_frame_grid_repair(path)?.0 {
        ProjectValidationOutcome::Valid(project) => Ok(project),
        ProjectValidationOutcome::FrameGridRepair(_) => {
            Err("Project needs frame-grid repair. Open and save it in the editor first.".into())
        }
    }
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

struct LockGuard<'a>(&'a Path, bool);
impl Drop for LockGuard<'_> {
    fn drop(&mut self) {
        if self.1 {
            release_project_lock(self.0);
        }
    }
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
    let mut lock = LockGuard(path, true);
    let started = Instant::now();
    tracing::info!(path = %path.display(), "Loading project");
    let (outcome, fingerprint) =
        read_project_with_frame_grid_repair(path).map_err(ProjectLoadError::Other)?;
    let mut project = match outcome {
        ProjectValidationOutcome::Valid(project) => project,
        ProjectValidationOutcome::FrameGridRepair(project) => {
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
    .map_err(ProjectLoadError::Other)?;
    lock.1 = false;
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

fn send_worker_request_async(
    build: impl FnOnce(Sender<Result<(), String>>) -> HistoryJob,
) -> Result<mpsc::Receiver<Result<(), String>>, String> {
    let sender = with_session(|s| s.sender.clone())
        .ok_or_else(|| "project history is unavailable".to_string())?;
    let (response_tx, response_rx) = mpsc::channel();
    sender
        .jobs
        .send(build(response_tx))
        .map_err(|_| "project history worker stopped unexpectedly".to_string())?;
    Ok(response_rx)
}

fn send_worker_request(
    build: impl FnOnce(Sender<Result<(), String>>) -> HistoryJob,
    dropped_label: &str,
) -> Result<(), String> {
    send_worker_request_async(build)?
        .recv()
        .map_err(|_| format!("project history worker dropped the {dropped_label} response"))?
}

pub(super) fn save_candidate(project: Arc<Project>, message: &str) -> Result<(), String> {
    let label = begin_commit_status(message);
    let result = send_worker_request(
        |response_tx| HistoryJob::CommitSaved {
            project,
            label,
            response_tx,
        },
        "commit",
    );
    finish_commit_status();
    if result.is_err() && is_remote() {
        REJECTED_REMOTE_EDIT.set(true);
    }
    result
}

pub fn take_rejected_remote_edit() -> bool {
    REJECTED_REMOTE_EDIT.replace(false)
}

pub fn clear_remote_save_error() {
    if is_remote() && attached_publication_conflict().is_none() {
        set_save_status(SaveStatus::Saved);
    }
}

pub fn has_unpublished_edits() -> bool {
    with_session(|s| s.sender.awaiting_publish.load(Ordering::Acquire)).unwrap_or(false)
}

pub fn attached_publication_conflict() -> Option<String> {
    with_session(|s| lock(s.sender.publication_conflict.as_ref()?).clone()).flatten()
}

pub fn adopt_attached_snapshot(project: &Project, read_started: Instant) -> Result<(), String> {
    if has_unpublished_edits() {
        return Err("local edits are waiting to be published".into());
    }
    project.validate()?;
    let project = Arc::new(project.clone());
    send_worker_request(
        |response_tx| HistoryJob::Adopt {
            project: project.clone(),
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
    if !queue_project(project.clone(), "Shared project update", None) {
        return Err("project history worker stopped unexpectedly".into());
    }
    adopt_peer(project);
    Ok(())
}

fn adopt_peer(project: Arc<Project>) {
    with_session_mut(|s| s.document.adopt_peer(project)).expect("project session exists");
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

pub struct PendingSave(mpsc::Receiver<Result<(), String>>);

impl PendingSave {
    pub fn wait(self) -> Result<(), String> {
        self.0
            .recv()
            .map_err(|_| "project history worker dropped the save response".to_string())?
    }
}

pub fn request_save() -> Result<PendingSave, String> {
    request_save_history(false)
}

pub fn request_flush() -> Result<PendingSave, String> {
    request_save_history(true)
}

fn request_save_history(only_pending: bool) -> Result<PendingSave, String> {
    send_worker_request_async(|response_tx| HistoryJob::Save {
        response_tx,
        only_pending,
    })
    .map(PendingSave)
}

fn save_history(only_pending: bool) -> Result<(), String> {
    request_save_history(only_pending)?.wait()
}

fn shutdown_history_with_save(save: bool) -> Result<(), String> {
    if ACTIVE_SESSION.with(|slot| slot.borrow().is_none()) {
        advance_history_revision();
        return Ok(());
    }
    let result = send_worker_request(
        |response_tx| HistoryJob::Shutdown { response_tx, save },
        "shutdown",
    );
    if save {
        result?;
    } else if result.is_err() {
        recovery::discard(&recovery::path(&active_project_path()));
    }
    ACTIVE_SESSION.with(|slot| slot.borrow_mut().take());
    advance_history_revision();
    Ok(())
}

pub fn shutdown_history() -> Result<(), String> {
    shutdown_history_with_save(true)
}

pub fn discard_history() {
    let _ = shutdown_history_with_save(false);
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

pub(super) fn queue_project(
    project: Arc<Project>,
    action: &str,
    coalesce: Option<(u64, &str)>,
) -> bool {
    let sender = history_worker(|| project.clone());
    let step = NEXT_HISTORY_STEP
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    let now = Instant::now();
    let label = begin_commit_status(action);
    tracing::trace!(step, action, "Queueing project snapshot");
    if sender.update(|pending| {
        push_action(
            &mut pending.actions,
            QueuedAction {
                step,
                project,
                label,
                coalesce: coalesce.map(|(generation, group)| (generation, group.into())),
                first_at: now,
                updated_at: now,
            },
        );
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
        read_started: Instant,
        response_tx: Sender<Result<(), String>>,
    },
    CommitSaved {
        project: Arc<Project>,
        label: Arc<str>,
        response_tx: Sender<Result<(), String>>,
    },
    Update,
    Save {
        response_tx: Sender<Result<(), String>>,
        only_pending: bool,
    },
    Shutdown {
        response_tx: Sender<Result<(), String>>,
        save: bool,
    },
}

fn history_worker(project: impl FnOnce() -> Arc<Project>) -> HistorySender {
    with_session(|s| s.sender.clone()).unwrap_or_else(|| {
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
            .map(|attachment| attachment.conflict.clone()),
    };
    let remote = attachment
        .as_ref()
        .is_some_and(|attachment| attachment.remote);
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
        queue: VecDeque::new(),
        awaiting_publish,
        pending_save: recovered,
        pending_content: recovered,
        last_update: Instant::now(),
        last_snapshot: Instant::now(),
        recovery_due: None,
        save_failed: false,
        status: status::sender(),
    };
    thread::spawn(move || worker.run(receiver));
    bump_coalesce_generation();
    ACTIVE_SESSION.with(|slot| {
        *slot.borrow_mut() = Some(ActiveSession {
            attached,
            remote,
            document,
            sender: sender.clone(),
            fingerprint,
        })
    });
    advance_history_revision();
    sender
}

enum PublishOutcome {
    Published,
    Conflict(String),
}

enum FlushError {
    Retry(String),
    Conflict(String),
}

impl FlushError {
    fn into_message(self) -> String {
        match self {
            Self::Retry(error) | Self::Conflict(error) => error,
        }
    }
}

struct HistoryWorker {
    project: Arc<Project>,
    path: PathBuf,
    recovery_path: PathBuf,
    observed_fingerprint: Arc<Mutex<Option<String>>>,
    attachment: Option<Attachment>,
    in_memory: bool,
    updates: Arc<Mutex<Option<PendingUpdates>>>,
    queue: VecDeque<QueuedAction>,
    awaiting_publish: Arc<AtomicBool>,
    pending_save: bool,
    pending_content: bool,
    last_update: Instant,
    last_snapshot: Instant,
    recovery_due: Option<Instant>,
    save_failed: bool,
    status: StatusSender,
}

impl HistoryWorker {
    fn drain_updates(&mut self) -> bool {
        let Some(pending) = lock(&self.updates).take() else {
            return false;
        };
        let had_actions = !pending.actions.is_empty();
        let was_empty = self.queue.is_empty();
        for action in pending.actions {
            let step = action.step;
            self.project = action.project.clone();
            if self.attachment.is_some() {
                push_action(&mut self.queue, action);
            }
            self.pending_content = true;
            if self.attachment.is_none() || was_empty {
                self.save_failed = false;
            }
            if self.attachment.is_none() {
                self.recovery_due
                    .get_or_insert(Instant::now() + RECOVERY_FLUSH_INTERVAL);
            }
            tracing::debug!(step, "Queued project snapshot");
        }
        if had_actions {
            self.status.post(StatusEvent::Save(SaveStatus::Pending));
            for _ in 0..pending.count {
                self.status.post(StatusEvent::Finish);
            }
        }
        if let Some(view) = pending.view {
            view.apply(Arc::make_mut(&mut self.project));
        }
        self.pending_save = true;
        self.last_update = Instant::now();
        true
    }

    fn finish_publish(&self) {
        if self.queue.is_empty() {
            let pending = lock(&self.updates);
            if pending.as_ref().is_none_or(|p| p.actions.is_empty()) {
                self.awaiting_publish.store(false, Ordering::Release);
            }
        }
    }

    fn attached_status(&self) -> SaveStatus {
        self.attachment
            .as_ref()
            .and_then(|attachment| lock(&attachment.conflict).clone())
            .map_or(SaveStatus::Saved, SaveStatus::Failed)
    }

    fn save_doc(&mut self, project: &Arc<Project>, label: &str) -> Result<(), String> {
        let result = if let Some(attachment) = self.attachment.as_mut() {
            self.status.post(StatusEvent::Save(SaveStatus::Saving));
            let result = publish_attached(project, label, attachment, false);
            let status = match &result {
                Ok(PublishOutcome::Published) => self.attached_status(),
                Ok(PublishOutcome::Conflict(_)) => unreachable!("immediate save rejects conflicts"),
                Err(error) => SaveStatus::Failed(error.clone()),
            };
            self.status.post(StatusEvent::Save(status));
            if result.is_ok() {
                write_editor_view(&self.path, project);
            }
            result.map(|_| ())
        } else if self.in_memory {
            View::capture(project).write(&self.path)
        } else {
            write_project(
                &self.path,
                project,
                &self.observed_fingerprint,
                true,
                &self.status,
            )
        };
        if let Err(error) = &result {
            tracing::warn!(path = %self.path.display(), "Could not save project: {error}");
        }
        result
    }

    fn publish_next_queued(&mut self) -> Result<PublishOutcome, String> {
        let Some(action) = self.queue.front().cloned() else {
            return Ok(PublishOutcome::Published);
        };
        self.status.post(StatusEvent::Save(SaveStatus::Saving));
        let outcome = {
            let attachment = self
                .attachment
                .as_mut()
                .expect("queued action requires attachment");
            publish_attached(&action.project, &action.label, attachment, true)
        };
        match outcome {
            Ok(PublishOutcome::Published) => {
                self.queue.pop_front();
                self.drain_updates();
                self.save_failed = false;
                if self.queue.is_empty() {
                    write_editor_view(&self.path, &self.project);
                    self.clear_pending();
                    self.status.post(StatusEvent::Save(self.attached_status()));
                } else {
                    self.pending_save = true;
                    self.status.post(StatusEvent::Save(SaveStatus::Pending));
                }
                Ok(PublishOutcome::Published)
            }
            Ok(PublishOutcome::Conflict(error)) => {
                self.drain_updates();
                let latest = self
                    .queue
                    .back()
                    .map_or_else(|| self.project.clone(), |entry| entry.project.clone());
                self.queue.clear();
                let message = {
                    let attachment = self
                        .attachment
                        .as_mut()
                        .expect("queued action requires attachment");
                    let message = preserve_conflict(attachment, &action.project, &latest, &error);
                    attachment.published = latest;
                    attachment.published_at = Instant::now();
                    attachment.staged = None;
                    message
                };
                write_editor_view(&self.path, &self.project);
                self.save_failed = false;
                self.clear_pending();
                self.status
                    .post(StatusEvent::Save(SaveStatus::Failed(message.clone())));
                Ok(PublishOutcome::Conflict(message))
            }
            Err(error) => {
                tracing::warn!(path = %self.path.display(), "Could not publish queued edit: {error}");
                self.save_failed = true;
                self.pending_save = true;
                self.last_update = Instant::now();
                self.status
                    .post(StatusEvent::Save(SaveStatus::Failed(error.clone())));
                Err(error)
            }
        }
    }

    fn flush_pending(&mut self, only_pending: bool) -> Result<(), FlushError> {
        self.drain_updates();
        if self.attachment.is_some() {
            while !self.queue.is_empty() {
                match self.publish_next_queued() {
                    Ok(PublishOutcome::Published) => {}
                    Ok(PublishOutcome::Conflict(message)) => {
                        return Err(FlushError::Conflict(message));
                    }
                    Err(error) => return Err(FlushError::Retry(error)),
                }
            }
            if let Some(attachment) = &self.attachment
                && attachment.remote
                && let Some(message) = lock(&attachment.conflict).clone()
            {
                self.pending_save = false;
                return Err(FlushError::Conflict(message));
            }
            if !only_pending || self.pending_save {
                save_view_state_project(
                    &self.path,
                    &self.project,
                    &self.observed_fingerprint,
                    true,
                )
                .map_err(FlushError::Retry)?;
                self.clear_pending();
            }
            return Ok(());
        }
        if only_pending && !self.pending_save {
            return Ok(());
        }
        if only_pending && !self.pending_content {
            save_view_state_project(
                &self.path,
                &self.project,
                &self.observed_fingerprint,
                self.in_memory,
            )
            .map_err(FlushError::Retry)
        } else {
            let project = self.project.clone();
            self.save_doc(&project, "Save project")
                .map_err(FlushError::Retry)
        }
    }

    fn next_wait(&self, now: Instant) -> Duration {
        if self.attachment.is_some() {
            if let Some(front) = self.queue.front() {
                return if self.save_failed {
                    ATTACHED_SAVE_RETRY.saturating_sub(now.duration_since(self.last_update))
                } else if self.queue.len() > 1 {
                    Duration::ZERO
                } else if front.coalesce.is_some() {
                    let idle = ATTACHED_COALESCE_DEBOUNCE
                        .saturating_sub(now.duration_since(front.updated_at));
                    let max = ATTACHED_COALESCE_MAX_WAIT
                        .saturating_sub(now.duration_since(front.first_at));
                    idle.min(max)
                } else {
                    ATTACHED_SAVE_DEBOUNCE.saturating_sub(now.duration_since(front.updated_at))
                };
            }
            return HISTORY_SAVE_DEBOUNCE.saturating_sub(now.duration_since(self.last_update));
        }
        let idle_wait = HISTORY_SAVE_DEBOUNCE.saturating_sub(now.duration_since(self.last_update));
        let periodic_wait =
            HISTORY_SAVE_INTERVAL.saturating_sub(now.duration_since(self.last_snapshot));
        let wait = if self.pending_content {
            idle_wait.min(periodic_wait)
        } else {
            idle_wait
        };
        self.recovery_due
            .map_or(wait, |due| wait.min(due.duration_since(now)))
    }

    fn clear_pending(&mut self) {
        self.finish_publish();
        self.pending_save = false;
        self.pending_content = false;
        self.recovery_due = None;
    }

    fn apply_save_result(&mut self, result: &Result<(), FlushError>) {
        match result {
            Ok(()) => {
                self.save_failed = false;
                self.clear_pending();
            }
            Err(FlushError::Conflict(_)) => {}
            Err(FlushError::Retry(_)) => {
                self.save_failed = true;
                self.pending_save = true;
                self.last_update = Instant::now();
            }
        }
    }

    fn run(&mut self, receiver: mpsc::Receiver<HistoryJob>) {
        loop {
            self.drain_updates();
            let now = Instant::now();
            if self.recovery_due.is_some_and(|due| due <= now) {
                self.recovery_due = None;
                let receipt = lock(&self.observed_fingerprint);
                if let Some(checkpoint) = receipt.as_deref()
                    && let Err(error) = storage::encode_project(&self.path, &self.project)
                        .and_then(|bytes| recovery::write(&self.recovery_path, checkpoint, &bytes))
                {
                    self.status
                        .post(StatusEvent::Save(SaveStatus::Failed(error)));
                }
            }
            let job = if self.pending_save || !self.queue.is_empty() {
                let wait = self.next_wait(now);
                let received = if wait.is_zero() {
                    match receiver.try_recv() {
                        Ok(job) => Ok(job),
                        Err(mpsc::TryRecvError::Empty) => Err(mpsc::RecvTimeoutError::Timeout),
                        Err(mpsc::TryRecvError::Disconnected) => {
                            Err(mpsc::RecvTimeoutError::Disconnected)
                        }
                    }
                } else {
                    receiver.recv_timeout(wait)
                };
                match received {
                    Ok(job) => job,
                    Err(mpsc::RecvTimeoutError::Timeout)
                        if self.recovery_due.is_some_and(|due| due <= Instant::now()) =>
                    {
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        self.drain_updates();
                        if self.attachment.is_some() && !self.queue.is_empty() {
                            if self.next_wait(Instant::now()).is_zero() {
                                let _ = self.publish_next_queued();
                            }
                            continue;
                        }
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
                    read_started,
                    response_tx,
                } => {
                    self.drain_updates();
                    if let Some(attachment) = &self.attachment
                        && read_started < attachment.published_at
                    {
                        let _ = response_tx.send(Err("a newer local edit was published".into()));
                        continue;
                    }
                    if self.pending_content || !self.queue.is_empty() {
                        let _ = response_tx.send(Err(
                            "project changed outside Shrimply while it had unsaved edits".into(),
                        ));
                        continue;
                    }
                    self.project = updated;
                    if let Some(attachment) = &mut self.attachment {
                        attachment.published = self.project.clone();
                    }
                    recovery::discard(&self.recovery_path);
                    self.pending_save &= self.attachment.is_some();
                    self.pending_content = false;
                    let had_conflict = self
                        .attachment
                        .as_ref()
                        .is_some_and(|attachment| lock(&attachment.conflict).take().is_some());
                    if !had_conflict || self.attachment.as_ref().is_some_and(|a| a.remote) {
                        self.status.post(StatusEvent::Save(SaveStatus::Saved));
                    }
                    let _ = response_tx.send(Ok(()));
                }
                HistoryJob::CommitSaved {
                    project: updated,
                    label,
                    response_tx,
                } => {
                    self.drain_updates();
                    if self.pending_content || !self.queue.is_empty() {
                        if let Err(error) = self.flush_pending(true) {
                            let _ = response_tx.send(Err(error.into_message()));
                            continue;
                        }
                        self.clear_pending();
                    }
                    let result = self.save_doc(&updated, &label);
                    if result.is_ok() {
                        self.project = updated;
                        self.clear_pending();
                    }
                    let _ = response_tx.send(result);
                }
                HistoryJob::Update => {
                    self.drain_updates();
                }
                HistoryJob::Save {
                    response_tx,
                    only_pending,
                } => {
                    let result = self.flush_pending(only_pending);
                    self.apply_save_result(&result);
                    let _ = response_tx.send(result.map_err(FlushError::into_message));
                }
                HistoryJob::Shutdown { response_tx, save } => {
                    let result = if save {
                        self.flush_pending(true)
                    } else {
                        recovery::discard(&self.recovery_path);
                        Ok(())
                    };
                    let result = match result {
                        Err(FlushError::Conflict(_))
                            if !self.attachment.as_ref().is_some_and(|a| a.remote) =>
                        {
                            Ok(())
                        }
                        other => other.map_err(FlushError::into_message),
                    };
                    let done = result.is_ok();
                    let _ = response_tx.send(result);
                    if done {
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

fn write_editor_view(path: &Path, project: &Project) {
    if let Err(error) = View::capture(project).write(path) {
        tracing::warn!(path = %path.display(), %error, "Could not save the editor view");
    }
}

fn preserve_conflict(
    attachment: &mut Attachment,
    staged_project: &Arc<Project>,
    latest: &Arc<Project>,
    error: &str,
) -> String {
    let backup = &attachment.recovery;
    let conflict = backup.with_file_name(format!("{}.shrimp", Uuid::new_v4()));
    let saved = if Arc::ptr_eq(staged_project, latest) && backup.is_file() {
        fs::rename(backup, &conflict).map_err(|e| e.to_string())
    } else {
        let write = fs::create_dir_all(backup.parent().expect("recovery path has a parent"))
            .map_err(|e| e.to_string())
            .and_then(|()| storage::write_project(&conflict, latest).map(|_| ()));
        if write.is_ok() {
            recovery::discard(backup);
        }
        write
    };
    let message = match saved {
        Ok(()) => format!(
            "{error}. Conflicting edits were preserved in {}",
            conflict.display()
        ),
        Err(save_error) => format!(
            "{error}. Pending edits remain at {} ({save_error})",
            backup.display()
        ),
    };
    *lock(&attachment.conflict) = Some(message.clone());
    message
}

fn publish_attached(
    project: &Arc<Project>,
    label: &str,
    attachment: &mut Attachment,
    preserve: bool,
) -> Result<PublishOutcome, String> {
    if !preserve && let Some(conflict) = lock(&attachment.conflict).clone() {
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
        if attachment.remote && lock(&attachment.conflict).is_some() {
            return Ok(PublishOutcome::Conflict(
                "The previous conflict is unresolved".into(),
            ));
        }
        match (attachment.publish)(&attachment.published, project, label, preserve) {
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
                return Ok(PublishOutcome::Conflict(error));
            }
            Err(PublishError::Retry(error) | PublishError::Conflict(error)) => return Err(error),
        }
        attachment.published = project.clone();
        attachment.published_at = Instant::now();
        attachment.staged = None;
    }
    Ok(PublishOutcome::Published)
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
    let result = write_local_checkpoint(path, project, &mut lock(fingerprint), true);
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
    status: &StatusSender,
) -> Result<(), String> {
    status.post(StatusEvent::Save(SaveStatus::Saving));
    let started = Instant::now();
    tracing::info!(path = %path.display(), "Saving project");
    // A watcher must not observe our replacement file with the previous receipt.
    let result = write_local_checkpoint(path, project, &mut lock(fingerprint), compare_checkpoint);
    status.post(StatusEvent::Save(match &result {
        Ok(()) => SaveStatus::Saved,
        Err(error) => SaveStatus::Failed(error.clone()),
    }));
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
    #[cfg(target_os = "android")]
    super::publish_document(path)?;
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
        ProjectLockError::CouldNotInspect(error) | ProjectLockError::CouldNotCreate(error) => {
            ProjectLoadError::Other(error)
        }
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
