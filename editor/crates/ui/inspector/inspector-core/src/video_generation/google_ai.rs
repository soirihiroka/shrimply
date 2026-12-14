use serde_json::{Value, json};
use shrimply_asset::Asset;
use shrimply_compute_client::CancellationToken;
use shrimply_video_generation::{
    GenerationResult, MediaAsset, VideoGenerationSettings, VideoGenerationValue,
};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use tokio::io::AsyncWriteExt;

const API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const MAXIMUM_MEDIA_BYTES: usize = 20 * 1024 * 1024;
const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity((input.len() / 4) * 3);
    let mut buf = 0_u32;
    let mut bits = 0_u32;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() || byte == b'=' {
            continue;
        }
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("Invalid base64 character".into()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .build()
            .expect("Google AI HTTP client")
    })
}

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

fn encode_image_asset(asset: &MediaAsset) -> Result<Value, String> {
    let data = asset.value.read()?;
    if data.len() > MAXIMUM_MEDIA_BYTES {
        return Err("Reference image exceeds 20 MiB".into());
    }
    Ok(json!({
        "bytesBase64Encoded": base64_encode(&data),
        "mimeType": image_mime_type(asset.value.path()),
    }))
}

fn text_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a str {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Text { value }) => value.as_str(),
        _ => "",
    }
}

fn select_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a str {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Select { value }) => value.as_str(),
        _ => "",
    }
}

fn media_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a [MediaAsset] {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Media { items }) => items.as_slice(),
        _ => &[],
    }
}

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
                frame_rate = video
                    .average_frame_rate
                    .as_ref()
                    .or(video.nominal_frame_rate.as_ref())
                    .filter(|r| r.numerator > 0 && r.denominator > 0)
                    .map(|r| panko_core::fraction_new(r.numerator, r.denominator))
                    .unwrap_or_else(|| panko_core::fraction_new(24, 1));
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

