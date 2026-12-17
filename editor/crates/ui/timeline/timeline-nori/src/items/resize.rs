use super::*;
use shrimply_timeline_snap::SnapRepo;

pub fn resize_drag_for_hit(
    project: &Project,
    selected_items: &[ItemKey],
    key: ItemKey,
    edge: ItemEdge,
    collision_mode: DragCollisionMode,
    ignore_grouping: bool,
    ripple: bool,
) -> Option<ResizeDrag> {
    let (start, end) = item_times(project, key)?;
    let seed = if selected_items.contains(&key) {
        selected_items
    } else {
        std::slice::from_ref(&key)
    };
    let mut members = if ignore_grouping {
        seed.to_vec()
    } else {
        expand_grouped_selection(project, seed)
    };
    if !members.contains(&key) {
        members.push(key);
    }
    members.sort_by_key(item_key_sort_key);
    members.dedup();
    let items: Vec<_> = members
        .into_iter()
        .filter_map(|key| {
            item_times(project, key).map(|(start, end)| ResizeDragItem { key, start, end })
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    Some(ResizeDrag {
        key,
        edge,
        start,
        end,
        target_start: start,
        target_end: end,
        collision_mode,
        ripple,
        valid: true,
        preview_status: DragPreviewStatus::Clear,
        blocked_indicators: Vec::new(),
        overwrite_indicators: Vec::new(),
        items,
    })
}

pub fn update_resize_drag(
    drag: &mut ResizeDrag,
    project: &Project,
    view: TimelineViewState,
    x: f64,
    snap_repository: &SnapRepo,
) {
    let min_dur = project.frame_step();
    let target = Time::from_seconds_f64(x_to_time(x, view));
    let target = crate::snapping::snap_to_frame(snap_repository, target, min_dur);
    match drag.edge {
        ItemEdge::Start => {
            let max_delta = drag
                .items
                .iter()
                .map(|i| i.end.saturating_sub(min_dur).signed_sub(i.start))
                .min()
                .expect("resize drag has no items");
            let earliest = drag
                .items
                .iter()
                .map(|i| i.start)
                .min()
                .expect("resize drag has no items");
            let delta = target
                .signed_sub(drag.start)
                .clamp(Time::ZERO.signed_sub(earliest), max_delta);
            drag.target_start = drag.start.saturating_add(delta);
            drag.target_end = drag.end;
        }
        ItemEdge::End => {
            let min_delta = drag
                .items
                .iter()
                .map(|i| i.start.saturating_add(min_dur).signed_sub(i.end))
                .max()
                .expect("resize drag has no items");
            let delta = target.signed_sub(drag.end).max(min_delta);
            drag.target_start = drag.start;
            drag.target_end = drag.end.saturating_add(delta);
        }
    }
    resolve_resize_drag(project, drag);
}

pub fn resize_item_times(drag: &ResizeDrag, item: &ResizeDragItem) -> Option<(Time, Time)> {
    let (start, end) = match drag.edge {
        ItemEdge::Start => (
            item.start
                .saturating_add(drag.target_start.signed_sub(drag.start)),
            item.end,
        ),
        ItemEdge::End => (
            item.start,
            item.end
                .saturating_add(drag.target_end.signed_sub(drag.end)),
        ),
    };
    (start < end).then_some((start, end))
}

fn ripple_shift_for_drag(project: &Project, drag: &ResizeDrag) -> (Time, Time) {
    let raw = match drag.edge {
        ItemEdge::End => drag.target_end.signed_sub(drag.end),
        ItemEdge::Start => drag.start.signed_sub(drag.target_start),
    };
    let cut = drag.end;
    (cut, clamp_ripple_shift(project, drag, cut, raw))
}

fn clamp_ripple_shift(project: &Project, drag: &ResizeDrag, cut: Time, raw: Time) -> Time {
    if raw >= Time::ZERO {
        return raw;
    }
    let wanted = Time::ZERO.signed_sub(raw);
    let mut max_left = wanted.min(cut);
    for kind in ALL_TRACK_KINDS {
        dispatch_track_kind!(kind, |T| {
            for (track_index, track) in T::tracks(project).iter().enumerate() {
                let mut prev_end = Time::ZERO;
                for (item_index, item) in track.items().iter().enumerate() {
                    let is_dragged =
                        placement::drag_items_contain(&drag.items, kind, track_index, item_index);
                    if is_dragged {
                        prev_end =
                            prev_end.max(item.end().saturating_sub(wanted).max(item.start()));
                        continue;
                    }
                    if item.start() >= cut {
                        let gap = item.start().saturating_sub(prev_end);
                        max_left = max_left.min(gap);
                        break;
                    }
                    prev_end = prev_end.max(item.end());
                }
            }
        });
    }
    Time::ZERO.signed_sub(max_left)
}

fn shift_downstream_items(
    project: &mut Project,
    dragged: &[ResizeDragItem],
    cut: Time,
    shift: Time,
) {
    if shift == Time::ZERO {
        return;
    }
    for kind in ALL_TRACK_KINDS {
        dispatch_track_kind!(kind, |T| {
            for (track_index, track) in T::tracks_mut(project).iter_mut().enumerate() {
                for (item_index, item) in track.items_mut().iter_mut().enumerate() {
                    if !placement::drag_items_contain(dragged, kind, track_index, item_index)
                        && item.start() >= cut
                    {
                        let s = item.start().saturating_add(shift);
                        let e = item.end().saturating_add(shift);
                        item.set_times(s, e);
                    }
                }
            }
        });
    }
}

fn ripple_resize_valid(project: &Project, drag: &ResizeDrag, cut: Time, shift: Time) -> bool {
    let min_dur = project.frame_step();
    let trim = Time::ZERO.signed_sub(shift);
    for item in &drag.items {
        let new_end = item.end.saturating_add(shift);
        let fits = match drag.edge {
            ItemEdge::End => new_end >= item.start.saturating_add(min_dur),
            ItemEdge::Start => {
                let trimmed = item.start.saturating_add(trim);
                trimmed < item.end
                    && item.end.signed_sub(trimmed) >= min_dur
                    && new_end >= item.start.saturating_add(min_dur)
            }
        };
        if !fits {
            return false;
        }
        if shift > Time::ZERO {
            let blocked = dispatch_track_kind!(item.key.kind, |T| {
                T::tracks(project)
                    .get(item.key.track_index)
                    .is_none_or(|track| {
                        track.items().iter().enumerate().any(|(idx, other)| {
                            !placement::drag_items_contain(
                                &drag.items,
                                item.key.kind,
                                item.key.track_index,
                                idx,
                            ) && other.start() < cut
                                && other.start() >= item.end
                                && other.start() < new_end
                        })
                    })
            });
            if blocked {
                return false;
            }
        }
    }
    true
}

pub fn apply_resize_drag(project: &mut Project, drag: ResizeDrag) -> Option<Vec<ItemKey>> {
    if drag.ripple {
        if !drag.valid {
            return None;
        }
        let (cut, shift) = ripple_shift_for_drag(project, &drag);
        if !ripple_resize_valid(project, &drag, cut, shift) {
            return None;
        }
        let mut selection = Vec::with_capacity(drag.items.len());
        let trim = Time::ZERO.signed_sub(shift);
        for item in &drag.items {
            dispatch_track_kind!(item.key.kind, |T| {
                let entry = T::tracks_mut(project)
                    .get_mut(item.key.track_index)?
                    .items_mut()
                    .get_mut(item.key.item_index)?;
                match drag.edge {
                    ItemEdge::End => {
                        entry.resize_preserving_transitions(
                            item.start,
                            item.end.saturating_add(shift),
                        );
                    }
                    ItemEdge::Start => {
                        let trimmed_start = item.start.saturating_add(trim);
                        entry.resize_preserving_transitions(trimmed_start, item.end);
                        entry.set_times(item.start, item.end.saturating_add(shift));
                    }
                }
            });
            selection.push(item.key);
        }
        shift_downstream_items(project, &drag.items, cut, shift);
        return Some(selection);
    }
    let placements = resize_placements(&drag)?;
    let overwrite = drag.collision_mode == DragCollisionMode::Overwrite;
    if !drag.valid
        || placements_collide(&placements)
        || (!overwrite
            && collides_with_project_by(
                project,
                &placements,
                |p| Some(p.target_track_index),
                |k, t, i| placement::drag_items_contain(&drag.items, k, t, i),
            ))
    {
        return None;
    }
    commit_placements_all(
        project,
        &placements,
        |_| Vec::new(),
        overwrite,
        false,
        false,
    )
}

pub fn cut_time_for_address(
    project: &Project,
    view: TimelineViewState,
    address: &ItemAddress,
    x: f64,
    snap_repository: &SnapRepo,
) -> Option<Time> {
    let context = crate::timeline_operation::SequenceTimeline::for_item(project, address)?;
    let (start, end) = context.timeline_item_times(project, address)?;
    let min_dur = project.frame_step();
    let cut = Time::from_seconds_f64(x_to_time(x, view));
    let cut = snap_repository.snap(cut).unwrap_or(cut);
    (start.saturating_add(min_dur)..=end.saturating_sub(min_dur))
        .contains(&cut)
        .then_some(cut)
}

pub use shrimply_timeline_edit::edit::split_item_address;

pub fn item_times(project: &Project, key: ItemKey) -> Option<(Time, Time)> {
    dispatch_track_kind!(key.kind, |T| {
        T::tracks(project)
            .get(key.track_index)?
            .items()
            .get(key.item_index)
            .map(|item| (item.start(), item.end()))
    })
}

pub fn resolve_resize_drag(project: &Project, drag: &mut ResizeDrag) {
    drag.blocked_indicators.clear();
    drag.overwrite_indicators.clear();
    if drag.ripple {
        let (cut, shift) = ripple_shift_for_drag(project, drag);
        let valid = ripple_resize_valid(project, drag, cut, shift);
        drag.valid = valid;
        drag.preview_status = if valid {
            DragPreviewStatus::Clear
        } else {
            DragPreviewStatus::Blocked
        };
        return;
    }
    let Some(placements) = resize_placements(drag) else {
        drag.valid = false;
        drag.preview_status = DragPreviewStatus::Blocked;
        return;
    };
    if placements_collide(&placements) {
        drag.valid = false;
        fill_placement_indicators(&placements, &mut drag.blocked_indicators);
        drag.preview_status = DragPreviewStatus::Blocked;
        return;
    }
    let is_overwrite = drag.collision_mode == DragCollisionMode::Overwrite;
    let items = &drag.items;
    let out = if is_overwrite {
        &mut drag.overwrite_indicators
    } else {
        &mut drag.blocked_indicators
    };
    fill_collision_indicators_by(
        project,
        &placements,
        |p| Some(p.target_track_index),
        |k, t, i| placement::drag_items_contain(items, k, t, i),
        out,
    );
    drag.valid = is_overwrite || out.is_empty();
    drag.preview_status = if out.is_empty() {
        DragPreviewStatus::Clear
    } else if is_overwrite {
        DragPreviewStatus::Overwrite
    } else {
        DragPreviewStatus::Blocked
    };
}

fn resize_placements(drag: &ResizeDrag) -> Option<Vec<ItemPlacement>> {
    if drag.items.iter().all(|item| item.key != drag.key) {
        return None;
    }
    drag.items
        .iter()
        .map(|item| {
            let (start, end) = resize_item_times(drag, item)?;
            Some(ItemPlacement {
                key: item.key,
                target_track_index: item.key.track_index,
                start,
                end,
            })
        })
        .collect()
}
