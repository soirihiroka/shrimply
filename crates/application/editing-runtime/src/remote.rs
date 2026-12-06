use std::{
    path::Path,
    sync::{Mutex, mpsc},
    time::Instant,
};

use shrimply_editing_api::protocol::SessionMesh;
use shrimply_project_protocol::{LiveRecordingRequest, MeshHostDevices};
use shrimply_project_service::{
    MediaCache, Presence, ProjectClient, RequestError, ServerVersion, SharedWorkspace,
    WorkspaceUpdate,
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
    revision: Option<u64>,
    last_error: Option<String>,
    pub(super) server_version: Option<ServerVersion>,
    pub(super) connected: bool,
}

struct SyncWorker {
    send: async_channel::Sender<SyncRequest>,
    receive: async_channel::Receiver<(Option<ServerVersion>, Result<WorkspaceUpdate, String>)>,
    inventory: mpsc::SyncSender<(Instant, MeshHostDevices)>,
}

struct SyncRequest {
    presence: Vec<Presence>,
    recording_requests: Vec<LiveRecordingRequest>,
}

impl SyncWorker {
    fn start(
        workspace: SharedWorkspace,
        uploads: SharedWorkspace,
        client: ProjectClient,
        cache: MediaCache,
    ) -> Self {
        let (wake_upload, upload_events) = async_channel::bounded(1);
        let upload_error = Arc::new(Mutex::new(None));
        let upload_error_thread = upload_error.clone();
        let upload_client = client.clone();
        thread::spawn(move || {
            while upload_events.recv_blocking().is_ok() {
                let result = uploads.upload_pending(&upload_client, &cache);
                *upload_error_thread
                    .lock()
                    .expect("upload status lock poisoned") = result.err();
            }
        });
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
            let mut workspace = workspace;
            let mut next_version_probe = Instant::now();
            let mut pending_recordings = Vec::new();
            while let Ok(SyncRequest {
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
                if workspace.has_pending_uploads().unwrap_or_default() {
                    let _ = wake_upload.try_send(());
                }
                let mut result = workspace.synchronize(&client, presence).map(|mut update| {
                    if update.conflict.is_none() {
                        update.conflict = upload_error
                            .lock()
                            .expect("upload status lock poisoned")
                            .clone();
                    }
                    update
                });
                let rejected = result.as_ref().is_ok_and(|update| update.rejected_edits);
                let can_start =
                    result.is_ok() && matches!(workspace.has_pending_edits(), Ok(false));
                pending_recordings.retain(|(until, request)| {
                    let response = if !matches!(request, LiveRecordingRequest::Finish(_))
                        && Instant::now() >= *until
                    {
                        if let Ok(update) = &mut result {
                            update.conflict.get_or_insert_with(|| {
                                "Recording request expired while synchronizing the project.".into()
                            });
                        }
                        return false;
                    } else {
                        match request {
                            LiveRecordingRequest::Start(_) if rejected => return false,
                            LiveRecordingRequest::Start(_) if !can_start => return true,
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
                            if let Ok(update) = &mut result {
                                update.conflict.get_or_insert_with(|| error.to_string());
                            }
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
                if outgoing.send_blocking((version, result)).is_err() {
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

impl Session {
    pub(super) fn open(
        project_path: &Path,
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        selection: SharedSelectionState,
    ) -> Result<Option<Rc<RefCell<Self>>>, String> {
        let Some(workspace) = SharedWorkspace::open(project_path)? else {
            return Ok(None);
        };
        let media_cache = workspace.media_cache()?;
        let media_client = ProjectClient::new(&workspace.link().server)?;
        let connection = || {
            SharedWorkspace::open(project_path)?
                .ok_or_else(|| "shared project workspace was removed".to_string())
        };
        let worker = SyncWorker::start(
            connection()?,
            connection()?,
            media_client.clone(),
            media_cache.clone(),
        );
        let name = peers::local_name();
        let revision = Some(workspace.confirmed_revision()?);
        let session = Self {
            workspace,
            worker,
            media_client,
            media_cache,
            project,
            player,
            selection,
            id: Uuid::new_v4(),
            name,
            pending: false,
            next_sync: Instant::now(),
            participants: Vec::new(),
            recording_requests: Vec::new(),
            mesh: SessionMesh::default(),
            revision,
            last_error: None,
            server_version: None,
            connected: false,
        };
        session.adopt_draft()?;
        Ok(Some(Rc::new(RefCell::new(session))))
    }

    pub(super) fn upload_directory(&self) -> PathBuf {
        self.workspace.upload_directory().to_path_buf()
    }

    pub(super) fn waveform_source(&self) -> (ProjectClient, Uuid) {
        (self.media_client.clone(), self.workspace.link().project_id)
    }

    pub(super) fn queue(
        &self,
        before: &Project,
        after: &Project,
        label: &str,
        media: &[shrimply_project_service::MediaBlob],
        receipt: Option<(Uuid, &MediaRewrites)>,
    ) -> Result<(), String> {
        self.workspace.queue(before, after, label, media, receipt)
    }

    pub(super) fn attached_receipt(&self, id: Uuid) -> Result<Option<MediaRewrites>, String> {
        self.workspace.attached_receipt(id)
    }

    pub(super) fn bind_media(&self, project: &mut Project) -> Result<(), String> {
        self.workspace
            .bind_media(project, &self.media_client, &self.media_cache)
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
            let (version, result) = match self.worker.receive.try_recv() {
                Ok(result) => result,
                Err(async_channel::TryRecvError::Empty) => return,
                Err(async_channel::TryRecvError::Closed) => {
                    (None, Err("project synchronization worker stopped".into()))
                }
            };
            self.pending = false;
            if version.is_some() {
                self.server_version = version;
            }
            let result = result.and_then(|update| {
                if self.revision != Some(update.revision) || update.draft_changed {
                    self.adopt_draft()?;
                    self.revision = Some(update.revision);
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
                Ok(update.conflict)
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

    fn adopt_draft(&self) -> Result<(), String> {
        let mut draft = self.workspace.draft()?;
        self.bind_media(&mut draft)?;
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
