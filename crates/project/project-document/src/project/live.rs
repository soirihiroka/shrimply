use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use shrimply_math_core::{Fraction, Time};
use shrimply_project_types::{
    DeviceFeatureKind, DeviceFeatureValue, LiveDeviceDescriptor, LiveTelemetryMap,
    RecordedFeatureTelemetry,
};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};

use super::{
    AudioItem, AudioSource, CanvasSize, ItemAddress, ItemKind, ItemRef, Project, Transform,
    VideoItemContent, VisualItem, VisualSource, playback_speed_or_default,
};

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
    pub automation: BTreeMap<String, LiveAutomation>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub automatic: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LiveAutomation {
    Number(TimelineValue<f32>),
    Boolean(TimelineValue<TimelineBool>),
}

impl LiveAutomation {
    pub fn value_at(&self, kind: &DeviceFeatureKind, time: Time) -> Option<DeviceFeatureValue> {
        match self {
            Self::Number(curve) => {
                DeviceFeatureValue::from_f32_for_kind(kind, curve.value_at(time))
            }
            Self::Boolean(curve) => {
                DeviceFeatureValue::Bool(curve.value_at(time).get()).validated_for(kind)
            }
        }
    }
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

    pub fn manual_curve(&self, id: &str) -> Option<&LiveAutomation> {
        self.automation
            .get(id)
            .filter(|_| !self.automatic.contains(id))
    }

    pub fn overrides(
        &self,
        device: &LiveDeviceDescriptor,
        mut evaluate: impl FnMut(&LiveAutomation, &DeviceFeatureKind) -> Option<DeviceFeatureValue>,
    ) -> LiveTelemetryMap {
        device
            .features
            .iter()
            .filter(|feature| {
                feature.is_adjustable()
                    && !device.is_linked_auto(&feature.id)
                    && !self.automatic.contains(&feature.id)
            })
            .filter_map(|feature| {
                let value = if let Some(curve) = self.manual_curve(&feature.id)
                    && feature.supports_automation()
                {
                    evaluate(curve, &feature.kind)
                } else if !feature.keyframeable
                    || matches!(feature.kind, DeviceFeatureKind::Bool { .. })
                {
                    self.settings.get(&feature.id)?.validated_for(&feature.kind)
                } else {
                    None
                }?;
                Some((feature.id.clone(), value))
            })
            .collect()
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

pub struct LiveClipPlacement<'a> {
    pub address: ItemAddress,
    pub live: &'a LiveClip,
    pub has_recording: bool,
    pub visible_start: Time,
    pub visible_end: Time,
    pub start: Time,
    pub end: Time,
    pub speed: Fraction,
    pub forward: bool,
}

impl Project {
    pub fn live_clip_placements(&self) -> Vec<LiveClipPlacement<'_>> {
        let mut clips = Vec::new();
        for kind in [ItemKind::Video, ItemKind::Audio] {
            let mut scopes = vec![(Vec::new(), Vec::new())];
            while let Some((path, sequence_ids)) = scopes.pop() {
                let items: Vec<_> = match kind {
                    ItemKind::Video => self
                        .video_tracks_for_path(&path)
                        .into_iter()
                        .flatten()
                        .filter(|track| track.enabled)
                        .flat_map(|track| {
                            track
                                .items
                                .iter()
                                .map(|item| (track.id, item.id, ItemRef::Video(item)))
                        })
                        .collect(),
                    ItemKind::Audio => self
                        .audio_tracks_for_path(&path)
                        .into_iter()
                        .flatten()
                        .filter(|track| track.enabled)
                        .flat_map(|track| {
                            track
                                .items
                                .iter()
                                .filter(|item| item.enabled)
                                .map(|item| (track.id, item.id, ItemRef::Audio(item)))
                        })
                        .collect(),
                    _ => unreachable!(),
                };
                for (track_id, item_id, item) in items {
                    let (nested, live, has_recording, speed, local_start, local_end) = match item {
                        ItemRef::Video(item) => (
                            match &item.content {
                                VideoItemContent::FoldedSequence(reference) => Some(reference),
                                _ => None,
                            },
                            item.live_item(),
                            item.has_recorded_live_media(),
                            item.playback_speed,
                            item.start,
                            item.end,
                        ),
                        ItemRef::Audio(item) => (
                            match &item.source {
                                AudioSource::FoldedSequence(reference) => Some(reference),
                                _ => None,
                            },
                            item.live_item(),
                            item.has_recorded_live_media(),
                            item.playback_speed,
                            item.start,
                            item.end,
                        ),
                        _ => unreachable!(),
                    };
                    if let Some(reference) = nested
                        && !sequence_ids.contains(&reference.sequence_id)
                    {
                        let mut child = path.clone();
                        child.push(item_id);
                        let mut ancestors = sequence_ids.clone();
                        ancestors.push(reference.sequence_id);
                        scopes.push((child, ancestors));
                    }
                    if let Some(live) = live {
                        let address = match kind {
                            ItemKind::Video => ItemAddress::Video {
                                sequence_path: path.clone(),
                                track_id,
                                item_id,
                            },
                            ItemKind::Audio => ItemAddress::Audio {
                                sequence_path: path.clone(),
                                track_id,
                                item_id,
                            },
                            _ => unreachable!(),
                        };
                        let track = address.track();
                        if let (Some(mapped_start), Some(mapped_end)) = (
                            self.sequence_time_to_timeline(&track, local_start),
                            self.sequence_time_to_timeline(&track, local_end),
                        ) && mapped_start != mapped_end
                            && let Some((visible_start, visible_end)) =
                                self.projected_item_times(&address)
                        {
                            let forward = mapped_end > mapped_start
                                && speed > shrimply_math_core::FRACTION_ZERO;
                            let start = mapped_start.min(mapped_end);
                            let end = mapped_start.max(mapped_end);
                            let speed = playback_speed_or_default(speed)
                                * (local_end.saturating_sub(local_start).seconds
                                    / end.saturating_sub(start).seconds);
                            clips.push(LiveClipPlacement {
                                address,
                                live,
                                has_recording,
                                visible_start,
                                visible_end,
                                start,
                                end,
                                speed,
                                forward,
                            });
                        }
                    }
                }
            }
        }
        clips
    }

    pub fn has_unrecorded_live_clips(&self) -> bool {
        self.live_clip_placements().into_iter().any(|clip| {
            let state = match self.item(&clip.address) {
                Some(ItemRef::Video(item)) => item.live_state(),
                Some(ItemRef::Audio(item)) => item.live_state(),
                _ => None,
            };
            state == Some(LiveClipState::Live)
        })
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
