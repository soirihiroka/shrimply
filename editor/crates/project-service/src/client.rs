use std::{
    collections::BTreeMap,
    error::Error as _,
    fmt,
    future::Future,
    io::{self, SeekFrom, Write as _},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use crate::ProjectTarget;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, stream};
use reqwest::{Client, Url, header};
use serde::{Serialize, de::DeserializeOwned};
use serde_value::Value;
use shrimply_project_document::project::{
    Project, ProjectChanges, decode_shared_document, decode_shrimp,
};
use shrimply_project_protocol::{
    DEFAULT_HTTP_PORT, LEGACY_CHECKPOINT_FIELD, LiveControlState, LiveFrame,
    LiveRecordingSessionState, LiveSessionSummary, MediaBlob, MeshHostDevices, ProjectSummary,
    ProjectVersionReceipt, PublishRequest, SERVER_PROTOCOL, ServerVersion, UPLOAD_CHUNK_BYTES,
    grpc::{
        CONNECTION_WINDOW_BYTES, MAX_RPC_BYTES, REVISION_METADATA, STREAM_WINDOW_BYTES,
        TRANSFER_CHUNK_BYTES,
    },
    valid_digest,
};
use shrimply_resource_pipeline::fingerprint::Writer;
use shrimply_rpc::{decode, encode, project as rpc, project_maintenance as maintenance};
use tokio::{
    io::{AsyncReadExt, AsyncSeekExt},
    sync::mpsc,
};
use tonic::{
    Code, Request, Response, Status, Streaming,
    transport::{Channel, ClientTlsConfig, Endpoint},
};
use uuid::Uuid;

use crate::{
    MediaCache, ProjectVersion, SyncRequest, SyncResponse, remove_if_exists, text, write_atomic,
};

const SIGN_IN_REQUIRED: &str =
    "Sign in to this project server in Settings or with shrimply project login";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

type RpcClient = rpc::project_service_client::ProjectServiceClient<Channel>;
type Document = BTreeMap<String, Value>;

macro_rules! rpc {
    (media $self:expr, $bulk:expr, $method:ident, $msg:expr) => {
        call_async($self.rpc($bulk).$method($self.media_request($msg).await?))
            .await
            .map_err(RequestError::from)
    };
    ($self:expr, $method:ident, $msg:expr) => {
        call($self.rpc(false).$method($self.request($msg)?))
    };
    (bulk $self:expr, $method:ident, $msg:expr) => {
        call($self.rpc(true).$method($self.request($msg)?))
    };
    (unit $self:expr, $method:ident, $msg:expr) => {
        call($self.rpc(false).$method($self.request($msg)?)).map(|_| ())
    };
    (opt $self:expr, $bulk:expr, $method:ident, $msg:expr) => {
        match call_raw($self.rpc($bulk).$method($self.request($msg)?)) {
            Ok(v) => Ok::<_, RequestError>(Some(v)),
            Err(s) if s.code() == Code::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
}

#[derive(Debug)]
pub enum RequestError {
    Transport(reqwest::Error),
    Rpc(Box<Status>),
    Media(io::Error),
    InvalidProject(String),
    Rejected {
        message: String,
        revision: Option<u64>,
    },
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(e) => e.fmt(f),
            Self::Rpc(e) => e.fmt(f),
            Self::Media(e) => e.fmt(f),
            Self::InvalidProject(e) => f.write_str(e),
            Self::Rejected {
                message,
                revision: None,
            } => f.write_str(message),
            Self::Rejected {
                message,
                revision: Some(r),
            } => write!(f, "{message}; shared revision is {r}"),
        }
    }
}

impl RequestError {
    pub fn live_publisher_replaced(&self) -> bool {
        matches!(self, Self::Rpc(status) if status.code() == Code::AlreadyExists)
    }
}

impl std::error::Error for RequestError {}

impl From<io::Error> for RequestError {
    fn from(error: io::Error) -> Self {
        Self::Media(error)
    }
}

impl From<Status> for RequestError {
    fn from(status: Status) -> Self {
        match status.code() {
            Code::Aborted
            | Code::InvalidArgument
            | Code::NotFound
            | Code::Unauthenticated
            | Code::PermissionDenied
            | Code::ResourceExhausted
            | Code::FailedPrecondition => Self::Rejected {
                message: status.message().to_owned(),
                revision: status
                    .metadata()
                    .get(REVISION_METADATA)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse().ok()),
            },
            _ => Self::Rpc(Box::new(status)),
        }
    }
}

#[derive(Clone)]
pub struct ProjectClient {
    client: Client,
    origin: http::Uri,
    control: Channel,
    bulk: Channel,
    base: Url,
    session_path: PathBuf,
}

