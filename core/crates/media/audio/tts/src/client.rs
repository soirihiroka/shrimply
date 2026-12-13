use std::time::Duration;

use panko_core::{deserialize_fraction, fraction_is_finite, serialize_fraction};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap};
use shrimply_compute_client::AudioUpload;
pub use shrimply_compute_client::CancellationToken;

use super::*;

const MESSAGE_PACK: &str = "application/msgpack";
const MESSAGE_PACK_STREAM: &str = "application/x-msgpack-stream";
const STREAM_HEADER_BYTES: usize = 8;
const MODELS_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Serialize)]
pub struct SpeechRequest {
    model: String,
    inputs: BTreeMap<String, InputValue>,
    #[serde(skip)]
    pub filename: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum InputValue {
    Text {
        value: String,
    },
    Select {
        value: String,
    },
    Audio {
        value: AudioUpload,
    },
    Toggle {
        value: bool,
    },
    Number {
        #[serde(serialize_with = "serialize_fraction")]
        value: Fraction,
    },
    Table {
        rows: Vec<BTreeMap<String, String>>,
    },
}

#[derive(Deserialize)]
pub struct Speech {
    #[serde(with = "serde_bytes")]
    pub wav: Vec<u8>,
    #[serde(deserialize_with = "deserialize_fraction")]
    pub speed_factor: Fraction,
}

#[derive(Deserialize)]
struct ModelsResponse {
    models: Vec<TtsModel>,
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
enum SpeechEvent {
    Queued { position: usize },
    Progress { message: String },
    Result { result: Speech },
    Error { message: String },
}

pub fn speech_request(model: &TtsModel, settings: &TtsSettings) -> Result<SpeechRequest, String> {
    tracing::info!(model = %model.id, "Preparing text-to-speech request");
    if settings.model.as_deref() != Some(model.id.as_str()) {
        return Err("Text-to-speech settings do not match the selected model".into());
    }
    let mut inputs = BTreeMap::new();
    let mut text = "";
    for definition in model
        .inputs
        .iter()
        .filter(|input| is_visible(input, &settings.inputs))
    {
        let Some(value) = settings.inputs.get(definition.key()) else {
            if matches!(
                definition,
                InputDefinition::Audio {
                    required: false,
                    ..
                }
            ) {
                continue;
            }
            return Err(format!("{} is required", definition.label()));
        };
        if definition.purpose() == Some(InputPurpose::Text)
            && let TtsValue::Text { value } = value
        {
            text = value;
        }
        inputs.insert(
            definition.key().to_string(),
            encode_value(definition, value)?,
        );
    }
    tracing::info!(model = %model.id, inputs = inputs.len(), "Prepared text-to-speech request");
    Ok(SpeechRequest {
        model: model.id.clone(),
        inputs,
        filename: speech_filename(&model.label, text),
    })
}

fn speech_filename(model: &str, text: &str) -> String {
    fn filename_part(value: &str, max_bytes: usize) -> String {
        let safe: String = value
            .chars()
            .map(|ch| {
                if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                    ' '
                } else {
                    ch
                }
            })
            .collect();
        let single_line = safe.split_whitespace().collect::<Vec<_>>().join(" ");
        if single_line.len() > max_bytes {
            let end = single_line.floor_char_boundary(max_bytes);
            format!("{}…", single_line[..end].trim_end())
        } else {
            single_line
        }
    }

