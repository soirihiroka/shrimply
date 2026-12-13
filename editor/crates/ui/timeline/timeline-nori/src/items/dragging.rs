use super::placement::{group_collides_with_project, group_existing_track, group_ignores_item};
use super::*;
use shrimply_project_document::project::{video_media_span, video_natural_end_position};
use shrimply_timeline_snap::SnapRepo;

pub fn dragged_group_for_hit(
    project: &Project,
    selected_items: &[ItemKey],
    hit: ItemKey,
    view: TimelineViewState,
    x: f64,
    collision_mode: DragCollisionMode,
) -> Option<DraggedGroup> {
    let (hit_start, _) = item_times(project, hit)?;
    let pointer_time = Time::from_seconds_f64(x_to_time(x, view));
    let mut items: Vec<_> = selected_items
        .iter()
        .copied()
        .filter_map(|key| item_times(project, key).map(|(start, end)| DraggedGroupItem { key, start, end }))
        .collect();
    if items.iter().all(|item| item.key != hit) {
        let (start, end) = item_times(project, hit)?;
        items = vec![DraggedGroupItem { key: hit, start, end }];
    }
    Some(DraggedGroup {
        grabbed: hit,
        grabbed_start: hit_start,
        pointer_offset: pointer_time.signed_sub(hit_start),
        target_start: hit_start,
        track_offsets: [0; 4],
        new_tracks: Vec::new(),
        collision_mode,
        valid_drop: true,
        preview_status: DragPreviewStatus::Clear,
        blocked_indicators: Vec::new(),
        overwrite_indicators: Vec::new(),
        items,
        cross_scope_preview_row: None,
        hover_track: None,
    })
}

pub fn update_dragged_group(
    group: &mut DraggedGroup,
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
    snap_repository: &SnapRepo,
) {
    let previous = (group.collision_mode == DragCollisionMode::Block).then(|| drag_position(group));
    let content_y = y + view.scroll_y;
    let target = Time::from_seconds_f64(x_to_time(x, view)).signed_sub(group.pointer_offset);
    let target = crate::snapping::snap_to_frame(snap_repository, target, project.frame_step());
    let earliest_start = group
        .items
        .iter()
        .map(|item| item.start)
        .min()
        .unwrap_or(group.grabbed_start);
    group.target_start = target.max(group.grabbed_start.signed_sub(earliest_start));
    group.blocked_indicators.clear();
    group.overwrite_indicators.clear();
    group.cross_scope_preview_row = None;

    let hover_track = (y >= RULER_HEIGHT)
        .then(|| crate::math::track_row_at_y(content_y))
        .flatten()
        .map(|row| {
            group
                .hover_track
                .filter(|(prev, track)| {
                    *prev == row
                        && match track {
                            DragTrackRow::Original(_) => true,
                            DragTrackRow::Provisional(key) => {
                                group.new_tracks.contains(&(key.kind, key.track_index))
                            }
                        }
                })
                .unwrap_or_else(|| (row, drag_track_row(project, &group.new_tracks, row)))
        });
    group.hover_track = hover_track;
    let offset = match hover_track {
        Some((_, DragTrackRow::Provisional(key))) if key.kind == group.grabbed.kind => {
            let delta = key.track_index as isize
                - group.grabbed.track_index as isize
                - track_offset(group, key.kind);
            for offset in &mut group.track_offsets {
                *offset += delta;
            }
            resolve_dragged_group(project, group, previous);
            return;
        }
        Some((_, DragTrackRow::Original(row))) => {
            target_track_at_y(project, group.grabbed.kind, row_y(row)).map(|(index, edge)| {
                index as isize - isize::from(edge == Some(0)) - group.grabbed.track_index as isize
            })
        }
        _ => None,
    };
    let Some(offset) = offset else {
        group.valid_drop = false;
        group.new_tracks.clear();
        group.preview_status = DragPreviewStatus::Blocked;
        return;
    };
    set_track_offsets(project, group, offset);
    resolve_dragged_group(project, group, previous);
}

fn drag_position(group: &DraggedGroup) -> DragPosition {
    DragPosition {
        target_start: group.target_start,
        track_offsets: group.track_offsets,
        new_tracks: group.new_tracks.clone(),
        valid_drop: group.valid_drop,
    }
}

