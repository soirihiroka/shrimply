use super::CatalogEntry;
use serde_json::{Value, json};
use shrimply_asset::Asset;
use shrimply_compute_client::CancellationToken;
use shrimply_video_generation::{
    GenerationResult, MediaAsset, VideoGenerationSettings, VideoGenerationValue,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use tokio::io::AsyncWriteExt;

const API_HOST: &str = "generativelanguage.googleapis.com";
const API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const MODEL_LIST_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const FILE_POLL_INTERVAL: Duration = Duration::from_secs(3);
const MAXIMUM_POLL_ATTEMPTS: usize = 240;
const MAXIMUM_MEDIA_BYTES: usize = 20 * 1024 * 1024;
const MAXIMUM_MODEL_PAGES: usize = 20;
const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

enum MediaPayload<'a> {
    Uri { uri: &'a str, mime_type: &'a str },
    Inline { data: &'a str, mime_type: &'a str },
}

impl<'a> MediaPayload<'a> {
    fn mime_type(&self) -> &'a str {
        match self {
            Self::Uri { mime_type, .. } | Self::Inline { mime_type, .. } => mime_type,
        }
    }
}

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
            .timeout(Duration::from_secs(600))
            .build()
            .expect("Google AI HTTP client")
    })
}

fn report_progress(
    cancellation: &CancellationToken,
    on_progress: &mut impl FnMut(&str) -> bool,
    message: &str,
) -> Result<(), String> {
    if !on_progress(message) {
        cancellation.cancel();
        return Err("Generation cancelled".into());
    }
    Ok(())
}

async fn sleep_cancellable(
    duration: Duration,
    cancellation: &CancellationToken,
) -> Result<(), String> {
    cancellation
        .until_cancelled(async {
            tokio::time::sleep(duration).await;
            Ok(())
        })
        .await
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

fn interaction_error(value: &Value) -> Option<String> {
    if let Some(errors) = value.get("errors").and_then(Value::as_array) {
        let messages: Vec<&str> = errors
            .iter()
            .filter_map(|e| e.get("message").and_then(Value::as_str))
            .filter(|m| !m.is_empty())
            .collect();
        if !messages.is_empty() {
            return Some(messages.join("; "));
        }
    }
    value
        .get("error")
        .and_then(|e| {
            e.get("message")
                .and_then(Value::as_str)
                .or_else(|| e.as_str())
        })
        .filter(|m| !m.is_empty())
        .map(str::to_owned)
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

fn encode_image_part(asset: &MediaAsset) -> Result<Value, String> {
    let data = asset.value.read()?;
    if data.len() > MAXIMUM_MEDIA_BYTES {
        return Err("Reference image exceeds 20 MiB".into());
    }
    Ok(json!({
        "type": "image",
        "data": base64_encode(&data),
        "mime_type": image_mime_type(asset.value.path()),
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

fn number_input(settings: &VideoGenerationSettings, key: &str) -> Option<i64> {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Number { value }) => {
            Some(panko_core::fraction_as_f64(*value).round() as i64)
        }
        _ => None,
    }
}

fn media_input<'a>(settings: &'a VideoGenerationSettings, key: &str) -> &'a [MediaAsset] {
    match settings.inputs.get(key) {
        Some(VideoGenerationValue::Media { items }) => items.as_slice(),
        _ => &[],
    }
}

fn has_string(value: &Value, key: &str, needle: &str) -> bool {
    value
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .any(|s| s.eq_ignore_ascii_case(needle))
        })
}

