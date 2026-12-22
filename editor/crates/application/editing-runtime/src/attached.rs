use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use shrimply_editing_api::{
    bridge::{Bridge, BridgeError},
    protocol::{
        ApplyChanges, BridgeCommand, LiveSnapshot, MediaRewrites, SessionMesh, SessionState,
        SessionUpdates, SessionVersion,
    },
};
use shrimply_project_document::project::{self, Project, ProjectChanges, PublishError};
use shrimply_project_service::{ProjectVersion, ServerVersion, SharedWorkspace, local};
use uuid::Uuid;

use super::{
    SharedPlayerState, SharedSelectionState, WorkerChannel, content_revision, decode, player_state,
    refresh_inspector, remote::RemoteMedia, replace_live_project, text,
};

mod version;
pub use version::{MatchVersion, VersionMismatch, VersionPrompt};

const INVENTORY_INTERVAL: Duration = Duration::from_secs(2);
const UPDATE_INTERVAL: Duration = Duration::from_millis(100);
const PERFORMANCE_INTERVAL: Duration = Duration::from_millis(500);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const OPEN_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum OpenError {
    Version(Box<VersionPrompt>),
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Version(prompt) => write!(f, "{prompt}"),
            Self::Failed(error) => f.write_str(error),
        }
    }
}

