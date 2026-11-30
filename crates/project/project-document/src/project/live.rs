use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use shrimply_math_core::{Fraction, Time};
use shrimply_project_types::{
    DeviceFeatureValue, LiveDeviceDescriptor, LiveTelemetryMap, RecordedFeatureTelemetry,
};
use shrimply_property_model::timeline_value::{TimelineBase, TimelineValue};

use super::{AudioItem, AudioSource, CanvasSize, Project, Transform, VisualItem, VisualSource};

pub const DEFAULT_LIVE_CLIP_DURATION_SECONDS: i64 = 5;

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct LiveDeviceRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}

impl LiveDeviceRef {
    pub fn local(device_id: Option<String>) -> Self {
        Self {
            host_id: None,
            device_id,
        }
    }

    pub fn hosted(host_id: Option<String>, device_id: Option<String>) -> Self {
        Self { host_id, device_id }
    }

    pub fn encode_key(&self) -> String {
        let id = self.device_id.as_deref().unwrap_or("");
        match &self.host_id {
            Some(host) => format!("{host}\t{id}"),
            None => id.to_owned(),
        }
    }

    pub fn decode_key(raw: &str) -> Self {
        if let Some((host, id)) = raw.split_once('\t') {
            Self {
                host_id: (!host.is_empty()).then(|| host.to_owned()),
                device_id: (!id.is_empty()).then(|| id.to_owned()),
            }
        } else {
            Self::local((!raw.is_empty()).then(|| raw.to_owned()))
        }
    }

