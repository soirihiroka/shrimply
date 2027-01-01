#![recursion_limit = "256"]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use panko_core::{Time, fraction_new, time_from_frame};
use serde::Serialize;
use serde_json::{Value, json};
use shrimply_asset::Asset;
use shrimply_audio_engine::waveform;
use shrimply_compositor::analysis::transparent_fill as transparent_fill_analysis;
use shrimply_editing_api::imports;
use shrimply_editing_api::preview::revision as content_revision;
use shrimply_editing_api::protocol::{
    ActiveScopeSnapshot, AnalyzeTransparentFillRequest, AnalyzeTransparentFillResponse,
    BridgeCommand, CaptionCueInput, CollisionBehavior, EditRequest, EditResponse,
    GenerateTtsRequest, GetManimClipRequest, InsertCaptionsRequest, ListSttModelsResponse,
    ListTtsModelsResponse, LiveSnapshot, ManimClipResponse,
    ManimParameterValue as ProtocolManimParameterValue, MediaRewrites, PlayerSnapshot,
    ReloadManimSourceRequest, ReloadManimSourceResponse, ScopeRef, SessionState, SessionUpdates,
    SessionVersion, SetManimClipRequest, TranscribeAudioRequest, TtsInputValue, ViewFrameResponse,
};
use shrimply_editor_state::{
    app_settings::{self, SharedSettings},
    playback_state::{self, ProjectChange, SharedPlaybackState},
};
use shrimply_project_document::project::{
    self as document, AudioSource, ItemAddress, ManimParameter, ManimParameterValue, Project,
    SequenceScopeId, TrackRef, VideoItemContent, caption_languages,
};
use shrimply_project_service::ProjectClient;
use shrimply_resource_pipeline::{CancelToken, process};
use shrimply_rpc::editing::{
    self as editing_rpc,
    editing_service_server::{EditingService, EditingServiceServer},
};
use shrimply_timeline_edit::selection_state::{self, EditorSelection, SharedSelectionState};
use shrimply_visual::transparent_fill::analysis::{
    self as transparent_fill_jobs, Status as TransparentFillStatus,
};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tonic::{Request, Response, Status};
use uuid::Uuid;

pub mod attached;
mod ebi;
#[cfg(target_os = "android")]
pub mod embedded;
mod execute;
mod file_sync;
mod frames;
pub mod live_recording;
mod manim;
mod peers;
mod project_history;
mod remote;
mod speech;
mod waveforms;

const EDIT_EXECUTION_TIMEOUT: Duration = Duration::from_secs(29 * 60);
const CANCELLATION_POLL_INTERVAL: Duration = Duration::from_millis(100);
const WORK_QUEUE_CAPACITY: usize = 32;
const ATTACHED_RECEIPT_LIMIT: usize = 1024;
const HEADLESS_POLL_INTERVAL: Duration = Duration::from_millis(5);

pub(crate) fn text(error: impl Display) -> String {
    error.to_string()
}

pub(crate) fn to_json(value: &impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(text)
}

pub(crate) fn to_json_vec<T: Serialize>(
    items: impl IntoIterator<Item = T>,
) -> Result<Vec<Value>, String> {
    items.into_iter().map(|v| to_json(&v)).collect()
}

macro_rules! decode {
    ($ty:ty, $value:expr) => {
        serde_json::from_value::<$ty>($value).map_err(crate::text)?
    };
}
pub(crate) use decode;

pub(crate) struct CancelOnDrop(pub(crate) CancelToken);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

pub(crate) struct WorkerChannel<Req, Res> {
    pub(crate) send: async_channel::Sender<Req>,
    pub(crate) receive: async_channel::Receiver<Res>,
}

impl<Req: Send + 'static, Res: Send + 'static> WorkerChannel<Req, Res> {
    pub(crate) fn spawn(mut run: impl FnMut(Req) -> Res + Send + 'static) -> Self {
        let (send, incoming) = async_channel::bounded(1);
        let (outgoing, receive) = async_channel::bounded(1);
        thread::spawn(move || {
            while let Ok(req) = incoming.recv_blocking() {
                if outgoing.send_blocking(run(req)).is_err() {
                    break;
                }
            }
        });
        Self { send, receive }
    }
}

