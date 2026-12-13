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
use shrimply_editing_api::imports;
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
use shrimply_preview_render_vulkan::analysis::transparent_fill as transparent_fill_analysis;
use shrimply_project_document::project::{
    self as document, AudioSource, ItemAddress, ManimParameter, ManimParameterValue, Project,
    SequenceScopeId, TrackRef, VideoItemContent, caption_languages,
};
use shrimply_project_service::ProjectClient;
use shrimply_resource_pipeline::process;
use shrimply_rpc::editing::{
    self as editing_rpc,
    editing_service_server::{EditingService, EditingServiceServer},
};
use shrimply_timeline_edit::selection_state::{self, EditorSelection, SharedSelectionState};
use shrimply_visual_core::transparent_fill::analysis::{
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

struct Work {
    command: BridgeCommand,
    response: oneshot::Sender<Result<Value, String>>,
    canceled: Arc<AtomicBool>,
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
    remote: Option<remote::OpenProject>,
) -> Result<Server, String> {
    let context = glib::MainContext::new();
    let raw_path = document::active_project_path();
    if let Err(error) = shrimply_project_service::catalog::register(&raw_path, &project.borrow()) {
        tracing::warn!(%error, "Could not register project");
    }
    let remote = remote.map(|opened| {
        remote::Session::open(
            opened,
            project.clone(),
            player_state.clone(),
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
    let (waveform_sender, waveform_receiver) = async_channel::bounded::<waveforms::Request>(1);
    let stop = Arc::new(AtomicBool::new(false));
    let shutdown = CancellationToken::new();
    let service = EditingRpc {
        project_path: Arc::from(project_path.as_str()),
        sender,
        presence_sender,
        waveform_sender,
        waveform_source: remote.as_ref().map(|r| r.borrow().waveform_source()),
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
    let waveform_project = project.clone();
    let waveform_task = context.spawn_local(async move {
        while let Ok(request) = waveform_receiver.recv().await {
            if !request.reply.is_closed() {
                let project = waveform_project.borrow();
                let item = project
                    .audio_items()
                    .find(|item| item.id == request.item && waveform::supports(item))
                    .map(|item| (item.clone(), waveform::chunks_per_second(project.fps)));
                let _ = request.reply.send(item);
            }
        }
    });

    let (actor_peers, presence_project, presence_remote) =
        (peers.clone(), project.clone(), remote.clone());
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
                    performance,
                    device_inventory,
                    recording_requests,
                } = *request;
                let caller = presence.id;
                let mut peers = actor_peers.borrow_mut();
                peers.update(presence, performance);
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
                participants.retain(|p| p.id != caller);
                participants.sort_by_key(|p| p.id);
                participants.dedup_by_key(|p| p.id);
                let version = SessionVersion {
                    epoch,
                    revision: document::history_revision(),
                };
                to_json(&SessionState {
                    version,
                    project: (known_version != Some(version))
                        .then(|| presence_project.borrow().clone()),
                    participants,
                    sync_error: remote.as_ref().and_then(|r| r.sync_error()),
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
        let mut receipts = HashMap::<_, Value>::new();
        let mut receipt_order = VecDeque::new();
        while let Ok(work) = receiver.recv().await {
            let annotate = matches!(
                &work.command,
                BridgeCommand::Execute(_) | BridgeCommand::Snapshot
            );
            let result = if work.canceled.load(Ordering::Acquire) {
                Err("editing API client canceled the request".into())
            } else {
                match work.command {
                    BridgeCommand::ProjectName => Ok(json!(project.borrow().name)),
                    BridgeCommand::Execute(call) => {
                        execute::call(
                            execute::Context {
                                project: &project,
                                player: &player_state,
                                selection: &selection_state,
                                preferences: &preferences,
                                remote: remote_actor.as_ref(),
                                peers: &command_peers,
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
                    BridgeCommand::Snapshot => snapshot(&project, &player_state, &selection_state)
                        .and_then(|s| to_json(&s)),
                }
            };
            let mut result = if annotate {
                result.and_then(|value| {
                    shrimply_editing_api::preview::with_state(value, &project.borrow(), "headless")
                })
            } else {
                result
            };
            if annotate
                && let Some(remote) = &remote_actor
                && let Ok(value) = &mut result
            {
                remote.borrow().annotate(value);
            }
            let closing = result
                .as_ref()
                .is_ok_and(|v| v.get("closing").and_then(Value::as_bool) == Some(true));
            let _ = work.response.send(result);
            if closing {
                executor_shutdown.cancel();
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
    waveform_sender: async_channel::Sender<waveforms::Request>,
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
        tokio::time::timeout(timeout, execute)
            .await
            .map_err(|_| Status::deadline_exceeded("editing API response timed out"))?
    }
}

struct CancelWork(Arc<AtomicBool>);

impl Drop for CancelWork {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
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
        let (item, density) = tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                let (reply, receive) = oneshot::channel();
                self.waveform_sender
                    .send(waveforms::Request { item, reply })
                    .await
                    .map_err(|_| Status::unavailable("editing service is closing"))?;
                if let Some((item, density)) = receive
                    .await
                    .map_err(|_| Status::unavailable("editing service is closing"))?
                    && waveform::key(&item, density) == req.key
                {
                    return Ok::<_, Status>((item, density));
                }
                tokio::time::sleep(CANCELLATION_POLL_INTERVAL).await;
            }
        })
        .await
        .map_err(|_| Status::aborted("waveform clip changed"))??;
        let cancel = self.shutdown.child_token();
        let _cancel_on_drop = cancel.clone().drop_guard();
        let bins = waveforms::load(item, density, self.waveform_source.clone(), cancel)
            .await
            .map_err(Status::failed_precondition)?;
        Ok(Response::new(shrimply_rpc::waveform::Peaks { bins }))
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
        ..
    } = context;
    let default_visual_duration = preferences::snapshot(preferences).default_visual_duration;
    if canceled.load(Ordering::Acquire) {
        return Err("editing API client canceled the edit".into());
    }
    let project_path = active_project_path();
    let project = live.borrow().clone();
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
    let playhead_frame = player_state::current_time(player).as_frame(project.fps);
    let active_scope = selection_state::active_scope(selection);
    let history_label = request.history_label.clone();
    let worker_path = project_path.clone();
    let mut prepared = run_cancellable("editing API edit", &canceled, move || {
        imports::prepare(
            project,
            &request,
            playhead_frame,
            active_scope,
            default_visual_duration,
            &worker_path,
        )
    })
    .await?;
    if active_project_path() != project_path {
        return Err("project path changed while the editing API edit was being prepared".into());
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
            let changes = ProjectChanges::between(base, &prepared.project).map_err(text)?;
            prepared.project = changes.apply(&current).map_err(text)?;
            original = revision;
        }
        prepared.project.copy_view_state_from(&current);
    }
    let duration_frame = shrimply_editing_api::query::frame_time_from_time(
        prepared.project.duration(),
        prepared.project.fps,
        true,
    );
    let results = prepared.results()?;
    prepared.ensure_linked_sources_current()?;
    if content_revision(&prepared.project)? == original {
        return to_json(&EditResponse {
            operations: results,
            duration: duration_frame,
            revision: player_state::snapshot(player).revision,
        });
    }
    if canceled.load(Ordering::Acquire) {
        return Err("editing API client canceled the edit before commit".into());
    }
    prepared.promote()?;
    if canceled.load(Ordering::Acquire) {
        prepared.discard_promoted();
        return Err("editing API client canceled the edit before commit".into());
    }
    match commit_candidate(
        live,
        remote,
        prepared.project.clone(),
        &original,
        &history_label,
        None,
        &canceled,
    )
    .await
    {
        Ok((candidate, _)) => {
            prepared.project = candidate;
            if remote.is_some() {
                prepared.discard_promoted();
            }
        }
        Err(error) => {
            prepared.discard_promoted();
            return Err(error);
        }
    }
    replace_live_project(live, player, selection, prepared.project);
    to_json(&EditResponse {
        operations: results,
        duration: duration_frame,
        revision: player_state::snapshot(player).revision,
    })
}

async fn apply_attached_changes(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    request: shrimply_editing_api::protocol::ApplyChanges,
    canceled: &Arc<AtomicBool>,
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
    to_json(&rewrites)
}

async fn commit_candidate(
    live: &Rc<RefCell<Project>>,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    mut candidate: Project,
    original: &str,
    label: &str,
    operation_id: Option<Uuid>,
    canceled: &Arc<AtomicBool>,
) -> Result<(Project, MediaRewrites), String> {
    candidate.index_assets()?;
    if canceled.load(Ordering::Acquire) {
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
            canceled.clone(),
        )
        .await?;
        document::commit_edit_checked(&published.0, label)?;
        return Ok(published);
    }
    if operation_id.is_some() && !cfg!(target_os = "android") {
        document::commit_edit_checked(&candidate, label)?;
    } else {
        document::commit_edit_saved(&candidate, label)?;
    }
    Ok((candidate, MediaRewrites::new()))
}

fn replace_live_project(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    project: Project,
) {
    let editor_selection = EditorSelection::capture(selection, &live.borrow()).reconcile(&project);
    let change = full_project_change(&project);
    *live.borrow_mut() = project;
    editor_selection.restore(selection, &live.borrow());
    player_state::refresh_project(player, change);
}

pub(crate) async fn run_blocking<T: Send + 'static>(
    label: &str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    process::spawn(label, move |_| work()).await
}

pub(crate) async fn run_cancellable<T: Send + 'static>(
    label: &str,
    canceled: &Arc<AtomicBool>,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    poll_task(label, canceled, None::<fn()>, work).await
}

pub(crate) async fn run_with_cancel_hook<T: Send + 'static>(
    label: &str,
    canceled: &Arc<AtomicBool>,
    on_cancel: impl FnMut(),
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    poll_task(label, canceled, Some(on_cancel), work).await
}

async fn poll_task<T: Send + 'static>(
    label: &str,
    canceled: &Arc<AtomicBool>,
    mut on_cancel: Option<impl FnMut()>,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let task = process::spawn(label, move |_| work());
    loop {
        if canceled.load(Ordering::Acquire) {
            task.cancel();
            match &mut on_cancel {
                Some(hook) => hook(),
                None => return Err(format!("editing API client canceled {label}")),
            }
        }
        if let Some(result) = task.try_take() {
            return result;
        }
        glib::timeout_future(CANCELLATION_POLL_INTERVAL).await;
    }
}

