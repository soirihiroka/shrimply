use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap};
use serde::{Deserialize, Serialize, de::DeserializeOwned, ser::SerializeStruct};
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::time::Duration;

mod managed;
pub mod ocr;
pub mod pneuma;

pub use managed::{CancellationToken, ManagedJobGuard, queued_status};

/// Reserve space for text and MessagePack metadata in a 65 MiB request.
pub const MAXIMUM_AUDIO_INPUT_BYTES: usize = 64 * 1024 * 1024;
pub const MAXIMUM_COMPUTE_EVENT_BYTES: usize = 256 * 1024 * 1024;

pub const MESSAGE_PACK: &str = "application/msgpack";
pub const MESSAGE_PACK_STREAM: &str = "application/x-msgpack-stream";
const PROTOCOL_MAJOR: u32 = 4;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const COMPUTE_STREAM_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(5);
const COMPUTE_STREAM_ALLOWED_MISSED_KEEPALIVES: u32 = 2;
pub const COMPUTE_STREAM_READ_TIMEOUT: Duration =
    COMPUTE_STREAM_KEEPALIVE_INTERVAL.saturating_mul(COMPUTE_STREAM_ALLOWED_MISSED_KEEPALIVES + 1);
const STREAM_HEADER_BYTES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const SAM2_CONTENT: &str = "application/x-shrimply-sam2-analysis";
const SAM2_ARCHIVE_MAGIC: &[u8; 8] = b"SHRMSA01";
#[cfg(not(target_arch = "wasm32"))]
const TRACKING_3D_CONTENT: &str = "application/x-shrimply-3dtracking-analysis";
const TRACKING_3D_ARCHIVE_MAGIC: &[u8; 8] = b"SHRM3D01";

#[derive(Deserialize)]
pub struct ServerStatus {
    pub protocol: Protocol,
    pub server: Server,
    pub status: String,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub installed_capabilities: Option<Vec<String>>,
    pub torch: Torch,
    pub compute: ComputeStatus,
}

#[derive(Deserialize)]
pub struct ComputeStatus {
    pub queued_jobs: usize,
    pub active_jobs: usize,
    pub reserved_ram_bytes: u64,
    pub reserved_vram_bytes: u64,
    pub workers: Vec<ComputeWorkerStatus>,
}

#[derive(Deserialize)]
pub struct ComputeWorkerStatus {
    pub service: String,
    pub model: String,
    pub configuration: std::collections::BTreeMap<String, String>,
    pub state: String,
    pub copies: usize,
}

#[derive(Deserialize)]
pub struct Protocol {
    pub major: u32,
    pub minor: u32,
}

#[derive(Deserialize)]
pub struct Server {
    pub version: String,
    #[serde(default)]
    pub git_hash: String,
    #[serde(default)]
    pub git_short_hash: String,
}

#[derive(Deserialize)]
pub struct Torch {
    pub version: String,
    pub cuda_runtime: Option<String>,
    pub cuda_available: bool,
    pub devices: Vec<Device>,
    pub selected_device: String,
}

#[derive(Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub total_memory_bytes: Option<u64>,
}

#[derive(Deserialize)]
pub struct Transcription {
    pub segments: Vec<TranscriptionSegment>,
}

