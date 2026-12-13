use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};

use shrimply_asset::AssetSnapshot;
use shrimply_audio_modifiers::{
    AudioModifierEffect, PNEUMA_MAX_PITCH_OFFSET, PNEUMA_MAX_SPEED, PNEUMA_MIN_PITCH_OFFSET,
    PNEUMA_MIN_SPEED,
};
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::AudioItem;

const CACHE_VERSION: u32 = 1;
const PNEUMA_OPUS_RATE: u32 = 48_000;
const PNEUMA_OPUS_BIT_RATE: usize = 192_000;
const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8787";

static SERVER_URL: LazyLock<RwLock<String>> =
    LazyLock::new(|| RwLock::new(DEFAULT_SERVER_URL.to_string()));

pub fn set_server_url(url: &str) {
    let url = url.trim();
    let mut current = SERVER_URL.write().expect("Pneuma server URL lock poisoned");
    if *current != url {
        *current = url.to_string();
    }
}

pub fn server_url() -> String {
    SERVER_URL
        .read()
        .expect("Pneuma server URL lock poisoned")
        .clone()
}

pub(crate) fn source(
    item: &AudioItem,
    original: &AssetSnapshot,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Option<PathBuf>, String> {
    let voice_changes: Vec<_> = item
        .modifiers
        .iter()
        .filter(|m| m.enabled)
        .filter_map(|m| match &m.effect {
            AudioModifierEffect::VoiceChange(v) => Some(v.as_ref()),
            _ => None,
        })
        .collect();
    if voice_changes.is_empty() {
        return Ok(None);
    }

    let cache_dir = project_cache_directory().join("pneuma");
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Could not create Pneuma cache: {e}"))?;
    let server_url = server_url();
    let mut input = original.path().to_path_buf();
    let mut cumulative = Vec::with_capacity(voice_changes.len());
    for voice_change in voice_changes {
        cumulative.push(voice_change);
        let hash = super::json_hash(&(
            CACHE_VERSION,
            original.cache_key(),
            item.track_id,
            &server_url,
            &cumulative,
        ));
        let output = cache_dir.join(format!("{hash:016x}.opus"));
        if output.is_file() {
            shrimply_profiling::increment("Pneuma cache / Hit");
            input = output;
            continue;
        }
        shrimply_profiling::increment("Pneuma cache / Miss");
        let materialized;
        let upload = if cumulative.len() == 1 && original.bound_reader_identity().is_some() {
            materialized = tempfile::tempdir().map_err(|e| e.to_string())?;
            let filename = original
                .path()
                .file_name()
                .ok_or("Missing voice source filename")?;
            let path = materialized.path().join(filename);
            original.copy_verified(fs::File::create(&path).map_err(|e| e.to_string())?)?;
            path
        } else {
            input.clone()
        };
        if cancelled() {
            return Err("Voice conversion canceled".into());
        }
        let cancellation = shrimply_compute_client::CancellationToken::new(&server_url)?;
        let converted = shrimply_compute_client::pneuma::convert(
            shrimply_compute_client::pneuma::ConvertRequest {
                model: &voice_change.model,
                input: &upload,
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
        )?;
        let mut downloaded = tempfile::Builder::new()
            .prefix("shrimply-pneuma-")
            .suffix(".audio")
            .tempfile()
            .map_err(|e| format!("Could not create Pneuma download: {e}"))?;
        downloaded
            .write_all(&converted)
            .map_err(|e| format!("Could not store Pneuma download: {e}"))?;
        original.ensure_current()?;
        let temporary = cache_dir.join(format!(
            ".{hash:016x}.{}.opus",
            uuid::Uuid::new_v4().simple()
        ));
        if let Err(error) = super::codec::transcode_to_opus(
            downloaded.path(),
            &temporary,
            Some(PNEUMA_OPUS_RATE),
            PNEUMA_OPUS_BIT_RATE,
        ) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        original.ensure_current()?;
        fs::rename(&temporary, &output)
            .map_err(|e| format!("Could not finish Pneuma cache file: {e}"))?;
        input = output;
    }
    Ok(Some(input))
}
