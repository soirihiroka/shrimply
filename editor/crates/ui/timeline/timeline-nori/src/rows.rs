use crate::project::{
    AudioSource, Project, SequenceReference, TrackAddress, TrackKey, TrackKind, VideoItemContent,
};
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
        let mut entries = Vec::with_capacity(
            project.comment_tracks.len()
                + project.caption_tracks.len()
                + project.video_tracks.len()
                + project.audio_tracks.len()
                + virtual_tracks.len(),
        );
        let mut root_rows = [
            vec![0; project.comment_tracks.len()],
            vec![0; project.caption_tracks.len()],
            vec![0; project.video_tracks.len()],
            vec![0; project.audio_tracks.len()],
        ];
        let mut stack = Vec::new();
        for kind in [
            TrackKind::Comment,
            TrackKind::Caption,
            TrackKind::Video,
            TrackKind::Audio,
        ] {
            let count = track_count(project, kind);
            let mut virtuals: Vec<usize> = virtual_tracks
                .iter()
                .filter_map(|&(k, i)| (k == kind).then_some(i))
                .collect();
            virtuals.sort_unstable();
            virtuals.dedup();
            let total = count + virtuals.len();
            let ascending = kind == TrackKind::Audio;
            for step in 0..total {
                let final_idx = if ascending { step } else { total - 1 - step };
                if virtuals.binary_search(&final_idx).is_ok() {
                    entries.push(LayoutRow::Virtual(TrackKey {
                        kind,
                        track_index: final_idx,
                    }));
                    continue;
                }
                let virtuals_before = virtuals.partition_point(|&v| v < final_idx);
                let real_idx = final_idx - virtuals_before;
                let row = entries.len();
                root_rows[kind_order(kind)][real_idx] = row;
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

fn push_root_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    entries: &mut Vec<LayoutRow>,
    stack: &mut Vec<Uuid>,
) {
    let key = Some(TrackKey { kind, track_index });
    match kind {
        TrackKind::Comment => entries.push(LayoutRow::Real(TrackRow {
            address: TrackAddress::Comment {
                track_id: project.comment_tracks[track_index].id,
            },
            root_key: key,
            depth: 0,
        })),
        TrackKind::Caption => entries.push(LayoutRow::Real(TrackRow {
            address: TrackAddress::Caption {
                track_id: project.caption_tracks[track_index].id,
            },
            root_key: key,
            depth: 0,
        })),
        TrackKind::Video => {
            let track = &project.video_tracks[track_index];
            entries.push(LayoutRow::Real(TrackRow {
                address: TrackAddress::Video {
                    sequence_path: Vec::new(),
                    track_id: track.id,
                },
                root_key: key,
                depth: 0,
            }));
            append_nested(project, kind, video_folded_hosts(&track.items), &[], 1, entries, stack);
        }
        TrackKind::Audio => {
            let track = &project.audio_tracks[track_index];
            entries.push(LayoutRow::Real(TrackRow {
                address: TrackAddress::Audio {
                    sequence_path: Vec::new(),
                    track_id: track.id,
                },
                root_key: key,
                depth: 0,
            }));
            append_nested(project, kind, audio_folded_hosts(&track.items), &[], 1, entries, stack);
        }
    }
}

fn video_folded_hosts(
    items: &[crate::project::VideoItem],
) -> impl Iterator<Item = (Uuid, SequenceReference)> + '_ {
    items.iter().filter_map(|item| match item.content {
        VideoItemContent::FoldedSequence(reference) => Some((item.id, reference)),
        _ => None,
    })
}

fn audio_folded_hosts(
    items: &[crate::project::AudioItem],
) -> impl Iterator<Item = (Uuid, SequenceReference)> + '_ {
    items.iter().filter_map(|item| match item.source {
        AudioSource::FoldedSequence(reference) => Some((item.id, reference)),
        _ => None,
    })
}

