#![recursion_limit = "256"]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use futures_util::{Stream, StreamExt, stream};
use panko_core::{Time, fraction_new, time_from_frame};
use serde_json::{Value, json};
use shrimply_asset::Asset;
use shrimply_audio_engine::waveform;
use shrimply_editing_api::preview::revision as content_revision;
use shrimply_editing_api::protocol::{
    ActiveScopeSnapshot, AnalyzeTransparentFillRequest, AnalyzeTransparentFillResponse,
    BridgeCommand, CaptionCueInput, CollisionBehavior, EditOperationResult, EditRequest,
    EditResponse, GenerateTtsRequest, GetManimClipRequest, InsertCaptionsRequest,
    ListSttModelsResponse, ListTtsModelsResponse, LiveSnapshot, ManimClipResponse,
    ManimParameterValue as ProtocolManimParameterValue, MediaRewrites, PlayerSnapshot,
    ReloadManimSourceRequest, ReloadManimSourceResponse, ScopeRef, SessionState, SessionUpdates,
    SessionVersion, SetManimClipRequest, TranscribeAudioRequest, TtsInputValue, ViewFrameResponse,
};
use shrimply_editor_state::{
    player_state::{self, ProjectChange, SharedPlayerState},
    preferences::{self, SharedPreferences},
};
#[cfg(target_os = "macos")]
use shrimply_preview_render_metal::transparent_fill_analysis;
#[cfg(not(target_os = "macos"))]
use shrimply_preview_render_vulkan::analysis::transparent_fill as transparent_fill_analysis_fn;
use shrimply_project_document::project::{
    AudioSource, ItemAddress, ManimParameter, ManimParameterControl, ManimParameterValue, Project,
    SequenceScopeId, TrackRef, VideoItemContent, caption_languages, fraction_denominator,
    fraction_numerator,
};
use shrimply_project_service::ProjectClient;
use shrimply_rpc::editing::{
    self as editing_rpc,
    editing_service_server::{EditingService, EditingServiceServer},
};
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use shrimply_visual_core::transparent_fill::analysis::{
    self as transparent_fill_jobs, Status as TransparentFillStatus,
};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tonic::{Code, Request, Response, Status};
use uuid::Uuid;

pub mod attached;
#[cfg(target_os = "android")]
pub mod embedded;
mod execute;
mod frames;
pub mod live_recording;
mod peers;
mod project_history;
mod remote;
use shrimply_editing_api::imports;
mod ebi;
mod manim;
mod speech;

use frames::*;
use manim::*;
use speech::*;

const EDIT_EXECUTION_TIMEOUT: Duration = Duration::from_secs(29 * 60);
const CANCELLATION_POLL_INTERVAL: Duration = Duration::from_millis(100);
const WAVEFORM_PUBLICATION_TIMEOUT: Duration = Duration::from_secs(25);
const WORK_QUEUE_CAPACITY: usize = 32;
const ATTACHED_RECEIPT_LIMIT: usize = 1024;
const HEADLESS_POLL_INTERVAL: Duration = Duration::from_millis(5);
const MANIM_ANTI_ALIASING_SAMPLES: [i64; 5] = [0, 2, 4, 8, 16];

struct Work {
    command: BridgeCommand,
    response: oneshot::Sender<Result<Value, String>>,
    canceled: Arc<AtomicBool>,
}

struct EditorSelection {
    items: Vec<shrimply_project_document::project::ItemAddress>,
    focused_item: Option<shrimply_project_document::project::ItemAddress>,
    tracks: Vec<shrimply_project_document::project::TrackAddress>,
    focused_track: Option<shrimply_project_document::project::TrackAddress>,
    gap: Option<selection_state::TrackAddressGap>,
    active_scope: shrimply_project_document::project::SequenceScopeId,
}

impl EditorSelection {
    fn capture(selection: &SharedSelectionState, project: &Project) -> Self {
        Self {
            items: selection_state::selected_item_addresses(selection, project),
            focused_item: selection_state::focused_item_address(selection, project),
            tracks: selection_state::selected_track_addresses(selection, project),
            focused_track: selection_state::focused_track_address(selection, project),
            gap: selection_state::selected_gap_address(selection, project),
            active_scope: selection_state::active_scope(selection),
        }
    }