fn resolve_dragged_group(project: &Project, group: &mut DraggedGroup, previous: Option<DragPosition>) {
    group.overwrite_indicators.clear();
    group.blocked_indicators.clear();
    let clear_status = |new_tracks: &[(TrackKind, usize)]| {
        if new_tracks.is_empty() {
            DragPreviewStatus::Clear
        } else {
            DragPreviewStatus::NewTrack
        }
    };
    match group.collision_mode {
        DragCollisionMode::Overwrite => {
            let Some(placements) = dragged_group_placements(project, group) else {
                group.valid_drop = false;
                group.preview_status = DragPreviewStatus::Blocked;
                return;
            };
            if placements_collide(&placements) {
                group.valid_drop = false;
                fill_placement_indicators(&placements, &mut group.blocked_indicators);
                group.preview_status = DragPreviewStatus::Blocked;
                return;
            }
            fill_collision_indicators_by(
                project,
                &placements,
                |p| group_existing_track(group, p),
                |k, t, i| group_ignores_item(group, k, t, i),
                &mut group.overwrite_indicators,
            );
            group.valid_drop = true;
            group.preview_status = if !group.overwrite_indicators.is_empty() {
                DragPreviewStatus::Overwrite
            } else {
                clear_status(&group.new_tracks)
            };
        }
        DragCollisionMode::Block => {
            if can_place_dragged_group(project, group) {
                group.valid_drop = true;
                group.preview_status = clear_status(&group.new_tracks);
                return;
            }
            if let Some(placements) = dragged_group_placements(project, group) {
                fill_placement_indicators(&placements, &mut group.blocked_indicators);
            }
            if let Some(prev) = previous {
                group.target_start = prev.target_start;
                group.track_offsets = prev.track_offsets;
                group.new_tracks = prev.new_tracks;
                group.valid_drop = prev.valid_drop;
            }
            group.preview_status = DragPreviewStatus::Blocked;
        }
        DragCollisionMode::NewTrack => {
            if !can_place_dragged_group(project, group) {
                add_collision_tracks(project, group);
            }
            let Some(placements) = dragged_group_placements(project, group) else {
                group.valid_drop = false;
                group.preview_status = DragPreviewStatus::Blocked;
                return;
            };
            if placements_collide(&placements) || group_collides_with_project(project, group, &placements) {
                group.valid_drop = false;
                fill_placement_indicators(&placements, &mut group.blocked_indicators);
                group.preview_status = DragPreviewStatus::Blocked;
                return;
            }
            group.valid_drop = true;
            group.preview_status = clear_status(&group.new_tracks);
        }
    }
}

pub fn item_natural_end_edges_at_address(project: &Project, address: &ItemAddress) -> Vec<Time> {
    let Some(item) = project.item(address) else {
        return Vec::new();
    };
    let track = address.track();
    item_natural_end_edges(project, &item)
        .into_iter()
        .filter_map(|time| project.sequence_time_to_timeline(&track, time))
        .collect()
}

fn item_natural_end_edges(project: &Project, item: &ItemRef<'_>) -> Vec<Time> {
    let mut local = Vec::new();
    match item {
        ItemRef::Video(item) => {
            let duration = shrimply_project_document::source_events::duration_for_item(
                item,
                project.canvas_size,
            );
            let first = video_natural_end_position(item, duration).filter(|m| *m > item.start);
            push_natural_end_times(&mut local, item.start, item.end, first, video_natural_end_interval(item));
        }
        ItemRef::Audio(item) => push_natural_end_times(
            &mut local,
            item.start,
            item.end,
            media_item_natural_end_position(
                item.start,
                item.time_offset,
                item.source_duration,
                item.playback_speed,
                item.repeat_strategy,
            )
            .filter(|m| *m > item.start),
            media_natural_end_interval(item.source_duration, item.playback_speed, item.repeat_strategy),
        ),
        ItemRef::Comment(_) | ItemRef::Caption(_) => {}
    }
    local
}

fn item_natural_span(project: &Project, item: &ItemRef<'_>) -> Option<(Time, Time)> {
    match item {
        ItemRef::Video(item) if item.repeats_keyframes() => generated_item_natural_span(item),
        ItemRef::Video(item) => video_media_span(
            item,
            shrimply_project_document::source_events::duration_for_item(item, project.canvas_size),
        ),
        ItemRef::Audio(item) => media_real_span(
            item.start,
            item.time_offset,
            item.source_duration,
            item.playback_speed,
            item.repeat_strategy,
        ),
        ItemRef::Comment(_) | ItemRef::Caption(_) => None,
    }
}

pub fn item_natural_snap_targets_for_item(
    project: &Project,
    track: &crate::project::TrackAddress,
    item: &ItemRef<'_>,
) -> Vec<Time> {
    let mut targets = item_natural_end_edges(project, item);
    if let Some((start, end)) = item_natural_span(project, item) {
        targets.extend([start, end]);
    }
    targets
        .into_iter()
        .filter_map(|time| project.sequence_time_to_timeline(track, time))
        .collect()
}

