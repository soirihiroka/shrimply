use crate::items::{ALL_TRACK_KINDS, TimelineTrack, dispatch_track_kind};
use crate::project::{Project, TrackAddress, TrackKey, TrackKind, TrackRef};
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
    kind_rows: [std::ops::Range<usize>; 4],
    rows_by_id: hashbrown::HashMap<(TrackKind, uuid::Uuid), usize>,
}

impl TrackLayout {
    pub fn build(project: &Project, virtual_tracks: &[(TrackKind, usize)]) -> Self {
        let mut entries = Vec::with_capacity(root_count(project) + virtual_tracks.len());
        let mut root_rows = ALL_TRACK_KINDS.map(|k| vec![0; track_count(project, k)]);
        let mut rows_by_id = hashbrown::HashMap::with_capacity(root_count(project));
        let kind_rows = ALL_TRACK_KINDS.map(|kind| {
            let start = entries.len();
            let count = track_count(project, kind);
            let virtuals = filtered_track_indices(virtual_tracks, kind);
            let total = count + virtuals.len();
            for step in 0..total {
                let final_idx = visual_index(kind, total, step);
                let real_idx = match virtuals.binary_search(&final_idx) {
                    Ok(_) => {
                        entries.push(LayoutRow::Virtual(TrackKey {
                            kind,
                            track_index: final_idx,
                        }));
                        continue;
                    }
                    Err(before) => final_idx - before,
                };
                let row = TrackRow::new(project, kind, real_idx);
                root_rows[kind_order(kind)][real_idx] = entries.len();
                rows_by_id.insert((kind, row.address.track_id()), entries.len());
                entries.push(LayoutRow::Real(row));
            }
            start..entries.len()
        });
        Self {
            entries,
            kind_rows,
            rows_by_id,
            root_rows,
            virtual_tracks: virtual_tracks.into(),
        }
    }

    pub fn row_for_track(&self, kind: TrackKind, track_index: usize) -> Option<usize> {
        self.root_rows[kind_order(kind)].get(track_index).copied()
    }

    pub fn preview_row_for_track(&self, kind: TrackKind, track_index: usize) -> Option<usize> {
        // Preview indices already include provisional tracks.
        let rows = &self.kind_rows[kind_order(kind)];
        (track_index < rows.len()).then(|| rows.start + visual_index(kind, rows.len(), track_index))
    }

    pub fn preview_index(&self, kind: TrackKind, row: usize) -> usize {
        let rows = &self.kind_rows[kind_order(kind)];
        visual_index(kind, rows.len(), row - rows.start)
    }

    pub fn row_for_address(&self, address: &TrackAddress) -> Option<usize> {
        if !address.is_root() {
            return None;
        }
        self.rows_by_id
            .get(&(address.kind(), address.track_id()))
            .copied()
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

impl TrackRow {
    fn new(project: &Project, kind: TrackKind, track_index: usize) -> Self {
        let key = TrackKey { kind, track_index };
        let address =
            crate::selection_state::track_address(project, key).expect("valid root track");
        Self { key, address }
    }

    pub(crate) fn at_y(project: &Project, y: f64) -> Option<Self> {
        let (kind, index, _) = track_at_y(project, y)?;
        Some(Self::new(project, kind, index))
    }

    pub(crate) fn current_row(&self, project: &Project) -> Option<usize> {
        // An async drop may outlive a reorder. Only trust the slot while its ID matches.
        let key = if crate::selection_state::track_address(project, self.key).as_ref()
            == Some(&self.address)
        {
            self.key
        } else {
            crate::selection_state::track_key(project, &self.address)?
        };
        row_for_track(project, key.kind, key.track_index)
    }
}

pub(crate) fn root_tracks(project: &Project) -> impl Iterator<Item = (TrackAddress, TrackRef<'_>)> {
    ALL_TRACK_KINDS.into_iter().flat_map(move |kind| {
        let count = track_count(project, kind);
        (0..count).map(move |position| {
            let track_index = visual_index(kind, count, position);
            crate::selection_state::root_track(project, TrackKey { kind, track_index })
                .expect("valid root track")
        })
    })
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
    // Dragged groups keep insertions sorted by kind and then final track index.
    let mut original_row = row;
    let mut start = 0;
    for kind in ALL_TRACK_KINDS {
        let end = virtual_tracks.partition_point(|&(k, _)| kind_order(k) <= kind_order(kind));
        let inserted = &virtual_tracks[start..end];
        let total = track_count(project, kind) + inserted.len();
        if original_row < total {
            let index = visual_index(kind, total, original_row);
            return match inserted.binary_search_by_key(&index, |&(_, i)| i) {
                Ok(_) => DragTrackRow::Provisional(TrackKey {
                    kind,
                    track_index: index,
                }),
                Err(before) => DragTrackRow::Original(
                    row_for_track(project, kind, index - before).expect("real track"),
                ),
            };
        }
        original_row -= total;
        start = end;
    }
    DragTrackRow::Original(row - virtual_tracks.len())
}

pub fn row_for_track(project: &Project, kind: TrackKind, track_index: usize) -> Option<usize> {
    let count = track_count(project, kind);
    (track_index < count)
        .then(|| prior_root_rows(project, kind) + visual_index(kind, count, track_index))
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
