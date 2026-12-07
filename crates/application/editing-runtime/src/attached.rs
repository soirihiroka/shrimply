use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    fs,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use shrimply_editing_api::{
    bridge::{Bridge, BridgeError},
    protocol::{
        ApplyChanges, BridgeCommand, LiveSnapshot, MediaRewrites, SessionState, SessionUpdates,
        SessionVersion,
    },
};
use shrimply_project_document::project::{self, Project, ProjectChanges, PublishError};
use shrimply_project_service::{MediaCache, ProjectClient, ServerVersion, SharedWorkspace};
use uuid::Uuid;

use super::{
    SharedPlayerState, SharedSelectionState, content_revision, player_state, replace_live_project,
};

mod version;
pub use shrimply_editing_api::protocol::BuildVersion;
pub use version::{MatchVersion, VersionMismatch, VersionPrompt};

const INVENTORY_INTERVAL: Duration = Duration::from_secs(2);
const UPDATE_INTERVAL: Duration = Duration::from_millis(100);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const OPEN_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum OpenError {
    Version(Box<VersionPrompt>),
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Version(prompt) => write!(formatter, "{prompt}"),
            Self::Failed(error) => formatter.write_str(error),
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

#[cfg(not(target_os = "android"))]
static REQUESTED_JOIN: std::sync::OnceLock<(
    std::path::PathBuf,
    shrimply_project_service::ProjectLink,
)> = std::sync::OnceLock::new();

#[cfg(not(target_os = "android"))]
pub fn request_join(path: &Path, server: &str, project_id: &str) -> Result<(), String> {
    let link = shrimply_project_service::ProjectLink {
        server: shrimply_editor_state::preferences::normalize_project_server_url(server)
            .map_err(str::to_owned)?,
        project_id: Uuid::parse_str(project_id).map_err(|error| error.to_string())?,
    };
    REQUESTED_JOIN
        .set((path.to_path_buf(), link))
        .map_err(|_| "A project join is already pending".into())
}

#[cfg(not(target_os = "android"))]
pub fn open(
    path: &Path,
    forced: &[VersionMismatch],
    action: Option<MatchVersion>,
) -> Result<Option<Project>, OpenError> {
    if let Some(action) = action
        && !action.apply(path)?
    {
        return Ok(None);
    }
    Ok(Some(load_snapshot(path, connect_project(path, forced)?)?))
}

#[cfg(not(target_os = "android"))]
pub fn connect_project(path: &Path, forced: &[VersionMismatch]) -> Result<Bridge, OpenError> {
    let requested = REQUESTED_JOIN
        .get()
        .filter(|(candidate, _)| candidate == path)
        .map(|(_, link)| link);
    let workspace = SharedWorkspace::open(path)?;
    let link = workspace.as_ref().map(SharedWorkspace::link);
    if requested
        .is_some_and(|requested| link.map_or_else(|| path.is_file(), |link| link != requested))
    {
        return Err(
            "The workspace already belongs to another project server or project"
                .to_string()
                .into(),
        );
    }
    if let Some(link) = requested.or(link)
        && let Some(prompt) = VersionPrompt::remote(&link.server)
        && !forced.contains(&prompt.mismatch)
    {
        return Err(OpenError::Version(Box::new(prompt)));
    }
    if let Some(link) = requested
        && !path.is_file()
    {
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| "Project needs a destination directory".to_string())?,
        )
        .map_err(|error| error.to_string())?;
        // A second launcher may have joined the same project during the version check.
        if let Err(error) = SharedWorkspace::join(path, &link.server, link.project_id)
            && !(path.is_file()
                && SharedWorkspace::open(path)?.is_some_and(|workspace| workspace.link() == link))
        {
            return Err(error.into());
        }
    }
    version::checked_bridge(path, forced)
}

pub fn load(path: &Path) -> Result<Project, String> {
    load_snapshot(
        path,
        Bridge::connect_or_launch(path).map_err(|error| error.to_string())?,
    )
}