fn classify_model(item: &Value) -> Option<CatalogEntry> {
    let raw_name = item.get("name").and_then(Value::as_str)?;
    let id = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
    if id.is_empty() {
        return None;
    }
    let id_lower = id.to_ascii_lowercase();
    let description = item
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if description.contains("shut down") || description.contains("deprecated") {
        return None;
    }
    if [
        "realtime",
        "live",
        "genie",
        "veo",
        "native-audio",
        "tts",
        "transcribe",
        "embed",
        "robotics",
    ]
    .iter()
    .any(|token| id_lower.contains(token))
    {
        return None;
    }
    if let Some(methods) = item
        .get("supportedGenerationMethods")
        .and_then(Value::as_array)
        && !methods.is_empty()
        && !methods.iter().filter_map(Value::as_str).any(|m| {
            m.eq_ignore_ascii_case("createInteraction") || m.eq_ignore_ascii_case("generateContent")
        })
    {
        return None;
    }

    let label = item
        .get("displayName")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
        .to_owned();

    let outputs_video = has_string(item, "outputModalities", "video")
        || has_string(item, "output_modalities", "video");
    let outputs_audio = has_string(item, "outputModalities", "audio")
        || has_string(item, "output_modalities", "audio");

    let is_video = outputs_video
        || id_lower.contains("omni")
        || (description.contains("video generation")
            && !description.contains("real-time")
            && !description.contains("interactive world"));
    if is_video {
        return Some(CatalogEntry {
            model: shrimply_video_generation::google_ai::video_model(id.to_owned(), label),
            installed: true,
        });
    }

    let is_audio = outputs_audio
        || id_lower.starts_with("lyria")
        || (description.contains("music generation") && !description.contains("real-time"));
    if is_audio {
        return Some(CatalogEntry {
            model: shrimply_video_generation::google_ai::audio_model(id.to_owned(), label),
            installed: true,
        });
    }
    None
}

async fn execute_json(
    req: reqwest::RequestBuilder,
    cancellation: Option<&CancellationToken>,
) -> Result<Value, String> {
    let send = async {
        req.send()
            .await
            .map_err(|e| format!("Google AI request failed: {}", e.without_url()))
    };
    let response = match cancellation {
        Some(token) => token.until_cancelled(send).await?,
        None => send.await?,
    };
    let status = response.status();
    let read = async {
        response
            .bytes()
            .await
            .map_err(|e| format!("Could not read Google AI response: {}", e.without_url()))
    };
    let bytes = match cancellation {
        Some(token) => token.until_cancelled(read).await?,
        None => read.await?,
    };
    if !status.is_success() {
        return Err(api_error(status, &bytes));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("Invalid Google AI JSON response: {e}"))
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
    execute_json(req, Some(cancellation)).await
}

pub(super) async fn list_models(api_key: String) -> Result<Vec<CatalogEntry>, String> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut page_token: Option<String> = None;

    for _ in 0..MAXIMUM_MODEL_PAGES {
        let mut req = http_client()
            .get(format!("{API_BASE}/models"))
            .timeout(MODEL_LIST_TIMEOUT)
            .header("x-goog-api-key", &api_key)
            .query(&[("pageSize", "1000")]);
        if let Some(token) = &page_token {
            req = req.query(&[("pageToken", token.as_str())]);
        }
        let body = execute_json(req, None).await?;
        if let Some(models) = body.get("models").and_then(Value::as_array) {
            for item in models {
                if let Some(entry) = classify_model(item)
                    && seen.insert(entry.model.id.clone())
                {
                    entries.push(entry);
                }
            }
        }
        page_token = body
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if page_token.is_none() {
            break;
        }
    }

    Ok(entries)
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

async fn run_interaction(
    api_key: &str,
    body: &Value,
    cancellation: &CancellationToken,
    mut on_progress: impl FnMut(&str) -> bool,
    progress_label: &str,
) -> Result<Value, String> {
    report_progress(cancellation, &mut on_progress, progress_label)?;
    let endpoint = format!("{API_BASE}/interactions");
    let mut interaction = send_json(
        reqwest::Method::POST,
        &endpoint,
        api_key,
        Some(body),
        cancellation,
    )
    .await?;

    let mut attempts = 0;
    while interaction.get("status").and_then(Value::as_str) == Some("in_progress") {
        if let Some(message) = interaction_error(&interaction) {
            return Err(format!("Google AI error: {message}"));
        }
        if attempts >= MAXIMUM_POLL_ATTEMPTS {
            return Err("Google AI generation timed out".into());
        }
        attempts += 1;
        let raw_id = interaction
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or("Google AI did not return an interaction ID")?;
        let id = raw_id
            .strip_prefix("interactions/")
            .unwrap_or(raw_id)
            .to_owned();
        report_progress(cancellation, &mut on_progress, progress_label)?;
        sleep_cancellable(POLL_INTERVAL, cancellation).await?;
        let poll_url = format!("{API_BASE}/interactions/{id}");
        interaction =
            send_json(reqwest::Method::GET, &poll_url, api_key, None, cancellation).await?;
    }

    if let Some(message) = interaction_error(&interaction) {
        return Err(format!("Google AI error: {message}"));
    }
    match interaction.get("status").and_then(Value::as_str) {
        Some("completed") | None => Ok(interaction),
        Some("cancelled") => Err("Generation cancelled".into()),
        Some("failed") => Err("Google AI generation failed".into()),
        Some(status) => Err(format!("Google AI generation ended with status: {status}")),
    }
}