impl ProjectClient {
    pub(crate) fn configured(base: &str) -> Result<Self, String> {
        let client = Self::new(base)?;
        client.session_token()?;
        Ok(client)
    }

    fn session_token(&self) -> Result<String, String> {
        std::fs::read_to_string(&self.session_path).map_err(|_| SIGN_IN_REQUIRED.into())
    }

    pub fn sign_in(address: &str, username: &str, password: &str) -> Result<String, String> {
        if username.trim().is_empty() || username.contains(':') || password.is_empty() {
            return Err("Enter a username without a colon and a password".into());
        }
        let (base, fallback) = Self::sign_in_endpoints(address)?;
        let client = Self::from_url(base)?;
        let (client, version) = match (fallback, client.version()) {
            (_, Ok(version)) => (client, version),
            (Some(base), Err(RequestError::Transport(error)))
                if is_fallback_connect_error(&error) =>
            {
                let http = Self::from_url(base)?;
                let version = http.version().map_err(|e| {
                    format!(
                        "Could not reach the project server on HTTP port {DEFAULT_HTTP_PORT}: {e}"
                    )
                })?;
                (http, version)
            }
            (None, Err(error)) => return Err(error.to_string()),
            (Some(_), Err(error)) => {
                return Err(format!(
                    "Could not connect to the project server over HTTPS: {error}"
                ));
            }
        };
        if version.protocol != SERVER_PROTOCOL {
            return Err(format!(
                "The project server uses protocol {}. Upgrade the application and server together.",
                version.protocol
            ));
        }
        let request = authorized(
            rpc::Empty {},
            format!(
                "Basic {}",
                STANDARD.encode(format!("{username}:{password}"))
            ),
        )
        .map_err(text)?;
        let mut login = rpc::project_sign_in_client::ProjectSignInClient::with_origin(
            client.control.clone(),
            client.origin.clone(),
        );
        let token = call(login.sign_in(request)).map_err(text)?.token;
        if token.is_empty()
            || token.chars().any(char::is_whitespace)
            || header::HeaderValue::from_str(&token).is_err()
        {
            return Err("The project server returned an invalid session".into());
        }
        std::fs::create_dir_all(
            client
                .session_path
                .parent()
                .expect("project server session directory"),
        )
        .map_err(text)?;
        write_atomic(&client.session_path, false, |f| {
            f.write_all(token.as_bytes())
        })
        .map_err(text)?;
        Ok(client.base.as_str().trim_end_matches('/').to_owned())
    }

    pub(crate) fn forget(base: &str) -> Result<(), String> {
        remove_if_exists(&Self::new(base)?.session_path).map_err(text)
    }

    pub fn new(base: &str) -> Result<Self, String> {
        Self::from_url(Self::parse_base(base)?)
    }

    pub fn normalize_sign_in_address(address: &str) -> Result<String, String> {
        let (base, fallback) = Self::sign_in_endpoints(address)?;
        Ok(if fallback.is_some() {
            address.trim()
        } else {
            base.as_str().trim_end_matches('/')
        }
        .to_owned())
    }

    fn sign_in_endpoints(address: &str) -> Result<(Url, Option<Url>), String> {
        let address = address.trim();
        if address.contains("://") {
            let url = shrimply_preferences_core::normalize_project_server_url(address)?;
            return Ok((Self::parse_base(&url)?, None));
        }
        let host = match address
            .strip_prefix('[')
            .and_then(|a| a.strip_suffix(']'))
            .unwrap_or(address)
            .parse::<IpAddr>()
        {
            Ok(IpAddr::V6(ip)) => format!("[{ip}]"),
            Ok(IpAddr::V4(ip)) => ip.to_string(),
            Err(_) if address.contains([':', '/', '\\', '@', '?', '#', '[', ']']) => {
                return Err("Enter a host name, IP address, or HTTP or HTTPS URL".into());
            }
            Err(_) => address.to_owned(),
        };
        Ok((
            Self::parse_base(&format!("https://{host}"))?,
            Some(Self::parse_base(&format!(
                "http://{host}:{DEFAULT_HTTP_PORT}"
            ))?),
        ))
    }

