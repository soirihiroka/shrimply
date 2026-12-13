use super::canvas::Color;
use super::project::{AudioSource, Project, SequenceReference, TrackAddress, VideoItemContent};
use super::project::{TrackKey, TrackKind};
use uuid::Uuid;

use super::{RULER_HEIGHT, TRACK_HEIGHT};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackRow {
    pub address: TrackAddress,
    pub root_key: Option<TrackKey>,
    pub depth: usize,
}

pub fn rows(project: &Project) -> Vec<TrackRow> {
    let mut rows = Vec::new();
    for (track_index, track) in project.comment_tracks.iter().enumerate().rev() {
        rows.push(TrackRow {
            address: TrackAddress::Comment { track_id: track.id },
            root_key: Some(TrackKey {
                kind: TrackKind::Comment,
                track_index,
            }),
            depth: 0,
        });
    }
    for (track_index, track) in project.caption_tracks.iter().enumerate().rev() {
        rows.push(TrackRow {
            address: TrackAddress::Caption { track_id: track.id },
            root_key: Some(TrackKey {
                kind: TrackKind::Caption,
                track_index,
            }),
            depth: 0,
        });
    }
    for (track_index, track) in project.video_tracks.iter().enumerate().rev() {
        rows.push(TrackRow {
            address: TrackAddress::Video {
                sequence_path: Vec::new(),
                track_id: track.id,
            },
            root_key: Some(TrackKey {
                kind: TrackKind::Video,
                track_index,
            }),
            depth: 0,
        });
        append_nested_items(
            project,
            TrackKind::Video,
            video_folded_hosts(&track.items),
            &[],
            1,
            &mut rows,
            &mut Vec::new(),
        );
    }
    for (track_index, track) in project.audio_tracks.iter().enumerate() {
        rows.push(TrackRow {
            address: TrackAddress::Audio {
                sequence_path: Vec::new(),
                track_id: track.id,
            },
            root_key: Some(TrackKey {
                kind: TrackKind::Audio,
                track_index,
            }),
            depth: 0,
        });
        append_nested_items(
            project,
            TrackKind::Audio,
            audio_folded_hosts(&track.items),
            &[],
            1,
            &mut rows,
            &mut Vec::new(),
        );
    }
    rows
}

fn video_folded_hosts(
    items: &[super::project::VideoItem],
) -> impl Iterator<Item = (Uuid, SequenceReference)> + '_ {
    items.iter().filter_map(|item| match item.content {
        VideoItemContent::FoldedSequence(reference) => Some((item.id, reference)),
        _ => None,
    })
}

fn audio_folded_hosts(
    items: &[super::project::AudioItem],
) -> impl Iterator<Item = (Uuid, SequenceReference)> + '_ {
    items.iter().filter_map(|item| match item.source {
        AudioSource::FoldedSequence(reference) => Some((item.id, reference)),
        AudioSource::Media
        | AudioSource::Tts(_)
        | AudioSource::Generator(_)
        | AudioSource::Live(_) => None,
    })
}

fn append_nested_items(
    project: &Project,
    kind: TrackKind,
    hosts: impl Iterator<Item = (Uuid, SequenceReference)>,
    path: &[Uuid],
    depth: usize,
    rows: &mut Vec<TrackRow>,
    stack: &mut Vec<Uuid>,
) {
    if project.expanded_sequence_paths.is_empty() {
        return;
    }
    for (id, reference) in hosts {
        let mut nested_path = path.to_vec();
        nested_path.push(id);
        if project
            .expanded_sequence_paths
            .iter()
            .any(|expanded| expanded == &nested_path)
        {
            append_sequence_rows(project, kind, reference, &nested_path, depth, rows, stack);
        }
    }
}

fn append_sequence_rows(
    project: &Project,
    kind: TrackKind,
    reference: SequenceReference,
    path: &[Uuid],
    depth: usize,
    rows: &mut Vec<TrackRow>,
    stack: &mut Vec<Uuid>,
) {
    if stack.contains(&reference.sequence_id) {
        return;
    }
    let Some(sequence) = project.folded_sequence(reference.sequence_id) else {
        return;
    };
    stack.push(reference.sequence_id);
    match kind {
        TrackKind::Video => {
            for track in sequence.video_tracks.iter().rev() {
                rows.push(TrackRow {
                    address: TrackAddress::Video {
                        sequence_path: path.to_vec(),
                        track_id: track.id,
                    },
                    root_key: None,
                    depth,
                });
                append_nested_items(
                    project,
                    kind,
                    video_folded_hosts(&track.items),
                    path,
                    depth + 1,
                    rows,
                    stack,
                );
            }
        }
        TrackKind::Audio => {
            for track in &sequence.audio_tracks {
                rows.push(TrackRow {
                    address: TrackAddress::Audio {
                        sequence_path: path.to_vec(),
                        track_id: track.id,
                    },
                    root_key: None,
                    depth,
                });
                append_nested_items(
                    project,
                    kind,
                    audio_folded_hosts(&track.items),
                    path,
                    depth + 1,
                    rows,
                    stack,
                );
            }
        }
        TrackKind::Comment | TrackKind::Caption => {}
    }
    stack.pop();
}