fn extract_step_media<'a>(
    value: &'a Value,
    media_type: &str,
    default_mime: &'a str,
) -> Option<MediaPayload<'a>> {
    let steps = value.get("steps").and_then(Value::as_array)?;
    for step in steps.iter().rev() {
        if step
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind != "model_output")
        {
            continue;
        }
        let Some(content) = step.get("content").and_then(Value::as_array) else {
            continue;
        };
        for item in content.iter().rev() {
            if item.get("type").and_then(Value::as_str) != Some(media_type) {
                continue;
            }
            let mime_type = item
                .get("mime_type")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or(default_mime);
            if let Some(uri) = item
                .get("uri")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                return Some(MediaPayload::Uri { uri, mime_type });
            }
            if let Some(data) = item
                .get("data")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                return Some(MediaPayload::Inline { data, mime_type });
            }
        }
    }
    None
}

fn is_google_ai_url(uri: &str) -> bool {
    reqwest::Url::parse(uri)
        .ok()
        .is_some_and(|u| u.scheme() == "https" && u.host_str() == Some(API_HOST))
}

fn files_api_id(uri: &str) -> Option<&str> {
    let rest = if let Some(rest) = uri.strip_prefix("files/") {
        rest
    } else if is_google_ai_url(uri) {
        let (_, rest) = uri.split_once("/files/")?;
        rest
    } else {
        return None;
    };
    rest.split([':', '?', '/']).next().filter(|s| !s.is_empty())
}

