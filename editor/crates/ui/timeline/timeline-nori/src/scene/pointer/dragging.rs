use super::*;
use crate::drop_area;

pub(super) fn update(runtime: &mut Scene, project: &Project, position: panko::DVec2) -> bool {
    if let Some(drag) = runtime.drags.folded_drag.as_mut() {
        crate::dragging::update_nested(
            drag,
            project,
            crate::dragging::DragRequest {
                view: runtime.view,
                position,
                collision_mode: runtime.drag_collision_mode,
                snap_repository: &runtime.snap_repository,
            },
        );
        return true;
    }
    if let Some(group) = runtime.drags.dragged_group.as_mut() {
        update_dragged_group(
            group,
            project,
            runtime.view,
            position.x,
            position.y,
            &runtime.snap_repository,
        );
        drop_area::update_root_preview(
            drop_area::DragDropContext {
                project,
                view: runtime.view,
                position,
                collision_mode: runtime.drag_collision_mode,
            },
            group,
        );
        return true;
    }
    if let Some(resize) = runtime.drags.resize_drag.as_mut() {
        update_resize_drag(
            resize,
            project,
            runtime.view,
            position.x,
            &runtime.snap_repository,
        );
        return true;
    }
    false
}

pub(super) fn finish(runtime: &mut Scene, position: panko::DVec2) -> bool {
    finish_nested(runtime, position)
        || finish_root(runtime, position)
        || finish_resize(runtime, position)
}

fn commit_drag(
    runtime: &Scene,
    mut project: std::cell::RefMut<'_, Project>,
    label: &str,
    change: ProjectChange,
    select: impl FnOnce(&Project),
) {
    project.normalize_clip_transitions();
    crate::project::commit_edit(&project, label);
    drop(project);
    select(&runtime.project.borrow());
    player_state::refresh_project(&runtime.player, change);
}

fn finish_nested(runtime: &mut Scene, position: panko::DVec2) -> bool {
    let Some(mut drag) = runtime.drags.folded_drag.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        return true;
    }
    let kind = drag.key.kind();
    let mut project = runtime.project.borrow_mut();
    let Some(outcome) = crate::dragging::finish_nested(
        &mut drag,
        &mut project,
        crate::dragging::DragRequest {
            view: runtime.view,
            position,
            collision_mode: runtime.drag_collision_mode,
            snap_repository: &runtime.snap_repository,
        },
    ) else {
        return true;
    };
    let change = project_change_for_kinds(Some(project.duration()), [kind], true, false);
    let focused = outcome
        .selected
        .iter()
        .find(|a| a.item_id() == drag.key.item_id())
        .cloned();
    commit_drag(runtime, project, outcome.commit_name, change, |p| {
        selection_state::set_selected_item_addresses(
            &runtime.selection,
            p,
            outcome.selected,
            focused,
        );
    });
    true
}

fn commit_root_drag(
    runtime: &Scene,
    mut project: std::cell::RefMut<'_, Project>,
    focus_key: ItemKey,
    label: &str,
    expand_groups: bool,
    apply: impl FnOnce(&mut Project) -> Option<Vec<ItemKey>>,
) {
    let focused_id = item_identity(&project, focus_key);
    let Some(selection) = apply(&mut project) else {
        return;
    };
    let focused = focused_id.and_then(|id| item_key_for_identity(&project, id));
    let change = project_change_for_kinds(
        Some(project.duration()),
        selection.iter().map(|k| k.kind),
        false,
        false,
    );
    commit_drag(runtime, project, label, change, |p| {
        set_selection(p, &runtime.selection, selection, focused, expand_groups);
    });
}

fn finish_root(runtime: &mut Scene, position: panko::DVec2) -> bool {
    let Some(mut group) = runtime.drags.dragged_group.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        if !runtime.pointer.modifiers.ctrl && !runtime.pointer.modifiers.shift {
            set_selection(
                &runtime.project.borrow(),
                &runtime.selection,
                vec![group.grabbed],
                Some(group.grabbed),
                true,
            );
        }
        return true;
    }
    let mut project = runtime.project.borrow_mut();
    update_dragged_group(
        &mut group,
        &project,
        runtime.view,
        position.x,
        position.y,
        &runtime.snap_repository,
    );
    if let Some(item_drop) = drop_area::root_item_drop(
        drop_area::DragDropContext {
            project: &project,
            view: runtime.view,
            position,
            collision_mode: runtime.drag_collision_mode,
        },
        &group,
    ) {
        if let Some(moved) = item_drop.apply(&mut project) {
            let change = project_change_for_kinds(
                Some(project.duration()),
                [group.grabbed.kind],
                true,
                false,
            );
            commit_drag(
                runtime,
                project,
                "move-timeline-item-between-tracks",
                change,
                |p| {
                    selection_state::set_selected_item_addresses(
                        &runtime.selection,
                        p,
                        vec![moved.clone()],
                        Some(moved),
                    );
                },
            );
        }
        return true;
    }
    if group.valid_drop {
        commit_root_drag(
            runtime,
            project,
            group.grabbed,
            "move-timeline-items",
            false,
            |p| move_dragged_group(p, &group),
        );
    }
    true
}

fn finish_resize(runtime: &mut Scene, position: panko::DVec2) -> bool {
    let Some(mut resize) = runtime.drags.resize_drag.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        return true;
    }
    let project = runtime.project.borrow_mut();
    update_resize_drag(
        &mut resize,
        &project,
        runtime.view,
        position.x,
        &runtime.snap_repository,
    );
    if resize.valid {
        commit_root_drag(
            runtime,
            project,
            resize.key,
            "resize-timeline-item",
            true,
            |p| apply_resize_drag(p, resize),
        );
    }
    true
}
