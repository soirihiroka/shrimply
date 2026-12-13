use crate::project::{Project, Time, VisualTrack};
use crate::timeline_search::{self, TimeSlice};

use super::{
    DragCollisionMode, DragIndicator, DraggedGroup, DraggedGroupItem, ItemKey, TimelineTrack,
    TrackKind, group_track_bounds, set_track_offset, target_item_times, target_track_at_y,
    target_track_index, track_count,
};

#[derive(Clone, Copy)]
pub enum NewItemTarget {
    Automatic,
    AtY(f64),
}

#[derive(Clone, Copy)]
pub struct TrackFootprintItem {
    pub track_offset: usize,
    pub start: Time,
    pub end: Time,
}

pub struct NewItemGroup {
    pub kind: TrackKind,
    pub footprint: Vec<TrackFootprintItem>,
}

#[derive(Default)]
pub struct NewItemPlacement {
    pub base: usize,
    pub new_tracks: std::ops::Range<usize>,
}

pub fn place_new_items(
    project: &Project,
    items: &NewItemGroup,
    target: NewItemTarget,
    collision_mode: DragCollisionMode,
) -> NewItemPlacement {
    let NewItemTarget::AtY(y) = target else {
        return place_new_items_automatically(project, items);
    };
    if items.footprint.is_empty() {
        return NewItemPlacement::default();
    }
    let span = track_footprint_span(&items.footprint);
    let Some((base, new_track)) = target_track_at_y(project, items.kind, y) else {
        return place_new_items_automatically(project, items);
    };
    if let Some(new_track) = new_track {
        return NewItemPlacement {
            base,
            new_tracks: new_track..base + span,
        };
    }
    let fits = base + span <= track_count(project, items.kind)
        && !footprint_collides_at(&items.footprint, base, |track, start, end| {
            new_item_collides(project, items.kind, track, start, end)
        });
    if collision_mode == DragCollisionMode::Block && !fits {
        place_new_items_automatically(project, items)
    } else {
        place_new_items_at_base(project, items, base, collision_mode)
    }
}

pub fn place_new_items_at_base(
    project: &Project,
    items: &NewItemGroup,
    base: usize,
    collision_mode: DragCollisionMode,
) -> NewItemPlacement {
    if items.footprint.is_empty() {
        return NewItemPlacement::default();
    }
    let count = track_count(project, items.kind);
    let span = track_footprint_span(&items.footprint);
    let occupied = footprint_collides_at(&items.footprint, base, |track, start, end| {
        track < count && new_item_collides(project, items.kind, track, start, end)
    });
    let first_new = if occupied && collision_mode != DragCollisionMode::Overwrite {
        base.min(count)
    } else {
        count
    };
    NewItemPlacement {
        base,
        new_tracks: first_new..base + span,
    }
}

fn place_new_items_automatically(project: &Project, items: &NewItemGroup) -> NewItemPlacement {
    let count = track_count(project, items.kind);
    let base = choose_track_base(
        count,
        &items.footprint,
        None,
        |track, start, end| new_item_collides(project, items.kind, track, start, end),
        |track, start, end| {
            items.kind == TrackKind::Video
                && visual_track_is_obscured(&project.video_tracks, track, start, end)
        },
    );
    NewItemPlacement {
        base,
        new_tracks: count..base + track_footprint_span(&items.footprint),
    }
}

fn new_item_collides(
    project: &Project,
    kind: TrackKind,
    track: usize,
    start: Time,
    end: Time,
) -> bool {
    match kind {
        TrackKind::Comment | TrackKind::Caption => true,
        TrackKind::Video => project
            .video_tracks
            .get(track)
            .is_none_or(|t| timeline_search::collides(&t.items, start, end)),
        TrackKind::Audio => project
            .audio_tracks
            .get(track)
            .is_none_or(|t| timeline_search::collides(&t.items, start, end)),
    }
}

pub fn choose_track_base(
    track_count: usize,
    footprint: &[TrackFootprintItem],
    preferred_base: Option<usize>,
    collides: impl Fn(usize, Time, Time) -> bool,
    obscures: impl Fn(usize, Time, Time) -> bool,
) -> usize {
    let span = track_footprint_span(footprint);
    let fits = |base| {
        base + span <= track_count
            && !footprint_collides_at(footprint, base, |t, s, e| collides(t, s, e))
    };
    if let Some(base) = preferred_base
        && fits(base)
    {
        return base;
    }
    track_count
        .checked_sub(span)
        .and_then(|last| {
            (0..=last).filter(|&b| fits(b)).min_by_key(|&b| {
                (
                    footprint_collides_at(footprint, b, |t, s, e| obscures(t, s, e)),
                    b,
                )
            })
        })
        .unwrap_or(track_count)
}

