use std::hash::Hasher;
use std::path::PathBuf;
use std::sync::RwLock;
use tokio::fs;

use shrimply_asset::AssetSnapshot;
use shrimply_audio_modifiers::{
    AudioModifier, AudioModifierEffect, PNEUMA_MAX_PITCH_OFFSET, PNEUMA_MAX_SPEED,
    PNEUMA_MIN_PITCH_OFFSET, PNEUMA_MIN_SPEED, VoiceChangeModifier,
};
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::AudioItem;

const CACHE_VERSION: u32 = 1;
const PNEUMA_OPUS_RATE: u32 = 48_000;
const PNEUMA_OPUS_BIT_RATE: usize = 192_000;

static SERVER_URLS: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub fn set_server_urls(urls: &[String]) {
    let next: Vec<String> = urls
        .iter()
        .map(|u| u.trim())
        .filter(|u| !u.is_empty())
        .map(str::to_owned)
        .collect();
    let mut current = SERVER_URLS
        .write()
        .expect("Pneuma server URLs lock poisoned");
    if *current != next {
        *current = next;
    }
}

async fn resolve_server_and_model(
    model: &str,
    configured: &[String],
) -> Result<(String, String), String> {
    if let Some((server, raw_model)) = shrimply_compute_client::parse_compute_model(model) {
        return Ok((server.to_owned(), raw_model.to_owned()));
    }
    let capability = format!("pneuma:{model}");
    for url in configured {
        if shrimply_compute_client::server_status(url)
            .await
            .is_ok_and(|status| status.capabilities.iter().any(|c| c == &capability))
        {
            return Ok((url.clone(), model.to_owned()));
        }
    }
    let fallback = configured
        .first()
        .cloned()
        .ok_or("Configure an Inference Server in Preferences")?;
    Ok((fallback, model.to_owned()))
}

pub(super) fn enabled(modifier: &AudioModifier) -> Option<&VoiceChangeModifier> {
    match &modifier.effect {
        AudioModifierEffect::VoiceChange(voice) if modifier.enabled => Some(voice),
        _ => None,
    }
}

pub(crate) fn source(
    item: &AudioItem,
    original: &AssetSnapshot,
    mut cancelled: impl FnMut() -> bool + Send + 'static,
) -> Result<Option<PathBuf>, String> {
    let voice_changes: Vec<_> = item.modifiers.iter().filter_map(enabled).cloned().collect();
    if voice_changes.is_empty() {
        return Ok(None);
    }

    let configured_urls = SERVER_URLS
        .read()
        .expect("Pneuma server URLs lock poisoned")
        .clone();
    let track_id = item.track_id;
    let cache_dir = project_cache_directory().join("pneuma");
    let key = shrimply_project_document::settings_hasher(&(
        cache_dir.as_os_str().as_encoded_bytes(),
        original.cache_key(),
        track_id,
        &configured_urls,
        &voice_changes,
    ))
    .finish();
    let original = original.clone();
    shrimply_dependency_queue::defer(format!("pneuma:{key:016x}"), async move {
        fs::create_dir_all(&cache_dir)
            .await
            .map_err(|e| format!("Could not create Pneuma cache: {e}"))?;
        let mut input = original.path().to_path_buf();
        for (i, voice_change) in voice_changes.iter().enumerate() {
            let (server_url, raw_model) =
                resolve_server_and_model(&voice_change.model, &configured_urls).await?;
            let hash = shrimply_project_document::settings_hasher(&(
                CACHE_VERSION,
                original.cache_key(),
                track_id,
                &server_url,
                &voice_changes[..=i],
            ))
            .finish();
            let output = cache_dir.join(format!("{hash:016x}.opus"));
            if fs::metadata(&output).await.is_ok_and(|m| m.is_file()) {
                shrimply_profiling::increment("Pneuma cache / Hit");
                input = output;
                continue;
            }
            shrimply_profiling::increment("Pneuma cache / Miss");
            let materialized;
            let staged;
            let upload = if i == 0 && original.bound_reader_identity().is_some() {
                materialized = tokio::task::spawn_blocking(tempfile::tempdir)
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())?;
                let directory = materialized.path().to_owned();
                let filename = original
                    .path()
                    .file_name()
                    .ok_or("Missing voice source filename")?
                    .to_owned();
                (staged, _) = original
                    .stage_copy_async(
                        move || {
                            tempfile::Builder::new()
                                .prefix(&filename)
                                .rand_bytes(0)
                                .tempfile_in(directory)
                        },
                        &mut cancelled,
                    )
                    .await?;
                staged.path()
            } else {
                input.as_path()
            };
            if cancelled() {
                return Err("Voice conversion canceled".into());
            }
            let cancellation = shrimply_compute_client::CancellationToken::new(&server_url)?;
            let converted = shrimply_compute_client::pneuma::convert(
                shrimply_compute_client::pneuma::ConvertRequest {
                    model: &raw_model,
                    input: upload,
                    pitch_offset: voice_change
                        .pitch_offset
                        .clamp(PNEUMA_MIN_PITCH_OFFSET, PNEUMA_MAX_PITCH_OFFSET),
                    f0_method: voice_change.f0_method.as_str(),
                    speed: voice_change.speed.clamp(PNEUMA_MIN_SPEED, PNEUMA_MAX_SPEED),
                    maintain_pitch: voice_change.maintain_pitch,
                },
                &server_url,
                &cancellation,
                || !cancelled() && original.is_current(),
            )
            .await?;
            original.ensure_current()?;
            let original = original.clone();
            input = tokio::task::spawn_blocking(move || {
                super::codec::stage_opus_file(&output, false, |staged| {
                    super::codec::transcode_bytes_to_opus(
                        &converted,
                        "audio",
                        staged,
                        Some(PNEUMA_OPUS_RATE),
                        PNEUMA_OPUS_BIT_RATE,
                    )?;
                    original.ensure_current()
                })?;
                Ok::<_, String>(output)
            })
            .await
            .map_err(|e| e.to_string())??;
        }
        Ok(input)
    })
    .map(Some)
}
