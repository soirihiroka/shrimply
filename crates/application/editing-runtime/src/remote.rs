use std::{path::Path, sync::mpsc, time::Instant};

use shrimply_editing_api::protocol::SessionMesh;
use shrimply_project_protocol::{LiveRecordingRequest, MeshHostDevices};
use shrimply_project_service::{
    MediaCache, Presence, ProjectClient, RequestError, ServerVersion, SharedWorkspace,
    SyncRequest as ServerSyncRequest, SyncResponse,
};

use super::*;

const SYNC_INTERVAL: Duration = Duration::from_millis(200);
const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const RECORDING_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DEVICE_LEASE: Duration = Duration::from_secs(8);
const DEVICE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);
const VERSION_PROBE_INTERVAL: Duration = Duration::from_secs(15);

pub(super) struct Session {
    workspace: SharedWorkspace,
    worker: SyncWorker,
    media_client: ProjectClient,
    media_cache: MediaCache,
    project: Rc<RefCell<Project>>,
    player: SharedPlayerState,
    selection: SharedSelectionState,
    id: Uuid,
    name: String,
    pending: bool,
    next_sync: Instant,
    participants: Vec<Presence>,
    recording_requests: Vec<LiveRecordingRequest>,
    pub(super) mesh: SessionMesh,
    revision: u64,
    publishing: bool,
    last_error: Option<String>,
    pub(super) server_version: Option<ServerVersion>,
    pub(super) connected: bool,
}

struct SyncWorker {
    send: async_channel::Sender<SyncRequest>,
    receive: async_channel::Receiver<SyncResult>,
    inventory: mpsc::SyncSender<(Instant, MeshHostDevices)>,
}

type SyncResult = (
    Option<ServerVersion>,
    Option<String>,
    Result<SyncResponse, String>,
);

struct SyncRequest {
    revision: u64,
    presence: Vec<Presence>,
    recording_requests: Vec<LiveRecordingRequest>,
}

