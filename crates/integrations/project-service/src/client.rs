use std::{
    collections::BTreeMap,
    error::Error as _,
    fmt,
    fs::File,
    future::Future,
    io::{self, SeekFrom},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, stream};
use reqwest::{Url, blocking::Client, header};
use serde::{Serialize, de::DeserializeOwned};
use serde_value::Value;
use shrimply_project_document::project::{Project, decode_shared_document, decode_shrimp};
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

use crate::{MediaCache, MediaReader, ProjectVersion, SyncRequest, SyncResponse};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

type RpcClient = rpc::project_service_client::ProjectServiceClient<Channel>;
type Document = BTreeMap<String, Value>;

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
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => error.fmt(formatter),
            Self::Rpc(error) => error.fmt(formatter),
            Self::Media(error) => error.fmt(formatter),
            Self::InvalidProject(error) => formatter.write_str(error),
            Self::Rejected {
                message,
                revision: None,
            } => formatter.write_str(message),
            Self::Rejected {
                message,
                revision: Some(revision),
            } => write!(formatter, "{message}; shared revision is {revision}"),
        }
    }
}

impl RequestError {
    pub fn live_publisher_replaced(&self) -> bool {
        matches!(self, Self::Rpc(status) if status.code() == Code::AlreadyExists)
    }
}

