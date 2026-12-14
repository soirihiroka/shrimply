use super::*;
use shrimply_compute_client::AudioUpload;
use tokio::io::AsyncWriteExt;

const MAXIMUM_MEDIA_BYTES: usize = 256 * 1024 * 1024;
const MAXIMUM_REQUEST_MEDIA_BYTES: usize = 512 * 1024 * 1024;
const MAXIMUM_EVENT_BYTES: usize = 2 * 1024 * 1024;
#[derive(Serialize)]
pub struct GenerationRequest {
    model: String,
    #[serde(skip)]
    output: ModelOutput,
    inputs: BTreeMap<String, InputValue>,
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
    Number {
        #[serde(serialize_with = "serialize_fraction")]
        value: Fraction,
    },
    Media {
        items: Vec<EncodedMedia>,
    },
}

#[derive(Serialize)]
struct EncodedMedia {
    kind: MediaKind,
    filename: String,
    data: MediaData,
}

#[derive(Serialize)]
#[serde(untagged)]
enum MediaData {
    Bytes(#[serde(with = "serde_bytes")] Vec<u8>),
    Audio(AudioUpload),
}

pub fn generation_request(
    model: &VideoGenerationModel,
    settings: &VideoGenerationSettings,
) -> Result<GenerationRequest, String> {
    let raw_model_id = shrimply_compute_client::raw_model_id(&model.id);
    if !settings
        .model
        .as_deref()
        .is_some_and(|saved| shrimply_compute_client::matches_model_id(&model.id, saved))
    {
        return Err("Generation settings do not match the selected model".to_string());
    }
    let active = model
        .inputs
        .iter()
        .filter(|input| is_visible(input, &settings.inputs))
        .collect::<Vec<_>>();
    let mut inputs = BTreeMap::new();
    let mut total_media_bytes = 0_usize;
    for definition in active {
        let value = settings
            .inputs
            .get(definition.key())
            .ok_or_else(|| format!("Missing input {}", definition.label()))?;
        let encoded = match (definition, value) {
            (
                InputDefinition::Text {
                    required,
                    max_length,
                    ..
                },
                VideoGenerationValue::Text { value },
            ) => {
                if *required && value.trim().is_empty() {
                    return Err(format!("{} is required", definition.label()));
                }
                if value.chars().count() > *max_length {
                    return Err(format!("{} is too long", definition.label()));
                }
                InputValue::Text {
                    value: value.clone(),
                }
            }
            (InputDefinition::Select { options, .. }, VideoGenerationValue::Select { value })
                if options.iter().any(|option| option.value == *value) =>
            {
                InputValue::Select {
                    value: value.clone(),
                }
            }
            (
                InputDefinition::Number {
                    minimum, maximum, ..
                },
                VideoGenerationValue::Number { value },
            ) => {
                if !panko_core::fraction_is_finite(*value) || value < minimum || value > maximum {
                    return Err(format!(
                        "{} must be a finite number within its allowed range",
                        definition.label()
                    ));
                }
                InputValue::Number { value: *value }
            }
            (
                InputDefinition::Media {
                    accepted,
                    minimum_items,
                    maximum_items,
                    ..
                },
                VideoGenerationValue::Media { items },
            ) => {
                if !(*minimum_items..=*maximum_items).contains(&items.len()) {
                    return Err(format!(
                        "{} has the wrong number of files",
                        definition.label()
                    ));
                }
                let items = items
                    .iter()
                    .map(|item| {
                        if !accepted.contains(&item.kind) {
                            return Err(format!(
                                "{} contains an unsupported file",
                                definition.label()
                            ));
                        }
                        let data = item.value.read()?;
                        if data.len() > MAXIMUM_MEDIA_BYTES {
                            return Err(format!(
                                "{} contains a file larger than 256 MiB",
                                definition.label()
                            ));
                        }
                        total_media_bytes = total_media_bytes.saturating_add(data.len());
                        Ok(EncodedMedia {
                            kind: item.kind,
                            filename: item
                                .value
                                .path()
                                .file_name()
                                .and_then(|value| value.to_str())
                                .unwrap_or("media")
                                .to_string(),
                            data: if item.kind == MediaKind::Audio {
                                MediaData::Audio(AudioUpload::Encoded { data })
                            } else {
                                MediaData::Bytes(data)
                            },
                        })
                    })
                    .collect::<Result<_, String>>()?;
                InputValue::Media { items }
            }
            _ => return Err(format!("{} has an invalid value", definition.label())),
        };
        inputs.insert(definition.key().to_string(), encoded);
    }
    if total_media_bytes > MAXIMUM_REQUEST_MEDIA_BYTES {
        return Err("Video-generation media exceeds 512 MiB".to_string());
    }
    Ok(GenerationRequest {
        model: raw_model_id.to_string(),
        output: model.output,
        inputs,
    })
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct GenerationResult {
    #[serde(deserialize_with = "deserialize_fraction")]
    pub duration: Fraction,
    #[serde(deserialize_with = "deserialize_fraction")]
    pub frame_rate: Fraction,
    pub width: u32,
    pub height: u32,
    pub video_streams: u32,
    pub audio_streams: u32,
}

#[derive(Deserialize)]
struct ModelsResponse {
    models: Vec<VideoGenerationModel>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum GenerationEvent {
    Queued {
        position: usize,
    },
    Progress {
        message: String,
    },
    OutputStart {
        content_type: String,
        bytes: u64,
    },
    OutputChunk {
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    Result {
        result: GenerationResult,
    },
    Error {
        message: String,
    },
}

pub async fn models(server_url: &str) -> Result<Vec<VideoGenerationModel>, String> {
    tracing::info!(server_url, "Requesting video-generation models");
    shrimply_compute_client::get_msgpack::<ModelsResponse>(server_url, "/video-generation/models")
        .await
        .map(|response| response.models)
}

pub async fn generate(
    server_url: &str,
    cancellation: &shrimply_compute_client::CancellationToken,
    request: &GenerationRequest,
    destination: &Path,
    mut on_progress: impl FnMut(&str) -> bool,
) -> Result<GenerationResult, String> {
    let expected_video_streams = u32::from(request.output.video);
    let expected_audio_streams = u32::from(request.output.audio);
    tracing::info!(server_url, destination = %destination.display(), "Sending video-generation request");
    let (mut stream, _job) = shrimply_compute_client::stream_msgpack(
        server_url,
        "/video-generations",
        request,
        cancellation,
        MAXIMUM_EVENT_BYTES,
    )
    .await?;
    let directory = destination.parent().unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let mut output: Option<(tokio::fs::File, tempfile::TempPath)> = None;
    let mut expected_bytes = None;
    let mut received_bytes = 0_u64;
    loop {
        match stream.next::<GenerationEvent>(cancellation).await? {
            GenerationEvent::Queued { position } => {
                if !on_progress(&shrimply_compute_client::queued_status(position)) {
                    cancellation.cancel();
                    return Err("Video generation cancelled".to_string());
                }
            }
            GenerationEvent::Progress { message } => {
                tracing::info!(server_url, %message, "Video-generation progress");
                if !on_progress(&message) {
                    cancellation.cancel();
                    return Err("Video generation cancelled".to_string());
                }
            }
            GenerationEvent::OutputStart {
                content_type,
                bytes,
            } => {
                let valid_content_type = if request.output.video {
                    content_type == "video/mp4"
                } else {
                    content_type.starts_with("audio/")
                };
                if !valid_content_type || bytes == 0 || output.is_some() {
                    return Err("Server returned invalid output metadata".to_string());
                }
                expected_bytes = Some(bytes);
                let suffix = if request.output.video { ".mp4" } else { ".wav" };
                let temp = tempfile::Builder::new()
                    .prefix(".shrimply-video-generation-")
                    .suffix(suffix)
                    .tempfile_in(directory)
                    .map_err(|error| format!("Could not create output file: {error}"))?;
                let (std_file, temp_path) = temp.into_parts();
                output = Some((tokio::fs::File::from_std(std_file), temp_path));
            }
            GenerationEvent::OutputChunk { data } => {
                if cancellation.is_cancelled() {
                    return Err("Video generation cancelled".to_string());
                }
                let Some((file, _)) = output.as_mut() else {
                    return Err("Server sent output data before metadata".to_string());
                };
                file.write_all(&data)
                    .await
                    .map_err(|error| format!("Could not save generated video: {error}"))?;
                received_bytes = received_bytes.saturating_add(data.len() as u64);
                if expected_bytes.is_some_and(|expected| received_bytes > expected) {
                    return Err("Server sent more output than advertised".to_string());
                }
            }
            GenerationEvent::Result { result } => {
                if cancellation.is_cancelled() {
                    return Err("Video generation cancelled".to_string());
                }
                if expected_bytes != Some(received_bytes) {
                    return Err("Generated output ended at the wrong size".to_string());
                }
                let valid_video = !request.output.video
                    || (panko_core::fraction_is_finite(result.frame_rate)
                        && result.frame_rate > panko_core::FRACTION_ZERO
                        && result.width > 0
                        && result.height > 0);
                if !panko_core::fraction_is_finite(result.duration)
                    || result.duration <= panko_core::FRACTION_ZERO
                    || !valid_video
                    || result.video_streams != expected_video_streams
                    || result.audio_streams != expected_audio_streams
                {
                    return Err("Server returned invalid audio-video metadata".to_string());
                }
                let (mut file, temp_path) =
                    output.ok_or_else(|| "Server returned no output".to_string())?;
                file.flush()
                    .await
                    .map_err(|error| format!("Could not flush generated video: {error}"))?;
                drop(file);
                temp_path.persist(destination).map_err(|error| {
                    format!("Could not finalize generated video: {}", error.error)
                })?;
                tracing::info!(
                    server_url,
                    received_bytes,
                    "Video-generation request completed"
                );
                return Ok(result);
            }
            GenerationEvent::Error { message } => return Err(message),
        }
    }
}