pub fn item_natural_resize_candidates_at_address(project: &Project, address: &ItemAddress) -> Vec<Time> {
    let Some(item) = project.item(address) else {
        return Vec::new();
    };
    let track = address.track();
    let mut targets = item_natural_snap_targets_for_item(project, &track, &item);
    if let Some((start, end)) = item_natural_span(project, &item)
        && let (Some(tl_start), Some(tl_end), Some((cur_start, cur_end))) = (
            project.sequence_time_to_timeline(&track, start),
            project.sequence_time_to_timeline(&track, end),
            project.timeline_item_times(address),
        )
    {
        let duration = tl_start.max(tl_end).saturating_sub(tl_start.min(tl_end));
        targets.extend([
            cur_end.saturating_sub(duration),
            cur_start.saturating_add(duration),
        ]);
    }
    targets
}

fn push_natural_end_times(
    edges: &mut Vec<Time>,
    start: Time,
    end: Time,
    first: Option<Time>,
    interval: Option<Time>,
) {
    let Some(mut position) = first else {
        return;
    };
    if let Some(interval) = interval {
        if interval <= Time::ZERO {
            return;
        }
        while position > start {
            let previous = Time {
                seconds: position.seconds - interval.seconds,
            };
            if previous <= start {
                break;
            }
            position = previous;
        }
        while position <= start {
            position = position.saturating_add(interval);
        }
    } else if position <= start {
        return;
    }
    while position < end {
        edges.push(position);
        let Some(interval) = interval else {
            break;
        };
        position = position.saturating_add(interval);
    }
}

pub fn target_track_index(group: &DraggedGroup, item: &DraggedGroupItem) -> Option<usize> {
    let index = item.key.track_index as isize + track_offset(group, item.key.kind);
    (index >= 0).then_some(index as usize)
}

pub fn track_offset(group: &DraggedGroup, kind: TrackKind) -> isize {
    group.track_offsets[kind_order(kind)]
}

pub fn set_track_offset(group: &mut DraggedGroup, kind: TrackKind, offset: isize) {
    group.track_offsets[kind_order(kind)] = offset;
}

pub fn set_track_offsets(project: &Project, group: &mut DraggedGroup, track_offset: isize) {
    group.track_offsets = [0; 4];
    group.new_tracks.clear();
    for kind in ALL_TRACK_KINDS {
        let Some((source_min, source_max)) = group_track_bounds(group, kind) else {
            continue;
        };
        let count = track_count(project, kind);
        let count_i = count as isize;
        let span = (source_max - source_min + 1) as usize;
        let new_before = (-(source_min + track_offset)).max(0).min(span as isize) as usize;
        let new_after = (source_max + track_offset + 1 - count_i).max(0).min(span as isize) as usize;
        let offset = (track_offset + new_before as isize)
            .clamp(-source_min, count_i + new_after as isize - 1 - source_max);
        set_track_offset(group, kind, offset);
        group.new_tracks.extend((0..new_before).map(|i| (kind, i)));
        group.new_tracks.extend((0..new_after).map(|i| (kind, count + i)));
    }
}

pub fn group_track_bounds(group: &DraggedGroup, kind: TrackKind) -> Option<(isize, isize)> {
    let mut tracks = group
        .items
        .iter()
        .filter(|item| item.key.kind == kind)
        .map(|item| item.key.track_index as isize);
    let first = tracks.next()?;
    Some(tracks.fold((first, first), |(lo, hi), t| (lo.min(t), hi.max(t))))
}

pub fn target_item_times(group: &DraggedGroup, item: &DraggedGroupItem) -> Option<(Time, Time)> {
    let delta = group.target_start.signed_sub(group.grabbed_start);
    let start = item.start.saturating_add(delta);
    Some((start, start.saturating_add(item.end.signed_sub(item.start))))
}

pub fn move_dragged_group(project: &mut Project, group: &DraggedGroup) -> Option<Vec<ItemKey>> {
    let placements = dragged_group_placements(project, group)?;
    let overwrite = group.collision_mode == DragCollisionMode::Overwrite;
    if placements_collide(&placements) || (!overwrite && group_collides_with_project(project, group, &placements)) {
        return None;
    }
    let mut selection = Vec::with_capacity(placements.len());
    for kind in ALL_TRACK_KINDS {
        let new_tracks = new_track_indices(group, kind);
        dispatch_track_kind!(kind, |T| {
            commit_placements::<T>(
                project,
                &placements,
                &new_tracks,
                overwrite,
                TimelineItem::set_times,
                &mut selection,
            )?
        });
    }
    Some(selection)
}