impl From<String> for OpenError {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

impl From<BridgeError> for OpenError {
    fn from(error: BridgeError) -> Self {
        match error {
            BridgeError::IncompatibleService(owner) => Self::Version(Box::new(VersionPrompt {
                mismatch: VersionMismatch::LegacyLocal,
                action: Some(MatchVersion::RestartLegacyService(owner)),
            })),
            error => Self::Failed(error.to_string()),
        }
    }
}

pub fn open(
    path: &Path,
    forced: &[VersionMismatch],
    action: Option<MatchVersion>,
    #[cfg(target_os = "android")] owner: &std::sync::OnceLock<crate::embedded::Lease>,
) -> Result<Option<Project>, OpenError> {
    if let Some(action) = action
        && !action.apply(path)?
    {
        return Ok(None);
    }
    #[cfg(target_os = "android")]
    {
        check_remote(path, forced)?;
        let lease = crate::embedded::Lease::open(path)?;
        let project = load_snapshot(path, Bridge::connect_or_launch(path).map_err(text)?)?;
        let _ = owner.set(lease);
        Ok(Some(project))
    }
    #[cfg(not(target_os = "android"))]
    Ok(Some(load_snapshot(path, connect_project(path, forced)?)?))
}

#[cfg(not(target_os = "android"))]
pub fn connect_project(path: &Path, forced: &[VersionMismatch]) -> Result<Bridge, OpenError> {
    check_remote(path, forced)?;
    version::check_bridge(path, Bridge::connect_or_launch(path)?, forced)
}

fn check_remote(path: &Path, forced: &[VersionMismatch]) -> Result<(), OpenError> {
    if let Some(workspace) = SharedWorkspace::open(path)?
        && let Some(prompt) = VersionPrompt::remote(&workspace.link().server)
        && !forced.contains(&prompt.mismatch)
    {
        return Err(OpenError::Version(Box::new(prompt)));
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub fn stop_local_service(path: &Path) -> Result<(), String> {
    if let Some(owner) = project::project_lock_owner(path)? {
        Bridge::close_owned(path, &owner).map_err(text)?;
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub fn restart_local_service(path: &Path) -> Result<(), String> {
    stop_local_service(path)?;
    Bridge::connect_or_launch(path)
        .and_then(Bridge::version)
        .map(|_| ())
        .map_err(text)
}

fn bind_snapshot_media(project: &mut Project, media: Option<&RemoteMedia>) -> Result<(), String> {
    if let Some(media) = media {
        return media.bind(project);
    }
    project.bind_project_files();
    Ok(())
}

pub fn load_snapshot(path: &Path, bridge: Bridge) -> Result<Project, String> {
    let response = bridge
        .request_with_timeout(BridgeCommand::Snapshot, OPEN_TIMEOUT)
        .map_err(text)?;
    let revision = response
        .pointer("/shared_project/revision")
        .or_else(|| response.get("local_revision"))
        .and_then(|v| v.as_u64());
    let mut snapshot = decode!(LiveSnapshot, response);
    snapshot.project.shared_revision = revision.map(|r| Arc::new(AtomicU64::new(r)));
    let media = RemoteMedia::open(path)?;
    if media.is_some() {
        revision.ok_or("Missing shared revision")?;
    }
    bind_snapshot_media(&mut snapshot.project, media.as_ref())?;
    project::restore_editor_view(path, &mut snapshot.project);
    Ok(snapshot.project)
}

pub fn load_saved_snapshot(path: &Path) -> Result<Project, String> {
    match RemoteMedia::open(path)? {
        Some(media) => Ok(Arc::unwrap_or_clone(media.load_version()?.project)),
        None if project::database_path(path).is_some() => {
            Ok(Arc::unwrap_or_clone(local::load(path)?.project))
        }
        None => project::load_project_snapshot(path),
    }
}

pub async fn save_as(path: PathBuf, snapshot: Project) -> Result<Option<PathBuf>, String> {
    if project::is_snapshot_path(&path) {
        save_copy(&path, snapshot, project::save_project_copy).await?;
        return Ok(None);
    }
    let source = project::active_project_path();
    if project::database_path(&source).is_some() {
        return super::run_blocking("Copy project history", move || {
            local::copy(&source, &path).map(Some)
        })
        .await;
    }
    save_copy(&path, snapshot, local::create).await?;
    Ok(Some(path))
}

pub async fn save_copy(
    path: &Path,
    mut project: Project,
    save: fn(&Path, &Project) -> Result<(), String>,
) -> Result<(), String> {
    use shrimply_project_service::{blob_digest, file_sync::stage_copy};
    let source = project::active_project_path();
    if project::database_path(&source).is_some() {
        let path = path.to_owned();
        return super::run_blocking("Export snapshot", move || save(&path, &project)).await;
    }
    let remote =
        super::run_blocking("Open project media", move || RemoteMedia::open(&source)).await?;
    if let Some(media) = remote {
        project.captured_http_assets.extend(
            media
                .workspace
                .captured_assets(&media.client, &media.cache)
                .await
                .map_err(text)?,
        );
    }
    let path = path.to_owned();
    let (path, project, stage) = super::run_blocking("Prepare project copy", move || {
        let path = project::normalized_project_path(&path);
        if SharedWorkspace::open(&path)?.is_some() {
            return Err("Choose a local destination outside shared project workspaces".into());
        }
        project.index_assets()?;
        if project.assets().is_empty() {
            return Ok((path, project, None));
        }
        let media = path.with_extension("media");
        if media.try_exists().map_err(text)? {
            return Err(format!(
                "Choose a destination without an existing media folder at {}",
                media.display()
            ));
        }
        let parent = path
            .parent()
            .ok_or("The project copy needs a parent directory")?;
        let stage = tempfile::Builder::new()
            .prefix(".shrimply-media-")
            .tempdir_in(parent)
            .map_err(text)?;
        Ok((path, project, Some(stage)))
    })
    .await?;
    let Some(stage) = stage else {
        return super::run_blocking("Save project copy", move || save(&path, &project)).await;
    };
    let media = path.with_extension("media");
    let mut sources = BTreeMap::<PathBuf, PathBuf>::new();
    let mut blobs = BTreeMap::<String, std::ffi::OsString>::new();
    for asset in project.assets() {
        let source = asset.path();
        if source.as_os_str().is_empty() || sources.contains_key(source) {
            continue;
        }
        let (file, blob) = stage_copy(asset, stage.path()).await?;
        if blob_digest(source).is_some_and(|expected| expected != blob.digest) {
            return Err(format!(
                "Media verification failed for {}",
                source.display()
            ));
        }
        let filename = match blobs.entry(blob.digest.clone()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let filename = blob
                    .reference_path(source)
                    .file_name()
                    .expect("blob reference has a filename")
                    .to_owned();
                let destination = stage.path().join(&filename);
                super::run_blocking("Store project media", move || {
                    file.persist_noclobber(destination).map(drop).map_err(text)
                })
                .await?;
                entry.insert(filename)
            }
        };
        sources.insert(source.to_owned(), media.join(filename));
    }
    super::run_blocking("Save project copy", move || {
        let mut project = project;
        project.visit_assets_mut(|asset| {
            if let Some(dest) = sources.get(asset.path()) {
                *asset = shrimply_asset::Asset::new(dest);
            }
        });
        project.project_http_assets = None;
        fs::rename(stage.path(), &media).map_err(text)?;
        if let Err(error) = save(&path, &project) {
            if let Err(cleanup) = fs::remove_dir_all(&media) {
                tracing::warn!(path = %media.display(), %cleanup, "Could not clean up the failed managed copy");
            }
            return Err(error);
        }
        Ok(())
    }).await
}

pub fn activate(path: &Path, project: &Project) {
    let target = path.to_path_buf();
    let remote = SharedWorkspace::open(path)
        .expect("project location was checked on open")
        .is_some();
    let revision = project.shared_revision.clone();
    let mut in_flight: Option<(ApplyChanges, Arc<Project>)> = None;
    let mut canonical_media = MediaRewrites::new();
    project::activate_attached_project(
        project,
        path,
        remote,
        move |before, after, label, retry| {
            let mut acknowledged = None;
            if let Some((operation, sent)) = &mut in_flight {
                let sent = sent.clone();
                let result = publish(&target, operation, revision.as_deref());
                if matches!(&result, Err(PublishError::Conflict(_))) {
                    in_flight = None;
                }
                canonical_media.extend(result?);
                acknowledged = Some(sent);
                in_flight = None;
            }
            let before = acknowledged.as_deref().unwrap_or(before);
            if !canonical_media.is_empty() {
                let paths = before.assets();
                canonical_media.retain(|source, _| paths.iter().any(|a| a.path() == source));
            }
            let changes = if canonical_media.is_empty() {
                ProjectChanges::between(before, after)
            } else {
                let (mut canonical_before, mut canonical_after) = (before.clone(), after.clone());
                for project in [&mut canonical_before, &mut canonical_after] {
                    project.visit_assets_mut(|asset| {
                        if let Some(reference) = canonical_media.get(asset.path()) {
                            *asset = reference.clone().into();
                        }
                    });
                }
                ProjectChanges::between(&canonical_before, &canonical_after)
            }
            .map_err(|e| PublishError::Retry(e.to_string()))?;
            if !changes.is_empty() {
                let mut operation = ApplyChanges {
                    id: Uuid::new_v4(),
                    label: if label.is_empty() {
                        "Edit project".into()
                    } else {
                        label.to_owned()
                    },
                    changes,
                    replay: false,
                    asset_import_sources: after.asset_import_sources.clone(),
                };
                let result = publish(&target, &mut operation, revision.as_deref());
                if retry && matches!(&result, Err(PublishError::Retry(_))) {
                    in_flight = Some((operation, Arc::new(after.clone())));
                }
                canonical_media.extend(result?);
            }
            Ok(())
        },
    );
}

fn publish(
    target: &Path,
    operation: &mut ApplyChanges,
    revision: Option<&AtomicU64>,
) -> Result<MediaRewrites, PublishError> {
    let bridge = version::reconnect(target).map_err(|e| PublishError::Retry(e.to_string()))?;
    let receipt = bridge
        .request(BridgeCommand::ApplyChanges(operation.clone()))
        .map_err(|error| match error {
            BridgeError::Rejected(message)
                if message.starts_with("revision conflict:")
                    || message.starts_with("project changed at ")
                    || message.starts_with("Shared source projects require ") =>
            {
                PublishError::Conflict(message)
            }
            error => {
                operation.replay = true;
                PublishError::Retry(error.to_string())
            }
        })?;
    // Retry the provider copy even when the service replayed a receipt.
    #[cfg(target_os = "android")]
    local::flush(target).map_err(PublishError::Retry)?;
    // A local editor explicitly attached to an older service gets only the rewrite map.
    if revision.is_none() && receipt.is_object() {
        return serde_json::from_value(receipt).map_err(|error| PublishError::Retry(text(error)));
    }
    let (rewrites, acknowledged): (MediaRewrites, Option<u64>) = serde_json::from_value(receipt)
        .map_err(|error| {
            operation.replay = true;
            PublishError::Retry(error.to_string())
        })?;
    if let (Some(revision), Some(value)) = (revision, acknowledged) {
        revision.store(value, Ordering::Release);
    }
    Ok(rewrites)
}

pub struct BranchResolution {
    pub fork: Option<PathBuf>,
    version: ProjectVersion,
    started: Instant,
    local_revision: u64,
}

pub fn resolve_branch(
    path: &Path,
    local_revision: u64,
    draft: Option<Project>,
) -> Result<BranchResolution, String> {
    let started = Instant::now();
    let media = RemoteMedia::open(path)?;
    let version = match &media {
        Some(media) => media.load_version()?,
        None => local::load(path)?,
    };
    let fork = if let Some(draft) = draft {
        let base = draft
            .shared_revision
            .as_ref()
            .ok_or("Missing branch revision")?
            .load(Ordering::Acquire);
        let path = if let Some(media) = media {
            let link = media.workspace.link();
            let fork = SharedWorkspace::new(link.with_target(link.target.checkout(base)));
            let (saved, _) = fork.publish(
                &media.client,
                fork.get(&media.client)?,
                draft,
                "Save conflicting edits",
                Uuid::new_v4(),
                false,
                &Default::default(),
            )?;
            (saved.revision != base).then(|| fork.link().session_path())
        } else {
            local::save_fork(path, base, &draft)?
        };
        Some(path.ok_or("No changes to save on a new branch. Reload to continue.")?)
    } else {
        None
    };
    Ok(BranchResolution {
        fork,
        version,
        started,
        local_revision,
    })
}

struct PollState {
    version: Option<SessionVersion>,
    applied_seek: Option<Uuid>,
    branch_name: Option<String>,
    next_update: Instant,
    next_inventory: Instant,
    sync_error: Option<String>,
    server_connected: Option<bool>,
    server_version: Option<ServerVersion>,
    file_sync_revision: Option<std::time::SystemTime>,
}

type PollReply = (
    Instant,
    Option<std::time::SystemTime>,
    Result<SessionState, String>,
);

pub struct Editor {
    project: Rc<RefCell<Project>>,
    player: SharedPlayerState,
    selection: SharedSelectionState,
    presence_id: Uuid,
    name: String,
    media: Option<RemoteMedia>,
    accepted_server_version: Option<ServerVersion>,
    state: RefCell<PollState>,
    worker: WorkerChannel<SessionUpdates, PollReply>,
}

impl Editor {
    pub fn new(
        target: &Path,
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        selection: SharedSelectionState,
        forced: &[VersionMismatch],
    ) -> Result<Self, String> {
        let media = RemoteMedia::open(target)?;
        let accepted_server_version = media.as_ref().and_then(|media| {
            forced.iter().rev().find_map(|m| match m {
                VersionMismatch::Remote { server, service }
                    if *server == media.workspace.link().server =>
                {
                    Some(service.clone())
                }
                _ => None,
            })
        });
        let target = target.to_path_buf();
        let worker_media = media.clone();
        let mut next_performance = Instant::now();
        let mut next_label = next_performance;
        let mut local_label = None;
        let worker = WorkerChannel::spawn(move |mut update: SessionUpdates| {
            let started = Instant::now();
            let file_sync_rev = worker_media.as_ref().and_then(|media| {
                shrimply_project_service::file_sync::Store::new(media.workspace.link()).modified()
            });
            let send_perf = started >= next_performance;
            if send_perf {
                update.performance = Some(
                    serde_json::to_value(shrimply_profiling::report())
                        .expect("performance report is serializable"),
                );
            }
            let result = version::reconnect(&target)
                .map_err(text)
                .and_then(|b| {
                    b.request_with_timeout(
                        BridgeCommand::SessionUpdates(Box::new(update)),
                        REQUEST_TIMEOUT,
                    )
                    .map_err(text)
                })
                .and_then(|v| serde_json::from_value::<SessionState>(v).map_err(text))
                .and_then(|mut state| {
                    if let Some(project) = &mut state.project {
                        bind_snapshot_media(project, worker_media.as_ref())?;
                    }
                    if worker_media.is_none() {
                        if started >= next_label || state.project.is_some() {
                            local_label = local::branch_label(&target)?;
                            next_label = started + INVENTORY_INTERVAL;
                        }
                        state.branch_name = local_label.clone();
                    }
                    Ok(state)
                });
            if send_perf && result.is_ok() {
                next_performance = started + PERFORMANCE_INTERVAL;
            }
            (started, file_sync_rev, result)
        });
        if let Some(media) = &media {
            shrimply_project_service::live::set_connection(
                media.workspace.link().target.branch_id,
                media.client.clone(),
            );
        }
        let now = Instant::now();
        Ok(Self {
            project,
            player,
            selection,
            presence_id: Uuid::new_v4(),
            name: super::peers::local_name(),
            media,
            accepted_server_version,
            state: RefCell::new(PollState {
                version: None,
                applied_seek: None,
                branch_name: None,
                next_update: now,
                next_inventory: now,
                sync_error: None,
                server_connected: None,
                server_version: None,
                file_sync_revision: None,
            }),
            worker,
        })
    }

    fn publish_live_mesh(&self, connected: bool, mesh: SessionMesh) {
        if self.media.is_some() {
            shrimply_project_service::live::update_sync(
                connected,
                self.presence_id,
                mesh.hosts,
                mesh.streams,
                mesh.recordings,
                mesh.live_playback,
            );
        }
    }

    pub fn poll(&self) -> Option<String> {
        if project::take_rejected_remote_edit()
            && let Some(committed) = project::committed_project()
        {
            let mut candidate = Arc::unwrap_or_clone(committed);
            candidate.copy_view_state_from(&self.project.borrow());
            replace_live_project(
                &self.project,
                &self.player,
                &self.selection,
                candidate,
                None,
            );
        }
        let mut version_notice = None;
        if let Ok((started, file_sync_rev, result)) = self.worker.receive.try_recv() {
            if self.media.is_some() {
                let changed = {
                    let mut s = self.state.borrow_mut();
                    std::mem::replace(&mut s.file_sync_revision, file_sync_rev) != file_sync_rev
                };
                if changed {
                    refresh_inspector(&self.player);
                }
            }
            match result {
                Err(error) => {
                    {
                        let mut s = self.state.borrow_mut();
                        s.sync_error = Some(error);
                        if self.media.is_some() {
                            s.next_inventory = Instant::now();
                        }
                    }
                    self.publish_live_mesh(false, SessionMesh::default());
                    player_state::set_collaborators(&self.player, Vec::new());
                }
                Ok(mut state) => {
                    let mesh = state.mesh.take().unwrap_or_default();
                    let connected = state.server_connected == Some(true);
                    let recovered = {
                        let mut s = self.state.borrow_mut();
                        s.sync_error = state.sync_error.take();
                        s.branch_name = state.branch_name.take();
                        if let Some(version) = state.server_version.take()
                            && s.server_version
                                .replace(version.clone())
                                .is_some_and(|prev| !prev.same_build(&version))
                            && !self
                                .accepted_server_version
                                .as_ref()
                                .is_some_and(|acc| acc.same_build(&version))
                            && let Some(media) = &self.media
                        {
                            let server = &media.workspace.link().server;
                            version_notice = Some(
                                match VersionPrompt::for_remote(server, version.clone()) {
                                    Some(prompt) => format!(
                                        "The project server version changed. Reopen the project to check it.\n\n{prompt}"
                                    ),
                                    None => {
                                        format!(
                                            "The project server at {server} updated to {version}."
                                        )
                                    }
                                },
                            );
                        }
                        std::mem::replace(&mut s.server_connected, state.server_connected)
                            == Some(false)
                            && connected
                    };
                    match self.sync_snapshot(started, state) {
                        Ok(()) => self.publish_live_mesh(connected, mesh),
                        Err(error) => {
                            tracing::debug!(%error, "Waiting to catch up with the editing service");
                        }
                    }
                    if recovered {
                        project::clear_remote_save_error();
                        player_state::refresh_project(
                            &self.player,
                            player_state::ProjectChange {
                                audio: true,
                                audio_beats: true,
                                audio_waveforms: true,
                                video: true,
                                inspector: true,
                                remote_media_reconnected: true,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
        let now = Instant::now();
        let (version, applied_seek, send_inventory) = {
            let mut s = self.state.borrow_mut();
            if now < s.next_update {
                return version_notice;
            }
            s.next_update = now + UPDATE_INTERVAL;
            (
                s.version,
                s.applied_seek,
                self.media.is_some() && now >= s.next_inventory,
            )
        };
        let presence = super::peers::capture(
            self.presence_id,
            &self.name,
            &self.player,
            &self.selection,
            &self.project.borrow(),
        );
        let device_inventory = send_inventory.then(|| {
            let mesh = shrimply_project_service::live::snapshot();
            shrimply_project_protocol::MeshHostDevices {
                host_id: mesh.local_host_id,
                host_name: mesh.local_host_name,
                supports_recording_finalization: true,
                supports_manual_recording: true,
                devices: mesh.local_devices.to_vec(),
            }
        });
        let recording_requests = self.media.as_ref().map_or_else(Vec::new, |_| {
            shrimply_project_service::live::take_recording_requests(
                !project::has_unpublished_edits(),
            )
        });
        match self.worker.send.try_send(SessionUpdates {
            version,
            presence,
            applied_seek,
            performance: None,
            device_inventory,
            recording_requests,
        }) {
            Ok(()) if send_inventory => {
                self.state.borrow_mut().next_inventory = now + INVENTORY_INTERVAL;
            }
            Ok(()) => {}
            Err(error) => {
                for req in error.into_inner().recording_requests {
                    shrimply_project_service::live::queue_recording_request(req);
                }
            }
        }
        version_notice
    }

    pub fn sync_error(&self) -> Option<String> {
        self.state.borrow().sync_error.clone()
    }

    pub fn branch_label(&self) -> Option<String> {
        self.state.borrow().branch_name.clone().or_else(|| {
            self.media
                .as_ref()?
                .workspace
                .link()
                .target
                .fork
                .map(|r| format!("r{r} · New branch on edit"))
        })
    }

    pub fn branch_conflict(&self) -> Option<String> {
        project::attached_publication_conflict()
    }

    pub fn reload_branch(&self, resolution: BranchResolution) -> Result<(), String> {
        if resolution.local_revision != project::history_revision()
            || self.branch_conflict().is_none()
        {
            return Err(
                "The draft changed while resolving the conflict. Your latest edits are still here."
                    .into(),
            );
        }
        let version = resolution.version;
        self.adopt_snapshot(
            resolution.started,
            Arc::unwrap_or_clone(version.project),
            Some(version.revision),
        )?;
        self.state.borrow_mut().version = None;
        Ok(())
    }

    fn sync_snapshot(&self, started: Instant, state: SessionState) -> Result<(), String> {
        let collaborators = state
            .participants
            .into_iter()
            .map(|peer| player_state::Collaborator {
                id: peer.id.as_u128(),
                name: peer.name,
                position: peer.position,
                playing: peer.playing,
                scope: project::SequenceScopeId::from_instance_ids(peer.scope.sequence_path),
                selected: peer.clips,
                selected_tracks: peer.tracks,
            })
            .collect();
        player_state::set_collaborators(&self.player, collaborators);
        if let Some(candidate) = state.project
            && self.branch_conflict().is_none()
        {
            self.adopt_snapshot(started, candidate, state.shared_revision)?;
        }
        let mut poll = self.state.borrow_mut();
        poll.version = Some(state.version);
        let previous = poll.applied_seek;
        poll.applied_seek = state.seek.map(|(id, _)| id);
        drop(poll);
        if let Some((id, position)) = state.seek
            && previous != Some(id)
        {
            player_state::seek_time(&self.player, position);
        }
        Ok(())
    }

    fn adopt_snapshot(
        &self,
        started: Instant,
        mut candidate: Project,
        shared_revision: Option<u64>,
    ) -> Result<(), String> {
        if project::has_unpublished_edits() {
            return Err("local edits are waiting to be published".into());
        }
        let project = self.project.borrow();
        let committed = project::committed_project().ok_or("editor session is closed")?;
        let revision = content_revision(&project)?;
        if content_revision(&committed)? != revision {
            return Err("an interactive edit is in progress".into());
        }
        let shared = project.shared_revision.clone();
        if let (Some(current), Some(incoming)) = (&shared, shared_revision)
            && incoming < current.load(Ordering::Acquire)
        {
            return Err("Waiting for the editing service to catch up".into());
        }
        candidate.shared_revision = shared.clone();
        candidate.copy_view_state_from(&project);
        drop(project);
        let candidate_revision = content_revision(&candidate)?;
        if candidate_revision != revision || project::attached_publication_conflict().is_some() {
            project::adopt_attached_snapshot(&candidate, started)?;
            if candidate_revision != revision {
                replace_live_project(
                    &self.project,
                    &self.player,
                    &self.selection,
                    candidate,
                    None,
                );
            }
        }
        if let (Some(shared), Some(value)) = (shared, shared_revision) {
            shared.store(value, Ordering::Release);
        }
        Ok(())
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        if self.media.is_some() {
            shrimply_project_service::live::clear();
        }
    }
}
