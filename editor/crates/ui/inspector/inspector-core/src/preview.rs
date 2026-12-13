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

    pub fn columns(
        self,
        len: usize,
        width: f64,
    ) -> impl Iterator<Item = (f64, std::ops::Range<usize>)> {
        let [a, b] = self.offsets;
        let span = panko_core::frame_range(a.min(b), a.max(b), self.density.into())
            .expect("positive waveform density");
        let bounded = |edge: u64| edge.min(len as u64) as usize;
        let span = bounded(span.start)..bounded(span.end);
        let reverse = a > b;
        let count = ((width / 4.) as usize).max(1).min(span.len());
        let edge =
            move |i: usize| span.start + ((i as u64 * span.len() as u64) / count as u64) as usize;
        (0..count).map(move |i| {
            let column = if reverse { count - 1 - i } else { i };
            let start = edge(column);
            (
                (i as f64 + 0.5) * width / count as f64,
                start..edge(column + 1).max(start + 1),
            )
        })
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