    let model = filename_part(model, 80);
    let model = if model.is_empty() { "TTS" } else { &model };
    let text = filename_part(text, 128);
    if text.is_empty() {
        format!("[{model}].opus")
    } else {
        format!("[{model}] {text}.opus")
    }
}

fn encode_value(definition: &InputDefinition, value: &TtsValue) -> Result<InputValue, String> {
    let label = definition.label();
    match (definition, value) {
        (
            InputDefinition::Text {
                required,
                max_length,
                ..
            },
            TtsValue::Text { value },
        ) => {
            if *required && value.trim().is_empty() {
                return Err(format!("{label} is required"));
            }
            if value.chars().count() > *max_length {
                return Err(format!("{label} is too long"));
            }
            Ok(InputValue::Text {
                value: value.clone(),
            })
        }
        (InputDefinition::Select { options, .. }, TtsValue::Select { value }) => {
            if !options.iter().any(|option| option.value == *value) {
                return Err(format!("{label} has an invalid value"));
            }
            Ok(InputValue::Select {
                value: value.clone(),
            })
        }
        (InputDefinition::Audio { .. }, TtsValue::Audio { value }) => {
            let data = value.read()?;
            tracing::info!(input = definition.key(), path = %value.path().display(), audio_bytes = data.len(), "Read text-to-speech reference audio");
            Ok(InputValue::Audio {
                value: AudioUpload::Encoded { data },
            })
        }
        (InputDefinition::Toggle { .. }, TtsValue::Toggle { value }) => {
            Ok(InputValue::Toggle { value: *value })
        }
        (
            InputDefinition::Number {
                minimum, maximum, ..
            },
            TtsValue::Number { value },
        ) => {
            if !fraction_is_finite(*value) {
                return Err(format!("{label} has an invalid denominator"));
            }
            if value < minimum || value > maximum {
                return Err(format!("{label} is outside its allowed range"));
            }
            Ok(InputValue::Number { value: *value })
        }
        (InputDefinition::Table { .. }, TtsValue::Table { rows }) => {
            Ok(InputValue::Table { rows: rows.clone() })
        }
        _ => Err(format!("{label} has the wrong value type")),
    }
}

fn endpoint(server_url: &str, path: &str) -> Result<String, String> {
    let server_url = server_url.trim();
    if server_url.is_empty() {
        return Err("Server URL is empty".into());
    }
    Ok(format!("{}{path}", server_url.trim_end_matches('/')))
}

fn content_type(headers: &HeaderMap) -> &str {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

fn check_content_type(ct: &str, expected: &str) -> Result<(), String> {
    if !ct.starts_with(expected) {
        return Err(format!("Server returned {ct:?}, expected {expected}"));
    }
    Ok(())
}

fn server_error(status: reqwest::StatusCode, body: &[u8]) -> String {
    let message = rmp_serde::from_slice::<ErrorEnvelope>(body)
        .map(|error| error.error.message)
        .unwrap_or_else(|_| status.to_string());
    format!("Server returned {status}: {message}")
}

fn finish_models(
    endpoint: &str,
    status: reqwest::StatusCode,
    ct: &str,
    body: &[u8],
) -> Result<Vec<TtsModel>, String> {
    tracing::info!(%endpoint, %status, content_type = %ct, "Received text-to-speech models response");
    if !status.is_success() {
        return Err(server_error(status, body));
    }
    check_content_type(ct, MESSAGE_PACK)?;
    rmp_serde::from_slice::<ModelsResponse>(body)
        .map(|response| response.models)
        .map_err(|error| format!("Invalid server response: {error}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn models(server_url: &str) -> Result<Vec<TtsModel>, String> {
    let url = endpoint(server_url, "/tts/models")?;
    tracing::info!(endpoint = %url, "Requesting text-to-speech models");
    let response = reqwest::blocking::Client::builder()
        .timeout(MODELS_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?
        .get(&url)
        .header(ACCEPT, MESSAGE_PACK)
        .send()
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let ct = content_type(response.headers()).to_string();
    let body = response.bytes().map_err(|e| e.to_string())?;
    finish_models(&url, status, &ct, &body)
}

#[cfg(target_arch = "wasm32")]
pub async fn models(server_url: &str) -> Result<Vec<TtsModel>, String> {
    let url = endpoint(server_url, "/tts/models")?;
    tracing::info!(endpoint = %url, "Requesting text-to-speech models");
    let response = reqwest::Client::new()
        .get(&url)
        .timeout(MODELS_TIMEOUT)
        .header(ACCEPT, MESSAGE_PACK)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    let status = response.status();
    let ct = content_type(response.headers()).to_string();
    let body = response
        .bytes()
        .await
        .map_err(|e| e.without_url().to_string())?;
    finish_models(&url, status, &ct, &body)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn synthesize(
    server_url: &str,
    cancellation: &CancellationToken,
    request: &SpeechRequest,
    on_progress: impl FnMut(&str) -> bool,
) -> Result<Speech, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Could not start speech network runtime: {error}"))?
        .block_on(synthesize_async(
            server_url,
            cancellation,
            request,
            on_progress,
        ))
}

pub async fn synthesize_async(
    server_url: &str,
    cancellation: &CancellationToken,
    request: &SpeechRequest,
    on_progress: impl FnMut(&str) -> bool,
) -> Result<Speech, String> {
    let url = endpoint(server_url, "/speech")?;
    tracing::info!("Encoding text-to-speech request");
    let body = rmp_serde::to_vec_named(request)
        .map_err(|error| format!("Could not encode speech request: {error}"))?;
    tracing::info!(endpoint = %url, body_bytes = body.len(), "Sending text-to-speech request");
    let builder = reqwest::Client::builder();
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder
        .connect_timeout(MODELS_TIMEOUT)
        .read_timeout(shrimply_compute_client::COMPUTE_STREAM_READ_TIMEOUT);
    let request = builder
        .build()
        .map_err(|e| e.to_string())?
        .post(&url)
        .header(ACCEPT, MESSAGE_PACK_STREAM)
        .header(CONTENT_TYPE, MESSAGE_PACK)
        .body(body);
    let (request, _job) = cancellation.manage_async(request)?;
    let response = receive_speech(request, &url, cancellation, on_progress);
    #[cfg(target_arch = "wasm32")]
    let response = cancellation.until_cancelled(response);
    response.await
}

async fn receive_speech(
    request: reqwest::RequestBuilder,
    endpoint: &str,
    cancellation: &CancellationToken,
    mut on_progress: impl FnMut(&str) -> bool,
) -> Result<Speech, String> {
    let response = request.send().await.map_err(|error| {
        tracing::error!(%endpoint, %error, "Text-to-speech request failed before response headers");
        format!("Compute server connection failed: {error}")
    })?;
    let status = response.status();
    let ct = content_type(response.headers()).to_string();
    tracing::info!(%endpoint, %status, content_type = %ct, "Received text-to-speech response headers");
    if !status.is_success() {
        let body = response.bytes().await.map_err(|e| e.to_string())?;
        return Err(server_error(status, &body));
    }
    check_content_type(&ct, MESSAGE_PACK_STREAM)?;
    #[cfg(not(target_arch = "wasm32"))]
    let (mut response, mut buffered) = (response, Vec::new());
    #[cfg(target_arch = "wasm32")]
    let mut buffered = response
        .bytes()
        .await
        .map_err(|e| e.without_url().to_string())?
        .to_vec();
    loop {
        #[cfg(not(target_arch = "wasm32"))]
        read_until(
            &mut response,
            &mut buffered,
            STREAM_HEADER_BYTES,
            cancellation,
        )
        .await?;
        if buffered.len() < STREAM_HEADER_BYTES {
            return Err("Speech response ended early".into());
        }
        let length = usize::try_from(u64::from_le_bytes(
            buffered[..STREAM_HEADER_BYTES]
                .try_into()
                .expect("speech event header is complete"),
        ))
        .ok()
        .filter(|&len| len <= shrimply_compute_client::MAXIMUM_COMPUTE_EVENT_BYTES)
        .ok_or("Server event is too large")?;
        let event_bytes = STREAM_HEADER_BYTES
            .checked_add(length)
            .ok_or("Server event is too large")?;
        #[cfg(not(target_arch = "wasm32"))]
        read_until(&mut response, &mut buffered, event_bytes, cancellation).await?;
        if buffered.len() < event_bytes {
            return Err("Speech event ended early".into());
        }
        let event = rmp_serde::from_slice::<SpeechEvent>(
            &buffered[STREAM_HEADER_BYTES..event_bytes],
        )
        .map_err(|error| format!("Invalid server event: {error}"))?;
        buffered.drain(..event_bytes);
        tracing::debug!(%endpoint, event_bytes = length, "Reading text-to-speech event payload");
        let progress = match event {
            SpeechEvent::Queued { position } => {
                shrimply_compute_client::queued_status(position)
            }
            SpeechEvent::Progress { message } => {
                tracing::info!(%endpoint, %message, "Text-to-speech progress");
                message
            }
            SpeechEvent::Result { result } => {
                if cancellation.is_cancelled() {
                    return Err("Speech generation cancelled".into());
                }
                tracing::info!(%endpoint, wav_bytes = result.wav.len(), "Text-to-speech request completed");
                return Ok(result);
            }
            SpeechEvent::Error { message } => {
                tracing::error!(%endpoint, %message, "Text-to-speech server returned an error");
                return Err(message);
            }
        };
        if !on_progress(&progress) {
            tracing::info!(%endpoint, "Cancelling text-to-speech response");
            cancellation.cancel();
            return Err("Speech generation cancelled".into());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn read_until(
    response: &mut reqwest::Response,
    buffered: &mut Vec<u8>,
    needed: usize,
    cancellation: &CancellationToken,
) -> Result<(), String> {
    while buffered.len() < needed {
        if cancellation.is_cancelled() {
            return Err("Speech generation cancelled".into());
        }
        let chunk = response
            .chunk()
            .await
            .map_err(|error| format!("Compute server connection failed: {error}"))?
            .ok_or("Compute server connection failed: response ended early")?;
        buffered.extend_from_slice(&chunk);
    }
    Ok(())
}