    fn reconcile(mut self, project: &Project) -> Self {
        self.items.retain(|address| project.item(address).is_some());
        self.focused_item = self
            .focused_item
            .filter(|address| self.items.contains(address));
        self.tracks
            .retain(|address| project.track(address).is_some());
        self.focused_track = self
            .focused_track
            .filter(|address| self.tracks.contains(address));
        self.gap = self.gap.filter(|gap| project.track(&gap.track).is_some());
        if project.sequence_id_for_scope(&self.active_scope).is_none() {
            self.active_scope = shrimply_project_document::project::SequenceScopeId::root();
        }
        self
    }

    fn restore(self, selection: &SharedSelectionState, project: &Project) {
        let items = self.items;
        let focused_item = self.focused_item;
        let tracks = self.tracks;
        let focused_track = self.focused_track;
        if !items.is_empty() {
            selection_state::set_selected_item_addresses(selection, project, items, focused_item);
        } else if !tracks.is_empty() {
            selection_state::set_selected_track_addresses(
                selection,
                project,
                tracks,
                focused_track,
            );
        } else if self.gap.is_some() {
            selection_state::set_selected_gap_address(selection, project, self.gap);
        } else {
            selection_state::set_selected_items(selection, Vec::new(), None);
            selection_state::set_active_scope(selection, self.active_scope);
        }
    }
}