pub(crate) fn active_project_path() -> PathBuf {
    document::normalized_project_path(&document::active_project_path())
}

pub(crate) fn full_project_change(project: &Project) -> ProjectChange {
    ProjectChange {
        duration: Some(project.duration()),
        frame_rate: Some(project.fps),
        audio: true,
        audio_beats: true,
        audio_waveforms: true,
        video: true,
        live_preview: true,
        captions: true,
        inspector: true,
        ..Default::default()
    }
}

pub(crate) fn refresh_inspector(player: &SharedPlaybackState) {
    playback_state::refresh_project(
        player,
        ProjectChange {
            inspector: true,
            ..Default::default()
        },
    );
}

struct Work {
    command: BridgeCommand,
    response: oneshot::Sender<Result<Value, String>>,
    canceled: CancelToken,
}

type WaveformQuery = (Uuid, oneshot::Sender<Option<waveform::Clip>>);

struct Server {
    socket_path: PathBuf,
    transport: Option<tokio::task::JoinHandle<()>>,
    shutdown: CancellationToken,
    stop: Arc<AtomicBool>,
    context: tokio::task::LocalSet,
    tasks: [tokio::task::JoinHandle<()>; 3],
    remote: Option<Rc<RefCell<remote::Session>>>,
    peers: Rc<RefCell<peers::Peers>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown.cancel();
        for task in &self.tasks {
            task.abort();
        }
        if let Some(mut transport) = self.transport.take() {
            shrimply_rpc::client_runtime()
                .expect("editing RPC runtime")
                .block_on(async {
                    if tokio::time::timeout(
                        shrimply_local_ipc::rpc::CONNECT_TIMEOUT,
                        &mut transport,
                    )
                    .await
                    .is_err()
                    {
                        transport.abort();
                        let _ = transport.await;
                    }
                });
        }
        shrimply_editing_api::bridge::disconnect(&self.socket_path);
    }
}