pub fn track_footprint_span(footprint: &[TrackFootprintItem]) -> usize {
    footprint
        .iter()
        .map(|item| item.track_offset + 1)
        .max()
        .unwrap_or(0)
}

fn footprint_collides_at(
    footprint: &[TrackFootprintItem],
    base: usize,
    collides: impl Fn(usize, Time, Time) -> bool,
) -> bool {
    footprint
        .iter()
        .any(|item| collides(base + item.track_offset, item.start, item.end))
}

pub fn visual_track_is_obscured(
    tracks: &[VisualTrack],
    track_index: usize,
    start: Time,
    end: Time,
) -> bool {
    !tracks[track_index].enabled
        || tracks[track_index + 1..]
            .iter()
            .any(|track| track.enabled && timeline_search::collides(&track.items, start, end))
}

#[derive(Clone, Copy)]
pub struct ItemPlacement {
    pub key: ItemKey,
    pub target_track_index: usize,
    pub start: Time,
    pub end: Time,
}

pub fn dragged_group_placements(
    project: &Project,
    group: &DraggedGroup,
) -> Option<Vec<ItemPlacement>> {
    let mut new_counts = [0usize; 4];
    for &(kind, _) in &group.new_tracks {
        new_counts[crate::rows::kind_order(kind)] += 1;
    }
    let mut placements = Vec::with_capacity(group.items.len());
    for item in &group.items {
        let target_track_index = target_track_index(group, item)?;
        let final_count = track_count(project, item.key.kind)
            + new_counts[crate::rows::kind_order(item.key.kind)];
        if target_track_index >= final_count {
            return None;
        }
        let (start, end) = target_item_times(group, item)?;
        placements.push(ItemPlacement {
            key: item.key,
            target_track_index,
            start,
            end,
        });
    }
    Some(placements)
}

pub fn can_place_dragged_group(project: &Project, group: &DraggedGroup) -> bool {
    let Some(placements) = dragged_group_placements(project, group) else {
        return false;
    };
    !placements_collide(&placements) && !group_collides_with_project(project, group, &placements)
}

pub fn placements_collide(placements: &[ItemPlacement]) -> bool {
    placements.iter().enumerate().any(|(i, a)| {
        placements[i + 1..].iter().any(|b| {
            a.key.kind == b.key.kind
                && a.target_track_index == b.target_track_index
                && time_ranges_collide(a.start, a.end, b.start, b.end)
        })
    })
}

pub(super) fn existing_track_for(
    new_tracks: &[(TrackKind, usize)],
    placement: ItemPlacement,
) -> Option<usize> {
    original_track_index(
        placement.target_track_index,
        new_tracks
            .iter()
            .filter_map(|&(k, i)| (k == placement.key.kind).then_some(i)),
    )
}

pub(crate) fn drag_items_contain(
    items: &[DraggedGroupItem],
    kind: TrackKind,
    track_index: usize,
    item_index: usize,
) -> bool {
    let key = ItemKey {
        kind,
        track_index,
        item_index,
    };
    items.iter().any(|item| item.key == key)
}

pub(super) fn group_collides_with_project(
    project: &Project,
    group: &DraggedGroup,
    placements: &[ItemPlacement],
) -> bool {
    collides_with_project_by(
        project,
        placements,
        |p| existing_track_for(&group.new_tracks, p),
        |k, t, i| drag_items_contain(&group.items, k, t, i),
    )
}

pub(super) fn collides_with_project_by(
    project: &Project,
    placements: &[ItemPlacement],
    mut existing_track: impl FnMut(ItemPlacement) -> Option<usize>,
    mut is_ignored: impl FnMut(TrackKind, usize, usize) -> bool,
) -> bool {
    placements.iter().copied().any(|placement| {
        let Some(track_index) = existing_track(placement) else {
            return false;
        };
        let (range_start, range_end) = (
            placement.start.min(placement.end),
            placement.start.max(placement.end),
        );
        dispatch_track_kind!(placement.key.kind, |T| {
            T::tracks(project).get(track_index).is_none_or(|track| {
                timeline_search::overlapping(track.items(), range_start, range_end).any(
                    |(i, item)| {
                        !is_ignored(placement.key.kind, track_index, i)
                            && item.start() < range_end
                            && item.end() > range_start
                    },
                )
            })
        })
    })
}