async fn write_media(
    api_key: &str,
    payload: MediaPayload<'_>,
    file: &mut tokio::fs::File,
    cancellation: &CancellationToken,
    mut on_progress: impl FnMut(&str) -> bool,
) -> Result<(), String> {
    match payload {
        MediaPayload::Uri { uri, .. } => {
            let download_url = if let Some(file_id) = files_api_id(uri) {
                let status_url = format!("{API_BASE}/files/{file_id}");
                let mut attempts = 0;
                loop {
                    let meta = send_json(
                        reqwest::Method::GET,
                        &status_url,
                        api_key,
                        None,
                        cancellation,
                    )
                    .await?;
                    match meta.get("state").and_then(Value::as_str) {
                        Some("FAILED") => {
                            let detail = interaction_error(&meta).unwrap_or_else(|| {
                                "Google AI failed to prepare generated media".into()
                            });
                            return Err(detail);
                        }
                        Some("PROCESSING") => {
                            if attempts >= MAXIMUM_POLL_ATTEMPTS {
                                return Err("Google AI timed out preparing generated media".into());
                            }
                            attempts += 1;
                            report_progress(
                                cancellation,
                                &mut on_progress,
                                "Finalizing media on Google AI…",
                            )?;
                            sleep_cancellable(FILE_POLL_INTERVAL, cancellation).await?;
                        }
                        _ => break,
                    }
                }
                format!("{API_BASE}/files/{file_id}:download?alt=media")
            } else {
                uri.to_owned()
            };
            report_progress(
                cancellation,
                &mut on_progress,
                "Downloading media from Google AI…",
            )?;
            let mut req = http_client().get(&download_url);
            if is_google_ai_url(&download_url) {
                req = req.header("x-goog-api-key", api_key);
            }
            let mut download = cancellation
                .until_cancelled(async {
                    req.send().await.map_err(|e| {
                        format!("Could not download generated media: {}", e.without_url())
                    })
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
                        .map_err(|e| format!("Could not read generated media: {}", e.without_url()))
                })
                .await?
            {
                file.write_all(&chunk)
                    .await
                    .map_err(|e| format!("Could not save generated media: {e}"))?;
            }
        }
        MediaPayload::Inline { data, .. } => {
            let bytes = base64_decode(data)
                .map_err(|e| format!("Invalid base64 media data from Google AI: {e}"))?;
            if bytes.is_empty() {
                return Err("Google AI returned empty media".into());
            }
            file.write_all(&bytes)
                .await
                .map_err(|e| format!("Could not save generated media: {e}"))?;
        }
    }
    Ok(())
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

fn build_input(prompt: &str, images: &[&MediaAsset]) -> Result<Value, String> {
    if images.is_empty() {
        return Ok(json!(prompt));
    }
    let mut parts = Vec::with_capacity(images.len() + 1);
    for asset in images {
        parts.push(encode_image_part(asset)?);
    }
    parts.push(json!({ "type": "text", "text": prompt }));
    Ok(Value::Array(parts))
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
    let duration = number_input(settings, "duration")
        .unwrap_or(10)
        .clamp(3, 15);
    let mut images = Vec::new();
    let mut task: Option<&str> = None;
    if workflow == "i2v" {
        let first = media_input(settings, "first_frame").first();
        let last = media_input(settings, "last_frame").first();
        if last.is_some() && first.is_none() {
            return Err("First frame is required when using a last frame".into());
        }
        if first.is_some() && last.is_some() && duration > 10 {
            return Err("First/last frame transitions support up to 10 seconds".into());
        }
        if let Some(first) = first {
            images.push(first);
            task = Some("image_to_video");
        }
        if let Some(last) = last {
            images.push(last);
        }
    } else if workflow == "ref2v" {
        let refs = media_input(settings, "references");
        if refs.is_empty() {
            return Err("At least one reference image is required".into());
        }
        images.extend(refs.iter());
        task = Some("reference_to_video");
    }

    let aspect_ratio = match select_input(settings, "aspect_ratio") {
        "9:16" => "9:16",
        _ => "16:9",
    };
    let resolution = match select_input(settings, "resolution") {
        "360p" => "360p",
        "1080p" => "1080p",
        "4k" => "4k",
        _ => "720p",
    };

    let mut body = json!({
        "model": model_id,
        "input": build_input(prompt, &images)?,
        "response_format": {
            "type": "video",
            "delivery": "uri",
            "aspect_ratio": aspect_ratio,
            "resolution": resolution,
            "duration": format!("{duration}s"),
        },
    });
    if let Some(task) = task {
        body.as_object_mut().expect("request object").insert(
            "generation_config".into(),
            json!({ "video_config": { "task": task } }),
        );
    }

    let response = run_interaction(
        api_key,
        &body,
        cancellation,
        &mut on_progress,
        "Generating video with Google AI…",
    )
    .await?;

    let payload = extract_step_media(&response, "video", "video/mp4")
        .ok_or("Google AI response did not contain generated video")?;
    let directory = destination.parent().unwrap_or_else(|| Path::new("."));
    let (mut file, temp_path) =
        create_temp_output(directory, ".shrimply-google-ai-video-", ".mp4").await?;
    write_media(api_key, payload, &mut file, cancellation, on_progress).await?;

    finish_and_probe(file, temp_path, destination, |metadata| {
        if metadata.video_streams == 0 || metadata.width == 0 || metadata.height == 0 {
            return Err("Google AI produced a file with no valid video stream".into());
        }
        Ok(())
    })
    .await
}

fn audio_extension_for_mime(mime: &str) -> &str {
    let media_type = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match media_type.as_str() {
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/ogg" | "audio/opus" | "audio/ogg_opus" => "ogg",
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
    let images: Vec<&MediaAsset> = media_input(settings, "image").iter().take(1).collect();
    let body = json!({
        "model": model_id,
        "input": build_input(prompt, &images)?,
        "response_format": { "type": "audio" },
    });

    let response = run_interaction(
        api_key,
        &body,
        cancellation,
        &mut on_progress,
        "Generating audio with Google AI…",
    )
    .await?;

    let payload = extract_step_media(&response, "audio", "audio/mp3")
        .ok_or("Google AI response did not contain generated audio")?;
    let ext = audio_extension_for_mime(payload.mime_type());
    let destination = directory.join(format!("{stem}.{ext}"));
    let (mut file, temp_path) =
        create_temp_output(directory, ".shrimply-google-ai-audio-", &format!(".{ext}")).await?;
    write_media(api_key, payload, &mut file, cancellation, on_progress).await?;

    let metadata = finish_and_probe(file, temp_path, &destination, |metadata| {
        if metadata.audio_streams == 0 {
            return Err("Google AI produced a file with no valid audio stream".into());
        }
        Ok(())
    })
    .await?;
    Ok((destination, metadata))
}