    pub fn targets_host(&self, local_host_id: &str, shared: bool) -> bool {
        self.host_id
            .as_deref()
            .map_or(!shared, |host| host == local_host_id)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LiveInput {
    pub device: LiveDeviceRef,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: LiveTelemetryMap,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub automation: BTreeMap<String, TimelineValue<f32>>,
}

impl LiveInput {
    pub fn new(device: LiveDeviceRef) -> Self {
        Self {
            device,
            ..Self::default()
        }
    }

    pub fn screen() -> Self {
        Self::new(LiveDeviceRef::local(Some(
            shrimply_project_types::SCREEN_DEVICE_ID.into(),
        )))
    }

    pub fn is_screen(&self) -> bool {
        self.device.device_id.as_deref() == Some(shrimply_project_types::SCREEN_DEVICE_ID)
    }

    pub fn overrides_at(&self, device: &LiveDeviceDescriptor, time: Time) -> LiveTelemetryMap {
        device.features.iter().filter(|feature| !feature.read_only).filter_map(|feature| {
            let value = if feature.keyframeable {
                self.automation.get(&feature.id)
                    .filter(|curve| matches!(&curve.base, TimelineBase::Keyframes(keys) if !keys.is_empty()))
                    .and_then(|curve| DeviceFeatureValue::from_f32_for_kind(&feature.kind, curve.value_at(time)))
            } else {
                self.settings.get(&feature.id)?.validated_for(&feature.kind)
            }?;
            Some((feature.id.clone(), value))
        }).collect()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LiveClip {
    pub source: LiveInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_settings_hash: Option<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub recorded_telemetry: RecordedFeatureTelemetry,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveClipState {
    Live,
    Recorded,
    Invalidated,
}

impl LiveClipState {
    pub fn needs_recording(self) -> bool {
        matches!(self, Self::Live | Self::Invalidated)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LiveProjectSummary {
    pub total: usize,
    pub live: usize,
    pub recorded: usize,
    pub invalidated: usize,
}

impl LiveProjectSummary {
    pub fn has_live_clips(self) -> bool {
        self.total > 0
    }

    pub fn needs_recording(self) -> bool {
        self.live > 0 || self.invalidated > 0
    }
}

impl LiveClip {
    fn settings_hash(&self, playback_speed: Fraction, duration: Time) -> u64 {
        let mut hash = Fnv1a64(0xcbf29ce484222325);
        serde_json::to_writer(
            &mut hash,
            &(
                &self.source,
                Time {
                    seconds: playback_speed,
                },
                duration,
            ),
        )
        .expect("live capture settings are serializable");
        hash.0
    }

    fn state(&self, has_media: bool, speed: Fraction, duration: Time) -> LiveClipState {
        if !has_media {
            LiveClipState::Live
        } else if self.recorded_settings_hash == Some(self.settings_hash(speed, duration)) {
            LiveClipState::Recorded
        } else {
            LiveClipState::Invalidated
        }
    }

    fn clear_recording(&mut self) {
        self.recorded_settings_hash = None;
        self.recorded_telemetry.clear();
    }

    fn mark_recorded(
        &mut self,
        speed: Fraction,
        duration: Time,
        telemetry: RecordedFeatureTelemetry,
    ) {
        self.recorded_settings_hash = Some(self.settings_hash(speed, duration));
        self.recorded_telemetry = telemetry;
    }
}

impl VisualItem {
    pub fn live_video_item(
        canvas_size: CanvasSize,
        start: Time,
        end: Time,
        source: LiveInput,
    ) -> Self {
        let mut item = Self::shape_item(canvas_size, start, end);
        item.transform = Transform::fill(canvas_size);
        item.modifiers.clear();
        item.source_width = canvas_size.width.max(1);
        item.source_height = canvas_size.height.max(1);
        item.content = VisualSource::Live(Box::new(LiveClip {
            source,
            ..LiveClip::default()
        }));
        item
    }

    pub fn is_live(&self) -> bool {
        matches!(self.content, VisualSource::Live(_))
    }

    pub fn live_item(&self) -> Option<&LiveClip> {
        match &self.content {
            VisualSource::Live(live) => Some(live),
            _ => None,
        }
    }

    pub fn live_item_mut(&mut self) -> Option<&mut LiveClip> {
        match &mut self.content {
            VisualSource::Live(live) => Some(live),
            _ => None,
        }
    }

    pub fn has_recorded_live_media(&self) -> bool {
        self.is_live() && !self.file.as_os_str().is_empty()
    }

    pub fn live_state(&self) -> Option<LiveClipState> {
        Some(self.live_item()?.state(
            !self.file.as_os_str().is_empty(),
            self.playback_speed,
            self.end.saturating_sub(self.start),
        ))
    }

    pub fn clear_live_recording(&mut self) -> bool {
        let VisualSource::Live(live) = &mut self.content else {
            return false;
        };
        let had_file = !self.file.as_os_str().is_empty() || live.recorded_settings_hash.is_some();
        self.file = Default::default();
        self.source_duration = Time::ZERO;
        self.time_offset = Time::ZERO;
        self.alpha_mask_video = None;
        live.clear_recording();
        had_file
    }

    pub fn mark_live_recorded(&mut self, telemetry: RecordedFeatureTelemetry) {
        let duration = self.end.saturating_sub(self.start);
        let speed = self.playback_speed;
        if let Some(live) = self.live_item_mut() {
            live.mark_recorded(speed, duration, telemetry);
        }
    }
}

impl AudioItem {
    pub fn live_audio_item(start: Time, end: Time, source: LiveInput) -> Self {
        Self::builder(start, end)
            .source(AudioSource::Live(Box::new(LiveClip {
                source,
                ..LiveClip::default()
            })))
            .build()
    }

    pub fn is_live(&self) -> bool {
        matches!(self.source, AudioSource::Live(_))
    }

    pub fn live_item(&self) -> Option<&LiveClip> {
        match &self.source {
            AudioSource::Live(live) => Some(live),
            _ => None,
        }
    }

    pub fn live_item_mut(&mut self) -> Option<&mut LiveClip> {
        match &mut self.source {
            AudioSource::Live(live) => Some(live),
            _ => None,
        }
    }

    pub fn has_recorded_live_media(&self) -> bool {
        self.is_live() && !self.file.as_os_str().is_empty()
    }

    pub fn live_state(&self) -> Option<LiveClipState> {
        Some(self.live_item()?.state(
            !self.file.as_os_str().is_empty(),
            self.playback_speed,
            self.end.saturating_sub(self.start),
        ))
    }

    pub fn clear_live_recording(&mut self) -> bool {
        let AudioSource::Live(live) = &mut self.source else {
            return false;
        };
        let had_file = !self.file.as_os_str().is_empty() || live.recorded_settings_hash.is_some();
        self.file = Default::default();
        self.source_duration = Time::ZERO;
        self.time_offset = Time::ZERO;
        live.clear_recording();
        had_file
    }

    pub fn mark_live_recorded(&mut self, telemetry: RecordedFeatureTelemetry) {
        let duration = self.end.saturating_sub(self.start);
        let speed = self.playback_speed;
        if let Some(live) = self.live_item_mut() {
            live.mark_recorded(speed, duration, telemetry);
        }
    }
}

impl Project {
    fn visit_enabled_live_states(&self, mut observe: impl FnMut(LiveClipState)) {
        let mut scan_tracks = |video_tracks: &[super::VisualTrack],
                               audio_tracks: &[super::AudioTrack]| {
            for track in video_tracks.iter().filter(|track| track.enabled) {
                for item in &track.items {
                    if let Some(state) = item.live_state() {
                        observe(state);
                    }
                }
            }
            for track in audio_tracks.iter().filter(|track| track.enabled) {
                for item in &track.items {
                    if item.enabled
                        && let Some(state) = item.live_state()
                    {
                        observe(state);
                    }
                }
            }
        };
        scan_tracks(&self.video_tracks, &self.audio_tracks);
        for sequence in &self.folded_sequences {
            scan_tracks(&sequence.video_tracks, &sequence.audio_tracks);
        }
    }

    pub fn live_clip_summary(&self) -> LiveProjectSummary {
        let mut summary = LiveProjectSummary::default();
        self.visit_enabled_live_states(|state| {
            summary.total += 1;
            match state {
                LiveClipState::Live => summary.live += 1,
                LiveClipState::Recorded => summary.recorded += 1,
                LiveClipState::Invalidated => summary.invalidated += 1,
            }
        });
        summary
    }

    pub fn has_unrecorded_live_clips(&self) -> bool {
        self.live_clip_summary().live > 0
    }
}

struct Fnv1a64(u64);

impl std::io::Write for Fnv1a64 {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x00000100000001b3);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
