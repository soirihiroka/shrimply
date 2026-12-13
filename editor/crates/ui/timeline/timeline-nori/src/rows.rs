use crate::items::{ALL_TRACK_KINDS, MediaTrack, TimelineItem, TimelineTrack};
use crate::project::{AudioTrack, Project, TrackAddress, TrackKey, TrackKind, VisualTrack};
use crate::renderer::Color;
use uuid::Uuid;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackRow {
    pub address: TrackAddress,
    pub root_key: Option<TrackKey>,
    pub depth: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum DragTrackRow {
    Provisional(TrackKey),
    Original(usize),
}

pub(crate) enum LayoutRow {
    Real(TrackRow),
    Virtual(TrackKey),
}

/// Unified single-pass visual row table for a frame (root + expanded + virtual tracks).
pub(crate) struct TrackLayout {
    pub entries: Vec<LayoutRow>,
    root_rows: [Vec<usize>; 4],
}

impl TrackLayout {
    pub fn build(project: &Project, virtual_tracks: &[(TrackKind, usize)]) -> Self {
        let total_root = ALL_TRACK_KINDS
            .into_iter()
            .map(|k| track_count(project, k))
            .sum::<usize>();
        let mut entries = Vec::with_capacity(total_root + virtual_tracks.len());
        let mut root_rows = ALL_TRACK_KINDS.map(|k| vec![0; track_count(project, k)]);
        let mut stack = Vec::new();
        for kind in ALL_TRACK_KINDS {
            let count = track_count(project, kind);
            let virtuals = filtered_track_indices(virtual_tracks, kind);
            let total = count + virtuals.len();
            for step in 0..total {
                let final_idx = visual_index(kind, total, step);
                if virtuals.binary_search(&final_idx).is_ok() {
                    entries.push(LayoutRow::Virtual(TrackKey {
                        kind,
                        track_index: final_idx,
                    }));
                    continue;
                }
                let real_idx = final_idx - virtuals.partition_point(|&v| v < final_idx);
                root_rows[kind_order(kind)][real_idx] = entries.len();
                push_root_track(project, kind, real_idx, &mut entries, &mut stack);
            }
        }
        Self { entries, root_rows }
    }

    pub fn row_for_track(&self, kind: TrackKind, track_index: usize) -> Option<usize> {
        self.root_rows[kind_order(kind)].get(track_index).copied()
    }

    pub fn row_for_virtual(&self, kind: TrackKind, index: usize) -> Option<usize> {
        self.entries.iter().position(|entry| {
            matches!(entry, LayoutRow::Virtual(key) if key.kind == kind && key.track_index == index)
        })
    }

    pub fn preview_row_for_track(
        &self,
        virtual_tracks: &[(TrackKind, usize)],
        kind: TrackKind,
        track_index: usize,
    ) -> Option<usize> {
        let inserted = virtual_tracks
            .iter()
            .filter_map(|&(k, i)| (k == kind).then_some(i));
        match crate::items::original_track_index(track_index, inserted) {
            Some(original) => self.row_for_track(kind, original),
            None => self.row_for_virtual(kind, track_index),
        }
    }

    pub fn row_for_address(&self, address: &TrackAddress) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| matches!(entry, LayoutRow::Real(row) if &row.address == address))
    }
}

pub(crate) fn visual_index(kind: TrackKind, count: usize, position: usize) -> usize {
    if kind == TrackKind::Audio {
        position
    } else {
        count - 1 - position
    }
}