#[cfg(not(target_os = "android"))]
pub fn stop_local_service(path: &Path) -> Result<(), String> {
    if let Some(owner) = project::project_lock_owner(path)? {
        Bridge::close_owned(path, &owner).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub fn restart_local_service(path: &Path) -> Result<(), String> {
    stop_local_service(path)?;
    Bridge::connect_or_launch(path)
        .and_then(Bridge::version)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn load_snapshot(path: &Path, bridge: Bridge) -> Result<Project, String> {
    let mut snapshot: LiveSnapshot = serde_json::from_value(
        bridge
            .request_with_timeout(BridgeCommand::Snapshot, OPEN_TIMEOUT)
            .map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if let Some(media) = Media::open(path)? {
        media.bind(&mut snapshot.project)?;
    }
    snapshot.project.bind_project_files();
    project::restore_editor_view(path, &mut snapshot.project);
    Ok(snapshot.project)
}

pub fn load_saved_snapshot(path: &Path) -> Result<Project, String> {
    let Some(media) = Media::open(path)? else {
        return project::load_project_snapshot(path);
    };
    let mut project = media.workspace.draft()?;
    media.bind(&mut project)?;
    Ok(project)
}

pub fn flush_checkpoint(path: &Path) -> Result<(), String> {
    request(path, BridgeCommand::FlushCheckpoint).map(|_| ())
}

pub fn reload_checkpoint(path: &Path) -> Result<Option<Project>, String> {
    let mut response = request(path, BridgeCommand::ReloadCheckpoint)?;
    let mut project: Option<Project> =
        serde_json::from_value(response["project"].take()).map_err(|error| error.to_string())?;
    if let Some(project) = &mut project {
        project.bind_project_files();
    }
    Ok(project)
}

pub fn save_copy(path: &Path, project: &Project) -> Result<(), String> {
    if SharedWorkspace::database(path).is_file() {
        return Err("Choose a destination outside other shared project workspaces".into());
    }
    if !project
        .assets()
        .iter()
        .any(|asset| shrimply_project_service::blob_digest(asset.path()).is_some())
    {
        return project::save_project_copy(path, project);
    }
    let path = project::normalized_project_path(path);
    let directory = tempfile::Builder::new()
        .prefix("shrimply-media-")
        .tempdir_in(
            path.parent()
                .ok_or("The project copy needs a parent directory")?,
        )
        .map_err(|error| error.to_string())?;
    let mut project = project.clone();
    let mut copied = HashSet::new();
    let mut result = Ok(());
    project.visit_assets_mut(|asset| {
        let Some(digest) = shrimply_project_service::blob_digest(asset.path()).map(str::to_owned)
        else {
            return;
        };
        if result.is_err() {
            return;
        }
        let destination = directory
            .path()
            .join(asset.path().file_name().expect("blob filename"));
        result = (|| {
            if copied.insert(destination.clone()) {
                let snapshot = asset.snapshot()?;
                let mut reader = snapshot
                    .seekable_reader()
                    .map_err(|error| error.to_string())?
                    .ok_or("The shared asset has no media reader")?;
                let mut file = fs::File::create(&destination).map_err(|error| error.to_string())?;
                let (copied, checksum) =
                    shrimply_resource_pipeline::fingerprint::copy(&mut reader, &mut file)
                        .map_err(|error| error.to_string())?;
                if copied != snapshot.len() || checksum != digest {
                    return Err(format!("The shared asset {digest} failed verification"));
                }
                file.sync_all().map_err(|error| error.to_string())?;
            }
            *asset = asset.with_storage_path(destination);
            Ok(())
        })();
    });
    result?;
    project::save_project_copy(&path, &project)?;
    let _ = directory.keep();
    Ok(())
}

pub fn activate(path: &Path, project: &Project) {
    let target = path.to_path_buf();
    let mut in_flight: Option<(ApplyChanges, Arc<Project>)> = None;
    let mut canonical_media = MediaRewrites::new();
    project::activate_attached_project(project, path, move |before, after| {
        let mut acknowledged = None;
        if let Some((operation, sent)) = &mut in_flight {
            let sent = sent.clone();
            let result = publish(&target, operation);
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
            canonical_media.retain(|source, _| paths.iter().any(|asset| asset.path() == source));
        }
        let changes = if canonical_media.is_empty() {
            ProjectChanges::between(before, after)
        } else {
            let mut canonical_before = before.clone();
            let mut canonical_after = after.clone();
            for project in [&mut canonical_before, &mut canonical_after] {
                project.visit_assets_mut(|asset| {
                    if let Some(reference) = canonical_media.get(asset.path()) {
                        *asset = asset.with_storage_path(reference);
                    }
                });
            }
            ProjectChanges::between(&canonical_before, &canonical_after)
        }
        .map_err(|error| PublishError::Retry(error.to_string()))?;
        if !changes.is_empty() {
            let mut operation = ApplyChanges {
                id: Uuid::new_v4(),
                label: "Edit project".into(),
                changes,
                replay: false,
            };
            let result = publish(&target, &mut operation);
            in_flight = Some((operation, Arc::new(after.clone())));
            if !matches!(&result, Err(PublishError::Retry(_))) {
                in_flight = None;
            }
            canonical_media.extend(result?);
        }
        Ok(())
    });
}

fn publish(target: &Path, operation: &mut ApplyChanges) -> Result<MediaRewrites, PublishError> {
    let bridge = reconnect(target).map_err(PublishError::Retry)?;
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
            BridgeError::Transport(message) => {
                operation.replay = true;
                PublishError::Retry(message)
            }
            error => PublishError::Retry(error.to_string()),
        })?;
    serde_json::from_value(receipt).map_err(|error| {
        operation.replay = true;
        PublishError::Retry(error.to_string())
    })
}

struct Media {
    workspace: SharedWorkspace,
    client: ProjectClient,
    cache: MediaCache,
}

impl Media {
    fn open(path: &Path) -> Result<Option<Self>, String> {
        let Some(workspace) = SharedWorkspace::open(path)? else {
            return Ok(None);
        };
        let client = ProjectClient::new(&workspace.link().server)?;
        let cache = workspace.media_cache()?;
        Ok(Some(Self {
            workspace,
            client,
            cache,
        }))
    }

    fn bind(&self, project: &mut Project) -> Result<(), String> {
        self.workspace
            .bind_media(project, &self.client, &self.cache)
    }
}

pub struct Editor {
    project: Rc<RefCell<Project>>,
    player: SharedPlayerState,
    selection: SharedSelectionState,
    presence_id: Uuid,
    name: String,
    version: Cell<Option<SessionVersion>>,
    media: Option<Media>,
    next_update: Cell<Instant>,
    next_inventory: Cell<Instant>,
    sync_error: RefCell<Option<String>>,
    server_connected: Cell<Option<bool>>,
    server_version: RefCell<Option<ServerVersion>>,
    accepted_server_version: Option<ServerVersion>,
    send: async_channel::Sender<SessionUpdates>,
    receive: async_channel::Receiver<(Instant, Result<SessionState, String>)>,
}

impl Editor {
    pub fn new(
        target: &Path,
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        selection: SharedSelectionState,
        forced: &[VersionMismatch],
    ) -> Result<Self, String> {
        let media = Media::open(target)?;
        let accepted_server_version = media.as_ref().and_then(|media| {
            forced.iter().rev().find_map(|mismatch| match mismatch {
                VersionMismatch::Remote { server, service }
                    if *server == media.workspace.link().server =>
                {
                    Some(service.clone())
                }
                _ => None,
            })
        });
        let target = target.to_path_buf();
        let name = super::peers::local_name();
        let (send, requests) = async_channel::bounded(1);
        let (responses, receive) = async_channel::bounded(1);
        std::thread::spawn(move || {
            while let Ok(update) = requests.recv_blocking() {
                let started = Instant::now();
                let result = request(&target, BridgeCommand::SessionUpdates(Box::new(update)))
                    .and_then(|value| {
                        serde_json::from_value(value).map_err(|error| error.to_string())
                    });
                if responses.send_blocking((started, result)).is_err() {
                    break;
                }
            }
        });
        if let Some(media) = &media {
            shrimply_project_service::live::set_connection(
                media.workspace.link().project_id,
                media.client.clone(),
            );
        }
        Ok(Self {
            project,
            player,
            selection,
            presence_id: Uuid::new_v4(),
            name,
            version: Cell::new(None),
            media,
            next_update: Cell::new(Instant::now()),
            next_inventory: Cell::new(Instant::now()),
            sync_error: RefCell::new(None),
            server_connected: Cell::new(None),
            server_version: RefCell::new(None),
            accepted_server_version,
            send,
            receive,
        })
    }

    pub fn poll(&self) -> Option<String> {
        let mut version_notice = None;
        if let Ok((started, result)) = self.receive.try_recv() {
            match result {
                Err(error) => {
                    self.sync_error.replace(Some(error));
                    if self.media.is_some() {
                        self.next_inventory.set(Instant::now());
                        shrimply_project_service::live::update_sync(
                            false,
                            self.presence_id,
                            Vec::new(),
                            Vec::new(),
                            Vec::new(),
                            Vec::new(),
                        );
                    }
                    player_state::set_collaborators(&self.player, Vec::new());
                }
                Ok(mut state) => {
                    let mesh = state.mesh.take().unwrap_or_default();
                    let connected = state.server_connected == Some(true);
                    self.sync_error.replace(state.sync_error.take());
                    if let Some(version) = state.server_version.take()
                        && self
                            .server_version
                            .replace(Some(version.clone()))
                            .is_some_and(|previous| !previous.same_build(&version))
                        && !self
                            .accepted_server_version
                            .as_ref()
                            .is_some_and(|accepted| accepted.same_build(&version))
                        && let Some(media) = &self.media
                    {
                        let server = &media.workspace.link().server;
                        version_notice = Some(
                            match VersionPrompt::for_remote(server, version.clone()) {
                                Some(prompt) => format!(
                                    "The project server version changed. Reopen the project to check it.\n\n{prompt}"
                                ),
                                None => {
                                    format!("The project server at {server} updated to {version}.")
                                }
                            },
                        );
                    }
                    let recovered = self.server_connected.replace(state.server_connected)
                        == Some(false)
                        && state.server_connected == Some(true);
                    match self.sync_snapshot(started, state) {
                        Ok(()) if self.media.is_some() => {
                            shrimply_project_service::live::update_sync(
                                connected,
                                self.presence_id,
                                mesh.hosts,
                                mesh.streams,
                                mesh.recordings,
                                mesh.live_playback,
                            );
                        }
                        Ok(()) => {}
                        Err(error) => {
                            tracing::debug!(%error, "Waiting to catch up with the editing service");
                        }
                    }
                    if recovered {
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
        if Instant::now() < self.next_update.get() {
            return version_notice;
        }
        let presence = super::peers::capture(
            self.presence_id,
            &self.name,
            &self.player,
            &self.selection,
            &self.project.borrow(),
        );
        let now = Instant::now();
        self.next_update.set(now + UPDATE_INTERVAL);
        let device_inventory =
            (self.media.is_some() && now >= self.next_inventory.get()).then(|| {
                let mesh = shrimply_project_service::live::snapshot();
                shrimply_project_protocol::MeshHostDevices {
                    host_id: mesh.local_host_id,
                    host_name: mesh.local_host_name,
                    supports_recording_finalization: true,
                    supports_manual_recording: true,
                    devices: mesh.local_devices.to_vec(),
                }
            });
        let sends_inventory = device_inventory.is_some();
        let recording_requests = self.media.as_ref().map_or_else(Vec::new, |_| {
            shrimply_project_service::live::take_recording_requests(
                !project::has_unpublished_edits(),
            )
        });
        match self.send.try_send(SessionUpdates {
            version: self.version.get(),
            presence,
            device_inventory,
            recording_requests,
        }) {
            Ok(()) if sends_inventory => self.next_inventory.set(now + INVENTORY_INTERVAL),
            Ok(()) => {}
            Err(error) => {
                for request in error.into_inner().recording_requests {
                    shrimply_project_service::live::queue_recording_request(request);
                }
            }
        }
        version_notice
    }

    pub fn sync_error(&self) -> Option<String> {
        self.sync_error.borrow().clone()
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
        if let Some(mut candidate) = state.project {
            let project = self.project.borrow();
            let committed = project::committed_project().ok_or("editor session is closed")?;
            let revision = content_revision(&project)?;
            if content_revision(&committed)? != revision {
                return Err("an interactive edit is in progress".into());
            }
            candidate.copy_view_state_from(&project);
            drop(project);
            let candidate_revision = content_revision(&candidate)?;
            if candidate_revision != revision {
                if let Some(media) = &self.media {
                    media.bind(&mut candidate)?;
                }
                project::adopt_attached_snapshot(&candidate, started)?;
                replace_live_project(&self.project, &self.player, &self.selection, candidate);
            }
        }
        self.version.set(Some(state.version));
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

fn request(target: &Path, command: BridgeCommand) -> Result<serde_json::Value, String> {
    reconnect(target)?
        .request_with_timeout(command, REQUEST_TIMEOUT)
        .map_err(|error| error.to_string())
}

fn reconnect(target: &Path) -> Result<Bridge, String> {
    #[cfg(not(target_os = "android"))]
    let bridge = version::reconnect(target).map_err(|error| error.to_string());
    #[cfg(target_os = "android")]
    let bridge = Bridge::connect_or_launch(target).map_err(|error| error.to_string());
    bridge
}
