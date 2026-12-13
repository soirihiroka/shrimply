use crate::drop_area::{self, DragDropContext, ItemDrop};
use crate::folded_sequence::{self, FoldedDrag, FoldedDragKind};
use crate::items::{DragCollisionMode, DragPreviewStatus};
use crate::project::{ItemAddress, Project};
use crate::timeline_operation::SequenceTimeline;
use crate::view::TimelineViewState;
use shrimply_timeline_snap::SnapRepo;

#[derive(Clone, Copy)]
pub struct DragRequest<'a> {
    pub view: TimelineViewState,
    pub position: panko::DVec2,
    pub collision_mode: DragCollisionMode,
    pub snap_repository: &'a SnapRepo,
}

fn drop_for(
    project: &Project,
    request: DragRequest<'_>,
    context: &SequenceTimeline,
    drag: &FoldedDrag,
) -> Option<ItemDrop> {
    ItemDrop::at(
        DragDropContext {
            project,
            view: request.view,
            position: request.position,
            collision_mode: request.collision_mode,
        },
        context,
        &drag.key,
        (drag.target_start, drag.target_end),
    )
}

fn update_drag_target_time(drag: &mut FoldedDrag, project: &Project, request: DragRequest<'_>) {
    let pointer = crate::math::time_at_x(request.view, request.position.x);
    let target = if drag.kind == FoldedDragKind::Move {
        pointer.signed_sub(drag.pointer_offset)
    } else {
        pointer
    };
    let target = request.snap_repository.snap(target).unwrap_or(target);
    folded_sequence::update_drag(drag, target, project.frame_step());
}

pub fn update_nested(drag: &mut FoldedDrag, project: &Project, request: DragRequest<'_>) {
    let previous = (request.collision_mode == DragCollisionMode::Block).then(|| {
        (
            drag.target_start,
            drag.target_end,
            drag.target_track.clone(),
            drag.items.clone(),
        )
    });
    let context = SequenceTimeline::for_item(project, &drag.key)
        .expect("dragged item must have a valid operation scope");
    drag.cross_scope_preview_row = None;
    let is_move = drag.kind == FoldedDragKind::Move;
    if is_move && let Some(drop) = drop_for(project, request, &context, drag) {
        if let Some(target) = drop.target_track().cloned() {
            let _ = drag.set_target_track(&context, project, target);
        } else if drop.is_nested() {
            drag.cross_scope_preview_row =
                crate::math::track_row_at_y(request.position.y + request.view.scroll_y);
        }
    }
    update_drag_target_time(drag, project, request);
    if is_move {
        let drop = drop_for(project, request, &context, drag);
        drag.valid_drop = drop.as_ref().is_some_and(|drop| {
            if drop.target_track().is_none() {
                drag.items.len() == 1 && drop.can_apply(project)
            } else {
                folded_sequence::can_apply_move_drag(project, drag, request.collision_mode)
            }
        });
        drag.preview_status = if !drag.valid_drop {
            DragPreviewStatus::Blocked
        } else {
            match request.collision_mode {
                DragCollisionMode::Overwrite => DragPreviewStatus::Overwrite,
                DragCollisionMode::Block => DragPreviewStatus::Clear,
                DragCollisionMode::NewTrack => DragPreviewStatus::NewTrack,
            }
        };
    }
    if let Some((start, end, track, items)) = previous
        && !folded_sequence::can_apply_drag(project, drag)
    {
        (drag.target_start, drag.target_end, drag.target_track, drag.items) =
            (start, end, track, items);
    }
}

pub struct NestedDrop {
    pub selected: Vec<ItemAddress>,
    pub commit_name: &'static str,
}

pub fn finish_nested(
    drag: &mut FoldedDrag,
    project: &mut Project,
    request: DragRequest<'_>,
) -> Option<NestedDrop> {
    let context = SequenceTimeline::for_item(project, &drag.key)?;
    update_drag_target_time(drag, project, request);
    if drag.kind == FoldedDragKind::Move {
        let item_drop = drop_for(project, request, &context, drag)?;
        let Some(target) = item_drop.target_track().cloned() else {
            if drag.items.len() != 1 {
                return None;
            }
            return Some(NestedDrop {
                selected: vec![item_drop.apply(project)?],
                commit_name: "move-timeline-item-between-tracks",
            });
        };
        if !drag.set_target_track(&context, project, target) {
            return None;
        }
        Some(NestedDrop {
            selected: folded_sequence::apply_move_drag(project, drag, request.collision_mode)?,
            commit_name: "move-timeline-items",
        })
    } else {
        let mode = match request.collision_mode {
            DragCollisionMode::NewTrack => DragCollisionMode::Block,
            mode => mode,
        };
        Some(NestedDrop {
            selected: folded_sequence::apply_resize_drag(project, drag, mode)?,
            commit_name: "resize-timeline-items",
        })
    }
}
