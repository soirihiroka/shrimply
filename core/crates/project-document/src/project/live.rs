use std::collections::{BTreeMap, BTreeSet};

use panko_core::{Fraction, Time};
use serde::{Deserialize, Serialize};
use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureValue, LiveDeviceDescriptor,
    LiveTelemetryMap, RecordedFeatureTelemetry,
};
use shrimply_property_model::timeline_value::{
    Interpolation, TimelineBase, TimelineBool, TimelineCurveKeyframe, TimelineStepKeyframe,
    TimelineValue,
};
use uuid::Uuid;

use super::item_address::{SequenceTrack, TimelineItem, interval_projection, map_sequence_time};
use super::{
    AudioItem, AudioSource, AudioTrack, CanvasSize, ItemAddress, PlaybackSpeed, Project,
    VisualItem, VisualSource, VisualTrack, playback_speed_const, playback_speed_or_default,
};

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveDeviceRef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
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
        let nonempty = |s: &str| (!s.is_empty()).then(|| s.to_owned());
        match raw.split_once('\t') {
            Some((host, id)) => Self::hosted(nonempty(host), nonempty(id)),
            None => Self::local(nonempty(raw)),
        }
    }

    pub fn targets_host(&self, local_host_id: &str, shared: bool) -> bool {
        self.host_id
            .as_deref()
            .map_or(!shared, |host| host == local_host_id)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveInput {
    pub device: LiveDeviceRef,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: LiveTelemetryMap,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub automation: BTreeMap<String, LiveAutomation>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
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
            .filter(|f| {
                f.is_adjustable()
                    && !device.is_linked_auto(&f.id)
                    && !self.automatic.contains(&f.id)
            })
            .filter_map(|f| {
                let value = if let Some(curve) = self.manual_curve(&f.id)
                    && f.supports_automation()
                {
                    evaluate(curve, &f.kind)
                } else if !f.keyframeable || matches!(f.kind, DeviceFeatureKind::Bool { .. }) {
                    self.settings.get(&f.id)?.validated_for(&f.kind)
                } else {
                    None
                }?;
                Some((f.id.clone(), value))
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveClip {
    pub source: LiveInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_settings_hash: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_frame: Option<RecordedFrame>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    recorded_telemetry: RecordedFeatureTelemetry,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub recorded_controls: BTreeMap<String, RecordedControl>,
}

/// Capture geometry is independent of the live slot and its animated transform.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RecordedFrame {
    pub size: [u32; 2],
    pub rotation_degrees: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordedControl {
    pub feature: DeviceFeatureDescriptor,
    pub curve: LiveAutomation,
}

impl RecordedControl {
    fn from_samples(
        item_id: Uuid,
        id: &str,
        samples: &[(Time, DeviceFeatureValue)],
        feature: Option<&DeviceFeatureDescriptor>,
        time: impl Fn(Time) -> Time,
    ) -> Option<Self> {
        let (_, initial) = samples.first()?;
        let key_id =
            |index| Uuid::from_u128(item_id.as_u128() ^ u128::from(fnv1a_json(&(id, index))));
        fn keyframes<T: shrimply_property_model::timeline_value::TimelineValueType>(
            id: Uuid,
            base: Vec<T::Keyframe>,
        ) -> TimelineValue<T> {
            TimelineValue {
                id,
                base: TimelineBase::Keyframes(base),
                expression: None,
            }
        }
        let (curve, fallback) = if let DeviceFeatureValue::Bool(default) = initial {
            let keys = samples
                .iter()
                .enumerate()
                .filter_map(|(i, (t, v))| {
                    Some(TimelineStepKeyframe {
                        id: key_id(i + 1),
                        time: time(*t),
                        value: TimelineBool::from(v.as_bool()?),
                    })
                })
                .collect();
            (
                LiveAutomation::Boolean(keyframes(key_id(0), keys)),
                DeviceFeatureKind::Bool { default: *default },
            )
        } else {
            let default = initial.as_f32().filter(|v| v.is_finite())?;
            let keys = samples
                .iter()
                .enumerate()
                .filter_map(|(i, (t, v))| {
                    Some(TimelineCurveKeyframe {
                        id: key_id(i + 1),
                        time: time(*t),
                        value: v.as_f32().filter(|v| v.is_finite())?,
                        interpolation_to_next: Interpolation::Jump,
                    })
                })
                .collect();
            let kind = match initial {
                DeviceFeatureValue::Int(default) => DeviceFeatureKind::Int {
                    min: i64::MIN,
                    max: i64::MAX,
                    step: 1,
                    default: *default,
                    unit: None,
                },
                _ => DeviceFeatureKind::Float {
                    min: f64::from(f32::MIN),
                    max: f64::from(f32::MAX),
                    step: 0.01,
                    default: f64::from(default),
                    unit: None,
                },
            };
            (LiveAutomation::Number(keyframes(key_id(0), keys)), kind)
        };
        let mut feature = feature.cloned().unwrap_or_else(|| DeviceFeatureDescriptor {
            id: id.into(),
            label: title_case_id(id),
            kind: fallback.clone(),
            current: None,
            keyframeable: true,
            auto_feature_id: None,
            read_only: false,
        });
        feature.keyframeable = true;
        feature.read_only = false;
        feature.current = None;
        feature.auto_feature_id = None;
        if !feature.supports_automation() || !feature.is_adjustable() {
            feature.kind = fallback;
        }
        Some(Self { feature, curve })
    }
}

fn title_case_id(id: &str) -> String {
    id.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(chars)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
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
    fn settings_hash(&self, playback_speed: &PlaybackSpeed, duration: Time) -> u64 {
        fnv1a_json(&(&self.source, playback_speed, duration))
    }

    fn state(&self, has_media: bool, speed: &PlaybackSpeed, duration: Time) -> LiveClipState {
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
        self.recorded_frame = None;
        self.recorded_telemetry.clear();
        self.recorded_controls.clear();
    }

    fn mark_recorded(
        &mut self,
        speed: &PlaybackSpeed,
        duration: Time,
        telemetry: RecordedFeatureTelemetry,
    ) {
        self.recorded_settings_hash = Some(self.settings_hash(speed, duration));
        self.recorded_telemetry = telemetry;
        self.recorded_controls.clear();
    }

    fn convert_recorded_controls(
        &mut self,
        item_id: Uuid,
        speed: &PlaybackSpeed,
        source_offset: Time,
        animation_offset: Time,
        features: &[DeviceFeatureDescriptor],
    ) {
        let Some(const_speed) = playback_speed_const(speed) else {
            return;
        };
        if super::playback_speed_is_zero(const_speed)
            || super::playback_speed_is_negative(const_speed)
        {
            return;
        }
        self.recorded_telemetry.retain(|id, samples| {
            let control = RecordedControl::from_samples(
                item_id,
                id,
                samples,
                features.iter().find(|feature| feature.id == *id),
                |time| {
                    animation_offset.saturating_add(super::unscaled_time_delta(
                        time.signed_sub(source_offset),
                        const_speed,
                    ))
                },
            );
            if let Some(control) = control {
                self.recorded_controls.insert(id.clone(), control);
                false
            } else {
                true
            }
        });
    }
}

impl super::VisitTimelines for LiveAutomation {
    fn visit_timelines<'a, V: super::TimelineVisitor<'a>>(&'a self, v: &mut V) {
        match self {
            Self::Number(c) => c.visit_timelines(v),
            Self::Boolean(c) => c.visit_timelines(v),
        }
    }
    fn visit_timelines_mut<'a, V: super::TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        match self {
            Self::Number(c) => c.visit_timelines_mut(v),
            Self::Boolean(c) => c.visit_timelines_mut(v),
        }
    }
}

impl super::VisitTimelines for LiveClip {
    fn visit_timelines<'a, V: super::TimelineVisitor<'a>>(&'a self, v: &mut V) {
        self.recorded_controls
            .values()
            .for_each(|c| c.curve.visit_timelines(v));
    }
    fn visit_timelines_mut<'a, V: super::TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        self.recorded_controls
            .values_mut()
            .for_each(|c| c.curve.visit_timelines_mut(v));
    }
}

macro_rules! impl_live_media_item {
    ($ty:ty, $field:ident, $variant:path, $anim_offset:expr, $on_clear:expr) => {
        impl $ty {
            pub fn is_live(&self) -> bool {
                matches!(self.$field, $variant(_))
            }

            pub fn live_item(&self) -> Option<&LiveClip> {
                match &self.$field {
                    $variant(live) => Some(live),
                    _ => None,
                }
            }

            pub fn live_item_mut(&mut self) -> Option<&mut LiveClip> {
                match &mut self.$field {
                    $variant(live) => Some(live),
                    _ => None,
                }
            }

            pub fn has_recorded_live_media(&self) -> bool {
                self.is_live() && !self.file.as_os_str().is_empty()
            }

            pub fn live_state(&self) -> Option<LiveClipState> {
                Some(self.live_item()?.state(
                    !self.file.as_os_str().is_empty(),
                    &self.playback_speed,
                    self.end.saturating_sub(self.start),
                ))
            }

            pub fn clear_live_recording(&mut self) -> bool {
                let $variant(live) = &mut self.$field else {
                    return false;
                };
                let had_file =
                    !self.file.as_os_str().is_empty() || live.recorded_settings_hash.is_some();
                self.file = Default::default();
                self.source_duration = Time::ZERO;
                self.time_offset = Time::ZERO;
                live.clear_recording();
                ($on_clear)(self);
                had_file
            }

            pub fn mark_live_recorded(
                &mut self,
                telemetry: RecordedFeatureTelemetry,
                features: &[DeviceFeatureDescriptor],
            ) {
                let (duration, speed) = (
                    self.end.saturating_sub(self.start),
                    self.playback_speed.clone(),
                );
                if let Some(live) = self.live_item_mut() {
                    live.mark_recorded(&speed, duration, telemetry);
                }
                self.convert_recorded_controls(features);
            }

            fn convert_recorded_controls(&mut self, features: &[DeviceFeatureDescriptor]) {
                let (id, speed, offset, animation) = (
                    self.id,
                    self.playback_speed.clone(),
                    self.time_offset,
                    ($anim_offset)(self),
                );
                if let Some(live) = self.live_item_mut() {
                    live.convert_recorded_controls(id, &speed, offset, animation, features);
                }
            }
        }
    };
}

impl_live_media_item!(
    VisualItem,
    content,
    VisualSource::Live,
    |item: &VisualItem| item.animation_time_offset,
    |item: &mut VisualItem| item.alpha_mask_video = None
);

impl_live_media_item!(
    AudioItem,
    source,
    AudioSource::Live,
    |_: &AudioItem| Time::ZERO,
    |_: &mut AudioItem| {}
);

impl VisualItem {
    pub fn live_video_item(
        canvas_size: CanvasSize,
        start: Time,
        end: Time,
        source: LiveInput,
    ) -> Self {
        Self::canvas_item(
            canvas_size,
            start,
            end,
            VisualSource::Live(Box::new(LiveClip {
                source,
                ..LiveClip::default()
            })),
        )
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
}

pub struct LiveClipPlacement<'a> {
    pub address: ItemAddress,
    pub live: &'a LiveClip,
    pub state: LiveClipState,
    pub visible_start: Time,
    pub visible_end: Time,
    pub start: Time,
    pub end: Time,
    pub speed: Fraction,
    pub forward: bool,
}

trait LiveSequenceTrack: SequenceTrack {
    fn item_enabled(item: &Self::Item) -> bool;
    fn live_info(item: &Self::Item) -> (Option<&LiveClip>, bool, &PlaybackSpeed);
    fn item_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress;
}

impl LiveSequenceTrack for VisualTrack {
    fn item_enabled(_: &VisualItem) -> bool {
        true
    }
    fn live_info(item: &VisualItem) -> (Option<&LiveClip>, bool, &PlaybackSpeed) {
        (
            item.live_item(),
            item.has_recorded_live_media(),
            &item.playback_speed,
        )
    }
    fn item_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress {
        ItemAddress::Video {
            sequence_path,
            track_id,
            item_id,
        }
    }
}

impl LiveSequenceTrack for AudioTrack {
    fn item_enabled(item: &AudioItem) -> bool {
        item.enabled
    }
    fn live_info(item: &AudioItem) -> (Option<&LiveClip>, bool, &PlaybackSpeed) {
        (
            item.live_item(),
            item.has_recorded_live_media(),
            &item.playback_speed,
        )
    }
    fn item_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress {
        ItemAddress::Audio {
            sequence_path,
            track_id,
            item_id,
        }
    }
}

impl Project {
    pub fn upgrade_recorded_controls(mut self) -> Self {
        for item in self.video_items_mut() {
            item.convert_recorded_controls(&[]);
        }
        for item in self.audio_items_mut() {
            item.convert_recorded_controls(&[]);
        }
        self
    }

    fn collect_live_placements<'a, T: LiveSequenceTrack + 'a>(
        &'a self,
        clips: &mut Vec<LiveClipPlacement<'a>>,
    ) {
        let mut scopes = vec![(Vec::new(), Vec::new())];
        while let Some((path, sequence_ids)) = scopes.pop() {
            let Some(tracks) = self.tracks_for_path::<T>(&path) else {
                continue;
            };
            let Some(hosts) = self.collect_hosts::<T>(&path) else {
                continue;
            };
            let Some(project) = interval_projection(hosts.clone()) else {
                continue;
            };
            for track in tracks.iter().filter(|track| track.enabled()) {
                for item in track.items().iter().filter(|item| T::item_enabled(item)) {
                    if let Some(reference) = T::sequence_reference(item)
                        && !sequence_ids.contains(&reference.sequence_id)
                    {
                        let mut child = path.clone();
                        child.push(item.id());
                        let mut ancestors = sequence_ids.clone();
                        ancestors.push(reference.sequence_id);
                        scopes.push((child, ancestors));
                    }
                    let (Some(live), has_recording, speed) = T::live_info(item) else {
                        continue;
                    };
                    let (local_start, local_end) = (item.start(), item.end());
                    let (Some(mapped_start), Some(mapped_end), Some((visible_start, visible_end))) = (
                        map_sequence_time(&hosts, local_start),
                        map_sequence_time(&hosts, local_end),
                        project((local_start, local_end)),
                    ) else {
                        continue;
                    };
                    if mapped_start == mapped_end {
                        continue;
                    }
                    let start = mapped_start.min(mapped_end);
                    let end = mapped_start.max(mapped_end);
                    let local_duration = local_end.saturating_sub(local_start);
                    let nominal_speed = playback_speed_const(speed)
                        .unwrap_or_else(|| super::playback_speed_at(speed, Time::ZERO));
                    clips.push(LiveClipPlacement {
                        address: T::item_address(path.clone(), track.id(), item.id()),
                        live,
                        state: live.state(has_recording, speed, local_duration),
                        visible_start,
                        visible_end,
                        start,
                        end,
                        speed: playback_speed_or_default(nominal_speed)
                            * (local_duration.seconds / end.saturating_sub(start).seconds),
                        forward: mapped_end > mapped_start
                            && nominal_speed > panko_core::FRACTION_ZERO,
                    });
                }
            }
        }
    }

    pub fn live_clip_placements(&self) -> Vec<LiveClipPlacement<'_>> {
        let mut clips = Vec::new();
        self.collect_live_placements::<VisualTrack>(&mut clips);
        self.collect_live_placements::<AudioTrack>(&mut clips);
        clips
    }

    pub fn has_unrecorded_live_clips(&self) -> bool {
        self.live_clip_placements()
            .into_iter()
            .any(|clip| clip.state == LiveClipState::Live)
    }
}

fn fnv1a_json(value: &impl Serialize) -> u64 {
    struct Fnv1a64(u64);
    impl std::io::Write for Fnv1a64 {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            for &byte in bytes {
                self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x00000100000001b3);
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut hash = Fnv1a64(0xcbf29ce484222325);
    serde_json::to_writer(&mut hash, value).expect("value is serializable");
    hash.0
}