#[derive(Deserialize)]
pub struct TranscriptionSegment {
    pub start_frame: u64,
    pub end_frame: u64,
    pub text: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AudioUpload {
    Pcm {
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
        sample_rate: u32,
        channels: u8,
    },
    Encoded {
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
}

#[derive(Serialize)]
struct TranscriptionRequest<'a> {
    model: &'a str,
    audio: &'a AudioUpload,
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ServerError,
}

#[derive(Deserialize)]
struct ServerError {
    message: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TranscriptionEvent {
    Queued { position: usize },
    Progress { message: String },
    Result { result: Transcription },
    Error { message: String },
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sam2Model {
    #[serde(rename = "facebook/sam2.1-hiera-tiny")]
    Tiny,
    #[serde(rename = "facebook/sam2.1-hiera-small")]
    Small,
    #[serde(rename = "facebook/sam2.1-hiera-base-plus")]
    BasePlus,
    #[serde(rename = "facebook/sam2.1-hiera-large")]
    Large,
}

pub struct Sam2Point {
    pub position: panko::Vec2,
    pub label: u8,
}

impl Serialize for Sam2Point {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut point = serializer.serialize_struct("Sam2Point", 3)?;
        point.serialize_field("x", &self.position.x)?;
        point.serialize_field("y", &self.position.y)?;
        point.serialize_field("label", &self.label)?;
        point.end()
    }
}

#[derive(Serialize)]
pub struct Sam2Box {
    pub minimum: panko::Vec2,
    pub maximum: panko::Vec2,
}

#[derive(Serialize)]
pub struct Sam2AnalysisRequest {
    version: u8,
    pub model: Sam2Model,
    pub frame_count: u64,
    pub seed_frame: u64,
    pub points: Vec<Sam2Point>,
    #[serde(rename = "box")]
    pub box_prompt: Option<Sam2Box>,
}

impl Sam2AnalysisRequest {
    pub fn new(
        model: Sam2Model,
        frame_count: u64,
        seed_frame: u64,
        points: Vec<Sam2Point>,
        box_prompt: Option<Sam2Box>,
    ) -> Self {
        Self {
            version: 1,
            model,
            frame_count,
            seed_frame,
            points,
            box_prompt,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Sam2Event {
    Queued {
        position: usize,
    },
    Progress {
        message: String,
        completed_frames: u64,
        total_frames: u64,
    },
    Mask {
        frame_index: u64,
        #[serde(with = "serde_bytes")]
        mask: Vec<u8>,
    },
    Result {
        completed_frames: u64,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Serialize)]
pub struct Tracking3dAnalysisRequest {
    version: u8,
    pub model: String,
    pub frame_count: u64,
    pub quality: Option<String>,
    pub camera_model: Option<String>,
}

impl Tracking3dAnalysisRequest {
    pub fn new(
        model: String,
        frame_count: u64,
        quality: Option<String>,
        camera_model: Option<String>,
    ) -> Self {
        Self {
            version: 1,
            model,
            frame_count,
            quality,
            camera_model,
        }
    }
}

#[derive(Deserialize)]
pub struct Tracking3dCamera {
    pub frame_index: u64,
    #[serde(flatten)]
    pub pose: panko_geometry::CameraPose,
    pub projection: String,
    pub image_width: u32,
    pub image_height: u32,
    pub focal_y: Option<f64>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Tracking3dEvent {
    Queued {
        position: usize,
    },
    Progress {
        message: String,
        completed_frames: u64,
        total_frames: u64,
    },
    Camera(Tracking3dCamera),
    Result {
        camera_count: u64,
    },
    Error {
        code: String,
        message: String,
    },
}

pub fn http_client() -> reqwest::Client {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
            reqwest::Client::builder()
                .connect_timeout(REQUEST_TIMEOUT)
                .read_timeout(COMPUTE_STREAM_READ_TIMEOUT)
                .build()
                .expect("HTTP client")
        });
        CLIENT.clone()
    }
    #[cfg(target_arch = "wasm32")]
    reqwest::Client::new()
}

pub async fn read_limited(
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))] mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|len| len > max_bytes as u64)
    {
        return Err("HTTP response exceeded size limit".into());
    }
    let mut bytes = Vec::new();
    #[cfg(not(target_arch = "wasm32"))]
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("could not read HTTP response: {e}"))?
    {
        if bytes.len().saturating_add(chunk.len()) > max_bytes {
            return Err("HTTP response exceeded size limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let data = response
            .bytes()
            .await
            .map_err(|e| format!("could not read HTTP response: {e}"))?;
        if data.len() > max_bytes {
            return Err("HTTP response exceeded size limit".into());
        }
        bytes.extend_from_slice(&data);
    }
    Ok(bytes)
}

pub fn endpoint(server_url: &str, path: &str) -> Result<String, String> {
    let server_url = server_url.trim().trim_end_matches('/');
    if server_url.is_empty() {
        return Err("Server URL is empty".to_string());
    }
    Ok(format!("{server_url}{path}"))
}

pub fn content_type(headers: &HeaderMap) -> &str {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

pub fn server_error(status: reqwest::StatusCode, body: &[u8]) -> String {
    let message = rmp_serde::from_slice::<ErrorEnvelope>(body)
        .map(|error| error.error.message)
        .unwrap_or_else(|_| status.to_string());
    format!("Server returned {status}: {message}")
}

pub async fn get_msgpack<T: DeserializeOwned>(server_url: &str, path: &str) -> Result<T, String> {
    let url = endpoint(server_url, path)?;
    request_msgpack(
        http_client()
            .get(&url)
            .timeout(REQUEST_TIMEOUT)
            .header(ACCEPT, MESSAGE_PACK),
    )
    .await
}

pub async fn stream(
    server_url: &str,
    path: &str,
    content_type: &str,
    body: impl Into<reqwest::Body>,
    timeout: Option<Duration>,
    cancellation: &CancellationToken,
    max_event_bytes: usize,
) -> Result<(EventStream, ManagedJobGuard), String> {
    let url = endpoint(server_url, path)?;
    let req = http_client()
        .post(&url)
        .header(ACCEPT, MESSAGE_PACK_STREAM)
        .header(CONTENT_TYPE, content_type)
        .body(body);
    let req = match timeout {
        Some(t) => req.timeout(t),
        None => req,
    };
    EventStream::open(req, cancellation, max_event_bytes).await
}

pub async fn stream_msgpack<B: Serialize>(
    server_url: &str,
    path: &str,
    body: &B,
    cancellation: &CancellationToken,
    max_event_bytes: usize,
) -> Result<(EventStream, ManagedJobGuard), String> {
    let payload = rmp_serde::to_vec_named(body)
        .map_err(|error| format!("Could not encode compute request: {error}"))?;
    stream(
        server_url,
        path,
        MESSAGE_PACK,
        payload,
        None,
        cancellation,
        max_event_bytes,
    )
    .await
}

pub async fn request_msgpack<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T, String> {
    let response = request
        .send()
        .await
        .map_err(|error| error.without_url().to_string())?;
    let status = response.status();
    let ct = content_type(response.headers()).to_string();
    let body = response
        .bytes()
        .await
        .map_err(|error| error.without_url().to_string())?;
    if !status.is_success() {
        return Err(server_error(status, &body));
    }
    if !ct.starts_with(MESSAGE_PACK) {
        return Err(format!("Server returned {ct:?}, expected {MESSAGE_PACK}"));
    }
    rmp_serde::from_slice(&body).map_err(|error| format!("Invalid server response: {error}"))
}

pub struct EventStream {
    #[cfg(not(target_arch = "wasm32"))]
    response: reqwest::Response,
    buffered: Vec<u8>,
    max_event_bytes: usize,
}

impl EventStream {
    pub async fn open(
        request: reqwest::RequestBuilder,
        cancellation: &CancellationToken,
        max_event_bytes: usize,
    ) -> Result<(Self, ManagedJobGuard), String> {
        let (request, guard) = cancellation.manage(request)?;
        let response = cancellation
            .until_cancelled(async {
                request
                    .send()
                    .await
                    .map_err(|error| format!("Compute server connection failed: {error}"))
            })
            .await?;
        let status = response.status();
        let ct = content_type(response.headers()).to_string();
        if !status.is_success() {
            let body = response
                .bytes()
                .await
                .map_err(|error| error.without_url().to_string())?;
            return Err(server_error(status, &body));
        }
        if !ct.starts_with(MESSAGE_PACK_STREAM) {
            return Err(format!(
                "Server returned {ct:?}, expected {MESSAGE_PACK_STREAM}"
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let stream = Self {
            response,
            buffered: Vec::new(),
            max_event_bytes,
        };
        #[cfg(target_arch = "wasm32")]
        let stream = Self {
            buffered: cancellation
                .until_cancelled(async {
                    response
                        .bytes()
                        .await
                        .map(|b| b.to_vec())
                        .map_err(|error| error.without_url().to_string())
                })
                .await?,
            max_event_bytes,
        };
        Ok((stream, guard))
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn fill(
        &mut self,
        needed: usize,
        cancellation: &CancellationToken,
    ) -> Result<(), String> {
        while self.buffered.len() < needed {
            let chunk = cancellation
                .until_cancelled(async {
                    self.response
                        .chunk()
                        .await
                        .map_err(|error| format!("Compute server connection failed: {error}"))?
                        .ok_or_else(|| {
                            "Compute server connection failed: response ended early".to_string()
                        })
                })
                .await?;
            self.buffered.extend_from_slice(&chunk);
        }
        Ok(())
    }

    pub async fn next<E: DeserializeOwned>(
        &mut self,
        #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
        cancellation: &CancellationToken,
    ) -> Result<E, String> {
        #[cfg(not(target_arch = "wasm32"))]
        self.fill(STREAM_HEADER_BYTES, cancellation).await?;
        if self.buffered.len() < STREAM_HEADER_BYTES {
            return Err("Compute server connection failed: response ended early".into());
        }
        let length = usize::try_from(u64::from_le_bytes(
            self.buffered[..STREAM_HEADER_BYTES]
                .try_into()
                .expect("event header is complete"),
        ))
        .ok()
        .filter(|&len| len <= self.max_event_bytes)
        .ok_or("Compute server event is too large")?;
        let total = STREAM_HEADER_BYTES
            .checked_add(length)
            .ok_or("Compute server event is too large")?;
        #[cfg(not(target_arch = "wasm32"))]
        self.fill(total, cancellation).await?;
        if self.buffered.len() < total {
            return Err("Compute server connection failed: response ended early".into());
        }
        let event = rmp_serde::from_slice(&self.buffered[STREAM_HEADER_BYTES..total])
            .map_err(|error| format!("Invalid server event: {error}"))?;
        self.buffered.drain(..total);
        Ok(event)
    }
}

pub async fn server_status(server_url: &str) -> Result<ServerStatus, String> {
    let url = endpoint(server_url, "/")?;
    tracing::info!(endpoint = %url, "Requesting server status");
    let status: ServerStatus = get_msgpack(server_url, "/").await?;
    validate_protocol(status)
}

pub async fn set_compute_device(server_url: &str, device: &str) -> Result<ServerStatus, String> {
    let url = endpoint(server_url, "/compute/device")?;
    tracing::info!(endpoint = %url, %device, "Selecting compute device");
    let status: ServerStatus = request_msgpack(
        http_client()
            .put(&url)
            .timeout(REQUEST_TIMEOUT)
            .query(&[("device", device)])
            .header(ACCEPT, MESSAGE_PACK),
    )
    .await?;
    validate_protocol(status)
}

fn validate_protocol(status: ServerStatus) -> Result<ServerStatus, String> {
    if status.protocol.major != PROTOCOL_MAJOR {
        return Err(format!(
            "Unsupported protocol {}.{}",
            status.protocol.major, status.protocol.minor
        ));
    }
    Ok(status)
}

pub fn write_tracking_3d_archive_header(
    output: &mut impl Write,
    request: &Tracking3dAnalysisRequest,
) -> Result<(), String> {
    let header = rmp_serde::to_vec_named(request)
        .map_err(|error| format!("Could not encode 3D tracking request: {error}"))?;
    output
        .write_all(TRACKING_3D_ARCHIVE_MAGIC)
        .and_then(|()| output.write_all(&(header.len() as u64).to_le_bytes()))
        .and_then(|()| output.write_all(&header))
        .map_err(|error| format!("Could not write 3D tracking archive: {error}"))
}

pub fn write_tracking_3d_archive_frame(
    output: &mut impl Write,
    frame_index: u64,
    jpeg: &[u8],
) -> Result<(), String> {
    output
        .write_all(&frame_index.to_le_bytes())
        .and_then(|()| output.write_all(&(jpeg.len() as u64).to_le_bytes()))
        .and_then(|()| output.write_all(jpeg))
        .map_err(|error| format!("Could not write 3D tracking frame: {error}"))
}

pub fn write_sam2_archive_header(
    output: &mut impl Write,
    request: &Sam2AnalysisRequest,
) -> Result<(), String> {
    let header = rmp_serde::to_vec_named(request)
        .map_err(|error| format!("Could not encode SAM2 request: {error}"))?;
    output
        .write_all(SAM2_ARCHIVE_MAGIC)
        .and_then(|()| output.write_all(&(header.len() as u64).to_le_bytes()))
        .and_then(|()| output.write_all(&header))
        .map_err(|error| format!("Could not write SAM2 proxy archive: {error}"))
}

pub fn write_sam2_archive_frame(output: &mut impl Write, jpeg: &[u8]) -> Result<(), String> {
    output
        .write_all(&(jpeg.len() as u64).to_le_bytes())
        .and_then(|()| output.write_all(jpeg))
        .map_err(|error| format!("Could not write SAM2 proxy frame: {error}"))
}

#[cfg(not(target_arch = "wasm32"))]
async fn open_archive_stream(
    server_url: &str,
    path: &str,
    content_type_header: &str,
    archive: &Path,
    cancellation: &CancellationToken,
) -> Result<(EventStream, ManagedJobGuard), String> {
    let url = endpoint(server_url, path)?;
    let file = tokio::fs::File::open(archive)
        .await
        .map_err(|error| format!("Open archive {}: {error}", archive.display()))?;
    let length = file
        .metadata()
        .await
        .map_err(|error| format!("Inspect archive {}: {error}", archive.display()))?
        .len();
    tracing::info!(endpoint = %url, job_id = %cancellation.job_id(), archive = %archive.display(), body_bytes = length, "Sending compute archive request");
    let request = http_client()
        .post(&url)
        .header(ACCEPT, MESSAGE_PACK_STREAM)
        .header(CONTENT_TYPE, content_type_header)
        .header(reqwest::header::CONTENT_LENGTH, length)
        .body(reqwest::Body::from(file));
    EventStream::open(request, cancellation, MAXIMUM_COMPUTE_EVENT_BYTES).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn analyze_tracking_3d(
    server_url: &str,
    cancellation: &CancellationToken,
    archive: &Path,
    mut on_event: impl FnMut(Tracking3dEvent) -> bool,
) -> Result<(), String> {
    let (mut stream, _job) = open_archive_stream(
        server_url,
        "/3dtracking/analyses",
        TRACKING_3D_CONTENT,
        archive,
        cancellation,
    )
    .await?;
    loop {
        let event = stream.next::<Tracking3dEvent>(cancellation).await?;
        let done = matches!(
            &event,
            Tracking3dEvent::Result { .. } | Tracking3dEvent::Error { .. }
        );
        if !on_event(event) || done {
            if !done {
                cancellation.cancel();
            }
            return Ok(());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn analyze_sam2(
    server_url: &str,
    cancellation: &CancellationToken,
    archive: &Path,
    mut on_event: impl FnMut(Sam2Event) -> bool,
) -> Result<(), String> {
    let (mut stream, _job) = open_archive_stream(
        server_url,
        "/sam2/analyses",
        SAM2_CONTENT,
        archive,
        cancellation,
    )
    .await?;
    loop {
        let event = stream.next::<Sam2Event>(cancellation).await?;
        let done = matches!(&event, Sam2Event::Result { .. });
        if !on_event(event) || done {
            if !done {
                cancellation.cancel();
            }
            return Ok(());
        }
    }
}

pub async fn transcribe(
    server_url: &str,
    cancellation: &CancellationToken,
    model: &str,
    audio: &AudioUpload,
    mut on_progress: impl FnMut(&str),
) -> Result<Transcription, String> {
    let (mut stream, _job) = stream_msgpack(
        server_url,
        "/transcriptions",
        &TranscriptionRequest { model, audio },
        cancellation,
        MAXIMUM_COMPUTE_EVENT_BYTES,
    )
    .await?;
    loop {
        match stream.next::<TranscriptionEvent>(cancellation).await? {
            TranscriptionEvent::Queued { position } => on_progress(&queued_status(position)),
            TranscriptionEvent::Progress { message } => on_progress(&message),
            TranscriptionEvent::Result { result } => {
                if cancellation.is_cancelled() {
                    return Err("Transcription cancelled".to_string());
                }
                return Ok(result);
            }
            TranscriptionEvent::Error { message } => return Err(message),
        }
    }
}

pub const COMPUTE_PROVIDER_PREFIX: &str = "compute|";
pub const GOOGLE_AI_PROVIDER_PREFIX: &str = "google_ai|";
pub const CLOUD_DOWNLOAD_ICON: &str = "cloud-symbolic";

impl ServerStatus {
    pub fn is_capability_installed(&self, prefix: &str, id: &str) -> bool {
        self.installed_capabilities
            .as_ref()
            .is_none_or(|caps| caps.iter().any(|cap| cap.strip_prefix(prefix) == Some(id)))
    }
}

pub fn server_display_name(server_url: &str) -> &str {
    let trimmed = server_url.trim().trim_end_matches('/');
    trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed)
}

pub fn qualified_compute_model(server_url: &str, model_id: &str) -> String {
    format!("{COMPUTE_PROVIDER_PREFIX}{server_url}|{model_id}")
}

pub fn parse_compute_model(value: &str) -> Option<(&str, &str)> {
    value.strip_prefix(COMPUTE_PROVIDER_PREFIX)?.split_once('|')
}

pub fn qualified_google_ai_model(model_id: &str) -> String {
    format!("{GOOGLE_AI_PROVIDER_PREFIX}{model_id}")
}

pub fn parse_google_ai_model(value: &str) -> Option<&str> {
    value.strip_prefix(GOOGLE_AI_PROVIDER_PREFIX)
}

pub fn qualified_label(label: &str, source_label: &str) -> String {
    format!("{label} · {source_label}")
}

pub fn raw_model_id(value: &str) -> &str {
    if let Some((_, model)) = parse_compute_model(value) {
        model
    } else if let Some(model) = parse_google_ai_model(value) {
        model
    } else {
        value
    }
}

pub fn matches_model_id(candidate: &str, query: &str) -> bool {
    candidate == query || raw_model_id(candidate) == query
}

pub fn install_option_icon(installed: bool) -> String {
    if installed {
        String::new()
    } else {
        CLOUD_DOWNLOAD_ICON.to_owned()
    }
}

pub fn provider_key(qualified_id: &str) -> &str {
    if let Some((server, _)) = parse_compute_model(qualified_id) {
        server
    } else if parse_google_ai_model(qualified_id).is_some() {
        "google_ai"
    } else {
        ""
    }
}

/// Orders model options by:
/// 1. Most recently used item
/// 2. Most recently used server/provider
/// 3. Server that already has the model installed (no download needed)
/// 4. Server that needs to download the model
pub fn sort_model_options<T>(
    items: &mut [T],
    recent_items: &[String],
    recent_servers: &[String],
    key: impl Fn(&T) -> (&str, bool),
) {
    items.sort_by_key(|item| {
        let (qualified_id, installed) = key(item);
        let server_key = provider_key(qualified_id);
        let item_rank = recent_items
            .iter()
            .position(|r| r == qualified_id)
            .unwrap_or(usize::MAX);
        let server_rank = recent_servers
            .iter()
            .position(|s| s == server_key)
            .unwrap_or(usize::MAX);
        (item_rank, server_rank, !installed)
    });
}