fn start_session(
    project: Rc<RefCell<Project>>,
    playback_state: SharedPlaybackState,
    selection_state: SharedSelectionState,
    app_settings: SharedSettings,
    remote: Option<remote::OpenProject>,
) -> Result<Server, String> {
    let context = tokio::task::LocalSet::new();
    let raw_path = document::active_project_path();
    if let Err(error) = shrimply_project_service::catalog::register(&raw_path, &project.borrow()) {
        tracing::warn!(%error, "Could not register project");
    }
    let remote = remote.map(|opened| {
        remote::Session::open(
            opened,
            project.clone(),
            playback_state.clone(),
            selection_state.clone(),
        )
    });
    let owner = document::current_project_lock_owner()?;
    let socket_path = shrimply_editing_api::bridge::socket_path(&owner)?;
    let runtime = shrimply_rpc::client_runtime().map_err(text)?;
    let listener = {
        let _runtime = runtime.enter();
        shrimply_local_ipc::rpc::Listener::bind(&socket_path).map_err(|error| {
            format!(
                "could not bind editing IPC at {}: {error}",
                socket_path.display()
            )
        })?
    };

    let project_path = active_project_path()
        .to_str()
        .ok_or("active project path is not valid UTF-8")?
        .to_owned();
    let (presence_sender, presence_receiver) = async_channel::bounded::<Work>(WORK_QUEUE_CAPACITY);
    let (sender, receiver) = async_channel::bounded::<Work>(WORK_QUEUE_CAPACITY);
    let (waveform_sender, waveform_receiver) = async_channel::bounded::<WaveformQuery>(1);
    let stop = Arc::new(AtomicBool::new(false));
    let shutdown = CancellationToken::new();
    let service = EditingRpc {
        project_path: Arc::from(project_path.as_str()),
        sender,
        presence_sender,
        waveform_sender,
        waveform_source: remote.as_ref().map(|r| r.borrow().media.waveform_source()),
        shutdown: shutdown.clone(),
    };
    let (server_stop, server_shutdown) = (stop.clone(), shutdown.clone());
    let transport = runtime.spawn(async move {
        let result = tonic::transport::Server::builder()
            .concurrency_limit_per_connection(WORK_QUEUE_CAPACITY * 2)
            .add_service(
                EditingServiceServer::new(service)
                    .max_decoding_message_size(editing_rpc::MAX_COMMAND_BYTES)
                    .max_encoding_message_size(editing_rpc::MAX_REPLY_BYTES),
            )
            .serve_with_incoming_shutdown(listener.incoming(), server_shutdown.cancelled_owned())
            .await;
        if let Err(error) = result {
            tracing::error!(%error, "editing IPC stopped");
        }
        server_stop.store(true, Ordering::Release);
    });

    let peers = Rc::new(RefCell::new(peers::Peers::default()));
    let (waveform_project, waveform_shutdown) = (project.clone(), shutdown.clone());
    let waveform_task = context.spawn_local(async move {
        let _shutdown = waveform_shutdown.drop_guard();
        while let Ok((item_id, reply)) = waveform_receiver.recv().await {
            if !reply.is_closed() {
                let project = waveform_project.borrow();
                let item = project
                    .audio_items()
                    .find(|item| item.id == item_id && waveform::supports(item))
                    .map(|item| waveform::Clip::new(&project, item));
                let _ = reply.send(item);
            }
        }
    });

    let (actor_peers, presence_project, presence_remote, presence_shutdown) = (
        peers.clone(),
        project.clone(),
        remote.clone(),
        shutdown.clone(),
    );
    let local_head = project.borrow().shared_revision.clone();
    let presence_head = local_head.clone();
    let presence_task = context.spawn_local(async move {
        let _shutdown = presence_shutdown.drop_guard();
        let epoch = Uuid::new_v4();
        while let Ok(work) = presence_receiver.recv().await {
            let BridgeCommand::SessionUpdates(request) = work.command else {
                unreachable!("the presence queue only accepts session updates");
            };
            let result = if work.canceled.is_cancelled() {
                Err("editing API client canceled the request".into())
            } else {
                let SessionUpdates {
                    version: known_version,
                    presence,
                    applied_seek,
                    performance,
                    device_inventory,
                    recording_requests,
                } = *request;
                let caller = presence.id;
                let mut peers = actor_peers.borrow_mut();
                let seek = peers.update(presence, performance, applied_seek);
                let mut participants = peers.active();
                let remote = presence_remote.as_ref().map(|r| {
                    r.borrow_mut()
                        .apply_client_updates(device_inventory, recording_requests);
                    r.borrow()
                });
                if let Some(remote) = &remote {
                    participants.extend_from_slice(&remote.participants);
                }
                participants.retain(|p| p.id != caller);
                participants.sort_by_key(|p| p.id);
                participants.dedup_by_key(|p| p.id);
                let version = SessionVersion {
                    epoch,
                    revision: document::history_revision(),
                };
                to_json(&SessionState {
                    seek,
                    shared_revision: remote
                        .as_ref()
                        .map(|r| r.revision)
                        .or_else(|| presence_head.as_ref().map(|r| r.load(Ordering::Acquire))),
                    branch_name: remote.as_ref().and_then(|r| r.branch_name.clone()),
                    version,
                    project: (known_version != Some(version))
                        .then(|| presence_project.borrow().clone()),
                    participants,
                    sync_error: remote.as_ref().and_then(|r| r.last_error.clone()),
                    server_connected: remote.as_ref().map(|r| r.connected),
                    mesh: remote.as_ref().map(|r| r.mesh.clone()),
                    server_version: remote.and_then(|r| r.server_version.clone()),
                })
            };
            let _ = work.response.send(result);
        }
    });

    let (executor_shutdown, remote_actor, command_peers) =
        (shutdown.clone(), remote.clone(), peers.clone());
    let task = context.spawn_local(async move {
        let _shutdown = executor_shutdown.drop_guard();
        let mut receipts = HashMap::<_, Value>::new();
        let mut receipt_order = VecDeque::new();
        while let Ok(work) = receiver.recv().await {
            let annotate = matches!(
                &work.command,
                BridgeCommand::Execute(_) | BridgeCommand::Snapshot
            );
            let result = if work.canceled.is_cancelled() {
                Err("editing API client canceled the request".into())
            } else {
                match work.command {
                    BridgeCommand::ProjectName => Ok(json!(project.borrow().name)),
                    BridgeCommand::Execute(call) => {
                        execute::call(
                            execute::Context {
                                project: &project,
                                player: &playback_state,
                                selection: &selection_state,
                                app_settings: &app_settings,
                                remote: remote_actor.as_ref(),
                                peers: &command_peers,
                            },
                            call,
                            work.canceled,
                        )
                        .await
                    }
                    BridgeCommand::ApplyChanges(request) => {
                        let id = request.id;
                        if let Some(receipt) = receipts.get(&id) {
                            Ok(receipt.clone())
                        } else {
                            let result = apply_attached_changes(
                                &project,
                                &playback_state,
                                &selection_state,
                                remote_actor.as_ref(),
                                request,
                                &work.canceled,
                            )
                            .await;
                            if let Ok(receipt) = &result {
                                receipts.insert(id, receipt.clone());
                                receipt_order.push_back(id);
                                if receipt_order.len() > ATTACHED_RECEIPT_LIMIT
                                    && let Some(expired) = receipt_order.pop_front()
                                {
                                    receipts.remove(&expired);
                                }
                            }
                            result
                        }
                    }
                    BridgeCommand::SessionUpdates(_) => {
                        unreachable!("presence requests have their own queue")
                    }
                    BridgeCommand::Snapshot => {
                        snapshot(&project, &playback_state, &selection_state)
                            .and_then(|s| to_json(&s))
                    }
                }
            };
            let result = if annotate {
                result.and_then(|value| {
                    let mut value = shrimply_editing_api::preview::with_state(
                        value,
                        &project.borrow(),
                        "headless",
                    )?;
                    if let Some(remote) = &remote_actor {
                        remote.borrow().annotate(&mut value);
                    } else if let Some(head) = &local_head
                        && let Some(obj) = value.as_object_mut()
                    {
                        obj.insert("local_revision".into(), json!(head.load(Ordering::Acquire)));
                    }
                    Ok(value)
                })
            } else {
                result
            };
            let closing = result
                .as_ref()
                .is_ok_and(|v| v.get("closing").and_then(Value::as_bool) == Some(true));
            let _ = work.response.send(result);
            if closing {
                break;
            }
        }
    });

    Ok(Server {
        socket_path,
        transport: Some(transport),
        shutdown,
        stop,
        context,
        tasks: [task, presence_task, waveform_task],
        remote,
        peers,
    })
}