pub fn color(kind: TrackKind) -> Color {
    match kind {
        TrackKind::Video => Color::ACCENT_BLUE,
        TrackKind::Comment => Color::ACCENT_YELLOW,
        TrackKind::Caption => Color::ACCENT_YELLOW,
        TrackKind::Audio => Color::ACCENT_GREEN,
    }
}

pub fn track_at_y(project: &Project, y: f64) -> Option<(TrackKind, usize, usize)> {
    if y < RULER_HEIGHT {
        return None;
    }

    let row = ((y - RULER_HEIGHT) / TRACK_HEIGHT).floor() as usize;
    if project.expanded_sequence_paths.is_empty() {
        let mut cursor = 0;
        for (kind, count) in [
            (TrackKind::Comment, project.comment_tracks.len()),
            (TrackKind::Caption, project.caption_tracks.len()),
            (TrackKind::Video, project.video_tracks.len()),
            (TrackKind::Audio, project.audio_tracks.len()),
        ] {
            if row < cursor + count {
                let offset = row - cursor;
                let track_index = if reversed(kind) {
                    count - 1 - offset
                } else {
                    offset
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
    if y < RULER_HEIGHT {
        return None;
    }

    let row = ((y - RULER_HEIGHT) / TRACK_HEIGHT).floor() as usize;
    let count = track_count(project, kind);
    if let Some(track_index) =
        (0..count).find(|track_index| row_for_track(project, kind, *track_index) == Some(row))
    {
        return Some((track_index, None));
    }
    let (start_row, end_row) = track_block_rows(project, kind);
    if row.checked_add(1) == Some(start_row) {
        let index = if reversed(kind) { count } else { 0 };
        return Some((index, Some(index)));
    }
    if row == end_row {
        let index = if reversed(kind) { 0 } else { count };
        return Some((index, Some(index)));
    }
    None
}

pub fn track_count(project: &Project, kind: TrackKind) -> usize {
    match kind {
        TrackKind::Comment => project.comment_tracks.len(),
        TrackKind::Caption => project.caption_tracks.len(),
        TrackKind::Video => project.video_tracks.len(),
        TrackKind::Audio => project.audio_tracks.len(),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DragTrackRow {
    Provisional(TrackKey),
    Original(usize),
}

pub(crate) fn drag_track_row(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    row: usize,
) -> DragTrackRow {
    let mut inserted_before = 0;
    for &track in virtual_tracks {
        let Some(virtual_row) = projected_row_for_virtual_track(project, virtual_tracks, track)
        else {
            continue;
        };
        if virtual_row == row {
            return DragTrackRow::Provisional(TrackKey {
                kind: track.0,
                track_index: track.1,
            });
        }
        inserted_before += usize::from(virtual_row < row);
    }
    DragTrackRow::Original(row.saturating_sub(inserted_before))
}

pub fn row_for_track(project: &Project, kind: TrackKind, track_index: usize) -> Option<usize> {
    if project.expanded_sequence_paths.is_empty() {
        let count = track_count(project, kind);
        if track_index >= count {
            return None;
        }
        let offset = if reversed(kind) {
            count - 1 - track_index
        } else {
            track_index
        };
        return Some(track_block_rows(project, kind).0 + offset);
    }
    rows(project)
        .iter()
        .position(|row| row.root_key == Some(TrackKey { kind, track_index }))
}

pub fn row_for_address(project: &Project, address: &TrackAddress) -> Option<usize> {
    rows(project).iter().position(|row| &row.address == address)
}

pub fn projected_row_for_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    virtual_tracks: &[(TrackKind, usize)],
) -> Option<usize> {
    let row = row_for_track(project, kind, track_index)?;
    let new_indices = virtual_indices(virtual_tracks, kind);
    let final_index = final_track_index(track_index, new_indices.iter().copied());
    let prior_kinds = virtual_tracks
        .iter()
        .filter(|(virtual_kind, _)| kind_order(*virtual_kind) < kind_order(kind))
        .count();
    let same_kind = new_indices
        .iter()
        .filter(|index| displayed_before(kind, **index, final_index))
        .count();
    Some(row + prior_kinds + same_kind)
}

pub fn projected_row_for_virtual_track(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    virtual_track: (TrackKind, usize),
) -> Option<usize> {
    if !virtual_tracks.contains(&virtual_track) {
        return None;
    }
    let (kind, virtual_index) = virtual_track;
    let new_indices = virtual_indices(virtual_tracks, kind);
    let prior_kinds = virtual_tracks
        .iter()
        .filter(|(virtual_kind, _)| kind_order(*virtual_kind) < kind_order(kind))
        .count();
    let prior_virtual = new_indices
        .iter()
        .filter(|index| displayed_before(kind, **index, virtual_index))
        .count();
    let prior_real = (0..track_count(project, kind))
        .filter(|track_index| {
            displayed_before(
                kind,
                final_track_index(*track_index, new_indices.iter().copied()),
                virtual_index,
            )
        })
        .map(|track_index| root_track_row_span(project, kind, track_index))
        .sum::<usize>();
    Some(track_block_rows(project, kind).0 + prior_kinds + prior_virtual + prior_real)
}

fn virtual_indices(virtual_tracks: &[(TrackKind, usize)], kind: TrackKind) -> Vec<usize> {
    let mut indices = virtual_tracks
        .iter()
        .filter_map(|(track_kind, index)| (*track_kind == kind).then_some(*index))
        .collect::<Vec<_>>();
    indices.sort_unstable();
    indices.dedup();
    indices
}

pub fn projected_track_index(key: TrackKey, virtual_tracks: &[(TrackKind, usize)]) -> usize {
    final_track_index(
        key.track_index,
        virtual_tracks
            .iter()
            .filter_map(|&(kind, index)| (kind == key.kind).then_some(index)),
    )
}

fn final_track_index(track_index: usize, new_indices: impl Iterator<Item = usize>) -> usize {
    new_indices.fold(track_index, |index, insertion| {
        index + usize::from(insertion <= index)
    })
}

fn displayed_before(kind: TrackKind, candidate: usize, target: usize) -> bool {
    if reversed(kind) {
        candidate > target
    } else {
        candidate < target
    }
}

fn reversed(kind: TrackKind) -> bool {
    matches!(
        kind,
        TrackKind::Comment | TrackKind::Caption | TrackKind::Video
    )
}

fn kind_order(kind: TrackKind) -> usize {
    match kind {
        TrackKind::Comment => 0,
        TrackKind::Caption => 1,
        TrackKind::Video => 2,
        TrackKind::Audio => 3,
    }
}

fn root_track_row_span(project: &Project, kind: TrackKind, track_index: usize) -> usize {
    let Some(row) = row_for_track(project, kind, track_index) else {
        return 0;
    };
    let next_index = if reversed(kind) {
        track_index.checked_sub(1)
    } else {
        track_index.checked_add(1)
    };
    next_index
        .and_then(|index| row_for_track(project, kind, index))
        .unwrap_or_else(|| track_block_rows(project, kind).1)
        .saturating_sub(row)
}

fn track_block_rows(project: &Project, kind: TrackKind) -> (usize, usize) {
    let comment_end = project.comment_tracks.len();
    let caption_end = comment_end + project.caption_tracks.len();
    let (expanded_video, expanded_audio) = if project.expanded_sequence_paths.is_empty() {
        (0, 0)
    } else {
        let all_rows = rows(project);
        (
            count_expanded_rows_before(&all_rows, TrackKind::Video, project.video_tracks.len()),
            count_expanded_rows_before(&all_rows, TrackKind::Audio, project.audio_tracks.len()),
        )
    };
    let video_end = caption_end + project.video_tracks.len() + expanded_video;
    let audio_end = video_end + project.audio_tracks.len() + expanded_audio;
    match kind {
        TrackKind::Comment => (0, comment_end),
        TrackKind::Caption => (comment_end, caption_end),
        TrackKind::Video => (caption_end, video_end),
        TrackKind::Audio => (video_end, audio_end),
    }
}

pub fn expanded_rows_before(project: &Project, kind: TrackKind, end: usize) -> usize {
    if project.expanded_sequence_paths.is_empty() {
        return 0;
    }
    count_expanded_rows_before(&rows(project), kind, end)
}

fn count_expanded_rows_before(all_rows: &[TrackRow], kind: TrackKind, end: usize) -> usize {
    let mut count = 0;
    for row in all_rows {
        if row
            .root_key
            .is_some_and(|key| key.kind == kind && key.track_index >= end)
        {
            break;
        }
        if row.root_key.is_none()
            && matches!(
                (&row.address, kind),
                (TrackAddress::Caption { .. }, TrackKind::Caption)
                    | (TrackAddress::Video { .. }, TrackKind::Video)
                    | (TrackAddress::Audio { .. }, TrackKind::Audio)
            )
        {
            count += 1;
        }
    }
    count
}
