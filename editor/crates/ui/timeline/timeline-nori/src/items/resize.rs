use super::*;
use shrimply_timeline_snap::SnapRepo;

pub fn resize_drag_for_hit(
    project: &Project,
    selected_items: &[ItemKey],
    key: ItemKey,
    edge: ItemEdge,
    collision_mode: DragCollisionMode,
) -> Option<ResizeDrag> {
    let (start, end) = item_times(project, key)?;
    let seed = if selected_items.contains(&key) {
        selected_items
    } else {
        std::slice::from_ref(&key)
    };
    let mut members = expand_grouped_selection(project, seed);
    if !members.contains(&key) {
        members.push(key);
    }
    members.sort_by_key(item_key_sort_key);
    members.dedup();
    let items: Vec<_> = members
        .into_iter()
        .filter_map(|key| item_times(project, key).map(|(start, end)| ResizeDragItem { key, start, end }))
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
            let delta = target.signed_sub(drag.start).clamp(Time::ZERO.signed_sub(earliest), max_delta);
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
        ItemEdge::Start => (item.start.saturating_add(drag.target_start.signed_sub(drag.start)), item.end),
        ItemEdge::End => (item.start, item.end.saturating_add(drag.target_end.signed_sub(drag.end))),
    };
    (start < end).then_some((start, end))
}

pub fn apply_resize_drag(project: &mut Project, drag: ResizeDrag) -> Option<Vec<ItemKey>> {
    let placements = resize_placements(&drag)?;
    let overwrite = drag.collision_mode == DragCollisionMode::Overwrite;
    if !drag.valid
        || placements_collide(&placements)
        || (!overwrite
            && collides_with_project_by(
                project,
                &placements,
                |p| Some(p.target_track_index),
                |k, t, i| is_resized_item(&drag, k, t, i),
            ))
    {
        return None;
    }
    let mut selection = Vec::with_capacity(placements.len());
    for kind in ALL_TRACK_KINDS {
        dispatch_track_kind!(kind, |T| {
            commit_placements::<T>(
                project,
                &placements,
                &[],
                overwrite,
                TimelineItem::resize_preserving_transitions,
                &mut selection,
            )?
        });
    }
    Some(selection)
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
        |k, t, i| items.iter().any(|item| item.key.kind == k && item.key.track_index == t && item.key.item_index == i),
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

fn is_resized_item(drag: &ResizeDrag, kind: TrackKind, track_index: usize, item_index: usize) -> bool {
    drag.items.iter().any(|item| {
        item.key.kind == kind && item.key.track_index == track_index && item.key.item_index == item_index
    })
}
