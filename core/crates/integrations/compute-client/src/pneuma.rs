use serde::Deserialize;
#[cfg(not(target_arch = "wasm32"))]
use serde::Serialize;

use crate::get_msgpack;
#[cfg(not(target_arch = "wasm32"))]
use crate::{
    AudioUpload, CancellationToken, MAXIMUM_COMPUTE_EVENT_BYTES, endpoint, queued_status,
    stream_msgpack,
};

#[derive(Clone, Debug, Deserialize)]
pub struct Model {
    pub name: String,
    #[serde(default)]
    pub metadata: ModelMetadata,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ModelMetadata {
    pub experiment_name: Option<String>,
    pub version: Option<String>,
    pub saved_at: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
pub struct ConvertRequest<'a> {
    pub model: &'a str,
    pub audio: AudioUpload,
    pub file_name: &'a str,
    pub pitch_offset: i32,
    pub f0_method: &'a str,
    pub speed: f32,
    pub maintain_pitch: bool,
}

#[derive(Deserialize)]
struct ModelsResponse {
    models: Vec<Model>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ConversionEvent {
    Queued { position: usize },
    Progress {},
    Result { result: ConvertedAudio },
    Error { message: String },
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
struct ConvertedAudio {
    #[serde(with = "serde_bytes")]
    wav: Vec<u8>,
}

pub async fn connect(server_url: &str) -> Result<(), String> {
    models(server_url).await.map(|_| ())
}

pub async fn models(server_url: &str) -> Result<Vec<Model>, String> {
    tracing::info!(server_url, "Requesting Pneuma models");
    get_msgpack::<ModelsResponse>(server_url, "/pneuma/models")
        .await
        .map(|response| response.models)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn convert(
    request: ConvertRequest<'_>,
    server_url: &str,
    cancellation: &CancellationToken,
    mut keep_running: impl FnMut() -> bool,
) -> Result<Vec<u8>, String> {
    let url = endpoint(server_url, "/pneuma/conversions")?;
    tracing::info!(endpoint = %url, "Sending Pneuma conversion request");
    let (mut stream, _job) = stream_msgpack(
        server_url,
        "/pneuma/conversions",
        &request,
        cancellation,
        MAXIMUM_COMPUTE_EVENT_BYTES,
    )
    .await?;
    drop(request);
    loop {
        let event = stream.next::<ConversionEvent>(cancellation).await?;
        if !keep_running() {
            cancellation.cancel();
            return Err("Pneuma conversion cancelled".to_string());
        }
        match event {
            ConversionEvent::Queued { position } => {
                tracing::info!(endpoint = %url, status = queued_status(position), "Pneuma conversion queued")
            }
            ConversionEvent::Progress {} => {
                tracing::info!(endpoint = %url, "Pneuma conversion progress")
            }
            ConversionEvent::Result { result } => {
                if cancellation.is_cancelled() {
                    return Err("Pneuma conversion cancelled".to_string());
                }
                tracing::info!(endpoint = %url, wav_bytes = result.wav.len(), "Pneuma conversion completed");
                return Ok(result.wav);
            }
            ConversionEvent::Error { message } => {
                tracing::error!(endpoint = %url, %message, "Pneuma server returned an error");
                return Err(message);
            }
        }
    }
}