impl std::error::Error for RequestError {}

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
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse().ok()),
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
        std::fs::read_to_string(&self.session_path).map_err(|_| {
            "Sign in to this project server in Settings or with shrimply project login".into()
        })
    }

    pub fn sign_in(address: &str, username: &str, password: &str) -> Result<String, String> {
        use std::io::Write as _;
        if username.trim().is_empty() || username.contains(':') || password.is_empty() {
            return Err("Enter a username without a colon and a password".into());
        }
        let (base, fallback) = Self::sign_in_endpoints(address)?;
        let client = Self::from_url(base)?;
        let (client, version) = match (fallback, client.version()) {
            (_, Ok(version)) => (client, version),
            (Some(base), Err(RequestError::Transport(error)))
                if error.is_connect()
                    && std::iter::successors(error.source(), |&cause| cause.source()).any(
                        |cause| {
                            cause.downcast_ref::<io::Error>().is_some_and(|error| {
                                matches!(
                                    error.kind(),
                                    io::ErrorKind::ConnectionRefused
                                        | io::ErrorKind::HostUnreachable
                                        | io::ErrorKind::NetworkUnreachable
                                )
                            })
                        },
                    ) =>
            {
                let http = Self::from_url(base)?;
                let version = http.version().map_err(|error| format!("Could not reach the project server on HTTP port {DEFAULT_HTTP_PORT}: {error}"))?;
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
        .map_err(|error| error.to_string())?;
        let mut login = rpc::project_sign_in_client::ProjectSignInClient::with_origin(
            client.control.clone(),
            client.origin.clone(),
        );
        let token = call(login.sign_in(request))
            .map_err(|error| error.to_string())?
            .token;
        if token.is_empty()
            || token.chars().any(char::is_whitespace)
            || header::HeaderValue::from_str(&token).is_err()
        {
            return Err("The project server returned an invalid session".into());
        }
        let path = client.session_path;
        let directory = path.parent().expect("project server session directory");
        std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let mut staged =
            tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
        staged
            .write_all(token.as_bytes())
            .map_err(|error| error.to_string())?;
        staged
            .persist(path)
            .map_err(|error| error.error.to_string())?;
        Ok(client.base.as_str().trim_end_matches('/').to_owned())
    }

    pub(crate) fn forget(base: &str) -> Result<(), String> {
        match std::fs::remove_file(Self::new(base)?.session_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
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
        let ip = address
            .strip_prefix('[')
            .and_then(|address| address.strip_suffix(']'))
            .unwrap_or(address)
            .parse::<IpAddr>();
        let host = match ip {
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
        let base = Url::parse(base).map_err(|error| error.to_string())?;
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
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| error.to_string())?;
        let session_path = shrimply_path_core::config_directory()
            .join("project-server-sessions")
            .join(shrimply_resource_pipeline::fingerprint::digest(
                base.as_str().trim_end_matches('/').as_bytes(),
            ));
        let origin: http::Uri = base
            .as_str()
            .trim_end_matches('/')
            .parse()
            .map_err(|error: http::uri::InvalidUri| error.to_string())?;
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
            .map_err(|error| error.to_string())?;
            endpoint = endpoint
                .tls_config_with_verifier(ClientTlsConfig::new(), Arc::new(verifier))
                .map_err(|error| error.to_string())?;
        }
        let _runtime = shrimply_rpc::client_runtime()
            .map_err(|error| error.to_string())?
            .enter();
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
        let channel = if bulk { &self.bulk } else { &self.control };
        RpcClient::with_origin(channel.clone(), self.origin.clone())
            .max_decoding_message_size(MAX_RPC_BYTES)
            .max_encoding_message_size(MAX_RPC_BYTES)
    }

    fn request<T>(&self, message: T) -> Result<Request<T>, RequestError> {
        let token = self.session_token().map_err(rejected)?;
        authorized(message, format!("Bearer {token}"))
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
        let request = self.request(rpc::CreateRequest {
            project: id.to_string(),
            document: encode_payload(&project)?,
        })?;
        decode_document(call(self.rpc(false).create(request))?)
    }

    pub fn list_projects(&self) -> Result<(Vec<ProjectSummary>, Option<String>), RequestError> {
        let reply = call(self.rpc(false).catalog(self.request(rpc::Empty {})?))?;
        let projects = reply
            .projects
            .into_iter()
            .map(|project| {
                Ok(ProjectSummary {
                    id: Uuid::parse_str(&project.project)
                        .map_err(|error| RequestError::InvalidProject(error.to_string()))?,
                    name: project.name,
                    opened_at: project.opened_at,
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
        self.client
            .get(url)
            .timeout(Duration::from_secs(3))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::json)
            .map_err(RequestError::Transport)
    }

    pub fn storage_info(&self) -> Result<Option<rpc::StorageInfoReply>, RequestError> {
        let result = call(self.rpc(false).storage_info(self.request(rpc::Empty {})?));
        match result {
            Err(RequestError::Rpc(status)) if status.code() == Code::Unimplemented => Ok(None),
            result => result.map(Some),
        }
    }

    pub fn maintenance_plan(&self) -> Result<maintenance::Plan, RequestError> {
        let mut rpc =
            maintenance::project_maintenance_client::ProjectMaintenanceClient::with_origin(
                self.control.clone(),
                self.origin.clone(),
            );
        call(rpc.available(self.request(maintenance::Empty {})?))
    }

    pub fn apply_maintenance(&self, plan: maintenance::Plan) -> Result<(), String> {
        let mut rpc =
            maintenance::project_maintenance_client::ProjectMaintenanceClient::with_origin(
                self.control.clone(),
                self.origin.clone(),
            );
        call(
            rpc.apply(
                self.request(plan.clone())
                    .map_err(|error| error.to_string())?,
            ),
        )
        .map_err(|error| error.to_string())?;
        let deadline = std::time::Instant::now() + Duration::from_secs(50);
        while std::time::Instant::now() < deadline {
            if self.version().is_ok_and(|version| {
                version.protocol == plan.protocol
                    && version.version.as_deref() == Some(plan.version.as_str())
                    && version.git_hash.as_deref() == Some(plan.revision.as_str())
            }) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        Err("The project server did not return with the expected build.".into())
    }

    pub fn get(&self, id: Uuid) -> Result<ProjectVersion, RequestError> {
        let request = self.request(rpc::ProjectId {
            project: id.to_string(),
        })?;
        decode_document(call(self.rpc(false).get(request))?)
    }

    pub fn waveform(&self, id: Uuid, key: &str) -> Result<Option<Vec<u8>>, RequestError> {
        let request = self.request(rpc::WaveformKey {
            project: id.to_string(),
            key: key.into(),
        })?;
        match call_raw(self.rpc(true).get_waveform(request)) {
            Ok(peaks) => Ok(Some(peaks.bins)),
            Err(error) if error.code() == tonic::Code::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn put_waveform(&self, id: Uuid, key: &str, bins: Vec<u8>) -> Result<(), RequestError> {
        let request = self.request(rpc::WaveformUpload {
            key: Some(rpc::WaveformKey {
                project: id.to_string(),
                key: key.into(),
            }),
            bins,
        })?;
        call(self.rpc(true).put_waveform(request)).map(|_| ())
    }

    pub fn delete(&self, id: Uuid) -> Result<(), RequestError> {
        let request = self.request(rpc::ProjectId {
            project: id.to_string(),
        })?;
        call(self.rpc(false).delete(request)).map(|_| ())
    }

    pub(super) fn publish(
        &self,
        id: Uuid,
        request: &PublishRequest<&Project>,
    ) -> Result<ProjectVersionReceipt, RequestError> {
        let request = self.request(rpc::PublishRequest {
            project: id.to_string(),
            operation: request.operation_id.to_string(),
            operation_digest: request.operation_digest.clone(),
            base_revision: request.base_revision,
            document: encode_payload(request.project)?,
            media: request.media.clone(),
            label: request.label.clone(),
            protocol: crate::SERVER_PROTOCOL,
        })?;
        call(self.rpc(false).publish(request))
    }

    pub fn revisions(
        &self,
        id: Uuid,
        before: Option<u64>,
        limit: u32,
    ) -> Result<rpc::RevisionList, RequestError> {
        let request = self.request(rpc::RevisionListRequest {
            project: id.to_string(),
            before,
            limit,
        })?;
        call(self.rpc(false).list_revisions(request))
    }

    pub fn revision(&self, id: Uuid, revision: u64) -> Result<ProjectVersion, RequestError> {
        let request = self.request(rpc::RevisionId {
            project: id.to_string(),
            revision,
        })?;
        decode_document(call(self.rpc(false).get_revision(request))?)
    }

    pub fn name_revision(
        &self,
        id: Uuid,
        revision: u64,
        name: String,
    ) -> Result<rpc::RevisionInfo, RequestError> {
        let request = self.request(rpc::RevisionName {
            version: Some(rpc::RevisionId {
                project: id.to_string(),
                revision,
            }),
            name,
        })?;
        call(self.rpc(false).name_revision(request))
    }

    pub(super) fn restore_revision(
        &self,
        id: Uuid,
        revision: u64,
        expected_head: u64,
        operation: Uuid,
    ) -> Result<u64, RequestError> {
        let request = self.request(rpc::RevisionRestore {
            version: Some(rpc::RevisionId {
                project: id.to_string(),
                revision,
            }),
            expected_head,
            operation: operation.to_string(),
        })?;
        call(self.rpc(false).restore_revision(request)).map(|receipt| receipt.revision)
    }

    pub(super) fn receipt(
        &self,
        id: Uuid,
        operation: Uuid,
    ) -> Result<Option<ProjectVersionReceipt>, RequestError> {
        let request = self.request(rpc::Operation {
            project: id.to_string(),
            operation: operation.to_string(),
        })?;
        match call_raw(self.rpc(false).operation_receipt(request)) {
            Ok(reply) => Ok(Some(reply)),
            Err(status) if status.code() == Code::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn sync(&self, id: Uuid, request: &SyncRequest) -> Result<SyncResponse, RequestError> {
        let request = self.request(project_value(id, request)?)?;
        let reply = call(self.rpc(false).sync(request))?;
        let reply: shrimply_project_protocol::SyncResponse<Document, crate::Presence> =
            decode_payload(&reply.msgpack)?;
        Ok(SyncResponse {
            version: reply.version.map(decode_version).transpose()?,
            participants: reply.participants,
            server_version: reply.server_version,
            mesh_devices: reply.mesh_devices,
            active_live_sessions: reply.active_live_sessions,
            live_recordings: reply.live_recordings,
            live_playback: reply.live_playback,
        })
    }

    pub fn register_mesh_node(&self, id: Uuid, node: &MeshHostDevices) -> Result<(), RequestError> {
        let request = self.request(project_value(id, node)?)?;
        call(self.rpc(false).register_node(request)).map(|_| ())
    }

    pub fn unregister_mesh_node(&self, id: Uuid, host_id: &str) -> Result<(), RequestError> {
        let request = self.request(rpc::Node {
            project: id.to_string(),
            host: host_id.into(),
        })?;
        call(self.rpc(false).unregister_node(request)).map(|_| ())
    }

    pub fn announce_live_session(
        &self,
        id: Uuid,
        publisher: Uuid,
        summary: &LiveSessionSummary,
    ) -> Result<LiveControlState, RequestError> {
        let request = self.request(rpc::LiveAnnouncement {
            live: Some(live_id(id, summary.item_id, Some(publisher))),
            msgpack: encode_payload(summary)?,
        })?;
        call(self.rpc(false).announce_live(request))
    }

    pub fn close_live_session(
        &self,
        id: Uuid,
        item_id: Uuid,
        publisher: Uuid,
    ) -> Result<(), RequestError> {
        let request = self.request(live_id(id, item_id, Some(publisher)))?;
        call(self.rpc(false).close_live(request)).map(|_| ())
    }

    pub fn watch_live_control(
        &self,
        id: Uuid,
        item_id: Uuid,
        publisher: Uuid,
    ) -> Result<LiveStream<LiveControlState>, RequestError> {
        let request = self.request(live_id(id, item_id, Some(publisher)))?;
        call(self.rpc(false).watch_live_control(request)).map(LiveStream)
    }

    pub fn request_remote_screen_pick(&self, id: Uuid, item_id: Uuid) -> Result<(), RequestError> {
        let request = self.request(live_id(id, item_id, None))?;
        call(self.rpc(false).pick_screen(request)).map(|_| ())
    }

    pub fn start_coordinated_recording(
        &self,
        id: Uuid,
        state: &LiveRecordingSessionState,
    ) -> Result<LiveRecordingSessionState, RequestError> {
        let request = self.request(project_value(id, state)?)?;
        let mut client = self.rpc(false);
        let reply = if state.manual {
            call(client.start_manual_clip_recording(request))?
        } else {
            call(client.start_clip_recording(request))?
        };
        decode_payload(&reply.msgpack)
    }

    pub fn stop_coordinated_recording(
        &self,
        id: Uuid,
        recording_id: Uuid,
        finalized: bool,
    ) -> Result<(), RequestError> {
        let request = self.request(rpc::RecordingId {
            project: id.to_string(),
            recording_id: recording_id.to_string(),
            finalized,
        })?;
        call(self.rpc(false).stop_clip_recording(request)).map(|_| ())
    }

    pub fn open_live_stream(
        &self,
        id: Uuid,
        item_id: Uuid,
    ) -> Result<LiveStream<LiveFrame>, RequestError> {
        let request = self.request(live_id(id, item_id, None))?;
        call(self.rpc(false).subscribe_live(request)).map(LiveStream)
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
        shrimply_rpc::client_runtime()
            .map_err(RequestError::Media)?
            .block_on(self.rpc(false).publish_live(request))
            .map(|_| ())
            .map_err(Into::into)
    }

    pub fn media_blob(&self, id: Uuid, digest: &str) -> Result<MediaBlob, RequestError> {
        let request = self.request(blob_id(id, digest)?)?;
        let blob = call(self.rpc(true).stat_blob(request))?;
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
    pub fn open_media(
        &self,
        id: Uuid,
        blob: MediaBlob,
        cache: MediaCache,
    ) -> Result<MediaReader, RequestError> {
        MediaReader::new(self.clone(), self.base.as_str(), id, blob, cache)
    }

    pub(super) fn blob_metadata(&self, id: Uuid, digest: &str) -> Result<Vec<u8>, RequestError> {
        let request = self.request(blob_id(id, digest)?)?;
        call(self.rpc(false).blob_metadata(request)).map(|metadata| metadata.msgpack)
    }

    pub(super) fn resolve_http_asset(
        &self,
        id: Uuid,
        url: &str,
        lease: &str,
    ) -> Result<rpc::HttpAsset, RequestError> {
        let request = self.request(rpc::HttpAssetRequest {
            project: id.to_string(),
            url: url.to_owned(),
            lease: lease.to_owned(),
        })?;
        call(self.rpc(false).resolve_http_asset(request))
    }

    pub(super) fn finish_http_asset(
        &self,
        id: Uuid,
        url: &str,
        lease: &str,
        digest: Option<String>,
    ) -> Result<rpc::HttpAsset, RequestError> {
        let request = self.request(rpc::HttpAssetCapture {
            project: id.to_string(),
            url: url.to_owned(),
            lease: lease.to_owned(),
            digest,
        })?;
        call(self.rpc(false).finish_http_asset(request))
    }

    pub(super) fn http_assets(&self, id: Uuid) -> Result<Vec<rpc::HttpAsset>, RequestError> {
        let request = self.request(rpc::ProjectId {
            project: id.to_string(),
        })?;
        call(self.rpc(false).list_http_assets(request)).map(|response| response.assets)
    }
    pub fn upload_file(&self, id: Uuid, path: &Path) -> Result<MediaBlob, RequestError> {
        self.upload_named_file(
            id,
            path,
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned()),
        )
    }

    pub(super) fn upload_named_file(
        &self,
        id: Uuid,
        path: &Path,
        filename: Option<String>,
    ) -> Result<MediaBlob, RequestError> {
        let mut file = File::open(path).map_err(RequestError::Media)?;
        let mut hash = Writer::default();
        let length = io::copy(&mut file, &mut hash).map_err(RequestError::Media)?;
        let blob = MediaBlob {
            digest: hash.finish(),
            length,
        };
        self.upload_blob(id, path, &blob, filename)?;
        Ok(blob)
    }

    pub(crate) fn upload_blob(
        &self,
        id: Uuid,
        path: &Path,
        blob: &MediaBlob,
        filename: Option<String>,
    ) -> Result<(), RequestError> {
        use rpc::blob_upload::Packet;

        let blob_id = blob_id(id, &blob.digest)?;
        let mut progress = call(
            self.rpc(true)
                .upload_progress(self.request(blob_id.clone())?),
        )?;
        let runtime = shrimply_rpc::client_runtime().map_err(RequestError::Media)?;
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
            progress = runtime.block_on(async {
                let mut file = tokio::fs::File::open(path)
                    .await
                    .map_err(RequestError::Media)?;
                file.seek(SeekFrom::Start(offset))
                    .await
                    .map_err(RequestError::Media)?;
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
                        let chunk = rpc::BlobUpload {
                            packet: Some(Packet::Chunk(rpc::Chunk { data: data.into() })),
                        };
                        Some((chunk, (file, remaining - count as u64)))
                    }
                });
                let request = self.request(stream::iter([start]).chain(chunks))?;
                let result = client.upload_blob(request).await;
                if let Some(error) = read_error.lock().expect("media read error").take() {
                    return Err(RequestError::Media(error));
                }
                result.map(Response::into_inner).map_err(Into::into)
            })?;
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

    pub fn read_range(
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
        let request = self.request(rpc::BlobRange {
            blob: Some(blob_id(id, &blob.digest)?),
            offset,
            length: length as u64,
            total: blob.length,
            original_filename: None,
        })?;
        let mut client = self.rpc(true);
        let runtime = shrimply_rpc::client_runtime().map_err(RequestError::Media)?;
        runtime.block_on(async {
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
                .map_err(|_| {
                    RequestError::from(Status::deadline_exceeded("media range timed out"))
                })?
        })
    }
}

pub struct LiveStream<T>(Streaming<T>);

impl<T> LiveStream<T> {
    // A timeout lets the worker check cancellation without reopening the stream.
    pub fn next(&mut self, wait: Duration) -> Result<Option<T>, RequestError> {
        let runtime = shrimply_rpc::client_runtime().map_err(RequestError::Media)?;
        match runtime.block_on(async { tokio::time::timeout(wait, self.0.message()).await }) {
            Err(_) => Ok(None),
            Ok(Ok(Some(message))) => Ok(Some(message)),
            Ok(Ok(None)) => Err(Status::unavailable("project server closed the stream").into()),
            Ok(Err(error)) => Err(error.into()),
        }
    }
}

fn call_raw<T>(future: impl Future<Output = Result<Response<T>, Status>>) -> Result<T, Status> {
    let runtime =
        shrimply_rpc::client_runtime().map_err(|error| Status::unavailable(error.to_string()))?;
    runtime.block_on(async {
        tokio::time::timeout(REQUEST_TIMEOUT, future)
            .await
            .map_err(|_| Status::deadline_exceeded("project server request timed out"))?
            .map(Response::into_inner)
    })
}

fn call<T>(future: impl Future<Output = Result<Response<T>, Status>>) -> Result<T, RequestError> {
    call_raw(future).map_err(Into::into)
}

fn authorized<T>(message: T, credentials: String) -> Result<Request<T>, RequestError> {
    let mut authorization: tonic::metadata::MetadataValue<_> = credentials
        .parse()
        .map_err(|_| rejected("Invalid project server credentials"))?;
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
    encode(value).map_err(|error| RequestError::InvalidProject(error.to_string()))
}

fn decode_payload<T: DeserializeOwned>(data: &[u8]) -> Result<T, RequestError> {
    decode(data).map_err(|error| RequestError::InvalidProject(error.to_string()))
}

fn decode_document(value: rpc::Document) -> Result<ProjectVersion, RequestError> {
    decode_version(shrimply_project_protocol::ProjectVersion {
        revision: value.revision,
        project: Arc::new(decode_payload(&value.document)?),
    })
}

fn decode_version(
    version: shrimply_project_protocol::ProjectVersion<Document>,
) -> Result<ProjectVersion, RequestError> {
    let document = Arc::unwrap_or_clone(version.project);
    let project = if let Some(legacy) = document.get(LEGACY_CHECKPOINT_FIELD) {
        let Value::String(legacy) = legacy else {
            return Err(RequestError::InvalidProject(
                "invalid legacy project checkpoint".into(),
            ));
        };
        let bytes = STANDARD
            .decode(legacy)
            .map_err(|error| RequestError::InvalidProject(error.to_string()))?;
        decode_shrimp(&bytes).map_err(RequestError::InvalidProject)?
    } else {
        decode_shared_document(document).map_err(RequestError::InvalidProject)?
    };
    project.validate().map_err(RequestError::InvalidProject)?;
    Ok(ProjectVersion {
        revision: version.revision,
        project: std::sync::Arc::new(project),
    })
}

fn rejected(message: impl Into<String>) -> RequestError {
    RequestError::Rejected {
        message: message.into(),
        revision: None,
    }
}

fn invalid_media(message: &'static str) -> RequestError {
    RequestError::Media(io::Error::new(io::ErrorKind::InvalidData, message))
}
