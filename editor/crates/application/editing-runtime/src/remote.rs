use std::{path::Path, sync::mpsc, time::Instant};

use shrimply_editing_api::protocol::SessionMesh;
use shrimply_project_document::project::AssetOrigin;
use shrimply_project_protocol::{LiveRecordingRequest, MeshHostDevices};
use shrimply_project_service::{
    MediaCache, Presence, ProjectClient, ProjectVersion, RequestError, ServerVersion,
    SharedWorkspace, SyncRequest as ServerSyncRequest, SyncResponse,
};

use super::*;

const SYNC_INTERVAL: Duration = Duration::from_millis(200);
const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const RECORDING_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DEVICE_LEASE: Duration = Duration::from_secs(8);
const DEVICE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);
const VERSION_PROBE_INTERVAL: Duration = Duration::from_secs(15);

#[derive(Clone)]
pub(crate) struct RemoteMedia {
    pub(crate) workspace: SharedWorkspace,
    pub(crate) client: ProjectClient,
    pub(crate) cache: MediaCache,
}

impl RemoteMedia {
    pub(crate) fn open(path: &Path) -> Result<Option<Self>, String> {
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

    pub(crate) fn bind(&self, project: &mut Project) -> Result<(), String> {
        self.workspace
            .bind_media(project, &self.client, &self.cache)
    }

    pub(crate) fn load_version(&self) -> Result<ProjectVersion, String> {
        let mut version = self.workspace.get(&self.client)?;
        self.bind(Arc::make_mut(&mut version.project))?;
        Ok(version)
    }

    pub(crate) fn waveform_source(&self) -> (ProjectClient, Uuid) {
        (self.client.clone(), self.workspace.link().target.project_id)
    }
}

pub(super) struct Session {
    pub(super) media: RemoteMedia,
    worker: SyncWorker,
    file_sync: super::file_sync::Worker,
    project: Rc<RefCell<Project>>,
    player: SharedPlaybackState,
    selection: SharedSelectionState,
    id: Uuid,
    name: String,
    pending: bool,
    next_sync: Instant,
    pub(super) participants: Vec<Presence>,
    recording_requests: Vec<LiveRecordingRequest>,
    pub(super) mesh: SessionMesh,
    pub(super) revision: u64,
    pub(super) branch_name: Option<String>,
    publishing: bool,
    pub(super) last_error: Option<String>,
    pub(super) server_version: Option<ServerVersion>,
    pub(super) connected: bool,
}

type SyncReply = (
    Option<ServerVersion>,
    Option<String>,
    Result<SyncResponse, String>,
);

struct SyncWorker {
    channel: WorkerChannel<SyncRequest, SyncReply>,
    inventory: mpsc::SyncSender<(Instant, MeshHostDevices)>,
}

struct SyncRequest {
    base: Arc<Project>,
    revision: u64,
    presence: Vec<Presence>,
    recording_requests: Vec<LiveRecordingRequest>,
}

impl SyncWorker {
    fn start(media: RemoteMedia) -> Self {
        let target = media.workspace.link().target;
        let project_id = target.branch_id;
        let (inventory, inventory_updates) = mpsc::sync_channel::<(Instant, MeshHostDevices)>(1);
        let inventory_client = media.client.clone();
        thread::spawn(move || {
            let (mut latest, mut announced) = (None, None);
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
        let mut next_version_probe = Instant::now();
        let mut pending_recordings = Vec::new();
        let channel = WorkerChannel::spawn(move |req: SyncRequest| {
            let deadline = Instant::now() + RECORDING_REQUEST_TIMEOUT;
            pending_recordings.extend(req.recording_requests.into_iter().map(|r| (deadline, r)));
            let mut warning = None;
            let mut result = media
                .client
                .sync(
                    target,
                    &ServerSyncRequest {
                        incremental: true,
                        revision: req.revision,
                        presence: None,
                        participants: req.presence,
                    },
                    &req.base,
                )
                .map_err(text)
                .and_then(|mut update| {
                    if let Some(version) = &mut update.version {
                        media.bind(Arc::make_mut(&mut version.project))?;
                    }
                    Ok(update)
                });
            pending_recordings.retain(|(until, request)| {
                if !matches!(request, LiveRecordingRequest::Finish(_)) && Instant::now() >= *until {
                    warning.get_or_insert_with(|| {
                        "Recording request expired while synchronizing the project.".into()
                    });
                    return false;
                }
                let response = match request {
                    LiveRecordingRequest::Start(_) if result.is_err() => return true,
                    LiveRecordingRequest::Start(rec) => media
                        .client
                        .start_coordinated_recording(project_id, rec)
                        .map(|_| ()),
                    LiveRecordingRequest::Stop(id) | LiveRecordingRequest::Finish(id) => {
                        media.client.stop_coordinated_recording(
                            project_id,
                            *id,
                            matches!(request, LiveRecordingRequest::Finish(_)),
                        )
                    }
                };
                match response {
                    Ok(()) => false,
                    Err(error @ (RequestError::Rejected { .. } | RequestError::Rpc(_)))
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
            let mut version = result.as_mut().ok().and_then(|u| u.server_version.take());
            if version.is_none() && Instant::now() >= next_version_probe {
                version = media.client.version().ok();
                next_version_probe = Instant::now() + VERSION_PROBE_INTERVAL;
            }
            (version, warning, result)
        });
        Self { channel, inventory }
    }
}

pub(super) struct OpenProject(RemoteMedia, u64);

impl OpenProject {
    pub(super) fn open(path: &Path) -> Result<Option<(Self, Project)>, String> {
        let Some(media) = RemoteMedia::open(path)? else {
            return Ok(None);
        };
        let version = media.load_version()?;
        let mut project = Arc::unwrap_or_clone(version.project);
        document::restore_editor_view(path, &mut project);
        Ok(Some((Self(media, version.revision), project)))
    }
}

impl Session {
    pub(super) fn open(
        OpenProject(media, revision): OpenProject,
        project: Rc<RefCell<Project>>,
        player: SharedPlaybackState,
        selection: SharedSelectionState,
    ) -> Rc<RefCell<Self>> {
        let worker = SyncWorker::start(media.clone());
        let file_sync = super::file_sync::Worker::start(media.clone());
        Rc::new(RefCell::new(Self {
            media,
            worker,
            file_sync,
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
            branch_name: None,
            publishing: false,
            last_error: None,
            server_version: None,
            connected: true,
        }))
    }

    pub(super) fn apply_client_updates(
        &mut self,
        inventory: Option<MeshHostDevices>,
        requests: Vec<LiveRecordingRequest>,
    ) {
        if let Some(inventory) = inventory {
            let _ = self
                .worker
                .inventory
                .try_send((Instant::now() + DEVICE_LEASE, inventory));
        }
        self.recording_requests.extend(requests);
    }

    pub(super) async fn publish(
        session: &Rc<RefCell<Self>>,
        before: Project,
        after: Project,
        label: &str,
        operation: Uuid,
        replay: bool,
        canceled: CancelToken,
    ) -> Result<(Project, MediaRewrites), String> {
        let (media, revision) = {
            let mut s = session.borrow_mut();
            s.publishing = true;
            (s.media.clone(), s.revision)
        };
        let label = label.to_owned();
        let result = run_blocking("remote publish", move || {
            let head = ProjectVersion {
                revision,
                project: Arc::new(before),
            };
            let recordings: HashSet<_> = after
                .audio_items()
                .filter(|item| {
                    !item.file.has_bound_reader()
                        && (item.has_recorded_live_media()
                            || item.file.project_path().is_some_and(|p| {
                                matches!(after.asset_origin(p), AssetOrigin::Recording)
                            }))
                })
                .map(|item| item.id)
                .collect();
            let (version, rewrites) = media.workspace.publish(
                &media.client,
                head,
                after,
                &label,
                operation,
                replay,
                canceled.flag(),
            )?;
            let mut project = Arc::unwrap_or_clone(version.project);
            media.bind(&mut project)?;
            if !recordings.is_empty() {
                waveforms::publish_recordings(&project, &recordings, media.waveform_source());
            }
            Ok((version.revision, project, rewrites))
        })
        .await;
        let mut s = session.borrow_mut();
        s.publishing = false;
        match result {
            Ok((revision, mut project, rewrites)) => {
                s.revision = revision;
                s.last_error = None;
                project.copy_view_state_from(&s.project.borrow());
                Ok((project, rewrites))
            }
            Err(error) => {
                s.last_error = Some(error.clone());
                Err(error)
            }
        }
    }

    pub(super) fn annotate(&self, response: &mut Value) {
        if let Some(obj) = response.as_object_mut() {
            let link = self.media.workspace.link();
            obj.insert(
                "shared_project".into(),
                json!({
                    "id": link.target.project_id, "branch":link.target.branch_id,"fork":link.target.fork,
                    "server": link.server,
                    "revision": self.revision,
                    "participants": self.participants,
                    "error": self.last_error,
                    "server_version": self.server_version,
                }),
            );
        }
    }

    fn set_disconnected(&mut self, error: String) {
        self.connected = false;
        self.mesh = SessionMesh::default();
        self.participants.clear();
        self.next_sync = Instant::now() + RETRY_INTERVAL;
        self.last_error = Some(error);
    }

    pub(super) fn poll(&mut self, mut local: Vec<Presence>) {
        self.file_sync.poll(self.revision);
        if self.pending {
            let (version, warning, result) = match self.worker.channel.receive.try_recv() {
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
                self.branch_name = update.branch_name;
                self.participants = update
                    .participants
                    .into_iter()
                    .filter(|p| p.id != self.id)
                    .collect();
                self.mesh = SessionMesh {
                    hosts: update.mesh_devices,
                    streams: update.active_live_sessions,
                    recordings: update.live_recordings,
                    live_playback: update.live_playback,
                };
                Ok(warning)
            });
            let error = match result {
                Ok(warning) => {
                    self.connected = true;
                    self.next_sync = Instant::now() + SYNC_INTERVAL;
                    warning
                }
                Err(error) => {
                    self.set_disconnected(error.clone());
                    Some(error)
                }
            };
            if error != self.last_error
                && let Some(message) = &error
            {
                tracing::warn!(
                    project = %self.media.workspace.link().target.project_id,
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
        match self.worker.channel.send.try_send(SyncRequest {
            base: document::committed_project().expect("active shared session"),
            revision: self.revision,
            presence: local,
            recording_requests: std::mem::take(&mut self.recording_requests),
        }) {
            Ok(()) => self.pending = true,
            Err(error) => {
                self.recording_requests = error.into_inner().recording_requests;
                self.set_disconnected("project synchronization worker stopped".into());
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
        document::commit_peer_snapshot(&draft)?;
        replace_live_project(&self.project, &self.player, &self.selection, draft, None);
        Ok(())
    }
}