struct EditingRpc {
    project_path: Arc<str>,
    sender: async_channel::Sender<Work>,
    presence_sender: async_channel::Sender<Work>,
    waveform_sender: async_channel::Sender<WaveformQuery>,
    waveform_source: Option<(ProjectClient, Uuid)>,
    shutdown: CancellationToken,
}

impl EditingRpc {
    fn verify_path(&self, path: &str) -> Result<(), Status> {
        if self.project_path.as_ref() == path {
            Ok(())
        } else {
            Err(Status::failed_precondition(format!(
                "editing service is open for {}",
                self.project_path
            )))
        }
    }

    async fn dispatch(
        &self,
        request: editing_rpc::Command,
        presence: bool,
    ) -> Result<Response<editing_rpc::Reply>, Status> {
        self.verify_path(&request.path)?;
        let command = shrimply_rpc::decode(&request.msgpack)
            .map_err(|e| Status::invalid_argument(format!("malformed editing command: {e}")))?;
        if matches!(command, BridgeCommand::SessionUpdates(_)) != presence {
            return Err(Status::invalid_argument(
                "editing command sent to the wrong RPC",
            ));
        }
        let result = self
            .submit(command, presence, EDIT_EXECUTION_TIMEOUT)
            .await?;
        shrimply_rpc::encode(&result)
            .map(|msgpack| Response::new(editing_rpc::Reply { msgpack }))
            .map_err(|e| Status::internal(e.to_string()))
    }