async fn send_json(
    method: reqwest::Method,
    url: &str,
    api_key: &str,
    body: Option<&Value>,
    cancellation: &CancellationToken,
) -> Result<Value, String> {
    let mut req = http_client()
        .request(method, url)
        .header("x-goog-api-key", api_key);
    if let Some(body) = body {
        let payload = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        req = req
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(payload);
    }
    let response = cancellation
        .until_cancelled(async {
            req.send()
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

async fn create_temp_output(
    directory: &Path,
    prefix: &str,
    suffix: &str,
) -> Result<(tokio::fs::File, tempfile::TempPath), String> {
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let temp = tempfile::Builder::new()
        .prefix(prefix)
        .suffix(suffix)
        .tempfile_in(directory)
        .map_err(|error| format!("Could not create output file: {error}"))?;
    let (std_file, temp_path) = temp.into_parts();
    Ok((tokio::fs::File::from_std(std_file), temp_path))
}

async fn finish_and_probe(
    mut file: tokio::fs::File,
    temp_path: tempfile::TempPath,
    destination: &Path,
    validate: impl FnOnce(&GenerationResult) -> Result<(), String>,
) -> Result<GenerationResult, String> {
    file.flush()
        .await
        .map_err(|e| format!("Could not flush generated media: {e}"))?;
    drop(file);
    let probe_path = temp_path.to_path_buf();
    let metadata = tokio::task::spawn_blocking(move || probe_generation_result(&probe_path))
        .await
        .map_err(|e| e.to_string())??;
    validate(&metadata)?;
    temp_path
        .persist(destination)
        .map_err(|e| format!("Could not finalize generated media: {}", e.error))?;
    Ok(metadata)
}

pub(super) async fn generate_video(
    api_key: &str,
    model_id: &str,
    settings: &VideoGenerationSettings,
    cancellation: &CancellationToken,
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
        let first = media_input(settings, "first_frame").first();
        let last = media_input(settings, "last_frame").first();
        if last.is_some() && first.is_none() {
            return Err("First frame is required when using a last frame".into());
        }
        if let Some(first) = first {
            instance_obj.insert("image".into(), encode_image_asset(first)?);
        }
        if let Some(last) = last {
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
    let mut parameters = json!({
        "sampleCount": 1,
        "aspectRatio": aspect_ratio,
        "resolution": resolution,
        "durationSeconds": duration_seconds,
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
    let operation = send_json(
        reqwest::Method::POST,
        &endpoint,
        api_key,
        Some(&json!({
            "instances": [instance],
            "parameters": parameters,
        })),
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

        let state = send_json(reqwest::Method::GET, &poll_url, api_key, None, cancellation).await?;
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
    let (mut file, temp_path) =
        create_temp_output(directory, ".shrimply-google-ai-video-", ".mp4").await?;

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
            let body = cancellation
                .until_cancelled(async {
                    download
                        .bytes()
                        .await
                        .map_err(|e| format!("Could not read error body: {}", e.without_url()))
                })
                .await
                .unwrap_or_default();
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
        let bytes = base64_decode(b64)
            .map_err(|e| format!("Invalid base64 video data from Google AI: {e}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("Could not save generated video: {e}"))?;
    } else {
        return Err("Google AI returned neither a video URI nor inline video bytes".into());
    }

    finish_and_probe(file, temp_path, destination, |metadata| {
        if metadata.video_streams == 0 || metadata.width == 0 || metadata.height == 0 {
            return Err("Google AI produced a file with no valid video stream".into());
        }
        Ok(())
    })
    .await
}

fn extract_interaction_audio(value: &Value) -> Option<(&str, &str)> {
    fn from_obj(obj: &Value) -> Option<(&str, &str)> {
        let data = obj.get("data").and_then(Value::as_str)?;
        let mime = obj
            .get("mime_type")
            .or_else(|| obj.get("mimeType"))
            .and_then(Value::as_str)
            .unwrap_or("audio/mpeg");
        Some((data, mime))
    }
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

fn audio_extension_for_mime(mime: &str) -> &str {
    match mime.split(';').next().unwrap_or("").trim() {
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/flac" => "flac",
        "audio/mp4" | "audio/aac" | "audio/m4a" => "m4a",
        _ => "mp3",
    }
}

pub(super) async fn generate_audio(
    api_key: &str,
    model_id: &str,
    settings: &VideoGenerationSettings,
    cancellation: &CancellationToken,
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
    let response = send_json(
        reqwest::Method::POST,
        &endpoint,
        api_key,
        Some(&json!({
            "model": model_id,
            "input": prompt,
            "store": false,
        })),
        cancellation,
    )
    .await?;

    if let Some(error) = response.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Google AI audio generation failed");
        return Err(format!("Google AI error: {message}"));
    }
    if response.get("status").and_then(Value::as_str) == Some("failed") {
        return Err("Google AI audio generation failed".into());
    }

    let (b64, mime) = extract_interaction_audio(&response)
        .ok_or("Google AI response did not contain generated audio")?;
    let bytes =
        base64_decode(b64).map_err(|e| format!("Invalid base64 audio data from Google AI: {e}"))?;
    if bytes.is_empty() {
        return Err("Google AI returned empty audio".into());
    }

    let ext = audio_extension_for_mime(mime);
    let destination = directory.join(format!("{stem}.{ext}"));
    let (mut file, temp_path) =
        create_temp_output(directory, ".shrimply-google-ai-audio-", &format!(".{ext}")).await?;
    file.write_all(&bytes)
        .await
        .map_err(|e| format!("Could not save generated audio: {e}"))?;
    let metadata = finish_and_probe(file, temp_path, &destination, |metadata| {
        if metadata.audio_streams == 0 {
            return Err("Google AI produced a file with no valid audio stream".into());
        }
        Ok(())
    })
    .await?;
    Ok((destination, metadata))
}