    fn parse_base(base: &str) -> Result<Url, String> {
        let base = Url::parse(base).map_err(text)?;
        if !matches!(base.scheme(), "http" | "https")
            || base.host().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err("project server URL must be a plain HTTP or HTTPS base URL".into());
        }
        Ok(base)
    }

    fn from_url(base: Url) -> Result<Self, String> {
        let client = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(text)?;
        let trimmed = base.as_str().trim_end_matches('/');
        let session_path = shrimply_path_core::config_directory()
            .join("project-server-sessions")
            .join(shrimply_resource_pipeline::fingerprint::digest(
                trimmed.as_bytes(),
            ));
        let origin: http::Uri = trimmed.parse().map_err(text)?;
        let mut endpoint = Endpoint::from(origin.clone())
            .connect_timeout(REQUEST_TIMEOUT)
            .initial_stream_window_size(STREAM_WINDOW_BYTES)
            .initial_connection_window_size(CONNECTION_WINDOW_BYTES)
            .http2_keep_alive_interval(Duration::from_secs(30))
            .keep_alive_timeout(REQUEST_TIMEOUT);
        if base.scheme() == "https" {
            let verifier = rustls_platform_verifier::Verifier::new(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .map_err(text)?;
            endpoint = endpoint
                .tls_config_with_verifier(ClientTlsConfig::new(), Arc::new(verifier))
                .map_err(text)?;
        }
        let _runtime = shrimply_rpc::client_runtime().map_err(text)?.enter();
        Ok(Self {
            client,
            origin,
            control: endpoint.connect_lazy(),
            bulk: endpoint.connect_lazy(),
            base,
            session_path,
        })
    }

    fn rpc(&self, bulk: bool) -> RpcClient {
        RpcClient::with_origin(
            if bulk { &self.bulk } else { &self.control }.clone(),
            self.origin.clone(),
        )
        .max_decoding_message_size(MAX_RPC_BYTES)
        .max_encoding_message_size(MAX_RPC_BYTES)
    }

    fn maintenance(
        &self,
    ) -> maintenance::project_maintenance_client::ProjectMaintenanceClient<Channel> {
        maintenance::project_maintenance_client::ProjectMaintenanceClient::with_origin(
            self.control.clone(),
            self.origin.clone(),
        )
    }

    fn request<T>(&self, message: T) -> Result<Request<T>, RequestError> {
        bearer_request(message, self.session_token())
    }

    async fn media_request<T>(&self, message: T) -> Result<Request<T>, RequestError> {
        let token = tokio::fs::read_to_string(&self.session_path)
            .await
            .map_err(|_| SIGN_IN_REQUIRED.into());
        bearer_request(message, token)
    }

    pub fn create(&self, id: Uuid, project: &Project) -> Result<ProjectVersion, RequestError> {
        if !project.assets().is_empty() {
            return Err(invalid_media(
                "A shared project must be created before uploading media",
            ));
        }
        let mut project = project.clone();
        project.clear_view_state();
        project.ensure_ids();
        project.validate().map_err(RequestError::InvalidProject)?;
        decode_document(rpc!(
            self,
            create,
            rpc::CreateRequest {
                project: id.to_string(),
                document: encode_payload(&project)?,
            }
        )?)
    }

    pub fn list_projects(&self) -> Result<(Vec<ProjectSummary>, Option<String>), RequestError> {
        let reply = rpc!(self, catalog, rpc::Empty {})?;
        let projects = reply
            .projects
            .into_iter()
            .map(|p| {
                let id = Uuid::parse_str(&p.project).map_err(invalid_project)?;
                Ok(ProjectSummary {
                    branch_id: if p.branch.is_empty() {
                        id
                    } else {
                        Uuid::parse_str(&p.branch).map_err(invalid_project)?
                    },
                    fork: p.fork,
                    id,
                    name: p.name,
                    opened_at: p.opened_at,
                })
            })
            .collect::<Result<_, RequestError>>()?;
        Ok((projects, reply.server_name))
    }

    pub fn version(&self) -> Result<ServerVersion, RequestError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .expect("project server URL has a path")
            .pop_if_empty()
            .push("v1");
        let client = self.client.clone();
        run_async(async move {
            client
                .get(url)
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(RequestError::Transport)?
                .json()
                .await
                .map_err(RequestError::Transport)
        })
    }

    pub fn storage_info(&self) -> Result<Option<rpc::StorageInfoReply>, RequestError> {
        match rpc!(self, storage_info, rpc::Empty {}) {
            Err(RequestError::Rpc(s)) if s.code() == Code::Unimplemented => Ok(None),
            result => result.map(Some),
        }
    }

    pub fn maintenance_plan(&self) -> Result<maintenance::Plan, RequestError> {
        call(
            self.maintenance()
                .available(self.request(maintenance::Empty {})?),
        )
    }

    pub fn apply_maintenance(&self, plan: maintenance::Plan) -> Result<(), String> {
        call(
            self.maintenance()
                .apply(self.request(plan.clone()).map_err(text)?),
        )
        .map_err(text)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(50);
        while std::time::Instant::now() < deadline {
            if self.version().is_ok_and(|v| {
                v.protocol == plan.protocol
                    && v.version.as_deref() == Some(plan.version.as_str())
                    && v.git_hash.as_deref() == Some(plan.revision.as_str())
            }) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        Err("The project server did not return with the expected build.".into())
    }

    pub fn get(&self, id: ProjectTarget) -> Result<ProjectVersion, RequestError> {
        decode_document(rpc!(
            self,
            get,
            rpc::ProjectId {
                project: id.to_string()
            }
        )?)
    }

    pub fn waveform(&self, id: Uuid, key: &str) -> Result<Option<Vec<u8>>, RequestError> {
        Ok(rpc!(opt self, true, get_waveform, rpc::WaveformKey { project: id.to_string(), key: key.into() })?
            .map(|p| p.bins))
    }

    pub fn put_waveform(&self, id: Uuid, key: &str, bins: Vec<u8>) -> Result<(), RequestError> {
        rpc!(
            bulk self,
            put_waveform,
            rpc::WaveformUpload {
                key: Some(rpc::WaveformKey { project: id.to_string(), key: key.into() }),
                bins,
            }
        )
        .map(|_| ())
    }

    pub fn delete(&self, id: Uuid) -> Result<(), RequestError> {
        rpc!(unit self, delete, project_id(id))
    }

    pub(crate) fn publish(
        &self,
        id: ProjectTarget,
        request: &PublishRequest<&Project>,
        patch: &[u8],
    ) -> Result<ProjectVersionReceipt, RequestError> {
        // Small deltas avoid an otherwise full serialization on every gesture.
        let (document, changes) = if patch.len() <= 4096 {
            (Vec::new(), patch.to_vec())
        } else {
            let document = encode_payload(request.project)?;
            if document.len() <= patch.len() {
                (document, Vec::new())
            } else {
                (Vec::new(), patch.to_vec())
            }
        };
        rpc!(
            self,
            publish,
            rpc::PublishRequest {
                project: id.to_string(),
                operation: request.operation_id.to_string(),
                operation_digest: request.operation_digest.clone(),
                base_revision: request.base_revision,
                document,
                changes,
                media: request.media.clone(),
                label: request.label.clone(),
                protocol: crate::SERVER_PROTOCOL,
            }
        )
    }

    pub fn branches(&self, id: Uuid) -> Result<rpc::BranchList, RequestError> {
        rpc!(self, list_branches, project_id(id))
    }

    pub fn update_branch(
        &self,
        id: Uuid,
        branch: String,
        name: Option<String>,
        make_default: bool,
    ) -> Result<(), RequestError> {
        rpc!(unit self,update_branch,rpc::BranchUpdate{project:id.to_string(),branch,name,make_default})
    }

    pub fn revisions(
        &self,
        id: ProjectTarget,
        grouped: bool,
        after_depth: Option<u64>,
        before: Option<u64>,
        limit: u32,
    ) -> Result<rpc::RevisionList, RequestError> {
        rpc!(
            self,
            list_revisions,
            rpc::RevisionListRequest {
                project: id.to_string(),
                before,
                grouped,
                graph: false,
                after_depth,
                limit
            }
        )
    }

    pub fn history_graph(
        &self,
        target: ProjectTarget,
        before: Option<u64>,
    ) -> Result<rpc::RevisionList, RequestError> {
        let page = rpc!(
            self,
            list_revisions,
            rpc::RevisionListRequest {
                project: target.to_string(),
                before,
                graph: true,
                limit: 60,
                ..Default::default()
            }
        )?;
        if before.is_none() && page.branches.is_empty() {
            return Err(RequestError::InvalidProject(
                "Update the project server to view the history graph.".into(),
            ));
        }
        Ok(page)
    }

    pub fn revision(&self, id: Uuid, revision: u64) -> Result<ProjectVersion, RequestError> {
        decode_document(rpc!(self, get_revision, revision_id(id, revision))?)
    }

    pub fn name_revision(
        &self,
        id: Uuid,
        revision: u64,
        name: String,
        description: Option<String>,
        remove: bool,
    ) -> Result<rpc::RevisionInfo, RequestError> {
        rpc!(
            self,
            name_revision,
            rpc::RevisionName {
                version: Some(revision_id(id, revision)),
                name,
                description,
                remove
            }
        )
    }

    pub(crate) fn restore_revision(
        &self,
        id: ProjectTarget,
        revision: u64,
        expected_head: u64,
        operation: Uuid,
    ) -> Result<u64, RequestError> {
        rpc!(
            self,
            restore_revision,
            rpc::RevisionRestore {
                version: Some(rpc::RevisionId {
                    project: id.to_string(),
                    revision
                }),
                expected_head,
                operation: operation.to_string(),
            }
        )
        .map(|r| r.revision)
    }

    pub(crate) fn receipt(
        &self,
        id: ProjectTarget,
        operation: Uuid,
    ) -> Result<Option<ProjectVersionReceipt>, RequestError> {
        rpc!(opt self, false, operation_receipt, rpc::Operation { project: id.to_string(), operation: operation.to_string() })
    }

    pub fn sync(
        &self,
        id: ProjectTarget,
        request: &SyncRequest,
        base: &Arc<Project>,
    ) -> Result<SyncResponse, RequestError> {
        let reply: shrimply_project_protocol::SyncResponse<Document, crate::Presence> =
            decode_payload(
                &rpc!(
                    self,
                    sync,
                    rpc::ProjectValue {
                        project: id.to_string(),
                        msgpack: encode_payload(request)?
                    }
                )?
                .msgpack,
            )?;
        let version = if reply.patches.is_empty() {
            reply
                .version
                .map(|v| decode_project(v.revision, Arc::unwrap_or_clone(v.project)))
                .transpose()?
        } else {
            let mut current = ProjectVersion {
                revision: request.revision,
                project: base.clone(),
            };
            for (revision, bytes) in reply.patches {
                let changes: ProjectChanges =
                    serde_json::from_slice(&bytes).map_err(invalid_project)?;
                let Ok(next) = changes.apply(&current.project) else {
                    current = self.get(id)?;
                    break;
                };
                current = ProjectVersion {
                    revision,
                    project: Arc::new(next),
                };
            }
            Some(current)
        };
        Ok(SyncResponse {
            branch_name: reply.branch_name,
            version,
            patches: Vec::new(),
            participants: reply.participants,
            server_version: reply.server_version,
            mesh_devices: reply.mesh_devices,
            active_live_sessions: reply.active_live_sessions,
            live_recordings: reply.live_recordings,
            live_playback: reply.live_playback,
        })
    }

    pub fn register_mesh_node(&self, id: Uuid, node: &MeshHostDevices) -> Result<(), RequestError> {
        rpc!(unit self, register_node, project_value(id, node)?)
    }

    pub fn unregister_mesh_node(&self, id: Uuid, host_id: &str) -> Result<(), RequestError> {
        rpc!(unit self, unregister_node, rpc::Node { project: id.to_string(), host: host_id.into() })
    }

    pub fn announce_live_session(
        &self,
        id: Uuid,
        publisher: Uuid,
        summary: &LiveSessionSummary,
    ) -> Result<LiveControlState, RequestError> {
        rpc!(
            self,
            announce_live,
            rpc::LiveAnnouncement {
                live: Some(live_id(id, summary.item_id, Some(publisher))),
                msgpack: encode_payload(summary)?,
            }
        )
    }

    pub fn close_live_session(
        &self,
        id: Uuid,
        item_id: Uuid,
        publisher: Uuid,
    ) -> Result<(), RequestError> {
        rpc!(unit self, close_live, live_id(id, item_id, Some(publisher)))
    }

    pub fn watch_live_control(
        &self,
        id: Uuid,
        item_id: Uuid,
        publisher: Uuid,
    ) -> Result<LiveStream<LiveControlState>, RequestError> {
        rpc!(
            self,
            watch_live_control,
            live_id(id, item_id, Some(publisher))
        )
        .map(LiveStream)
    }

    pub fn request_remote_screen_pick(&self, id: Uuid, item_id: Uuid) -> Result<(), RequestError> {
        rpc!(unit self, pick_screen, live_id(id, item_id, None))
    }

    pub fn start_coordinated_recording(
        &self,
        id: Uuid,
        state: &LiveRecordingSessionState,
    ) -> Result<LiveRecordingSessionState, RequestError> {
        let msg = project_value(id, state)?;
        let reply = if state.manual {
            rpc!(self, start_manual_clip_recording, msg)?
        } else {
            rpc!(self, start_clip_recording, msg)?
        };
        decode_payload(&reply.msgpack)
    }

    pub fn stop_coordinated_recording(
        &self,
        id: Uuid,
        recording_id: Uuid,
        finalized: bool,
    ) -> Result<(), RequestError> {
        rpc!(
            unit self,
            stop_clip_recording,
            rpc::RecordingId {
                project: id.to_string(),
                recording_id: recording_id.to_string(),
                finalized,
            }
        )
    }

    pub fn open_live_stream(
        &self,
        id: Uuid,
        item_id: Uuid,
    ) -> Result<LiveStream<LiveFrame>, RequestError> {
        rpc!(self, subscribe_live, live_id(id, item_id, None)).map(LiveStream)
    }

    pub fn publish_live_stream(
        &self,
        id: Uuid,
        item_id: Uuid,
        publisher: Uuid,
        frames: mpsc::Receiver<LiveFrame>,
        sent_frame: Arc<AtomicBool>,
    ) -> Result<(), RequestError> {
        use rpc::live_upload::Packet;
        let start = rpc::LiveUpload {
            packet: Some(Packet::Start(live_id(id, item_id, Some(publisher)))),
        };
        let frames = stream::unfold(
            (frames, sent_frame),
            |(mut frames, sent_frame)| async move {
                let frame = frames.recv().await?;
                sent_frame.store(true, Ordering::Release);
                Some((
                    rpc::LiveUpload {
                        packet: Some(Packet::Frame(frame)),
                    },
                    (frames, sent_frame),
                ))
            },
        );
        let request = self.request(stream::iter([start]).chain(frames))?;
        run_async(async {
            self.rpc(false)
                .publish_live(request)
                .await
                .map(|_| ())
                .map_err(Into::into)
        })
    }

    pub async fn media_blob(&self, id: Uuid, digest: &str) -> Result<MediaBlob, RequestError> {
        let blob = rpc!(media self, true, stat_blob, blob_id(id, digest)?)?;
        if blob.digest != digest {
            return Err(invalid_media(
                "project server did not identify the requested media revision",
            ));
        }
        Ok(MediaBlob {
            digest: blob.digest,
            length: blob.length,
        })
    }

    pub(super) fn bind_asset(
        &self,
        asset: &mut shrimply_asset::Asset,
        project: Uuid,
        blob: MediaBlob,
        cache: &MediaCache,
    ) {
        let key = shrimply_resource_pipeline::fingerprint::digest(
            format!("{}\n{}", self.base, blob.digest).as_bytes(),
        );
        let (client, digest) = (self.clone(), blob.digest.clone());
        asset.bind_metadata(move || {
            let (client, digest) = (client.clone(), digest.clone());
            async move { client.blob_metadata(project, &digest).await.map_err(text) }
        });
        let length = blob.length;
        let source = Arc::new((self.clone(), blob, cache.clone(), key));
        asset.bind_remote_reader(length, crate::cache::BLOCK_BYTES, move |start, length| {
            let source = source.clone();
            async move {
                let (client, blob, cache, key) = &*source;
                cache
                    .read_block(
                        key,
                        start,
                        length,
                        client.read_range(project, blob, start, length),
                    )
                    .await
            }
        });
    }

    pub(crate) async fn blob_metadata(
        &self,
        id: Uuid,
        digest: &str,
    ) -> Result<Vec<u8>, RequestError> {
        rpc!(media self, false, blob_metadata, blob_id(id, digest)?).map(|m| m.msgpack)
    }

    pub(crate) async fn resolve_http_asset(
        &self,
        id: Uuid,
        url: &str,
        lease: &str,
    ) -> Result<rpc::HttpAsset, RequestError> {
        rpc!(media self, false,
            resolve_http_asset,
            rpc::HttpAssetRequest {
                project: id.to_string(),
                url: url.to_owned(),
                lease: lease.to_owned()
            }
        )
    }

    pub(crate) async fn finish_http_asset(
        &self,
        id: Uuid,
        url: &str,
        lease: &str,
        digest: Option<String>,
    ) -> Result<rpc::HttpAsset, RequestError> {
        rpc!(media self, false,
            finish_http_asset,
            rpc::HttpAssetCapture {
                project: id.to_string(),
                url: url.to_owned(),
                lease: lease.to_owned(),
                digest
            }
        )
    }

    pub(crate) async fn http_assets(&self, id: Uuid) -> Result<Vec<rpc::HttpAsset>, RequestError> {
        rpc!(media self, false, list_http_assets, project_id(id)).map(|r| r.assets)
    }

    pub async fn upload_file(&self, id: Uuid, path: &Path) -> Result<MediaBlob, RequestError> {
        self.upload_named_file(
            id,
            path,
            path.file_name().map(|n| n.to_string_lossy().into_owned()),
        )
        .await
    }

    pub(crate) async fn upload_named_file(
        &self,
        id: Uuid,
        path: &Path,
        filename: Option<String>,
    ) -> Result<MediaBlob, RequestError> {
        let mut file = tokio::fs::File::open(path).await?;
        let mut hash = Writer::default();
        let mut length = 0;
        let mut buffer = vec![0; TRANSFER_CHUNK_BYTES];
        loop {
            let count = file.read(&mut buffer).await?;
            if count == 0 {
                break;
            }
            hash.write_all(&buffer[..count])?;
            length += count as u64;
        }
        let blob = MediaBlob {
            digest: hash.finish(),
            length,
        };
        self.upload_blob(id, path, &blob, filename).await?;
        Ok(blob)
    }

    pub(crate) async fn upload_blob(
        &self,
        id: Uuid,
        path: &Path,
        blob: &MediaBlob,
        filename: Option<String>,
    ) -> Result<(), RequestError> {
        use rpc::blob_upload::Packet;
        let blob_id = blob_id(id, &blob.digest)?;
        let mut progress = rpc!(media self, true, upload_progress, blob_id.clone())?;
        let mut client = self.rpc(true);
        while !progress.complete {
            let offset = progress.offset;
            let length = blob
                .length
                .checked_sub(offset)
                .ok_or_else(|| invalid_media("upload progress exceeds the file length"))?;
            let start = rpc::BlobUpload {
                packet: Some(Packet::Start(rpc::BlobRange {
                    blob: Some(blob_id.clone()),
                    offset,
                    length,
                    total: blob.length,
                    original_filename: filename.clone(),
                })),
            };
            let read_error = Arc::new(Mutex::new(None));
            let source_error = read_error.clone();
            progress = {
                let mut file = tokio::fs::File::open(path).await?;
                file.seek(SeekFrom::Start(offset)).await?;
                let chunks = stream::unfold((file, length), move |(mut file, remaining)| {
                    let source_error = source_error.clone();
                    async move {
                        if remaining == 0 {
                            return None;
                        }
                        let count = remaining.min(UPLOAD_CHUNK_BYTES as u64) as usize;
                        let mut data = vec![0; count];
                        if let Err(error) = file.read_exact(&mut data).await {
                            *source_error.lock().expect("media read error") = Some(error);
                            return None;
                        }
                        Some((
                            rpc::BlobUpload {
                                packet: Some(Packet::Chunk(rpc::Chunk { data: data.into() })),
                            },
                            (file, remaining - count as u64),
                        ))
                    }
                });
                let request = self
                    .media_request(stream::iter([start]).chain(chunks))
                    .await?;
                let result = client.upload_blob(request).await;
                if let Some(error) = read_error.lock().expect("media read error").take() {
                    return Err(error.into());
                }
                result?.into_inner()
            };
            if progress.offset <= offset && !progress.complete {
                return Err(invalid_media("project server did not advance the upload"));
            }
        }
        if progress.offset != blob.length {
            return Err(invalid_media(
                "uploaded media length does not match the local file",
            ));
        }
        Ok(())
    }

    pub async fn read_range(
        &self,
        id: Uuid,
        blob: &MediaBlob,
        offset: u64,
        length: usize,
    ) -> Result<Vec<u8>, RequestError> {
        if length == 0 {
            return Ok(Vec::new());
        }
        if length > UPLOAD_CHUNK_BYTES
            || offset
                .checked_add(length as u64)
                .is_none_or(|end| end > blob.length)
        {
            return Err(invalid_media("invalid media byte range"));
        }
        let request = self
            .media_request(rpc::BlobRange {
                blob: Some(blob_id(id, &blob.digest)?),
                offset,
                length: length as u64,
                total: blob.length,
                original_filename: None,
            })
            .await?;
        let mut client = self.rpc(true);
        let transfer = async {
            let mut stream = client.read_blob(request).await?.into_inner();
            let mut bytes = Vec::with_capacity(length);
            while let Some(chunk) = stream.message().await? {
                if chunk.data.is_empty()
                    || chunk.data.len() > TRANSFER_CHUNK_BYTES
                    || chunk.data.len() > length - bytes.len()
                {
                    return Err(invalid_media(
                        "project server returned an invalid media chunk",
                    ));
                }
                bytes.extend_from_slice(&chunk.data);
            }
            if bytes.len() != length {
                return Err(invalid_media(
                    "project server returned an incomplete media range",
                ));
            }
            Ok(bytes)
        };
        tokio::time::timeout(REQUEST_TIMEOUT, transfer)
            .await
            .map_err(|_| RequestError::from(Status::deadline_exceeded("media range timed out")))?
    }
}