pub(crate) fn ensure_project_unchanged(
    live: &RefCell<Project>,
    expected_path: &Path,
    expected_revision: &str,
    canceled: &AtomicBool,
    action: &str,
) -> Result<(), String> {
    if canceled.load(Ordering::Acquire) {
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

pub(crate) fn single_op_edit_response(
    project: &Project,
    player: &SharedPlayerState,
    operation: &str,
    mutation: shrimply_editing_api::edit::MutationResult,
) -> Result<Value, String> {
    let item_ids: HashSet<Uuid> = mutation.changed_item_ids.into_iter().collect();
    let mut presentations =
        shrimply_editing_api::query::presentations_affected_by_items(project, &item_ids)?;
    let changed_addresses = presentations.iter().map(|c| c.address.clone()).collect();
    presentations.extend(mutation.deleted_presentations);
    to_json(&EditResponse {
        operations: vec![EditOperationResult {
            details: None,
            index: 0,
            operation: operation.to_owned(),
            changed_addresses,
            deleted_addresses: mutation.deleted_addresses,
            changed_tracks: mutation.changed_tracks,
            presentations,
        }],
        duration: shrimply_editing_api::query::frame_time_from_time(
            project.duration(),
            project.fps,
            true,
        ),
        revision: player_state::snapshot(player).revision,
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
        let prepared = document::prepare_project(path)
            .map_err(|error| format!("could not acquire project: {error:?}"))?;
        (None, document::activate_project(prepared))
    };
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
            remote,
        )?;
        ready();
        while !stop.load(Ordering::Acquire) && !server.stop.load(Ordering::Acquire) {
            server.poll();
            document::poll_commit_status();
            thread::sleep(HEADLESS_POLL_INTERVAL);
        }
        Ok(())
    })();
    let saved = document::shutdown_history();
    document::release_project_lock(path);
    result.and(saved)
}
