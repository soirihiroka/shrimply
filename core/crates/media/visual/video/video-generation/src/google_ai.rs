use super::*;

#[cfg(not(target_arch = "wasm32"))]
use base64::Engine as _;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Value, json};
#[cfg(not(target_arch = "wasm32"))]
use std::{path::PathBuf, sync::OnceLock, time::Duration};
#[cfg(not(target_arch = "wasm32"))]
use tokio::io::AsyncWriteExt;

#[cfg(not(target_arch = "wasm32"))]
const API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
#[cfg(not(target_arch = "wasm32"))]
const POLL_INTERVAL: Duration = Duration::from_secs(5);
#[cfg(not(target_arch = "wasm32"))]
const MAXIMUM_MEDIA_BYTES: usize = 20 * 1024 * 1024;

fn sel(
    key: &str,
    label: &str,
    options: &[(&str, &str)],
    default: &str,
    visible_when: Option<VisibleWhen>,
) -> InputDefinition {
    InputDefinition::Select {
        key: key.into(),
        label: label.into(),
        options: options
            .iter()
            .map(|&(value, label)| SelectOption {
                value: value.into(),
                label: label.into(),
            })
            .collect(),
        default: default.into(),
        visible_when,
    }
}

fn vis(input: &str, value: &str) -> Option<VisibleWhen> {
    Some(VisibleWhen {
        input: input.into(),
        values: vec![value.into()],
    })
}

fn prompt_input() -> InputDefinition {
    InputDefinition::Text {
        key: "prompt".into(),
        label: "Prompt".into(),
        default: String::new(),
        required: true,
        multiline: true,
        max_length: 16_384,
        visible_when: None,
    }
}

fn veo_inputs(supports_references: bool) -> Vec<InputDefinition> {
    let workflows: &[(&str, &str)] = if supports_references {
        &[
            ("t2v", "Text to video"),
            ("i2v", "First/last frame to video"),
            ("ref2v", "Reference images to video"),
        ]
    } else {
        &[
            ("t2v", "Text to video"),
            ("i2v", "First/last frame to video"),
        ]
    };
    let mut inputs = vec![
        sel("workflow", "Workflow", workflows, "t2v", None),
        prompt_input(),
        InputDefinition::Text {
            key: "negative_prompt".into(),
            label: "Negative prompt".into(),
            default: String::new(),
            required: false,
            multiline: true,
            max_length: 16_384,
            visible_when: None,
        },
        sel(
            "aspect_ratio",
            "Aspect ratio",
            &[("16:9", "Landscape · 16:9"), ("9:16", "Portrait · 9:16")],
            "16:9",
            None,
        ),
        sel(
            "resolution",
            "Resolution",
            &[("720p", "720p"), ("1080p", "1080p"), ("4k", "4K")],
            "720p",
            None,
        ),
        sel(
            "duration",
            "Duration",
            &[
                ("4", "4 seconds"),
                ("6", "6 seconds"),
                ("8", "8 seconds"),
            ],
            "8",
            None,
        ),
        sel(
            "generate_audio",
            "Audio",
            &[("true", "Enabled"), ("false", "Disabled")],
            "true",
            None,
        ),
        InputDefinition::Media {
            key: "first_frame".into(),
            label: "First frame".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 0,
            maximum_items: 1,
            ordered: false,
            visible_when: vis("workflow", "i2v"),
        },
        InputDefinition::Media {
            key: "last_frame".into(),
            label: "Last frame".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 0,
            maximum_items: 1,
            ordered: false,
            visible_when: vis("workflow", "i2v"),
        },
    ];
    if supports_references {
        inputs.push(InputDefinition::Media {
            key: "references".into(),
            label: "Reference images".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 1,
            maximum_items: 3,
            ordered: false,
            visible_when: vis("workflow", "ref2v"),
        });
    }
    inputs
}

pub fn video_models() -> Vec<VideoGenerationModel> {
    [
        ("veo-3.1-generate-preview", "Veo 3.1", true),
        ("veo-3.1-fast-generate-preview", "Veo 3.1 Fast", true),
        ("veo-3.1-lite-generate-preview", "Veo 3.1 Lite", false),
    ]
    .into_iter()
    .map(|(id, label, refs)| VideoGenerationModel {
        id: id.into(),
        label: label.into(),
        inputs: veo_inputs(refs),
        output: ModelOutput {
            video: true,
            audio: true,
        },
    })
    .collect()
}