pub struct LiveStream<T>(Streaming<T>);

impl<T> LiveStream<T> {
    pub fn next(&mut self, wait: Duration) -> Result<Option<T>, RequestError> {
        run_async(async {
            match tokio::time::timeout(wait, self.0.message()).await {
                Err(_) => Ok(None),
                Ok(Ok(Some(message))) => Ok(Some(message)),
                Ok(Ok(None)) => Err(Status::unavailable("project server closed the stream").into()),
                Ok(Err(error)) => Err(error.into()),
            }
        })
    }
}

fn is_fallback_connect_error(error: &reqwest::Error) -> bool {
    error.is_connect()
        && std::iter::successors(error.source(), |&c| c.source()).any(|c| {
            c.downcast_ref::<io::Error>().is_some_and(|e| {
                matches!(
                    e.kind(),
                    io::ErrorKind::ConnectionRefused
                        | io::ErrorKind::HostUnreachable
                        | io::ErrorKind::NetworkUnreachable
                )
            })
        })
}

pub(super) fn run_async<T>(
    future: impl Future<Output = Result<T, RequestError>>,
) -> Result<T, RequestError> {
    shrimply_rpc::client_runtime()?.block_on(future)
}

async fn call_async<T>(
    future: impl Future<Output = Result<Response<T>, Status>>,
) -> Result<T, Status> {
    tokio::time::timeout(REQUEST_TIMEOUT, future)
        .await
        .map_err(|_| Status::deadline_exceeded("project server request timed out"))?
        .map(Response::into_inner)
}