    async fn submit(
        &self,
        command: BridgeCommand,
        presence: bool,
        timeout: Duration,
    ) -> Result<Value, Status> {
        let queue = if presence {
            &self.presence_sender
        } else {
            &self.sender
        };
        let (response, receive) = oneshot::channel();
        let canceled = CancelToken::default();
        let _cancel = CancelOnDrop(canceled.clone());
        let execute = async {
            queue
                .send(Work {
                    command,
                    response,
                    canceled,
                })
                .await
                .map_err(|_| {
                    Status::unavailable("editing API executor stopped; the session may be closing")
                })?;
            receive
                .await
                .map_err(|_| Status::unavailable("editing API executor dropped the response"))?
                .map_err(Status::failed_precondition)
        };
        tokio::time::timeout(timeout, execute)
            .await
            .map_err(|_| Status::deadline_exceeded("editing API response timed out"))?
    }
}

#[tonic::async_trait]
impl EditingService for EditingRpc {
    async fn version(
        &self,
        request: Request<editing_rpc::Project>,
    ) -> Result<Response<editing_rpc::Build>, Status> {
        self.verify_path(&request.into_inner().path)?;
        let v = shrimply_editing_api::protocol::BuildVersion::current();
        Ok(Response::new(editing_rpc::Build {
            version: v.version,
            git_hash: v.git_hash,
            protocol: v.protocol,
            source_time: v.source_time,
        }))
    }

    async fn handshake(
        &self,
        request: Request<editing_rpc::Project>,
    ) -> Result<Response<editing_rpc::Ready>, Status> {
        let path = request.into_inner().path;
        let (project_path, project_name) = if path.is_empty() {
            let name = self
                .submit(BridgeCommand::ProjectName, false, Duration::from_secs(1))
                .await
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned));
            (Some(self.project_path.to_string()), name)
        } else {
            self.verify_path(&path)?;
            (None, None)
        };
        Ok(Response::new(editing_rpc::Ready {
            mode: "headless".into(),
            project_path,
            project_name,
        }))
    }

    async fn execute(
        &self,
        request: Request<editing_rpc::Command>,
    ) -> Result<Response<editing_rpc::Reply>, Status> {
        self.dispatch(request.into_inner(), false).await
    }

    async fn update_presence(
        &self,
        request: Request<editing_rpc::Command>,
    ) -> Result<Response<editing_rpc::Reply>, Status> {
        self.dispatch(request.into_inner(), true).await
    }

    async fn waveform(
        &self,
        request: Request<editing_rpc::WaveformRequest>,
    ) -> Result<Response<shrimply_rpc::waveform::Peaks>, Status> {
        let req = request.into_inner();
        self.verify_path(&req.path)?;
        let item = Uuid::parse_str(&req.item)
            .map_err(|_| Status::invalid_argument("invalid waveform clip ID"))?;
        let clip = tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                let (reply, receive) = oneshot::channel();
                self.waveform_sender
                    .send((item, reply))
                    .await
                    .map_err(|_| Status::unavailable("editing service is closing"))?;
                if let Some(clip) = receive
                    .await
                    .map_err(|_| Status::unavailable("editing service is closing"))?
                    && clip.key() == req.key
                {
                    return Ok::<_, Status>(clip);
                }
                tokio::time::sleep(CANCELLATION_POLL_INTERVAL).await;
            }
        })
        .await
        .map_err(|_| Status::aborted("waveform clip changed"))??;
        let cancel = self.shutdown.child_token();
        let _cancel_on_drop = cancel.clone().drop_guard();
        let bins = waveforms::load(clip, self.waveform_source.clone(), cancel)
            .await
            .map_err(Status::failed_precondition)?;
        Ok(Response::new(shrimply_rpc::waveform::Peaks { bins }))
    }
}

