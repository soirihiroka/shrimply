//! Unified audio & visual modifier cache presentation, editing, and status polling.

use std::collections::HashMap;
use std::path::PathBuf;

use shrimply_audio_modifiers::{
    AudioModifierEffect, CacheFormat, CacheModifier as AudioCacheModifier, OpusCacheQuality,
};
use shrimply_editor_state::player_state::{self, ProjectChange};
use shrimply_project_document::project::ItemAddress;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    cache::{CacheModifier as VisualCacheModifier, CacheQuality},
};
use uuid::Uuid;

use crate::{
    AnalysisControlPresentation, AnalysisTooltip, ControlKind, InspectorControl,
    InspectorController, InspectorSection, InspectorTarget,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CacheStatus {
    Missing,
    Baking { completed: u64, total: u64 },
    Ready,
    Failed(String),
}

pub(crate) fn cache_analysis(status: CacheStatus) -> AnalysisControlPresentation {
    let (label, progress, tooltip, baking) = match status {
        CacheStatus::Missing => ("Bake", -1.0, String::new(), false),
        CacheStatus::Baking { completed, total } => (
            "Baking…",
            if total == 0 {
                -1.0
            } else {
                completed as f64 / total as f64
            },
            String::new(),
            true,
        ),
        CacheStatus::Ready => ("Rebake", -1.0, String::new(), false),
        CacheStatus::Failed(error) => ("Bake", -1.0, error, false),
    };
    AnalysisControlPresentation {
        label: label.into(),
        progress,
        tooltip: AnalysisTooltip::RawError(tooltip),
        sensitive: true,
        running: baking,
        cancelling: false,
        terminal: !baking,
        suggested: !baking,
    }
}

#[derive(Default)]
pub(crate) struct ActiveCaches {
    project_path: PathBuf,
    items: HashMap<(ItemAddress, Uuid), CacheStatus>,
}

const AUDIO_FORMATS: &[(&str, &str)] = &[
    ("opus_compact", "Opus · Compact"),
    ("opus_balanced", "Opus · Balanced"),
    ("opus_high", "Opus · High"),
    ("flac", "FLAC · Lossless"),
];

const VISUAL_FORMATS: &[(&str, &str)] = &[
    ("compact", "H.265 · Compact"),
    ("balanced", "H.265 · Balanced"),
    ("high", "H.265 · High"),
    ("lossless", "H.265 · Lossless"),
];

fn cache_section(
    cache_kind: ControlKind,
    format_path: String,
    bake_path: String,
    value: &str,
    options: &[(&str, &str)],
    status: CacheStatus,
    id: Uuid,
    commit: &'static str,
) -> InspectorSection {
    let analysis = cache_analysis(status);
    let baking = analysis.running;
    let mut section = InspectorSection::default();
    section.add(
        InspectorControl::new(ControlKind::CacheFormat, format_path, "Format")
            .target(id)
            .value(value)
            .choices(
                options.iter().map(|&(k, _)| k.to_string()).collect(),
                options.iter().map(|&(_, l)| l.to_string()).collect(),
            )
            .sensitive(!baking)
            .immediate_commit(commit),
    );
    section.add(
        InspectorControl::new(cache_kind, bake_path, "")
            .target(id)
            .value(&analysis.label)
            .tooltip(analysis.tooltip.as_str()),
    );
    section
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn audio_cache_presentation(value: &AudioCacheModifier, id: Uuid) -> InspectorSection {
    let key = match (value.format, value.opus_quality) {
        (CacheFormat::Flac, _) => "flac",
        (CacheFormat::Opus, OpusCacheQuality::Compact) => "opus_compact",
        (CacheFormat::Opus, OpusCacheQuality::Balanced) => "opus_balanced",
        (CacheFormat::Opus, OpusCacheQuality::High) => "opus_high",
    };
    cache_section(
        ControlKind::AudioCache,
        String::new(),
        String::new(),
        key,
        AUDIO_FORMATS,
        cache_status_for(
            &ItemAddress::Audio {
                sequence_path: Vec::new(),
                track_id: Uuid::nil(),
                item_id: Uuid::nil(),
            },
            id,
        ),
        id,
        "audio-cache-format",
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn visual_cache_presentation(
    value: &VisualCacheModifier,
    index: usize,
    id: Uuid,
    address: &ItemAddress,
) -> InspectorSection {
    let base = format!("/modifiers/{index}/effect/effect/config");
    let key = crate::present::enum_text(value.quality);
    cache_section(
        ControlKind::VisualCache,
        format!("{base}/quality"),
        format!("{base}/bake"),
        &key,
        VISUAL_FORMATS,
        cache_status_for(address, id),
        id,
        "visual-cache-format",
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cache_status_for(address: &ItemAddress, id: Uuid) -> CacheStatus {
    match address {
        ItemAddress::Audio { .. } => match shrimply_audio_engine::modifier_cache::status(id) {
            shrimply_audio_engine::modifier_cache::Status::Missing => CacheStatus::Missing,
            shrimply_audio_engine::modifier_cache::Status::Baking { completed, total } => {
                CacheStatus::Baking { completed, total }
            }
            shrimply_audio_engine::modifier_cache::Status::Ready => CacheStatus::Ready,
            shrimply_audio_engine::modifier_cache::Status::Failed(error) => {
                CacheStatus::Failed(error)
            }
        },
        ItemAddress::Video { .. } => {
            match shrimply_visual_core::modifier_cache::status(address, id) {
                shrimply_visual_core::modifier_cache::Status::Missing => CacheStatus::Missing,
                shrimply_visual_core::modifier_cache::Status::Baking { completed, total } => {
                    CacheStatus::Baking { completed, total }
                }
                shrimply_visual_core::modifier_cache::Status::Ready => CacheStatus::Ready,
                shrimply_visual_core::modifier_cache::Status::Failed(error) => {
                    CacheStatus::Failed(error)
                }
            }
        }
        _ => CacheStatus::Failed("cache requires an audio or video item".into()),
    }
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn observe_cache(&self, target: &InspectorTarget, id: Uuid) -> CacheStatus {
        let InspectorTarget::Item(address) = target else {
            return CacheStatus::Failed("cache requires an item".into());
        };
        let status = cache_status_for(address, id);
        if matches!(status, CacheStatus::Baking { .. }) {
            let mut active = self.cache_transitions.borrow_mut();
            let path = shrimply_project_document::project::active_project_path();
            if active.project_path != path {
                active.items.clear();
                active.project_path = path;
            }
            active
                .items
                .entry((address.clone(), id))
                .or_insert_with(|| status.clone());
        }
        status
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_caches(&self) -> bool {
        let mut active = self.cache_transitions.borrow_mut();
        if active.project_path != shrimply_project_document::project::active_project_path() {
            active.items.clear();
            return false;
        }
        let project = self.project.borrow();
        let (mut changed, mut audio_done, mut video_done) = (false, false, false);
        active.items.retain(|(address, id), previous| {
            let exists = match address {
                ItemAddress::Audio { .. } => project
                    .audio_item(address)
                    .is_some_and(|i| i.modifiers.iter().any(|m| m.id == *id)),
                ItemAddress::Video { .. } => project
                    .video_item(address)
                    .is_some_and(|i| i.modifiers.iter().any(|m| m.id == *id)),
                _ => false,
            };
            if !exists {
                return false;
            }
            let status = cache_status_for(address, *id);
            changed |= *previous != status;
            let baking = matches!(status, CacheStatus::Baking { .. });
            *previous = status;
            if !baking {
                match address {
                    ItemAddress::Audio { .. } => audio_done = true,
                    ItemAddress::Video { .. } => video_done = true,
                    _ => {}
                }
            }
            baking
        });
        drop(project);
        drop(active);
        if audio_done || video_done {
            player_state::refresh_project(
                &self.player_state,
                ProjectChange {
                    audio: audio_done,
                    audio_waveforms: audio_done,
                    video: video_done,
                    inspector: true,
                    ..Default::default()
                },
            );
        }
        changed
    }

    pub(crate) fn set_cache_format(
        &self,
        target: &InspectorTarget,
        id: Uuid,
        value: &str,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("cache format requires an item".into());
        };
        let mut project = self.project.borrow_mut();
        let (changed, commit) = match address {
            ItemAddress::Audio { .. } => {
                let cache = project
                    .audio_item_mut(address)
                    .and_then(|item| item.modifiers.iter_mut().find(|m| m.id == id))
                    .and_then(|m| match &mut m.effect {
                        AudioModifierEffect::Cache(cache) => Some(cache),
                        _ => None,
                    })
                    .ok_or("audio cache modifier is no longer available")?;
                let (format, quality) = match value {
                    "opus_compact" => (CacheFormat::Opus, OpusCacheQuality::Compact),
                    "opus_balanced" => (CacheFormat::Opus, OpusCacheQuality::Balanced),
                    "opus_high" => (CacheFormat::Opus, OpusCacheQuality::High),
                    "flac" => (CacheFormat::Flac, cache.opus_quality),
                    _ => return Err(format!("unknown audio cache preset: {value}")),
                };
                let changed = cache.format != format || cache.opus_quality != quality;
                cache.format = format;
                cache.opus_quality = quality;
                (changed, "audio-cache-format")
            }
            ItemAddress::Video { .. } => {
                let quality: CacheQuality =
                    serde_json::from_value(serde_json::Value::String(value.to_string()))
                        .map_err(|_| format!("unknown visual cache quality: {value}"))?;
                let cache = project
                    .video_item_mut(address)
                    .and_then(|item| item.modifiers.iter_mut().find(|m| m.id == id))
                    .and_then(|m| match &mut m.effect {
                        ModifierEffect::Raster(e) => match &mut **e {
                            RasterModifierEffect::Cache(c) => Some(c),
                            _ => None,
                        },
                        _ => None,
                    })
                    .ok_or("visual cache modifier is no longer available")?;
                let changed = cache.quality != quality;
                cache.quality = quality;
                (changed, "visual-cache-format")
            }
            _ => return Err("cache format requires an audio or video item".into()),
        };
        if changed {
            shrimply_project_document::project::commit_edit(&project, commit);
            drop(project);
            player_state::refresh_project(
                &self.player_state,
                ProjectChange {
                    inspector: true,
                    ..Default::default()
                },
            );
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn toggle_cache(&self, target: &InspectorTarget, id: Uuid) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("cache requires an audio or video item".into());
        };
        let is_audio = matches!(address, ItemAddress::Audio { .. });
        let baking = matches!(cache_status_for(address, id), CacheStatus::Baking { .. });
        if is_audio {
            if baking {
                shrimply_audio_engine::modifier_cache::invalidate(id)?;
            } else {
                shrimply_audio_engine::modifier_cache::bake(
                    self.project.borrow().clone(),
                    address.clone(),
                    id,
                )?;
            }
        } else {
            let project = self.project.borrow();
            let exists = project.video_item(address).is_some_and(|item| {
                item.modifiers.iter().any(|m| {
                    m.id == id && matches!(&m.effect, ModifierEffect::Raster(e) if matches!(&**e, RasterModifierEffect::Cache(_)))
                })
            });
            if !exists {
                return Err("visual cache modifier is no longer available".into());
            }
            if baking {
                drop(project);
                shrimply_visual_core::modifier_cache::invalidate(address, id)?;
            } else {
                let bake = self
                    .analysis_backend
                    .visual_cache
                    .ok_or("visual cache baking is unavailable on this renderer")?;
                let cloned = project.clone();
                drop(project);
                bake(cloned, address.clone(), id)?;
            }
        }
        self.observe_cache(target, id);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                audio: is_audio,
                audio_waveforms: is_audio,
                video: !is_audio,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}