pub fn new_track_indices(group: &DraggedGroup, kind: TrackKind) -> Vec<usize> {
    crate::rows::filtered_track_indices(&group.new_tracks, kind)
}

pub(super) fn fill_placement_indicators(
    placements: &[ItemPlacement],
    out: &mut Vec<DragIndicator>,
) {
    out.clear();
    out.extend(placements.iter().map(|p| DragIndicator {
        kind: p.key.kind,
        track_index: p.target_track_index,
        start: p.start,
        end: p.end,
    }));
}

pub(super) fn fill_collision_indicators_by(
    project: &Project,
    placements: &[ItemPlacement],
    mut existing_track: impl FnMut(ItemPlacement) -> Option<usize>,
    mut is_ignored: impl FnMut(TrackKind, usize, usize) -> bool,
    out: &mut Vec<DragIndicator>,
) {
    out.clear();
    for &placement in placements {
        let Some(track_index) = existing_track(placement) else {
            continue;
        };
        dispatch_track_kind!(placement.key.kind, |T| {
            if let Some(track) = T::tracks(project).get(track_index) {
                for (index, item) in
                    timeline_search::overlapping(track.items(), placement.start, placement.end)
                {
                    if is_ignored(placement.key.kind, track_index, index) {
                        continue;
                    }
                    let start = item.start().max(placement.start);
                    let end = item.end().min(placement.end);
                    if start < end {
                        out.push(DragIndicator {
                            kind: placement.key.kind,
                            track_index: placement.target_track_index,
                            start,
                            end,
                        });
                    }
                }
            }
        });
    }
}

pub fn add_collision_tracks(project: &Project, group: &mut DraggedGroup) {
    let Some(placements) = dragged_group_placements(project, group) else {
        return;
    };
    let mut colliding = [false; 4];
    for &p in &placements {
        if group_collides_with_project(project, group, &[p]) {
            colliding[crate::rows::kind_order(p.key.kind)] = true;
        }
    }
    for kind in super::ALL_TRACK_KINDS {
        if !colliding[crate::rows::kind_order(kind)] {
            continue;
        }
        let Some((min_track, max_track)) = group_track_bounds(group, kind) else {
            continue;
        };
        let (source_base, span) = (min_track as usize, (max_track - min_track + 1) as usize);
        let target_base = placements
            .iter()
            .filter(|p| p.key.kind == kind)
            .map(|p| p.target_track_index)
            .min()
            .unwrap_or(source_base);
        group.new_tracks.retain(|&(k, _)| k != kind);
        let count = track_count(project, kind);
        if span > 0 && span <= count {
            if let Some(existing_base) =
                (target_base.saturating_add(1)..=count - span).find(|&base| {
                    set_track_offset(group, kind, base as isize - source_base as isize);
                    dragged_group_placements(project, group).is_some_and(|ps| {
                        let kind_ps: Vec<_> =
                            ps.into_iter().filter(|p| p.key.kind == kind).collect();
                        !placements_collide(&kind_ps)
                            && !group_collides_with_project(project, group, &kind_ps)
                    })
                })
            {
                set_track_offset(group, kind, existing_base as isize - source_base as isize);
                continue;
            }
        }
        let new_track_base = match kind {
            TrackKind::Audio => count,
            _ => target_base.saturating_add(span).min(count),
        };
        set_track_offset(group, kind, new_track_base as isize - source_base as isize);
        group
            .new_tracks
            .extend((0..span).map(|offset| (kind, new_track_base + offset)));
    }
}

pub fn insert_new_tracks<T: Default>(tracks: &mut Vec<T>, indices: &[usize]) -> Option<()> {
    let mut indices = indices.to_vec();
    indices.sort_unstable();
    indices.dedup();
    for index in indices {
        if index > tracks.len() {
            return None;
        }
        tracks.insert(index, T::default());
    }
    Some(())
}

pub(crate) fn original_track_index(
    target: usize,
    inserted: impl IntoIterator<Item = usize>,
) -> Option<usize> {
    let mut inserted_before = 0;
    for index in inserted {
        if index == target {
            return None;
        }
        inserted_before += usize::from(index < target);
    }
    target.checked_sub(inserted_before)
}

pub use shrimply_timeline_edit::edit::time_ranges_collide;