pub(crate) fn snapshot(
    project: &Rc<RefCell<Project>>,
    player: &SharedPlaybackState,
    selection: &SharedSelectionState,
) -> Result<LiveSnapshot, String> {
    let project = project.borrow();
    let player_snapshot = playback_state::snapshot(player);
    let active_scope = selection_state::active_scope(selection);
    let scope_paths = |kind| {
        project
            .sequence_paths_for_scope(kind, &active_scope)
            .into_iter()
            .map(|sequence_path| ScopeRef { sequence_path })
            .collect()
    };
    let asset_revisions = project
        .assets()
        .into_iter()
        .filter_map(|asset| {
            asset
                .snapshot()
                .ok()
                .map(|s| (asset.path().to_string_lossy().into_owned(), s.revision()))
        })
        .collect();
    Ok(LiveSnapshot {
        project_path: active_project_path()
            .to_str()
            .ok_or("active project path is not valid UTF-8")?
            .to_string(),
        project: project.clone(),
        player: PlayerSnapshot {
            position: player_snapshot.position,
            duration: player_snapshot.duration,
            playing: player_snapshot.playing,
            revision: player_snapshot.revision,
        },
        active_scope: ActiveScopeSnapshot {
            instance_path: active_scope
                .instance_ids()
                .iter()
                .map(Uuid::to_string)
                .collect(),
            video_paths: scope_paths(document::ItemKind::Video),
            audio_paths: scope_paths(document::ItemKind::Audio),
        },
        focused_item: selection_state::focused_item_address(selection, &project),
        selected_items: selection_state::selected_item_addresses(selection, &project),
        focused_track: selection_state::focused_track_address(selection, &project),
        selected_tracks: selection_state::selected_track_addresses(selection, &project),
        asset_revisions,
    })
}

async fn apply_edit(
    context: &execute::Context<'_>,
    request: EditRequest,
    allow_rebase: bool,
    canceled: CancelToken,
) -> Result<Value, String> {
    use shrimply_editing_api::protocol::EditOperation;
    use shrimply_project_document::project::ProjectChanges;

    let default_visual_duration =
        app_settings::snapshot(context.app_settings).default_visual_duration;
    if canceled.is_cancelled() {
        return Err("editing API client canceled the edit".into());
    }
    let project_path = active_project_path();
    let project = context.project.borrow().clone();
    let mut original = content_revision(&project)?;
    let text_base = (allow_rebase
        && request.operations.iter().all(|op| {
            matches!(
                op,
                EditOperation::WriteProjectFile(_)
                    | EditOperation::MoveProjectFile(_)
                    | EditOperation::RemoveProjectFile(_)
            )
        }))
    .then(|| project.clone());
    let playhead_frame = playback_state::current_time(context.player).as_frame(project.fps);
    let active_scope = selection_state::active_scope(context.selection);
    let history_label = request.history_label.clone();
    let worker_path = project_path.clone();
    let mut prepared = prepare_cancellable("editing API edit", &canceled, move || {
        imports::prepare(
            project.clone(),
            &request,
            playhead_frame,
            active_scope.clone(),
            default_visual_duration,
            &worker_path,
        )
    })
    .await?;
    if active_project_path() != project_path {
        return Err("project path changed while the editing API edit was being prepared".into());
    }
    {
        let current = context.project.borrow();
        let revision = content_revision(&current)?;
        if revision != original {
            let Some(base) = &text_base else {
                return Err(
                    "project changed while the editing API edit was being prepared; retry the edit"
                        .into(),
                );
            };
            let changes = ProjectChanges::between(base, &prepared.project).map_err(text)?;
            prepared.project = changes.apply(&current).map_err(text)?;
            original = revision;
        }
        prepared.project.copy_view_state_from(&current);
    }
    let duration = shrimply_editing_api::query::frame_time_from_time(
        prepared.project.duration(),
        prepared.project.fps,
        true,
    );
    let operations = prepared.results()?;
    prepared.ensure_linked_sources_current()?;
    if content_revision(&prepared.project)? != original {
        if canceled.is_cancelled() {
            return Err("editing API client canceled the edit before commit".into());
        }
        prepared.promote()?;
        if canceled.is_cancelled() {
            prepared.discard_promoted();
            return Err("editing API client canceled the edit before commit".into());
        }
        match context
            .commit(
                prepared.project.clone(),
                &original,
                &history_label,
                None,
                &canceled,
            )
            .await
        {
            Ok(()) if context.remote.is_some() => prepared.discard_promoted(),
            Ok(()) => {}
            Err(error) => {
                prepared.discard_promoted();
                return Err(error);
            }
        }
    }
    to_json(&EditResponse {
        operations,
        duration,
        revision: playback_state::snapshot(context.player).revision,
    })
}