fn append_nested(
    project: &Project,
    kind: TrackKind,
    hosts: impl Iterator<Item = (Uuid, SequenceReference)>,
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
    for (id, reference) in hosts {
        nested_path.truncate(path.len());
        nested_path.push(id);
        if project
            .expanded_sequence_paths
            .iter()
            .any(|expanded| expanded == &nested_path)
            && !stack.contains(&reference.sequence_id)
            && let Some(sequence) = project.folded_sequence(reference.sequence_id)
        {
            stack.push(reference.sequence_id);
            match kind {
                TrackKind::Video => {
                    for track in sequence.video_tracks.iter().rev() {
                        entries.push(LayoutRow::Real(TrackRow {
                            address: TrackAddress::Video {
                                sequence_path: nested_path.clone(),
                                track_id: track.id,
                            },
                            root_key: None,
                            depth,
                        }));
                        append_nested(
                            project,
                            kind,
                            video_folded_hosts(&track.items),
                            &nested_path,
                            depth + 1,
                            entries,
                            stack,
                        );
                    }
                }
                TrackKind::Audio => {
                    for track in &sequence.audio_tracks {
                        entries.push(LayoutRow::Real(TrackRow {
                            address: TrackAddress::Audio {
                                sequence_path: nested_path.clone(),
                                track_id: track.id,
                            },
                            root_key: None,
                            depth,
                        }));
                        append_nested(
                            project,
                            kind,
                            audio_folded_hosts(&track.items),
                            &nested_path,
                            depth + 1,
                            entries,
                            stack,
                        );
                    }
                }
                TrackKind::Comment | TrackKind::Caption => {}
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

pub fn track_at_y(project: &Project, y: f64) -> Option<(TrackKind, usize, usize)> {
    let row = crate::math::track_row_at_y(y)?;
    if project.expanded_sequence_paths.is_empty() {
        let mut cursor = 0;
        for kind in [
            TrackKind::Comment,
            TrackKind::Caption,
            TrackKind::Video,
            TrackKind::Audio,
        ] {
            let count = track_count(project, kind);
            if row < cursor + count {
                let offset = row - cursor;
                let track_index = if kind == TrackKind::Audio {
                    offset
                } else {
                    count - 1 - offset
                };
                return Some((kind, track_index, row));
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
        let prior: usize = [
            TrackKind::Comment,
            TrackKind::Caption,
            TrackKind::Video,
            TrackKind::Audio,
        ]
        .into_iter()
        .take_while(|&k| k != kind)
        .map(|k| track_count(project, k))
        .sum();
        let offset = if kind == TrackKind::Audio {
            track_index
        } else {
            count - 1 - track_index
        };
        return Some(prior + offset);
    }
    TrackLayout::build(project, &[]).row_for_track(kind, track_index)
}

pub fn row_for_address(project: &Project, address: &TrackAddress) -> Option<usize> {
    TrackLayout::build(project, &[]).row_for_address(address)
}

pub fn projected_row_for_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    virtual_tracks: &[(TrackKind, usize)],
) -> Option<usize> {
    if virtual_tracks.is_empty() {
        return row_for_track(project, kind, track_index);
    }
    TrackLayout::build(project, virtual_tracks).row_for_track(kind, track_index)
}

pub fn projected_row_for_virtual_track(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    virtual_track: (TrackKind, usize),
) -> Option<usize> {
    TrackLayout::build(project, virtual_tracks).row_for_virtual(virtual_track.0, virtual_track.1)
}

pub fn projected_track_index(key: TrackKey, virtual_tracks: &[(TrackKind, usize)]) -> usize {
    let mut indices: Vec<usize> = virtual_tracks
        .iter()
        .filter_map(|&(k, i)| (k == key.kind).then_some(i))
        .collect();
    indices.sort_unstable();
    indices.dedup();
    indices
        .into_iter()
        .fold(key.track_index, |idx, ins| idx + usize::from(ins <= idx))
}