fn call_raw<T>(future: impl Future<Output = Result<Response<T>, Status>>) -> Result<T, Status> {
    let runtime = shrimply_rpc::client_runtime().map_err(|e| Status::unavailable(e.to_string()))?;
    runtime.block_on(call_async(future))
}

fn call<T>(future: impl Future<Output = Result<Response<T>, Status>>) -> Result<T, RequestError> {
    call_raw(future).map_err(Into::into)
}

fn project_id(project: Uuid) -> rpc::ProjectId {
    rpc::ProjectId {
        project: project.to_string(),
    }
}

fn revision_id(project: Uuid, revision: u64) -> rpc::RevisionId {
    rpc::RevisionId {
        project: project.to_string(),
        revision,
    }
}

fn bearer_request<T>(
    message: T,
    token: Result<String, String>,
) -> Result<Request<T>, RequestError> {
    let token = token.map_err(|message| RequestError::Rejected {
        message,
        revision: None,
    })?;
    authorized(message, format!("Bearer {token}"))
}

fn authorized<T>(message: T, credentials: String) -> Result<Request<T>, RequestError> {
    let mut authorization: tonic::metadata::MetadataValue<_> =
        credentials.parse().map_err(|_| RequestError::Rejected {
            message: "Invalid project server credentials".into(),
            revision: None,
        })?;
    authorization.set_sensitive(true);
    let mut request = Request::new(message);
    request
        .metadata_mut()
        .insert("authorization", authorization);
    Ok(request)
}