async fn apply_attached_changes(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlaybackState,
    selection: &SharedSelectionState,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    request: shrimply_editing_api::protocol::ApplyChanges,
    canceled: &CancelToken,
) -> Result<Value, String> {
    let before = live.borrow().clone();
    let mut candidate = if request.replay {
        request
            .changes
            .confirm(&before)
            .or_else(|_| request.changes.apply(&before))
    } else {
        request.changes.apply(&before)
    }
    .map_err(|error| format!("revision conflict: {error}"))?;
    candidate.asset_import_sources = request.asset_import_sources;
    if canceled.is_cancelled() {
        return Err("project edit was canceled".into());
    }
    let original = content_revision(&before)?;
    let receipt = |rewrites| {
        to_json(&(
            rewrites,
            remote.map(|r| r.borrow().revision).or_else(|| {
                before
                    .shared_revision
                    .as_ref()
                    .map(|head| head.load(Ordering::Acquire))
            }),
        ))
    };
    if original == content_revision(&candidate)? {
        return receipt(shrimply_editing_api::protocol::MediaRewrites::new());
    }
    let (candidate, rewrites) = commit_candidate(
        live,
        remote,
        candidate,
        &original,
        &request.label,
        Some(request.id),
        request.replay,
        canceled,
    )
    .await?;
    replace_live_project(live, player, selection, candidate, None);
    receipt(rewrites)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn commit_candidate(
    live: &Rc<RefCell<Project>>,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    mut candidate: Project,
    original: &str,
    label: &str,
    operation_id: Option<Uuid>,
    replay: bool,
    canceled: &CancelToken,
) -> Result<(Project, MediaRewrites), String> {
    candidate.index_assets()?;
    if canceled.is_cancelled() {
        return Err("project edit was canceled before commit".into());
    }
    let before = live.borrow().clone();
    if content_revision(&before)? != original {
        return Err("revision conflict: project changed while preparing the edit".into());
    }
    if let Some(remote) = remote {
        let published = remote::Session::publish(
            remote,
            before,
            candidate,
            label,
            operation_id.unwrap_or_else(Uuid::new_v4),
            replay,
            canceled.clone(),
        )
        .await?;
        document::commit_edit_checked(&published.0, label)?;
        return Ok(published);
    }
    candidate.shared_revision = before.shared_revision;
    document::commit_edit_saved(&candidate, label)?;
    Ok((candidate, MediaRewrites::new()))
}

pub(crate) fn replace_live_project(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlaybackState,
    selection: &SharedSelectionState,
    project: Project,
    change: Option<ProjectChange>,
) {
    let editor_selection = EditorSelection::capture(selection, &live.borrow()).reconcile(&project);
    let change = change.unwrap_or_else(|| full_project_change(&project));
    *live.borrow_mut() = project;
    editor_selection.restore(selection, &live.borrow());
    playback_state::refresh_project(player, change);
}

pub(crate) async fn run_blocking<T: Send + 'static>(
    label: &str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    process::spawn(label, move |_| work()).await
}

pub(crate) async fn run_cancellable<T: Send + 'static>(
    label: &str,
    canceled: &CancelToken,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    poll_task(
        label,
        canceled,
        None::<fn()>,
        process::spawn(label, move |_| work()),
    )
    .await
}

async fn prepare_cancellable<T: Send + 'static>(
    label: &str,
    canceled: &CancelToken,
    mut work: impl FnMut() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let task = shrimply_dependency_queue::enqueue_setup(label, move |_| work());
    poll_task(label, canceled, None::<fn()>, task).await
}

pub(crate) async fn run_with_cancel_hook<T: Send + 'static>(
    label: &str,
    canceled: &CancelToken,
    on_cancel: impl FnOnce(),
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    poll_task(
        label,
        canceled,
        Some(on_cancel),
        process::spawn(label, move |_| work()),
    )
    .await
}

async fn poll_task<T: Send + 'static>(
    label: &str,
    canceled: &CancelToken,
    mut on_cancel: Option<impl FnOnce()>,
    mut task: process::ProcessTask<T>,
) -> Result<T, String> {
    let has_hook = on_cancel.is_some();
    loop {
        if canceled.is_cancelled() {
            task.cancel();
            if !has_hook {
                return Err(format!("editing API client canceled {label}"));
            }
            if let Some(hook) = on_cancel.take() {
                hook();
            }
        }
        tokio::select! {
            result = &mut task => return result,
            _ = tokio::time::sleep(CANCELLATION_POLL_INTERVAL) => {}
        }
    }
}

