use crate::items::{ALL_TRACK_KINDS, TimelineTrack, dispatch_track_kind};
use crate::project::{Project, TrackAddress, TrackKey, TrackKind};
use crate::renderer::Color;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackRow {
    pub address: TrackAddress,
    pub key: TrackKey,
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

/// Shared row positions for real and provisional tracks.
pub(crate) struct TrackLayout {
    pub entries: Vec<LayoutRow>,
    pub virtual_tracks: Box<[(TrackKind, usize)]>,
    root_rows: [Vec<usize>; 4],
}

impl TrackLayout {
    pub fn build(project: &Project, virtual_tracks: &[(TrackKind, usize)]) -> Self {
        let mut entries = Vec::with_capacity(root_count(project) + virtual_tracks.len());
        let mut root_rows = ALL_TRACK_KINDS.map(|k| vec![0; track_count(project, k)]);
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
                push_root_track(project, kind, real_idx, &mut entries);
            }
        }
        Self {
            entries,
            root_rows,
            virtual_tracks: virtual_tracks.into(),
        }
    }

    pub fn row_for_track(&self, kind: TrackKind, track_index: usize) -> Option<usize> {
        self.root_rows[kind_order(kind)].get(track_index).copied()
    }

    pub fn preview_row_for_track(&self, kind: TrackKind, track_index: usize) -> Option<usize> {
        let inserted = self
            .virtual_tracks
            .iter()
            .filter_map(|&(k, i)| (k == kind).then_some(i));
        match crate::items::original_track_index(track_index, inserted) {
            Some(original) => self.row_for_track(kind, original),
            None => self.entries.iter().position(|entry| {
                matches!(
                    entry,
                    LayoutRow::Virtual(key) if key.kind == kind && key.track_index == track_index
                )
            }),
        }
    }

    pub fn row_for_address(&self, address: &TrackAddress) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| matches!(entry, LayoutRow::Real(row) if &row.address == address))
    }
}

pub(crate) fn indices_increase_downward(kind: TrackKind) -> bool {
    kind == TrackKind::Audio
}

pub(crate) fn visual_index(kind: TrackKind, count: usize, position: usize) -> usize {
    if indices_increase_downward(kind) {
        position
    } else {
        count - 1 - position
    }
}

fn prior_root_rows(project: &Project, kind: TrackKind) -> usize {
    ALL_TRACK_KINDS
        .into_iter()
        .take_while(|&k| k != kind)
        .map(|k| track_count(project, k))
        .sum()
}

pub(crate) fn root_count(project: &Project) -> usize {
    ALL_TRACK_KINDS
        .into_iter()
        .map(|k| track_count(project, k))
        .sum()
}

fn push_root_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    entries: &mut Vec<LayoutRow>,
) {
    let address = dispatch_track_kind!(kind, |T| {
        T::root_track_address(T::tracks(project)[track_index].id())
    });
    entries.push(LayoutRow::Real(TrackRow {
        address,
        key: TrackKey { kind, track_index },
    }));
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
    dispatch_track_kind!(kind, |T| T::tracks(project).len())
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
    let id = track.track_id();
    match track {
        TrackAddress::Comment { .. } => project.comment_tracks.iter().position(|t| t.id == id),
        TrackAddress::Caption { .. } => project.caption_tracks.iter().position(|t| t.id == id),
        TrackAddress::Video { sequence_path, .. } => project
            .video_tracks_for_path(sequence_path)?
            .iter()
            .position(|t| t.id == id),
        TrackAddress::Audio { sequence_path, .. } => project
            .audio_tracks_for_path(sequence_path)?
            .iter()
            .position(|t| t.id == id),
    }
}

pub fn track_at_y(project: &Project, y: f64) -> Option<(TrackKind, usize, usize)> {
    let row = crate::math::track_row_at_y(y)?;
    let mut cursor = 0;
    for kind in ALL_TRACK_KINDS {
        let count = track_count(project, kind);
        if row < cursor + count {
            return Some((kind, visual_index(kind, count, row - cursor), row));
        }
        cursor += count;
    }
    None
}

pub fn target_track_at_y(
    project: &Project,
    kind: TrackKind,
    y: f64,
) -> Option<(usize, Option<usize>)> {
    let row = crate::math::track_row_at_y(y)?;
    let count = track_count(project, kind);
    let ascending = indices_increase_downward(kind);
    let start_row = prior_root_rows(project, kind);
    let end_row = start_row + count;
    if (start_row..end_row).contains(&row) {
        return Some((visual_index(kind, count, row - start_row), None));
    }
    if row.checked_add(1) == Some(start_row) {
        let index = if ascending { 0 } else { count };
        Some((index, Some(index)))
    } else if row == end_row {
        let index = if ascending { count } else { 0 };
        Some((index, Some(index)))
    } else {
        None
    }
}

pub(crate) fn drag_track_row(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    row: usize,
) -> DragTrackRow {
    if virtual_tracks.is_empty() {
        return DragTrackRow::Original(row);
    }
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
    let count = track_count(project, kind);
    (track_index < count)
        .then(|| prior_root_rows(project, kind) + visual_index(kind, count, track_index))
}

pub fn row_for_address(project: &Project, address: &TrackAddress) -> Option<usize> {
    let key = crate::selection_state::track_key(project, address)?;
    row_for_track(project, key.kind, key.track_index)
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

/// Import and drag placement both emit increasing indices within each kind.
pub fn projected_track_index(key: TrackKey, virtual_tracks: &[(TrackKind, usize)]) -> usize {
    if virtual_tracks.is_empty() {
        return key.track_index;
    }
    virtual_tracks
        .iter()
        .filter_map(|&(k, i)| (k == key.kind).then_some(i))
        .fold(key.track_index, |idx, ins| idx + usize::from(ins <= idx))
}