fn push_root_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    entries: &mut Vec<LayoutRow>,
    stack: &mut Vec<Uuid>,
) {
    let key = Some(TrackKey { kind, track_index });
    let address = match kind {
        TrackKind::Comment => TrackAddress::Comment {
            track_id: project.comment_tracks[track_index].id,
        },
        TrackKind::Caption => TrackAddress::Caption {
            track_id: project.caption_tracks[track_index].id,
        },
        TrackKind::Video => TrackAddress::Video {
            sequence_path: Vec::new(),
            track_id: project.video_tracks[track_index].id,
        },
        TrackKind::Audio => TrackAddress::Audio {
            sequence_path: Vec::new(),
            track_id: project.audio_tracks[track_index].id,
        },
    };
    entries.push(LayoutRow::Real(TrackRow {
        address,
        root_key: key,
        depth: 0,
    }));
    match kind {
        TrackKind::Video => append_nested::<VisualTrack>(
            project,
            project.video_tracks[track_index].items(),
            &[],
            1,
            entries,
            stack,
        ),
        TrackKind::Audio => append_nested::<AudioTrack>(
            project,
            project.audio_tracks[track_index].items(),
            &[],
            1,
            entries,
            stack,
        ),
        TrackKind::Comment | TrackKind::Caption => {}
    }
}

fn append_nested<T: MediaTrack>(
    project: &Project,
    items: &[T::Item],
    path: &[Uuid],
    depth: usize,
    entries: &mut Vec<LayoutRow>,
    stack: &mut Vec<Uuid>,
) {
    if project.expanded_sequence_paths.is_empty() {
        return;
    }
    let mut nested_path = Vec::with_capacity(path.len() + 1);
    nested_path.extend_from_slice(path);
    for host in items {
        let Some(reference) = T::folded_reference(host) else {
            continue;
        };
        nested_path.truncate(path.len());
        nested_path.push(host.id());
        if project
            .expanded_sequence_paths
            .iter()
            .any(|p| p == &nested_path)
            && !stack.contains(&reference.sequence_id)
            && let Some(sequence) = project.folded_sequence(reference.sequence_id)
        {
            stack.push(reference.sequence_id);
            let tracks = T::folded_tracks(sequence);
            for step in 0..tracks.len() {
                let track = &tracks[visual_index(T::KIND, tracks.len(), step)];
                entries.push(LayoutRow::Real(TrackRow {
                    address: T::make_track_address(nested_path.clone(), track.id()),
                    root_key: None,
                    depth,
                }));
                append_nested::<T>(
                    project,
                    track.items(),
                    &nested_path,
                    depth + 1,
                    entries,
                    stack,
                );
            }
            stack.pop();
        }
    }
}

pub fn rows(project: &Project) -> Vec<TrackRow> {
    TrackLayout::build(project, &[])
        .entries
        .into_iter()
        .filter_map(|entry| match entry {
            LayoutRow::Real(row) => Some(row),
            LayoutRow::Virtual(_) => None,
        })
        .collect()
}

pub fn color(kind: TrackKind) -> Color {
    match kind {
        TrackKind::Video => Color::ACCENT_BLUE,
        TrackKind::Comment | TrackKind::Caption => Color::ACCENT_YELLOW,
        TrackKind::Audio => Color::ACCENT_GREEN,
    }
}

pub fn track_kind_label_color(kind: TrackKind) -> Color {
    if kind == TrackKind::Caption {
        Color::YELLOW5
    } else {
        color(kind)
    }
}

pub fn track_count(project: &Project, kind: TrackKind) -> usize {
    match kind {
        TrackKind::Comment => project.comment_tracks.len(),
        TrackKind::Caption => project.caption_tracks.len(),
        TrackKind::Video => project.video_tracks.len(),
        TrackKind::Audio => project.audio_tracks.len(),
    }
}

pub fn kind_order(kind: TrackKind) -> usize {
    match kind {
        TrackKind::Comment => 0,
        TrackKind::Caption => 1,
        TrackKind::Video => 2,
        TrackKind::Audio => 3,
    }
}

pub(crate) fn track_index_in_path(project: &Project, track: &TrackAddress) -> Option<usize> {
    match track {
        TrackAddress::Comment { track_id } => project
            .comment_tracks
            .iter()
            .position(|t| t.id == *track_id),
        TrackAddress::Caption { track_id } => project
            .caption_tracks
            .iter()
            .position(|t| t.id == *track_id),
        TrackAddress::Video {
            sequence_path,
            track_id,
        } => project
            .video_tracks_for_path(sequence_path)?
            .iter()
            .position(|t| t.id == *track_id),
        TrackAddress::Audio {
            sequence_path,
            track_id,
        } => project
            .audio_tracks_for_path(sequence_path)?
            .iter()
            .position(|t| t.id == *track_id),
    }
}