pub(crate) fn ensure_project_unchanged(
    live: &RefCell<Project>,
    expected_path: &Path,
    expected_revision: &str,
    canceled: &CancelToken,
    action: &str,
) -> Result<(), String> {
    if canceled.is_cancelled() {
        return Err(format!("editing API client canceled {action}"));
    }
    if active_project_path() != expected_path {
        return Err(format!("project path changed during {action}"));
    }
    if content_revision(&live.borrow())? != expected_revision {
        return Err(format!(
            "project changed during {action}; retry the request"
        ));
    }
    Ok(())
}

pub(crate) fn single_item_edit_response(
    project: &Project,
    player: &SharedPlaybackState,
    operation: &str,
    item_id: Uuid,
) -> Result<Value, String> {
    single_op_edit_response(
        project,
        player,
        operation,
        shrimply_editing_api::edit::MutationResult {
            changed_item_ids: vec![item_id],
            ..Default::default()
        },
    )
}

pub(crate) fn single_op_edit_response(
    project: &Project,
    player: &SharedPlaybackState,
    operation: &str,
    mutation: shrimply_editing_api::edit::MutationResult,
) -> Result<Value, String> {
    to_json(&EditResponse {
        operations: vec![mutation.to_operation_result(project, 0, operation)?],
        duration: shrimply_editing_api::query::frame_time_from_time(
            project.duration(),
            project.fps,
            true,
        ),
        revision: playback_state::snapshot(player).revision,
    })
}

/// Run a project owner without a display server or audio playback device.
pub fn serve(path: &Path) -> Result<(), String> {
    serve_until(path, &AtomicBool::new(false), || {})
}

fn serve_until(path: &Path, stop: &AtomicBool, ready: impl FnOnce()) -> Result<(), String> {
    ffmpeg_next::init().map_err(text)?;
    let (remote, project) = if let Some((remote, project)) = remote::OpenProject::open(path)? {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(text)?;
        }
        document::acquire_project_lock(path)
            .map_err(|error| format!("Could not acquire remote project session: {error:?}"))?;
        document::activate_remote_project(path, &project);
        (Some(remote), project)
    } else {
        if document::database_path(path).is_none() {
            return Err(
                "Open the .shrimp snapshot and choose a .shrimplydb destination before editing."
                    .into(),
            );
        }
        document::acquire_project_lock(path)
            .map_err(|e| format!("Could not acquire local project: {e:?}"))?;
        let project = shrimply_project_service::local::activate(path)
            .inspect_err(|_| document::release_project_lock(path))?;
        (None, project)
    };
    let result = (|| {
        let app_settings = app_settings::open_with_defaults();
        let preference = app_settings::snapshot(&app_settings);
        shrimply_blender::set_binary(preference.blender_binary);
        shrimply_browser::set_binary(preference.chrome_binary);
        shrimply_audio_engine::pneuma::set_server_urls(&preference.compute_server_urls);
        shrimply_visual::inochi::set_server_urls(&preference.compute_server_urls);
        let player = playback_state::from_project(&project);
        let server = start_session(
            Rc::new(RefCell::new(project)),
            player,
            selection_state::new(),
            app_settings,
            remote,
        )?;
        ready();
        // Local actors share Rc project state. Drive them on this session's thread
        // while the existing RPC runtime handles transport and timers.
        server
            .context
            .block_on(shrimply_rpc::client_runtime().map_err(text)?, async {
                while !stop.load(Ordering::Acquire) && !server.stop.load(Ordering::Acquire) {
                    if let Some(remote) = &server.remote {
                        remote.borrow_mut().poll(server.peers.borrow_mut().active());
                    }
                    document::poll_commit_status();
                    tokio::time::sleep(HEADLESS_POLL_INTERVAL).await;
                }
            });
        Ok(())
    })();
    let saved =
        document::shutdown_history().and_then(|()| shrimply_project_service::local::flush(path));
    document::release_project_lock(path);
    result.and(saved)
}