struct Server {
    socket_path: PathBuf,
    transport: Option<tokio::task::JoinHandle<()>>,
    shutdown: CancellationToken,
    stop: Arc<AtomicBool>,
    context: glib::MainContext,
    tasks: [glib::JoinHandle<()>; 3],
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
    player_state: SharedPlayerState,
    selection_state: SharedSelectionState,
    preferences: SharedPreferences,
) -> Result<Server, String> {
    let context = glib::MainContext::new();
    let path = shrimply_project_document::project::active_project_path();
    if let Err(error) = shrimply_project_service::catalog::register(&path, &project.borrow()) {
        tracing::warn!(%error, "Could not register project");
    }
    let remote = remote::Session::open(
        &path,
        project.clone(),
        player_state.clone(),
        selection_state.clone(),
    )?;
    let owner = shrimply_project_document::project::current_project_lock_owner()?;
    let socket_path = shrimply_editing_api::bridge::socket_path(&owner)?;
    let runtime = shrimply_rpc::client_runtime().map_err(|error| error.to_string())?;
    let listener = {
        let _runtime = runtime.enter();
        shrimply_local_ipc::rpc::Listener::bind(&socket_path).map_err(|error| {
            format!(
                "could not bind editing IPC at {}: {error}",
                socket_path.display()
            )
        })?
    };

    let project_path = shrimply_project_document::project::normalized_project_path(
        &shrimply_project_document::project::active_project_path(),
    );
    let project_path = project_path
        .to_str()
        .ok_or("active project path is not valid UTF-8")?
        .to_owned();
    let (presence_sender, presence_receiver) = async_channel::bounded::<Work>(WORK_QUEUE_CAPACITY);
    let (sender, receiver) = async_channel::bounded::<Work>(WORK_QUEUE_CAPACITY);
    let (waveform_sender, waveform_receiver) =
        async_channel::bounded::<oneshot::Sender<waveform::Inputs>>(1);
    let stop = Arc::new(AtomicBool::new(false));
    let shutdown = CancellationToken::new();
    let service = EditingRpc {
        project_path: Arc::from(project_path.as_str()),
        sender,
        presence_sender,
        waveform_sender,
        waveform_source: remote
            .as_ref()
            .map(|remote| remote.borrow().waveform_source()),
        waveform_cache: shrimply_path_core::project_cache_directory(),
        shutdown: shutdown.clone(),
    };
    let server_stop = stop.clone();
    let server_shutdown = shutdown.clone();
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
    let executor_shutdown = shutdown.clone();
    let remote_actor = remote.clone();
    let peers = Rc::new(RefCell::new(peers::Peers::default()));
    let actor_peers = peers.clone();
    let presence_project = project.clone();
    let presence_remote = remote.clone();
    let waveform_project = project.clone();
    let waveform_task = context.spawn_local(async move {
        while let Ok(request) = waveform_receiver.recv().await {
            if !request.is_closed() {
                let _ = request.send(waveform::Inputs::new(&waveform_project.borrow()));
            }
        }
    });
    let presence_task = context.spawn_local(async move {
        let epoch = Uuid::new_v4();
        while let Ok(work) = presence_receiver.recv().await {
            let BridgeCommand::SessionUpdates(request) = work.command else {
                unreachable!("the presence queue only accepts session updates");
            };
            let result = if work.canceled.load(Ordering::Acquire) {
                Err("editing API client canceled the request".into())
            } else {
                let SessionUpdates {
                    version: known_version,
                    presence,
                    device_inventory,
                    recording_requests,
                } = *request;
                let caller = presence.id;
                let mut peers = actor_peers.borrow_mut();
                peers.update(presence);
                let mut participants = peers.active();
                let remote = presence_remote.as_ref().map(|remote| {
                    {
                        let mut remote = remote.borrow_mut();
                        if let Some(inventory) = device_inventory {
                            remote.set_inventory(inventory);
                        }
                        remote.request_recordings(recording_requests);
                    }
                    remote.borrow()
                });
                if let Some(remote) = &remote {
                    participants.extend_from_slice(remote.participants());
                }
                participants.retain(|participant| participant.id != caller);
                participants.sort_by_key(|participant| participant.id);
                participants.dedup_by_key(|participant| participant.id);
                let version = SessionVersion {
                    epoch,
                    revision: shrimply_project_document::project::history_revision(),
                };
                serde_json::to_value(SessionState {
                    version,
                    project: (known_version != Some(version))
                        .then(|| presence_project.borrow().clone()),
                    participants,
                    sync_error: remote.as_ref().and_then(|remote| remote.sync_error()),
                    server_connected: remote.as_ref().map(|remote| remote.connected),
                    mesh: remote.as_ref().map(|remote| remote.mesh.clone()),
                    server_version: remote.and_then(|remote| remote.server_version.clone()),
                })
                .map_err(|error| error.to_string())
            };
            let _ = work.response.send(result);
        }
    });
    let task = context.spawn_local(async move {
        let mut receipts = HashMap::<_, Value>::new();
        let mut receipt_order = VecDeque::new();
        while let Ok(work) = receiver.recv().await {
            let annotate = matches!(
                &work.command,
                BridgeCommand::Execute(_) | BridgeCommand::Snapshot
            );
            let result = if work.canceled.load(Ordering::Acquire) {
                Err("editing API client canceled the request".to_string())
            } else {
                match work.command {
                    BridgeCommand::Execute(call) => {
                        execute::call(
                            execute::Context {
                                project: &project,
                                player: &player_state,
                                selection: &selection_state,
                                preferences: &preferences,
                                remote: remote_actor.as_ref(),
                            },
                            call,
                            work.canceled.clone(),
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
                                &player_state,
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
                    BridgeCommand::FlushCheckpoint => {
                        shrimply_project_document::flush_history().map(|()| json!(true))
                    }
                    BridgeCommand::ReloadCheckpoint => reload_checkpoint(
                        &project_path,
                        &project,
                        &player_state,
                        &selection_state,
                        remote_actor.is_some(),
                    )
                    .map(|changed| json!({"project":changed.then(|| project.borrow().clone())})),
                    BridgeCommand::Snapshot => snapshot(&project, &player_state, &selection_state)
                        .and_then(|snapshot| {
                            serde_json::to_value(snapshot).map_err(|error| error.to_string())
                        }),
                }
            };
            let result = if annotate {
                result.and_then(|value| {
                    shrimply_editing_api::preview::with_state(value, &project.borrow(), "headless")
                })
            } else {
                result
            };
            let mut result = result;
            if annotate
                && let Some(remote) = &remote_actor
                && let Ok(value) = &mut result
            {
                remote.borrow().annotate(value);
            }
            let closing = result.as_ref().is_ok_and(is_closing);
            let _ = work.response.send(result);
            if closing {
                executor_shutdown.cancel();
                // Reject queued work once close succeeds; the transport finishes the reply.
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

impl Server {
    fn poll(&self) {
        if let Some(remote) = &self.remote {
            remote.borrow_mut().poll(self.peers.borrow_mut().active());
        }
        self.context
            .with_thread_default(|| {
                while self.context.pending() {
                    self.context.iteration(false);
                }
            })
            .expect("editing context must remain on its owning thread");
    }
}

struct EditingRpc {
    project_path: Arc<str>,
    sender: async_channel::Sender<Work>,
    presence_sender: async_channel::Sender<Work>,
    waveform_sender: async_channel::Sender<oneshot::Sender<waveform::Inputs>>,
    waveform_source: Option<(ProjectClient, Uuid)>,
    waveform_cache: PathBuf,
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
        let command = shrimply_rpc::decode(&request.msgpack).map_err(|error| {
            Status::invalid_argument(format!("malformed editing command: {error}"))
        })?;
        if matches!(command, BridgeCommand::SessionUpdates(_)) != presence {
            return Err(Status::invalid_argument(
                "editing command sent to the wrong RPC",
            ));
        }
        let queue = if presence {
            &self.presence_sender
        } else {
            &self.sender
        };
        let (response, receive) = oneshot::channel();
        let canceled = Arc::new(AtomicBool::new(false));
        let _cancel = CancelWork(canceled.clone());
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
        let result = tokio::time::timeout(EDIT_EXECUTION_TIMEOUT, execute)
            .await
            .map_err(|_| Status::deadline_exceeded("editing API response timed out"))??;
        shrimply_rpc::encode(&result)
            .map(|msgpack| Response::new(editing_rpc::Reply { msgpack }))
            .map_err(|error| Status::internal(error.to_string()))
    }
}

struct CancelWork(Arc<AtomicBool>);

impl Drop for CancelWork {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn is_closing(value: &Value) -> bool {
    value.get("closing").and_then(Value::as_bool) == Some(true)
}

#[tonic::async_trait]
impl EditingService for EditingRpc {
    async fn version(
        &self,
        request: Request<editing_rpc::Project>,
    ) -> Result<Response<editing_rpc::Build>, Status> {
        self.verify_path(&request.into_inner().path)?;
        let version = shrimply_editing_api::protocol::BuildVersion::current();
        Ok(Response::new(editing_rpc::Build {
            version: version.version,
            git_hash: version.git_hash,
            protocol: version.protocol,
            source_time: version.source_time,
        }))
    }

    async fn handshake(
        &self,
        request: Request<editing_rpc::Project>,
    ) -> Result<Response<editing_rpc::Ready>, Status> {
        self.verify_path(&request.into_inner().path)?;
        Ok(Response::new(editing_rpc::Ready {
            mode: "headless".into(),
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

    type WaveformsStream =
        std::pin::Pin<Box<dyn Stream<Item = Result<waveform::Update, Status>> + Send>>;

    async fn waveforms(
        &self,
        request: Request<editing_rpc::WaveformRequest>,
    ) -> Result<Response<Self::WaveformsStream>, Status> {
        let request = request.into_inner();
        self.verify_path(&request.path)?;
        let updates: Self::WaveformsStream = if let Some((client, id)) = &self.waveform_source {
            let shared = tokio::time::timeout(WAVEFORM_PUBLICATION_TIMEOUT, async {
                loop {
                    let response = tokio::time::timeout(
                        Duration::from_secs(3),
                        client.waveforms(*id, &request.inputs),
                    )
                    .await
                    .map_err(|_| {
                        Status::deadline_exceeded("project server waveform request timed out")
                    })?;
                    match response {
                        Err(error) if error.code() == Code::Aborted => {
                            tokio::time::sleep(Duration::from_millis(500)).await;
                        }
                        response => return response,
                    }
                }
            })
            .await
            .map_err(|_| {
                Status::aborted("waveform inputs have not been published to the project server")
            })??;
            Box::pin(stream::try_unfold(shared, |mut shared| async {
                let update = tokio::time::timeout(Duration::from_secs(30), shared.message())
                    .await
                    .map_err(|_| {
                        Status::deadline_exceeded("project server waveform stream timed out")
                    })??;
                Ok(update.map(|update| (update, shared)))
            }))
        } else {
            // Attached editors can request peaks before their edit reaches the service.
            let inputs = tokio::time::timeout(WAVEFORM_PUBLICATION_TIMEOUT, async {
                loop {
                    let (send, receive) = oneshot::channel();
                    self.waveform_sender
                        .send(send)
                        .await
                        .map_err(|_| Status::unavailable("editing service is closing"))?;
                    let inputs = receive
                        .await
                        .map_err(|_| Status::unavailable("editing service is closing"))?;
                    if inputs.signature() == request.inputs {
                        break Ok::<_, Status>(inputs);
                    }
                    tokio::time::sleep(CANCELLATION_POLL_INTERVAL).await;
                }
            })
            .await
            .map_err(|_| {
                Status::aborted("waveform inputs changed before the edit was published")
            })??;
            Box::pin(waveform::stream(inputs, self.waveform_cache.clone()))
        };
        Ok(Response::new(Box::pin(
            updates.take_until(self.shutdown.clone().cancelled_owned()),
        )))
    }
}

pub fn snapshot(
    project: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
) -> Result<LiveSnapshot, String> {
    let project = project.borrow();
    let player_snapshot = player_state::snapshot(player);
    let active_scope = selection_state::active_scope(selection);
    let asset_revisions = project
        .assets()
        .into_iter()
        .filter_map(|asset| {
            asset.snapshot().ok().map(|snapshot| {
                (
                    asset.path().to_string_lossy().into_owned(),
                    snapshot.revision(),
                )
            })
        })
        .collect();
    Ok(LiveSnapshot {
        project_path: shrimply_project_document::project::normalized_project_path(
            &shrimply_project_document::project::active_project_path(),
        )
        .to_str()
        .ok_or_else(|| "active project path is not valid UTF-8".to_string())?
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
            video_paths: project
                .sequence_paths_for_scope(
                    shrimply_project_document::project::ItemKind::Video,
                    &active_scope,
                )
                .into_iter()
                .map(|path| ScopeRef {
                    sequence_path: path,
                })
                .collect(),
            audio_paths: project
                .sequence_paths_for_scope(
                    shrimply_project_document::project::ItemKind::Audio,
                    &active_scope,
                )
                .into_iter()
                .map(|path| ScopeRef {
                    sequence_path: path,
                })
                .collect(),
        },
        focused_item: selection_state::focused_item_address(selection, &project),
        selected_items: selection_state::selected_item_addresses(selection, &project),
        focused_track: selection_state::focused_track_address(selection, &project),
        selected_tracks: selection_state::selected_track_addresses(selection, &project),
        asset_revisions,
    })
}

async fn apply_edit(
    context: execute::Context<'_>,
    request: EditRequest,
    allow_rebase: bool,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    use shrimply_editing_api::protocol::EditOperation;
    use shrimply_project_document::project::ProjectChanges;

    let execute::Context {
        project: live,
        player,
        selection,
        preferences,
        remote,
    } = context;
    let default_visual_duration = preferences::snapshot(preferences).default_visual_duration;
    if canceled.load(Ordering::Acquire) {
        return Err("editing API client canceled the edit".to_string());
    }
    let project_path = shrimply_project_document::project::normalized_project_path(
        &shrimply_project_document::project::active_project_path(),
    );
    let project = live.borrow().clone();
    let mut original = content_revision(&project)?;
    let text_base = (allow_rebase
        && request.operations.iter().all(|operation| {
            matches!(
                operation,
                EditOperation::WriteProjectFile(_)
                    | EditOperation::MoveProjectFile(_)
                    | EditOperation::RemoveProjectFile(_)
            )
        }))
    .then(|| project.clone());
    let playhead_frame = player_state::current_time(player).as_frame(project.fps);
    let active_scope = selection_state::active_scope(selection);
    let history_label = request.history_label.clone();
    let worker_path = project_path.clone();
    let (sender, receiver) = async_channel::bounded(1);
    thread::Builder::new()
        .name("shrimply-editing-edit".to_string())
        .spawn(move || {
            let result = imports::prepare(
                project,
                &request,
                playhead_frame,
                active_scope,
                default_visual_duration,
                &worker_path,
            );
            let _ = sender.send_blocking(result);
        })
        .map_err(|error| format!("could not start editing API edit worker: {error}"))?;

    let mut prepared = loop {
        if canceled.load(Ordering::Acquire) {
            return Err("editing API client canceled the edit".to_string());
        }
        match receiver.try_recv() {
            Ok(result) => break result?,
            Err(async_channel::TryRecvError::Empty) => {
                glib::timeout_future(CANCELLATION_POLL_INTERVAL).await;
            }
            Err(async_channel::TryRecvError::Closed) => {
                return Err("editing API edit worker stopped without a result".to_string());
            }
        }
    };
    let current_path = shrimply_project_document::project::normalized_project_path(
        &shrimply_project_document::project::active_project_path(),
    );
    if current_path != project_path {
        return Err(
            "project path changed while the editing API edit was being prepared".to_string(),
        );
    }
    {
        let current = live.borrow();
        let revision = content_revision(&current)?;
        if revision != original {
            let Some(base) = &text_base else {
                return Err(
                    "project changed while the editing API edit was being prepared; retry the edit"
                        .into(),
                );
            };
            let changes = ProjectChanges::between(base, &prepared.project)
                .map_err(|error| error.to_string())?;
            prepared.project = changes.apply(&current).map_err(|error| error.to_string())?;
            original = revision;
        }
        prepared.project.copy_view_state_from(&current);
    }
    let duration = prepared.project.duration();
    let duration_frame =
        shrimply_editing_api::query::frame_time_from_time(duration, prepared.project.fps, true);
    let results = prepared.results()?;
    prepared.ensure_linked_sources_current()?;
    if content_revision(&prepared.project)? == original {
        return serde_json::to_value(EditResponse {
            operations: results,
            duration: duration_frame,
            revision: player_state::snapshot(player).revision,
        })
        .map_err(|error| error.to_string());
    }
    if canceled.load(Ordering::Acquire) {
        return Err("editing API client canceled the edit before commit".to_string());
    }
    prepared.promote()?;
    if canceled.load(Ordering::Acquire) {
        prepared.discard_promoted();
        return Err("editing API client canceled the edit before commit".to_string());
    }
    let result = commit_candidate(
        live,
        remote,
        prepared.project.clone(),
        &original,
        &history_label,
        None,
        &canceled,
    )
    .await;
    match result {
        Ok((candidate, _)) => prepared.project = candidate,
        Err(error) => {
            prepared.discard_promoted();
            return Err(error);
        }
    }
    replace_live_project(live, player, selection, prepared.project);
    serde_json::to_value(EditResponse {
        operations: results,
        duration: duration_frame,
        revision: player_state::snapshot(player).revision,
    })
    .map_err(|error| format!("could not serialize editing API edit result: {error}"))
}

async fn apply_attached_changes(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    request: shrimply_editing_api::protocol::ApplyChanges,
    canceled: &AtomicBool,
) -> Result<Value, String> {
    let before = live.borrow().clone();
    if let Some(remote) = remote
        && let Some(rewrites) = remote.borrow().attached_receipt(request.id)?
    {
        return serde_json::to_value(rewrites).map_err(|error| error.to_string());
    }
    let candidate = if request.replay {
        request.changes.confirm(&before)
    } else {
        request.changes.apply(&before)
    }
    .map_err(|error| format!("revision conflict: {error}"))?;
    if canceled.load(Ordering::Acquire) {
        return Err("project edit was canceled".into());
    }
    let original = content_revision(&before)?;
    if original == content_revision(&candidate)? {
        return Ok(json!({}));
    }
    let (candidate, rewrites) = commit_candidate(
        live,
        remote,
        candidate,
        &original,
        &request.label,
        Some(request.id),
        canceled,
    )
    .await?;
    replace_live_project(live, player, selection, candidate);
    serde_json::to_value(rewrites).map_err(|error| error.to_string())
}

async fn commit_candidate(
    live: &Rc<RefCell<Project>>,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    mut candidate: Project,
    original: &str,
    label: &str,
    operation_id: Option<Uuid>,
    canceled: &AtomicBool,
) -> Result<(Project, MediaRewrites), String> {
    candidate.index_assets()?;
    let (media, rewrites) = if let Some(remote) = remote
        && candidate
            .assets()
            .iter()
            .any(|asset| shrimply_project_service::blob_digest(asset.path()).is_none())
    {
        let upload_directory = remote.borrow().upload_directory();
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let result =
                shrimply_project_service::prepare_uploads(&upload_directory, &mut candidate)
                    .map(|media| (candidate, media));
            let _ = sender.send_blocking(result);
        });
        let (next, media) = receiver.recv().await.map_err(|error| error.to_string())??;
        candidate = next;
        media
    } else {
        (Vec::new(), MediaRewrites::new())
    };
    if canceled.load(Ordering::Acquire) {
        return Err("project edit was canceled before commit".into());
    }
    if content_revision(&live.borrow())? != original {
        return Err("revision conflict: project changed while preparing the edit".into());
    }

    if let Some(remote) = remote {
        let remote = remote.borrow();
        remote.queue(
            &live.borrow(),
            &candidate,
            label,
            &media,
            operation_id.map(|id| (id, &rewrites)),
        )?;
        if let Err(error) = remote.bind_media(&mut candidate) {
            tracing::warn!(%error, "Shared edit is queued, but media could not be opened");
        }
        if let Err(error) =
            shrimply_project_document::project::commit_edit_checked(&candidate, label)
        {
            tracing::warn!(%error, "Shared edit remains in the local recovery queue");
        }
    } else if operation_id.is_some() && !cfg!(target_os = "android") {
        shrimply_project_document::project::commit_edit_checked(&candidate, label)?;
    } else {
        shrimply_project_document::project::commit_edit_saved(&candidate, label)?;
    }
    Ok((candidate, rewrites))
}

fn replace_live_project(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    project: Project,
) {
    let editor_selection = EditorSelection::capture(selection, &live.borrow()).reconcile(&project);
    let duration = project.duration();
    let frame_rate = project.fps;
    *live.borrow_mut() = project;
    editor_selection.restore(selection, &live.borrow());
    player_state::refresh_project(
        player,
        ProjectChange {
            duration: Some(duration),
            frame_rate: Some(frame_rate),
            audio: true,
            audio_beats: true,
            audio_waveforms: true,
            video: true,
            live_preview: true,
            captions: true,
            inspector: true,
            ..Default::default()
        },
    );
}

fn reload_checkpoint(
    path: &str,
    project: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    shared: bool,
) -> Result<bool, String> {
    use shrimply_project_document as document;
    if shared {
        return Ok(false);
    }
    let path = std::path::Path::new(path);
    let observed = document::checkpoint_fingerprint(path)?;
    let Some((mut candidate, fingerprint)) = document::changed_checkpoint(path, &observed)? else {
        return Ok(false);
    };
    candidate.copy_view_state_from(&project.borrow());
    document::adopt_project_snapshot(&candidate, &fingerprint)?;
    replace_live_project(project, player, selection, candidate);
    Ok(true)
}

/// Run a project owner without a display server or audio playback device.
pub fn serve(path: &std::path::Path) -> Result<(), String> {
    serve_until(path, &AtomicBool::new(false), || {})
}

fn serve_until(
    path: &std::path::Path,
    stop: &AtomicBool,
    ready: impl FnOnce(),
) -> Result<(), String> {
    ffmpeg_next::init().map_err(|error| error.to_string())?;
    let prepared = shrimply_project_document::project::prepare_project(path)
        .map_err(|error| format!("could not acquire project: {error:?}"))?;
    let project = shrimply_project_document::project::activate_project(prepared);
    let result = (|| {
        let preferences = preferences::open_with_defaults();
        let preference = preferences::snapshot(&preferences);
        shrimply_blender_core::set_binary(preference.blender_binary);
        shrimply_audio_engine::pneuma::set_server_url(&preference.compute_server_url);
        let player = player_state::new(project.duration(), project.fps);
        if let Some(position) = project.cursor_position {
            player_state::seek_time(&player, position);
        }
        let server = start_session(
            Rc::new(RefCell::new(project)),
            player,
            selection_state::new(),
            preferences,
        )?;
        ready();
        while !stop.load(Ordering::Acquire) && !server.stop.load(Ordering::Acquire) {
            server.poll();
            shrimply_project_document::project::poll_commit_status();
            thread::sleep(HEADLESS_POLL_INTERVAL);
        }
        Ok(())
    })();
    let saved = shrimply_project_document::project::shutdown_history();
    shrimply_project_document::project::release_project_lock(path);
    result.and(saved)
}
