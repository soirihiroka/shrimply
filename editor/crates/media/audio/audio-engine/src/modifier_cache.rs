use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use shrimply_audio_modifiers::{AudioModifierEffect, CacheFormat, CacheModifier};
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::{
    AudioItem, AudioSource, AudioTrack, ItemAddress, Project, RepeatStrategy, Time,
    default_playback_speed,
};
use shrimply_resource_pipeline::JobContext;
pub use shrimply_resource_pipeline::baked_cache::BakeStatus as Status;
use shrimply_resource_pipeline::baked_cache::{BakeProgress as Progress, BakedCache};
use uuid::Uuid;

use super::{
    CHANNELS,
    codec::{EncodeCodec, encode_audio},
};

const MANIFEST_NAME: &str = "manifest.json";
const CACHE_VERSION: u32 = 1;
const SAMPLE_RATE: u32 = 48_000;

struct BakeInput {
    project: Project,
    settings: CacheModifier,
    duration: Time,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    kind: String,
    format: CacheFormat,
    duration: Time,
    sample_rate: u32,
    channels: u32,
}

struct ReadyEntry {
    path: PathBuf,
    duration: Time,
}

static CACHE: LazyLock<BakedCache<Uuid, BakeInput>> = LazyLock::new(|| {
    BakedCache::builder(
        "audio",
        |modifier_id| cache_directory(*modifier_id),
        |modifier_id, input: BakeInput, context| {
            bake_inner(
                input.project,
                modifier_id,
                &input.settings,
                input.duration,
                context,
            )
        },
    )
    .build()
});

pub fn status(modifier_id: Uuid) -> Status {
    CACHE.status(&modifier_id, |id| ready_entry(*id).map(|_| ()))
}

pub fn bake(project: Project, address: ItemAddress, modifier_id: Uuid) -> Result<(), String> {
    CACHE.bake(modifier_id, || {
        let (project, settings, duration) = bake_project(project, &address, modifier_id)?;
        let total = duration.as_sample_frame(SAMPLE_RATE);
        Ok((
            BakeInput {
                project,
                settings,
                duration,
            },
            total,
        ))
    })
}

pub fn invalidate(modifier_id: Uuid) -> Result<(), String> {
    CACHE.invalidate(&modifier_id)
}

pub(crate) fn effective_item(item: &AudioItem) -> Result<Option<AudioItem>, String> {
    let mut ready = None;
    for (index, modifier) in item.modifiers.iter().enumerate().rev() {
        if !modifier.enabled
            || !matches!(modifier.effect, AudioModifierEffect::Cache(_))
            || !cache_directory(modifier.id).exists()
        {
            continue;
        }
        ready = Some((index, ready_entry(modifier.id)?));
        break;
    }
    let Some((index, entry)) = ready else {
        return Ok(None);
    };
    let mut effective = item.clone();
    effective.file = entry.path.into();
    effective.source = AudioSource::Media;
    effective.track_id = 0;
    effective.time_offset = Time::ZERO;
    effective.source_duration = entry.duration;
    effective.playback_speed = default_playback_speed();
    effective.repeat_strategy = RepeatStrategy::Empty;
    effective.modifiers = item.modifiers[index + 1..].to_vec();
    Ok(Some(effective))
}

fn bake_project(
    mut project: Project,
    address: &ItemAddress,
    modifier_id: Uuid,
) -> Result<(Project, CacheModifier, Time), String> {
    let item = project
        .audio_item(address)
        .ok_or_else(|| "audio cache item no longer exists".to_string())?;
    let index = item
        .modifiers
        .iter()
        .position(|modifier| modifier.id == modifier_id)
        .ok_or_else(|| "audio cache modifier no longer exists".to_string())?;
    let AudioModifierEffect::Cache(settings) = &item.modifiers[index].effect else {
        return Err("selected audio modifier is not a cache".to_string());
    };
    let settings = settings.clone();
    let duration = item.end.saturating_sub(item.start);
    if duration == Time::ZERO {
        return Err("cannot cache an empty audio item".to_string());
    }
    let mut item = item.clone();
    item.start = Time::ZERO;
    item.end = duration;
    item.modifiers.truncate(index);
    item.gain = Default::default();
    item.transitions = Default::default();
    project.caption_tracks.clear();
    project.video_tracks.clear();
    project.audio_tracks = vec![AudioTrack {
        items: vec![item],
        ..Default::default()
    }];
    Ok((project, settings, duration))
}

fn bake_inner(
    project: Project,
    modifier_id: Uuid,
    settings: &CacheModifier,
    duration: Time,
    context: &JobContext<Progress>,
) -> Result<(), String> {
    if context.is_cancelled() {
        return Err("audio cache bake cancelled".to_string());
    }
    let root = project_cache_directory().join("modifiers");
    fs::create_dir_all(&root).map_err(|error| format!("could not create cache folder: {error}"))?;
    let temporary = root.join(format!(
        ".{}-{}",
        modifier_id.simple(),
        Uuid::new_v4().simple()
    ));
    fs::create_dir(&temporary)
        .map_err(|error| format!("could not create temporary cache folder: {error}"))?;
    let result = (|| {
        let total = duration.as_sample_frame(SAMPLE_RATE);
        let samples = super::streaming::mix_project_offline(&project, SAMPLE_RATE, |done, _| {
            context.report(Progress {
                completed: done,
                total,
            })
        })?;
        if context.is_cancelled() {
            return Err("audio cache bake cancelled".to_string());
        }
        let path = temporary.join(media_name(settings.format));
        let codec = match settings.format {
            CacheFormat::Opus => EncodeCodec::Opus {
                bit_rate: settings.opus_quality.bitrate(),
            },
            CacheFormat::Flac => EncodeCodec::Flac,
        };
        encode_audio(&path, &samples, SAMPLE_RATE, codec)?;
        let manifest = Manifest {
            version: CACHE_VERSION,
            kind: "audio".to_string(),
            format: settings.format,
            duration,
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS as u32,
        };
        fs::write(
            temporary.join(MANIFEST_NAME),
            serde_json::to_vec(&manifest)
                .map_err(|error| format!("could not encode audio cache manifest: {error}"))?,
        )
        .map_err(|error| format!("could not write audio cache manifest: {error}"))?;
        CACHE.commit(&modifier_id, context, &temporary)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&temporary);
    }
    result
}

fn ready_entry(modifier_id: Uuid) -> Result<ReadyEntry, String> {
    let directory = cache_directory(modifier_id);
    let bytes = fs::read(directory.join(MANIFEST_NAME))
        .map_err(|error| format!("audio cache is missing its manifest: {error}"))?;
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|error| format!("audio cache manifest is invalid: {error}"))?;
    if manifest.version != CACHE_VERSION || manifest.kind != "audio" {
        return Err("audio cache version is unsupported; invalidate and rebake it".to_string());
    }
    if manifest.sample_rate != SAMPLE_RATE || manifest.channels != CHANNELS as u32 {
        return Err("audio cache layout is unsupported; invalidate and rebake it".to_string());
    }
    let path = directory.join(media_name(manifest.format));
    if !path.is_file() {
        return Err("audio cache media is missing".to_string());
    }
    Ok(ReadyEntry {
        path,
        duration: manifest.duration,
    })
}

fn cache_directory(modifier_id: Uuid) -> PathBuf {
    project_cache_directory()
        .join("modifiers")
        .join(modifier_id.simple().to_string())
}

fn media_name(format: CacheFormat) -> &'static str {
    match format {
        CacheFormat::Opus => "audio.opus",
        CacheFormat::Flac => "audio.flac",
    }
}