pub fn audio_models() -> Vec<VideoGenerationModel> {
    [
        ("lyria-3.5", "Lyria 3.5"),
        ("lyria-3-clip-preview", "Lyria 3 Clip"),
    ]
    .into_iter()
    .map(|(id, label)| VideoGenerationModel {
        id: id.into(),
        label: label.into(),
        inputs: vec![prompt_input()],
        output: ModelOutput {
            video: false,
            audio: true,
        },
    })
    .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .build()
            .expect("Google AI HTTP client")
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn api_error(status: reqwest::StatusCode, body: &[u8]) -> String {
    if let Ok(json) = serde_json::from_slice::<Value>(body)
        && let Some(message) = json
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(Value::as_str)
    {
        return format!("Google AI error ({status}): {message}");
    }
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        format!("Google AI request failed ({status})")
    } else {
        format!("Google AI error ({status}): {trimmed}")
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn image_mime_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("tif" | "tiff") => "image/tiff",
        _ => "image/png",
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn encode_image_asset(asset: &MediaAsset) -> Result<Value, String> {
    let data = asset.value.read()?;
    if data.len() > MAXIMUM_MEDIA_BYTES {
        return Err("Reference image exceeds 20 MiB".into());
    }
    Ok(json!({
        "bytesBase64Encoded": base64::engine::general_purpose::STANDARD.encode(data),
        "mimeType": image_mime_type(asset.value.path()),
    }))
}

#[cfg(not(target_arch = "wasm32"))]
fn text_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a str {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Text { value }) => value.as_str(),
        _ => "",
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn select_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a str {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Select { value }) => value.as_str(),
        _ => "",
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn media_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a [MediaAsset] {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Media { items }) => items.as_slice(),
        _ => &[],
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn probe_generation_result(path: &Path) -> Result<GenerationResult, String> {
    let info = shrimply_media_info::inspect(&Asset::new(path.to_path_buf()))?;
    let duration = info
        .playback_duration()
        .map(|t| t.seconds)
        .ok_or("Could not determine generated media duration")?;
    let mut video_streams = 0_u32;
    let mut audio_streams = 0_u32;
    let mut width = 0_u32;
    let mut height = 0_u32;
    let mut frame_rate = panko_core::FRACTION_ZERO;
    for stream in &info.streams {
        if stream.disposition.contains("ATTACHED_PIC") {
            continue;
        }
        if let Some(video) = &stream.video {
            video_streams += 1;
            if video_streams == 1 {
                width = video.width;
                height = video.height;
                let fps = video
                    .average_frame_rate
                    .as_ref()
                    .or(video.nominal_frame_rate.as_ref())
                    .filter(|r| r.numerator > 0 && r.denominator > 0)
                    .map(|r| panko_core::fraction_new(r.numerator, r.denominator))
                    .unwrap_or_else(|| panko_core::fraction_new(24, 1));
                frame_rate = fps;
            }
        } else if stream.audio.is_some() {
            audio_streams += 1;
        }
    }
    Ok(GenerationResult {
        duration,
        frame_rate,
        width,
        height,
        video_streams,
        audio_streams,
    })
}

#[cfg(not(target_arch = "wasm32"))]
async fn post_json(
    url: &str,
    api_key: &str,
    body: &Value,
    cancellation: &shrimply_compute_client::CancellationToken,
) -> Result<Value, String> {
    let payload = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    let response = cancellation
        .until_cancelled(async {
            http_client()
                .post(url)
                .header("x-goog-api-key", api_key)
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(payload)
                .send()
                .await
                .map_err(|e| format!("Google AI request failed: {}", e.without_url()))
        })
        .await?;
    let status = response.status();
    let bytes = cancellation
        .until_cancelled(async {
            response
                .bytes()
                .await
                .map_err(|e| format!("Could not read Google AI response: {}", e.without_url()))
        })
        .await?;
    if !status.is_success() {
        return Err(api_error(status, &bytes));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("Invalid Google AI JSON response: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn generate_video(
    api_key: &str,
    model_id: &str,
    settings: &VideoGenerationSettings,
    cancellation: &shrimply_compute_client::CancellationToken,
    destination: &Path,
    mut on_progress: impl FnMut(&str) -> bool,
) -> Result<GenerationResult, String> {
    let prompt = text_input(settings, "prompt").trim();
    if prompt.is_empty() {
        return Err("Prompt is required".into());
    }
    let workflow = select_input(settings, "workflow");
    let mut instance = json!({ "prompt": prompt });
    let instance_obj = instance.as_object_mut().expect("instance object");
    if workflow == "i2v" {
        if let Some(first) = media_input(settings, "first_frame").first() {
            instance_obj.insert("image".into(), encode_image_asset(first)?);
        }
        if let Some(last) = media_input(settings, "last_frame").first() {
            instance_obj.insert("lastFrame".into(), encode_image_asset(last)?);
        }
    } else if workflow == "ref2v" {
        let refs = media_input(settings, "references");
        if refs.is_empty() {
            return Err("At least one reference image is required".into());
        }
        let encoded = refs
            .iter()
            .map(|asset| {
                Ok(json!({
                    "image": encode_image_asset(asset)?,
                    "referenceType": "asset",
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        instance_obj.insert("referenceImages".into(), Value::Array(encoded));
    }

    let duration_seconds: u32 = select_input(settings, "duration").parse().unwrap_or(8);
    let aspect_ratio = match select_input(settings, "aspect_ratio") {
        "9:16" => "9:16",
        _ => "16:9",
    };
    let resolution = match select_input(settings, "resolution") {
        "1080p" => "1080p",
        "4k" => "4k",
        _ => "720p",
    };
    let generate_audio = select_input(settings, "generate_audio") != "false";
    let mut parameters = json!({
        "sampleCount": 1,
        "aspectRatio": aspect_ratio,
        "resolution": resolution,
        "durationSeconds": duration_seconds,
        "generateAudio": generate_audio,
    });
    let negative_prompt = text_input(settings, "negative_prompt").trim();
    if !negative_prompt.is_empty() {
        parameters
            .as_object_mut()
            .expect("parameters object")
            .insert("negativePrompt".into(), json!(negative_prompt));
    }

    if !on_progress("Submitting request to Google AI…") {
        cancellation.cancel();
        return Err("Video generation cancelled".into());
    }
    let endpoint = format!("{API_BASE}/models/{model_id}:predictLongRunning");
    let operation = post_json(
        &endpoint,
        api_key,
        &json!({
            "instances": [instance],
            "parameters": parameters,
        }),
        cancellation,
    )
    .await?;

    let op_name = operation
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("Google AI did not return an operation name")?
        .to_owned();
    let poll_url = format!("{API_BASE}/{}", op_name.trim_start_matches('/'));

    let completed = loop {
        if !on_progress("Generating video with Google AI…") {
            cancellation.cancel();
            return Err("Video generation cancelled".into());
        }
        cancellation
            .until_cancelled(async {
                tokio::time::sleep(POLL_INTERVAL).await;
                Ok(())
            })
            .await?;

        let response = cancellation
            .until_cancelled(async {
                http_client()
                    .get(&poll_url)
                    .header("x-goog-api-key", api_key)
                    .send()
                    .await
                    .map_err(|e| format!("Google AI status check failed: {}", e.without_url()))
            })
            .await?;
        let status = response.status();
        let bytes = cancellation
            .until_cancelled(async {
                response
                    .bytes()
                    .await
                    .map_err(|e| format!("Could not read Google AI status: {}", e.without_url()))
            })
            .await?;
        if !status.is_success() {
            return Err(api_error(status, &bytes));
        }
        let state: Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid Google AI operation JSON: {e}"))?;
        if let Some(error) = state.get("error") {
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Google AI video generation failed");
            return Err(format!("Google AI error: {message}"));
        }
        if state.get("done").and_then(Value::as_bool) == Some(true) {
            break state;
        }
    };

    let video_response = completed
        .pointer("/response/generateVideoResponse")
        .ok_or("Google AI response did not include generateVideoResponse")?;
    if let Some(reasons) = video_response
        .get("raiMediaFilteredReasons")
        .and_then(Value::as_array)
        .filter(|r| !r.is_empty())
    {
        let joined = reasons
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("Google AI filtered the generated video: {joined}"));
    }

    let sample_video = video_response
        .pointer("/generatedSamples/0/video")
        .ok_or("Google AI returned no generated video sample")?;

    let directory = destination.parent().unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let temp = tempfile::Builder::new()
        .prefix(".shrimply-google-ai-video-")
        .suffix(".mp4")
        .tempfile_in(directory)
        .map_err(|error| format!("Could not create output file: {error}"))?;
    let (std_file, temp_path) = temp.into_parts();
    let mut file = tokio::fs::File::from_std(std_file);

    if let Some(uri) = sample_video.get("uri").and_then(Value::as_str) {
        if !on_progress("Downloading video from Google AI…") {
            cancellation.cancel();
            return Err("Video generation cancelled".into());
        }
        let mut download = cancellation
            .until_cancelled(async {
                http_client()
                    .get(uri)
                    .header("x-goog-api-key", api_key)
                    .send()
                    .await
                    .map_err(|e| format!("Could not download generated video: {}", e.without_url()))
            })
            .await?;
        let status = download.status();
        if !status.is_success() {
            let body = download.bytes().await.unwrap_or_default();
            return Err(api_error(status, &body));
        }
        while let Some(chunk) = cancellation
            .until_cancelled(async {
                download
                    .chunk()
                    .await
                    .map_err(|e| format!("Could not read generated video: {}", e.without_url()))
            })
            .await?
        {
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Could not save generated video: {e}"))?;
        }
    } else if let Some(b64) = sample_video
        .get("bytesBase64Encoded")
        .and_then(Value::as_str)
    {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("Invalid base64 video data from Google AI: {e}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("Could not save generated video: {e}"))?;
    } else {
        return Err("Google AI returned neither a video URI nor inline video bytes".into());
    }

    file.flush()
        .await
        .map_err(|e| format!("Could not flush generated video: {e}"))?;
    drop(file);
    temp_path
        .persist(destination)
        .map_err(|e| format!("Could not finalize generated video: {}", e.error))?;

    let probe_path = destination.to_path_buf();
    let metadata = tokio::task::spawn_blocking(move || probe_generation_result(&probe_path))
        .await
        .map_err(|e| e.to_string())??;
    if metadata.video_streams == 0 || metadata.width == 0 || metadata.height == 0 {
        return Err("Google AI produced a file with no valid video stream".into());
    }
    Ok(metadata)
}

#[cfg(not(target_arch = "wasm32"))]
fn extract_interaction_audio(value: &Value) -> Option<(&str, &str)> {
    let from_obj = |obj: &Value| {
        let data = obj.get("data").and_then(Value::as_str)?;
        let mime = obj
            .get("mime_type")
            .or_else(|| obj.get("mimeType"))
            .and_then(Value::as_str)
            .unwrap_or("audio/mpeg");
        Some((data, mime))
    };
    if let Some(audio) = value
        .get("output_audio")
        .or_else(|| value.get("outputAudio"))
        .and_then(from_obj)
    {
        return Some(audio);
    }
    if let Some(outputs) = value.get("outputs").and_then(Value::as_array) {
        for item in outputs {
            if item.get("type").and_then(Value::as_str) == Some("audio")
                && let Some(audio) = from_obj(item)
            {
                return Some(audio);
            }
        }
    }
    if let Some(steps) = value.get("steps").and_then(Value::as_array) {
        for step in steps {
            if let Some(content) = step.get("content").and_then(Value::as_array) {
                for item in content {
                    if item.get("type").and_then(Value::as_str) == Some("audio")
                        && let Some(audio) = from_obj(item)
                    {
                        return Some(audio);
                    }
                }
            }
        }
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn audio_extension_for_mime(mime: &str) -> &str {
    match mime.split(';').next().unwrap_or("").trim() {
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/flac" => "flac",
        "audio/mp4" | "audio/aac" | "audio/m4a" => "m4a",
        _ => "mp3",
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn generate_audio(
    api_key: &str,
    model_id: &str,
    settings: &VideoGenerationSettings,
    cancellation: &shrimply_compute_client::CancellationToken,
    directory: &Path,
    stem: &str,
    mut on_progress: impl FnMut(&str) -> bool,
) -> Result<(PathBuf, GenerationResult), String> {
    let prompt = text_input(settings, "prompt").trim();
    if prompt.is_empty() {
        return Err("Prompt is required".into());
    }
    if !on_progress("Generating audio with Google AI…") {
        cancellation.cancel();
        return Err("Audio generation cancelled".into());
    }
    let endpoint = format!("{API_BASE}/interactions");
    let response = post_json(
        &endpoint,
        api_key,
        &json!({
            "model": model_id,
            "input": prompt,
            "store": false,
        }),
        cancellation,
    )
    .await?;

    let (b64, mime) = extract_interaction_audio(&response)
        .ok_or("Google AI response did not contain generated audio")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Invalid base64 audio data from Google AI: {e}"))?;
    if bytes.is_empty() {
        return Err("Google AI returned empty audio".into());
    }

    let ext = audio_extension_for_mime(mime);
    let destination = directory.join(format!("{stem}.{ext}"));
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let temp = tempfile::Builder::new()
        .prefix(".shrimply-google-ai-audio-")
        .suffix(&format!(".{ext}"))
        .tempfile_in(directory)
        .map_err(|error| format!("Could not create output file: {error}"))?;
    let (std_file, temp_path) = temp.into_parts();
    let mut file = tokio::fs::File::from_std(std_file);
    file.write_all(&bytes)
        .await
        .map_err(|e| format!("Could not save generated audio: {e}"))?;
    file.flush()
        .await
        .map_err(|e| format!("Could not flush generated audio: {e}"))?;
    drop(file);
    temp_path
        .persist(&destination)
        .map_err(|e| format!("Could not finalize generated audio: {}", e.error))?;

    let probe_path = destination.clone();
    let metadata = tokio::task::spawn_blocking(move || probe_generation_result(&probe_path))
        .await
        .map_err(|e| e.to_string())??;
    if metadata.audio_streams == 0 {
        return Err("Google AI produced a file with no valid audio stream".into());
    }
    Ok((destination, metadata))
}