pub fn track_at_y(project: &Project, y: f64) -> Option<(TrackKind, usize, usize)> {
    let row = crate::math::track_row_at_y(y)?;
    if project.expanded_sequence_paths.is_empty() {
        let mut cursor = 0;
        for kind in ALL_TRACK_KINDS {
            let count = track_count(project, kind);
            if row < cursor + count {
                return Some((kind, visual_index(kind, count, row - cursor), row));
            }
            cursor += count;
        }
        return None;
    }
    let key = rows(project).get(row)?.root_key?;
    Some((key.kind, key.track_index, row))
}

pub fn target_track_at_y(
    project: &Project,
    kind: TrackKind,
    y: f64,
) -> Option<(usize, Option<usize>)> {
    let row = crate::math::track_row_at_y(y)?;
    let layout = TrackLayout::build(project, &[]);
    if let Some(LayoutRow::Real(entry)) = layout.entries.get(row)
        && let Some(key) = entry.root_key
        && key.kind == kind
    {
        return Some((key.track_index, None));
    }
    let count = track_count(project, kind);
    let start_row = layout
        .entries
        .iter()
        .position(|e| matches!(e, LayoutRow::Real(r) if r.address.kind() == kind))
        .unwrap_or_else(|| {
            layout
                .entries
                .iter()
                .filter(|e| matches!(e, LayoutRow::Real(r) if kind_order(r.address.kind()) < kind_order(kind)))
                .count()
        });
    let end_row = layout
        .entries
        .iter()
        .rposition(|e| matches!(e, LayoutRow::Real(r) if r.address.kind() == kind))
        .map_or(start_row, |last| last + 1);
    let ascending = kind == TrackKind::Audio;
    if row.checked_add(1) == Some(start_row) {
        let index = if ascending { 0 } else { count };
        return Some((index, Some(index)));
    }
    if row == end_row {
        let index = if ascending { count } else { 0 };
        return Some((index, Some(index)));
    }
    None
}

pub(crate) fn drag_track_row(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    row: usize,
) -> DragTrackRow {
    let layout = TrackLayout::build(project, virtual_tracks);
    if let Some(LayoutRow::Virtual(key)) = layout.entries.get(row) {
        return DragTrackRow::Provisional(*key);
    }
    let inserted_before = layout
        .entries
        .iter()
        .take(row)
        .filter(|entry| matches!(entry, LayoutRow::Virtual(_)))
        .count();
    DragTrackRow::Original(row.saturating_sub(inserted_before))
}

pub fn row_for_track(project: &Project, kind: TrackKind, track_index: usize) -> Option<usize> {
    if project.expanded_sequence_paths.is_empty() {
        let count = track_count(project, kind);
        if track_index >= count {
            return None;
        }
        let prior: usize = ALL_TRACK_KINDS
            .into_iter()
            .take_while(|&k| k != kind)
            .map(|k| track_count(project, k))
            .sum();
        return Some(prior + visual_index(kind, count, track_index));
    }
    TrackLayout::build(project, &[]).row_for_track(kind, track_index)
}

pub fn row_for_address(project: &Project, address: &TrackAddress) -> Option<usize> {
    TrackLayout::build(project, &[]).row_for_address(address)
}

pub(crate) fn filtered_track_indices(
    virtual_tracks: &[(TrackKind, usize)],
    kind: TrackKind,
) -> Vec<usize> {
    let mut indices: Vec<usize> = virtual_tracks
        .iter()
        .filter_map(|&(k, i)| (k == kind).then_some(i))
        .collect();
    indices.sort_unstable();
    indices.dedup();
    indices
}

pub fn projected_track_index(key: TrackKey, virtual_tracks: &[(TrackKind, usize)]) -> usize {
    filtered_track_indices(virtual_tracks, key.kind)
        .into_iter()
        .fold(key.track_index, |idx, ins| idx + usize::from(ins <= idx))
}
