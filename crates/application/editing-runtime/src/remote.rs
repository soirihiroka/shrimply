use std::{path::Path, sync::Mutex, time::Instant};

use shrimply_editing_api::protocol::SessionMesh;
use shrimply_project_protocol::{LiveRecordingSessionState, MeshHostDevices};
use shrimply_project_service::{
    MediaCache, Presence, ProjectClient, ServerVersion, SharedWorkspace, WorkspaceUpdate,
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
    inventory: Option<(Instant, Arc<MeshHostDevices>)>,
    recording_request: Option<LiveRecordingSessionState>,
    pub(super) mesh: SessionMesh,
    revision: Option<u64>,
    last_error: Option<String>,
    pub(super) server_version: Option<ServerVersion>,
    pub(super) connected: bool,
}

struct SyncWorker {
    send: async_channel::Sender<SyncRequest>,
    receive: async_channel::Receiver<(Option<ServerVersion>, Result<WorkspaceUpdate, String>)>,
}

struct SyncRequest {
    presence: Vec<Presence>,
    inventory: Option<Arc<MeshHostDevices>>,
    recording_request: Option<LiveRecordingSessionState>,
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
        thread::spawn(move || {
            let mut workspace = workspace;
            let mut next_version_probe = Instant::now();
            let mut next_device_publish = Instant::now();
            let project_id = workspace.link().project_id;
            let mut announced = None;
            let mut pending_recording = None;
            while let Ok(SyncRequest {
                presence,
                inventory,
                recording_request,
            }) = incoming.recv_blocking()
            {
                if let Some(recording) = recording_request {
                    if recording.active {
                        pending_recording =
                            Some((Instant::now() + RECORDING_REQUEST_TIMEOUT, recording));
                    } else {
                        pending_recording = None;
                        if let Err(error) = client
                            .stop_coordinated_recording(project_id, &recording.initiator_host_id)
                        {
                            tracing::warn!(%error, "could not stop coordinated recording");
                        }
                    }
                }
                if let Some(inventory) = inventory {
                    if Instant::now() >= next_device_publish {
                        next_device_publish = Instant::now() + DEVICE_HEARTBEAT_INTERVAL;
                        if let Err(error) = client.register_mesh_node(project_id, &inventory) {
                            tracing::debug!(%error, "could not register local mesh devices");
                        } else {
                            announced = Some(inventory.host_id.clone());
                        }
                    }
                } else if let Some(host_id) = announced.take() {
                    let _ = client.unregister_mesh_node(project_id, &host_id);
                    next_device_publish = Instant::now();
                }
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
                if pending_recording
                    .as_ref()
                    .is_some_and(|(until, _)| Instant::now() >= *until)
                {
                    pending_recording = None;
                    if let Ok(update) = &mut result {
                        update.conflict.get_or_insert_with(|| {
                            "Recording request expired while synchronizing the project.".into()
                        });
                    }
                }
                if result.as_ref().is_ok_and(|update| update.rejected_edits) {
                    pending_recording = None;
                }
                // Publish the device assignment before another editor can act on Record.
                if pending_recording.is_some()
                    && result.is_ok()
                    && matches!(workspace.has_pending_edits(), Ok(false))
                    && let Some((_, recording)) = pending_recording.take()
                    && let Err(error) = client.start_coordinated_recording(project_id, &recording)
                {
                    tracing::warn!(%error, "could not start coordinated recording");
                }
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
            if let Some(host_id) = announced {
                let _ = client.unregister_mesh_node(project_id, &host_id);
            }
        });
        Self { send, receive }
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
            inventory: None,
            recording_request: None,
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

    pub(super) fn queue(
        &self,
        before: &Project,
        after: &Project,
        media: &[shrimply_project_service::MediaBlob],
        receipt: Option<(Uuid, &MediaRewrites)>,
    ) -> Result<(), String> {
        self.workspace.queue(before, after, media, receipt)
    }

    pub(super) fn attached_receipt(&self, id: Uuid) -> Result<Option<MediaRewrites>, String> {
        self.workspace.attached_receipt(id)
    }

    pub(super) fn bind_media(&self, project: &mut Project) -> Result<(), String> {
        self.workspace
            .bind_media(project, &self.media_client, &self.media_cache)
    }

    pub(super) fn set_inventory(&mut self, inventory: MeshHostDevices) {
        self.inventory = (!inventory.devices.is_empty())
            .then(|| (Instant::now() + DEVICE_LEASE, Arc::new(inventory)));
    }

    pub(super) fn request_recording(&mut self, recording: LiveRecordingSessionState) {
        self.recording_request = Some(recording);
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
                    recording: update.live_recording,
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
            self.last_error = match result {
                Ok(conflict) => conflict,
                Err(error) => {
                    self.participants.clear();
                    Some(error)
                }
            };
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
        let inventory = self
            .inventory
            .as_ref()
            .filter(|(until, _)| Instant::now() < *until)
            .map(|(_, inventory)| Arc::clone(inventory));
        match self.worker.send.try_send(SyncRequest {
            presence: local,
            inventory,
            recording_request: self.recording_request.take(),
        }) {
            Ok(()) => self.pending = true,
            Err(error) => {
                self.recording_request = error.into_inner().recording_request;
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