impl SyncWorker {
    fn start(workspace: SharedWorkspace, client: ProjectClient, cache: MediaCache) -> Self {
        let (send, incoming) = async_channel::bounded(1);
        let (outgoing, receive) = async_channel::bounded(1);
        let project_id = workspace.link().project_id;
        let (inventory, inventory_updates) = mpsc::sync_channel::<(Instant, MeshHostDevices)>(1);
        let inventory_client = client.clone();
        thread::spawn(move || {
            let mut latest = None;
            let mut announced = None;
            loop {
                match inventory_updates.recv_timeout(DEVICE_HEARTBEAT_INTERVAL) {
                    Ok(update) => latest = Some(update),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if let Some((until, node)) = &latest
                    && Instant::now() < *until
                    && !node.devices.is_empty()
                {
                    if let Err(error) = inventory_client.register_mesh_node(project_id, node) {
                        tracing::debug!(%error, "could not register local mesh devices");
                    } else {
                        announced = Some(node.host_id.clone());
                    }
                } else if let Some(host_id) = announced.take() {
                    let _ = inventory_client.unregister_mesh_node(project_id, &host_id);
                }
            }
            if let Some(host_id) = announced {
                let _ = inventory_client.unregister_mesh_node(project_id, &host_id);
            }
        });
        thread::spawn(move || {
            let mut next_version_probe = Instant::now();
            let mut pending_recordings = Vec::new();
            while let Ok(SyncRequest {
                revision,
                presence,
                recording_requests,
            }) = incoming.recv_blocking()
            {
                let deadline = Instant::now() + RECORDING_REQUEST_TIMEOUT;
                pending_recordings.extend(
                    recording_requests
                        .into_iter()
                        .map(|request| (deadline, request)),
                );
                let mut warning = None;
                let mut result = client
                    .sync(
                        project_id,
                        &ServerSyncRequest {
                            revision,
                            presence: None,
                            participants: presence,
                        },
                    )
                    .map_err(|error| error.to_string())
                    .and_then(|mut update| {
                        if let Some(version) = &mut update.version {
                            workspace.bind_media(
                                Arc::make_mut(&mut version.project),
                                &client,
                                &cache,
                            )?;
                        }
                        Ok(update)
                    });
                pending_recordings.retain(|(until, request)| {
                    let response = if !matches!(request, LiveRecordingRequest::Finish(_))
                        && Instant::now() >= *until
                    {
                        warning.get_or_insert_with(|| {
                            "Recording request expired while synchronizing the project.".into()
                        });
                        return false;
                    } else {
                        match request {
                            LiveRecordingRequest::Start(_) if result.is_err() => return true,
                            LiveRecordingRequest::Start(recording) => client
                                .start_coordinated_recording(project_id, recording)
                                .map(|_| ()),
                            LiveRecordingRequest::Stop(id) | LiveRecordingRequest::Finish(id) => {
                                client.stop_coordinated_recording(
                                    project_id,
                                    *id,
                                    matches!(request, LiveRecordingRequest::Finish(_)),
                                )
                            }
                        }
                    };
                    match response {
                        Ok(()) => false,
                        Err(error @ RequestError::Rejected { .. })
                        | Err(error @ RequestError::Rpc(_))
                            if matches!(request, LiveRecordingRequest::Start(_)) =>
                        {
                            warning.get_or_insert_with(|| error.to_string());
                            false
                        }
                        Err(RequestError::Rejected { .. }) => false,
                        Err(error) => {
                            tracing::debug!(%error, "recording request will retry");
                            true
                        }
                    }
                });
                let mut version = result
                    .as_mut()
                    .ok()
                    .and_then(|update| update.server_version.take());
                if version.is_none() && Instant::now() >= next_version_probe {
                    // Also cover older servers and servers that reject the sync protocol.
                    version = client.version().ok();
                    next_version_probe = Instant::now() + VERSION_PROBE_INTERVAL;
                }
                if outgoing.send_blocking((version, warning, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            send,
            receive,
            inventory,
        }
    }
}

pub(super) struct OpenProject {
    workspace: SharedWorkspace,
    client: ProjectClient,
    cache: MediaCache,
    revision: u64,
}

impl OpenProject {
    pub(super) fn open(path: &Path) -> Result<Option<(Self, Project)>, String> {
        let Some(workspace) = SharedWorkspace::open(path)? else {
            return Ok(None);
        };
        let client = ProjectClient::new(&workspace.link().server)?;
        let cache = workspace.media_cache()?;
        let version = workspace.get(&client)?;
        let mut project = Arc::unwrap_or_clone(version.project);
        workspace.bind_media(&mut project, &client, &cache)?;
        shrimply_project_document::project::restore_editor_view(path, &mut project);
        Ok(Some((
            Self {
                workspace,
                client,
                cache,
                revision: version.revision,
            },
            project,
        )))
    }
}

impl Session {
    pub(super) fn open(
        opened: OpenProject,
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        selection: SharedSelectionState,
    ) -> Rc<RefCell<Self>> {
        let OpenProject {
            workspace,
            client,
            cache,
            revision,
        } = opened;
        let worker = SyncWorker::start(workspace.clone(), client.clone(), cache.clone());
        Rc::new(RefCell::new(Self {
            workspace,
            worker,
            media_client: client,
            media_cache: cache,
            project,
            player,
            selection,
            id: Uuid::new_v4(),
            name: peers::local_name(),
            pending: false,
            next_sync: Instant::now(),
            participants: Vec::new(),
            recording_requests: Vec::new(),
            mesh: SessionMesh::default(),
            revision,
            publishing: false,
            last_error: None,
            server_version: None,
            connected: true,
        }))
    }

    pub(super) fn waveform_source(&self) -> (ProjectClient, Uuid) {
        (self.media_client.clone(), self.workspace.link().project_id)
    }

    pub(super) async fn publish(
        session: &Rc<RefCell<Self>>,
        before: Project,
        after: Project,
        label: &str,
        operation: Uuid,
        canceled: Arc<AtomicBool>,
    ) -> Result<(Project, MediaRewrites), String> {
        let (workspace, client, cache, revision) = {
            let mut session = session.borrow_mut();
            session.publishing = true;
            (
                session.workspace.clone(),
                session.media_client.clone(),
                session.media_cache.clone(),
                session.revision,
            )
        };
        let (sender, receiver) = async_channel::bounded(1);
        let label = label.to_owned();
        thread::spawn(move || {
            let head = shrimply_project_service::ProjectVersion {
                revision,
                project: Arc::new(before),
            };
            let recordings = after
                .audio_items()
                .filter(|item| item.has_recorded_live_media() && !item.file.has_bound_reader())
                .map(|item| (item.id, item.file.clone()))
                .collect::<HashMap<_, _>>();
            let result =
                workspace
                    .publish(&client, head, after, &label, operation, &canceled)
                    .and_then(|(version, rewrites)| {
                        let mut project = Arc::unwrap_or_clone(version.project);
                        workspace.bind_media(&mut project, &client, &cache)?;
                        if !recordings.is_empty()
                            && let Ok(runtime) = shrimply_rpc::client_runtime()
                        {
                            let density = waveform::chunks_per_second(project.fps);
                            let clips: Vec<_> = project
                                .audio_items()
                                .filter_map(|item| {
                                    let recording = recordings.get(&item.id)?.snapshot().ok();
                                    let mut clip = item.clone();
                                    if let Some(recording) = recording {
                                        clip.file.bind_reader(recording.len(), move || {
                                            recording.open_reader()
                                        });
                                    }
                                    Some(clip)
                                })
                                .collect();
                            let shared = (client.clone(), workspace.link().project_id);
                            runtime.spawn(async move {
                            for clip in clips {
                                if let Err(error) = waveforms::load(
                                    clip,
                                    density,
                                    Some(shared.clone()),
                                    CancellationToken::new(),
                                ).await {
                                    tracing::debug!(%error, "Could not prepare recorded waveform");
                                }
                            }
                        });
                        }
                        Ok((version.revision, project, rewrites))
                    });
            let _ = sender.send_blocking(result);
        });
        let result = receiver
            .recv()
            .await
            .map_err(|error| error.to_string())
            .and_then(|result| result);
        let mut session = session.borrow_mut();
        session.publishing = false;
        match result {
            Ok((revision, mut project, rewrites)) => {
                session.revision = revision;
                session.last_error = None;
                project.copy_view_state_from(&session.project.borrow());
                Ok((project, rewrites))
            }
            Err(error) => {
                session.last_error = Some(error.clone());
                Err(error)
            }
        }
    }

    pub(super) fn set_inventory(&mut self, inventory: MeshHostDevices) {
        let _ = self
            .worker
            .inventory
            .try_send((Instant::now() + DEVICE_LEASE, inventory));
    }

    pub(super) fn request_recordings(&mut self, requests: Vec<LiveRecordingRequest>) {
        self.recording_requests.extend(requests);
    }

    pub(super) fn participants(&self) -> &[Presence] {
        &self.participants
    }

    pub(super) fn sync_error(&self) -> Option<String> {
        self.last_error.clone()
    }

    pub(super) fn annotate(&self, response: &mut Value) {
        if let Some(response) = response.as_object_mut() {
            response.insert(
                "shared_project".into(),
                json!({
                    "id": self.workspace.link().project_id,
                    "server": self.workspace.link().server,
                    "revision": self.revision,
                    "participants": self.participants,
                    "error": self.last_error,
                    "server_version": self.server_version,
                }),
            );
        }
    }

    pub(super) fn poll(&mut self, mut local: Vec<Presence>) {
        if self.pending {
            let (version, warning, result) = match self.worker.receive.try_recv() {
                Ok(result) => result,
                Err(async_channel::TryRecvError::Empty) => return,
                Err(async_channel::TryRecvError::Closed) => (
                    None,
                    None,
                    Err("project synchronization worker stopped".into()),
                ),
            };
            self.pending = false;
            if version.is_some() {
                self.server_version = version;
            }
            let result = result.and_then(|update| {
                if !self.publishing
                    && let Some(version) = update.version
                    && version.revision > self.revision
                {
                    self.adopt(Arc::unwrap_or_clone(version.project))?;
                    self.revision = version.revision;
                }
                self.participants = update
                    .participants
                    .into_iter()
                    .filter(|participant| participant.id != self.id)
                    .collect();
                self.mesh = SessionMesh {
                    hosts: update.mesh_devices,
                    streams: update.active_live_sessions,
                    recordings: update.live_recordings,
                    live_playback: update.live_playback,
                };
                Ok(warning)
            });
            self.connected = result.is_ok();
            if !self.connected {
                self.mesh = SessionMesh::default();
            }
            self.next_sync = Instant::now()
                + if self.connected {
                    SYNC_INTERVAL
                } else {
                    RETRY_INTERVAL
                };
            let error = match result {
                Ok(conflict) => conflict,
                Err(error) => {
                    self.participants.clear();
                    Some(error)
                }
            };
            if error != self.last_error
                && let Some(message) = &error
            {
                tracing::warn!(
                    project = %self.workspace.link().project_id,
                    error = %message,
                    "Shared project synchronization failed"
                );
            }
            self.last_error = error;
        }
        if Instant::now() < self.next_sync {
            return;
        }
        if local.is_empty() {
            local.push(peers::capture(
                self.id,
                &self.name,
                &self.player,
                &self.selection,
                &self.project.borrow(),
            ));
        }
        match self.worker.send.try_send(SyncRequest {
            revision: self.revision,
            presence: local,
            recording_requests: std::mem::take(&mut self.recording_requests),
        }) {
            Ok(()) => self.pending = true,
            Err(error) => {
                self.recording_requests = error.into_inner().recording_requests;
                self.connected = false;
                self.participants.clear();
                self.next_sync = Instant::now() + RETRY_INTERVAL;
                self.last_error = Some("project synchronization worker stopped".into());
            }
        }
    }

    fn adopt(&self, mut draft: Project) -> Result<(), String> {
        let current = self.project.borrow();
        draft.copy_view_state_from(&current);
        if content_revision(&draft)? == content_revision(&current)? {
            return Ok(());
        }
        drop(current);
        shrimply_project_document::project::commit_peer_snapshot(&draft)?;
        replace_live_project(&self.project, &self.player, &self.selection, draft);
        Ok(())
    }
}