fn project_value(project: Uuid, value: &impl Serialize) -> Result<rpc::ProjectValue, RequestError> {
    Ok(rpc::ProjectValue {
        project: project.to_string(),
        msgpack: encode_payload(value)?,
    })
}

fn live_id(project: Uuid, item: Uuid, publisher: Option<Uuid>) -> rpc::LiveId {
    rpc::LiveId {
        project: project.to_string(),
        item: item.to_string(),
        publisher: publisher.map(|id| id.to_string()).unwrap_or_default(),
    }
}

fn blob_id(project: Uuid, digest: &str) -> Result<rpc::BlobId, RequestError> {
    if !valid_digest(digest) {
        return Err(invalid_media("invalid media identifier"));
    }
    Ok(rpc::BlobId {
        project: project.to_string(),
        digest: digest.into(),
    })
}

fn encode_payload(value: &impl Serialize) -> Result<Vec<u8>, RequestError> {
    encode(value).map_err(invalid_project)
}

fn decode_payload<T: DeserializeOwned>(data: &[u8]) -> Result<T, RequestError> {
    decode(data).map_err(invalid_project)
}

fn decode_document(value: rpc::Document) -> Result<ProjectVersion, RequestError> {
    decode_project(value.revision, decode_payload(&value.document)?)
}

fn decode_project(revision: u64, document: Document) -> Result<ProjectVersion, RequestError> {
    let project = if let Some(legacy) = document.get(LEGACY_CHECKPOINT_FIELD) {
        let Value::String(legacy) = legacy else {
            return Err(RequestError::InvalidProject(
                "invalid legacy project checkpoint".into(),
            ));
        };
        let bytes = STANDARD.decode(legacy).map_err(invalid_project)?;
        decode_shrimp(&bytes).map_err(RequestError::InvalidProject)?
    } else {
        decode_shared_document(document).map_err(RequestError::InvalidProject)?
    };
    project.validate().map_err(RequestError::InvalidProject)?;
    Ok(ProjectVersion {
        revision,
        project: Arc::new(project),
    })
}

fn invalid_project(error: impl fmt::Display) -> RequestError {
    RequestError::InvalidProject(error.to_string())
}

fn invalid_media(message: &'static str) -> RequestError {
    RequestError::Media(io::Error::new(io::ErrorKind::InvalidData, message))
}
