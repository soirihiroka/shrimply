use crate::items::{ALL_TRACK_KINDS, MediaTrack, TimelineItem, TimelineTrack, dispatch_track_kind};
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
        let total_root: usize = ALL_TRACK_KINDS
            .into_iter()
            .map(|k| track_count(project, k))
            .sum();
        let mut entries = Vec::with_capacity(total_root + virtual_tracks.len());
        let mut root_rows = ALL_TRACK_KINDS.map(|k| vec![0; track_count(project, k)]);
        let mut stack = Vec::new();
        let mut path = Vec::new();
        let has_virtual = !virtual_tracks.is_empty();
        for kind in ALL_TRACK_KINDS {
            let count = track_count(project, kind);
            if !has_virtual {
                for step in 0..count {
                    let real_idx = visual_index(kind, count, step);
                    root_rows[kind_order(kind)][real_idx] = entries.len();
                    push_root_track(project, kind, real_idx, &mut entries, &mut path, &mut stack);
                }
                continue;
            }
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
                push_root_track(project, kind, real_idx, &mut entries, &mut path, &mut stack);
            }
        }
        Self { entries, root_rows }
    }

    pub fn row_for_track(&self, kind: TrackKind, track_index: usize) -> Option<usize> {
        self.root_rows[kind_order(kind)].get(track_index).copied()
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

pub(crate) fn visual_index(kind: TrackKind, count: usize, position: usize) -> usize {
    if kind == TrackKind::Audio {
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

fn visit_nested<T: MediaTrack>(
    project: &Project,
    items: &[T::Item],
    path: &mut Vec<Uuid>,
    depth: usize,
    stack: &mut Vec<Uuid>,
    on_track: &mut impl FnMut(&[Uuid], &T, usize),
) {
    for host in items {
        let Some(reference) = T::folded_reference(host) else {
            continue;
        };
        path.push(host.id());
        if project.expanded_sequence_paths.iter().any(|p| p == path)
            && !stack.contains(&reference.sequence_id)
            && let Some(sequence) = project.folded_sequence(reference.sequence_id)
        {
            stack.push(reference.sequence_id);
            let tracks = T::folded_tracks(sequence);
            for step in 0..tracks.len() {
                let track = &tracks[visual_index(T::KIND, tracks.len(), step)];
                on_track(path, track, depth);
                visit_nested::<T>(project, track.items(), path, depth + 1, stack, on_track);
            }
            stack.pop();
        }
        path.pop();
    }
}

pub(crate) fn row_count(project: &Project) -> usize {
    let mut count: usize = ALL_TRACK_KINDS
        .into_iter()
        .map(|k| track_count(project, k))
        .sum();
    if project.expanded_sequence_paths.is_empty() {
        return count;
    }
    let (mut path, mut stack) = (Vec::new(), Vec::new());
    for track in &project.video_tracks {
        visit_nested::<VisualTrack>(
            project,
            &track.items,
            &mut path,
            1,
            &mut stack,
            &mut |_, _, _| count += 1,
        );
    }
    for track in &project.audio_tracks {
        visit_nested::<AudioTrack>(
            project,
            &track.items,
            &mut path,
            1,
            &mut stack,
            &mut |_, _, _| count += 1,
        );
    }
    count
}

fn push_root_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    entries: &mut Vec<LayoutRow>,
    path: &mut Vec<Uuid>,
    stack: &mut Vec<Uuid>,
) {
    let address = match kind {
        TrackKind::Comment => TrackAddress::Comment {
            track_id: project.comment_tracks[track_index].id,
        },
        TrackKind::Caption => TrackAddress::Caption {
            track_id: project.caption_tracks[track_index].id,
        },
        TrackKind::Video => {
            VisualTrack::make_track_address(Vec::new(), project.video_tracks[track_index].id)
        }
        TrackKind::Audio => {
            AudioTrack::make_track_address(Vec::new(), project.audio_tracks[track_index].id)
        }
    };
    entries.push(LayoutRow::Real(TrackRow {
        address,
        root_key: Some(TrackKey { kind, track_index }),
        depth: 0,
    }));
    if project.expanded_sequence_paths.is_empty() {
        return;
    }
    path.clear();
    let mut push =
        |p: &[Uuid], id: Uuid, depth: usize, make: fn(Vec<Uuid>, Uuid) -> TrackAddress| {
            entries.push(LayoutRow::Real(TrackRow {
                address: make(p.to_vec(), id),
                root_key: None,
                depth,
            }));
        };
    match kind {
        TrackKind::Video => visit_nested::<VisualTrack>(
            project,
            &project.video_tracks[track_index].items,
            path,
            1,
            stack,
            &mut |p, track, depth| push(p, track.id, depth, VisualTrack::make_track_address),
        ),
        TrackKind::Audio => visit_nested::<AudioTrack>(
            project,
            &project.audio_tracks[track_index].items,
            path,
            1,
            stack,
            &mut |p, track, depth| push(p, track.id, depth, AudioTrack::make_track_address),
        ),
        TrackKind::Comment | TrackKind::Caption => {}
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
    let count = track_count(project, kind);
    let ascending = kind == TrackKind::Audio;
    let (start_row, end_row) = if project.expanded_sequence_paths.is_empty() {
        let start = prior_root_rows(project, kind);
        let end = start + count;
        if (start..end).contains(&row) {
            return Some((visual_index(kind, count, row - start), None));
        }
        (start, end)
    } else {
        let layout = TrackLayout::build(project, &[]);
        if let Some(LayoutRow::Real(entry)) = layout.entries.get(row)
            && let Some(key) = entry.root_key
            && key.kind == kind
        {
            return Some((key.track_index, None));
        }
        let start = layout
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
        let end = layout
            .entries
            .iter()
            .rposition(|e| matches!(e, LayoutRow::Real(r) if r.address.kind() == kind))
            .map_or(start, |last| last + 1);
        (start, end)
    };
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
    if project.expanded_sequence_paths.is_empty() {
        let count = track_count(project, kind);
        return (track_index < count)
            .then(|| prior_root_rows(project, kind) + visual_index(kind, count, track_index));
    }
    TrackLayout::build(project, &[]).row_for_track(kind, track_index)
}

pub fn row_for_address(project: &Project, address: &TrackAddress) -> Option<usize> {
    if project.expanded_sequence_paths.is_empty() && address.is_root() {
        return row_for_track(
            project,
            address.kind(),
            track_index_in_path(project, address)?,
        );
    }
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

/// Assumes `virtual_tracks` is sorted and deduplicated (as produced by `active_virtual_tracks`).
pub fn projected_track_index(key: TrackKey, virtual_tracks: &[(TrackKind, usize)]) -> usize {
    if virtual_tracks.is_empty() {
        return key.track_index;
    }
    virtual_tracks
        .iter()
        .filter_map(|&(k, i)| (k == key.kind).then_some(i))
        .fold(key.track_index, |idx, ins| idx + usize::from(ins <= idx))
}
