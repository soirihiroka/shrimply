use crate::InspectorTarget;
use shrimply_audio_engine::waveform;
use shrimply_project_document::project::{AudioItem, ItemKind, ItemRef, Project, Time};

#[cfg(not(target_arch = "wasm32"))]
use shrimply_preview_render_core::CaptureTarget;

pub const CATEGORY: &str = "preview";

pub fn media_kind(target: &InspectorTarget) -> Option<ItemKind> {
    match target {
        InspectorTarget::Item(item) => Some(item.kind()),
        InspectorTarget::Track(track) => Some(track.kind()),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn capture_target(target: &InspectorTarget) -> Option<CaptureTarget> {
    if media_kind(target) != Some(ItemKind::Video) {
        return None;
    }
    match target {
        InspectorTarget::Item(item) => Some(CaptureTarget::Item(item.clone())),
        InspectorTarget::Track(track) => Some(CaptureTarget::Track(track.clone())),
        _ => None,
    }
}

/// The timeline range is clipped by each parent sequence. The two source
/// offsets preserve playback direction, including reversed sequence hosts.
#[derive(Clone, Copy, PartialEq)]
pub struct WaveformClip {
    pub id: uuid::Uuid,
    pub range: [Time; 2],
    offsets: [Time; 2],
    density: u32,
}

impl WaveformClip {
    pub fn resolve(
        project: &Project,
        target: &InspectorTarget,
        item: &AudioItem,
        range: [Time; 2],
    ) -> Option<Self> {
        if !waveform::supports(item) {
            return None;
        }
        let path = match target {
            InspectorTarget::Item(address) => address.sequence_path(),
            InspectorTarget::Track(track) => track.sequence_path(),
            _ => return None,
        };
        let [start, end] = range.map(|time| {
            project
                .timeline_time_to_sequence_path(ItemKind::Audio, path, time)
                .map(|time| time.saturating_sub(item.start))
        });
        Some(Self {
            id: item.id,
            range,
            offsets: [start?, end?],
            density: waveform::chunks_per_second(project.fps),
        })
    }

    pub fn bin_span(self, len: usize) -> [f32; 2] {
        let [a, b] = self.offsets;
        let limit = len.saturating_sub(1) as f64;
        let density = f64::from(self.density);
        let to_bin = |time: Time| (time.as_secs_f64() * density).clamp(0.0, limit) as f32;
        [to_bin(a), to_bin(b)]
    }
}

pub fn playback_range(
    project: &Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<[Time; 2]> {
    let (start, end) = match target {
        InspectorTarget::Track(track) if track.kind() == ItemKind::Video => project
            .projected_track_items(track)?
            .map(|(_, times)| times)
            .reduce(|(start, end), (next_start, next_end)| {
                (start.min(next_start), end.max(next_end))
            })?,
        InspectorTarget::Track(_) => preview_item(project, target, position)?.1,
        InspectorTarget::Item(address) => project.projected_item_times(address)?,
        _ => return None,
    };
    Some([start, end])
}

pub fn preview_item<'a>(
    project: &'a Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<(ItemRef<'a>, (Time, Time))> {
    match target {
        InspectorTarget::Item(address)
            if matches!(address.kind(), ItemKind::Comment | ItemKind::Caption) =>
        {
            let item = project.item(address)?;
            let times = item.times();
            Some((item, times))
        }
        InspectorTarget::Item(address) => project.projected_item(address),
        InspectorTarget::Track(track) => project
            .projected_track_items(track)?
            .min_by_key(|(_, (start, end))| (!(position >= *start && position < *end), *start)),
        _ => None,
    }
}

pub fn text(item: ItemRef<'_>) -> Option<&str> {
    let text = match item {
        ItemRef::Caption(item) => &item.text,
        ItemRef::Comment(item) => &item.text,
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}
