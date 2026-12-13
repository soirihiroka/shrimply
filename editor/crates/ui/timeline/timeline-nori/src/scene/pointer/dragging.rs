use super::*;
use crate::drop_area;

pub(super) fn update(runtime: &mut Scene, project: &Project, position: panko::DVec2) -> bool {
    if let Some(drag) = runtime.folded_drag.as_mut() {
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
    if let Some(group) = runtime.dragged_group.as_mut() {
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
    if let Some(resize) = runtime.resize_drag.as_mut() {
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

fn commit_and_select_addresses(
    runtime: &Scene,
    mut project: std::cell::RefMut<'_, Project>,
    label: &str,
    change: ProjectChange,
    selected: Vec<project::ItemAddress>,
    focused: Option<project::ItemAddress>,
) {
    project.normalize_clip_transitions();
    crate::project::commit_edit(&project, label);
    drop(project);
    selection_state::set_selected_item_addresses(
        &runtime.selection,
        &runtime.project.borrow(),
        selected,
        focused,
    );
    player_state::refresh_project(&runtime.player, change);
}

fn commit_and_select_keys(
    runtime: &Scene,
    mut project: std::cell::RefMut<'_, Project>,
    label: &str,
    change: ProjectChange,
    selected: Vec<ItemKey>,
    focused: Option<ItemKey>,
    expand_groups: bool,
) {
    project.normalize_clip_transitions();
    crate::project::commit_edit(&project, label);
    drop(project);
    set_selection(
        &runtime.project.borrow(),
        &runtime.selection,
        selected,
        focused,
        expand_groups,
    );
    player_state::refresh_project(&runtime.player, change);
}

fn finish_nested(runtime: &mut Scene, position: panko::DVec2) -> bool {
    let Some(mut drag) = runtime.folded_drag.take() else {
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
    commit_and_select_addresses(
        runtime,
        project,
        outcome.commit_name,
        change,
        outcome.selected,
        focused,
    );
    true
}

fn finish_root(runtime: &mut Scene, position: panko::DVec2) -> bool {
    let Some(mut group) = runtime.dragged_group.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        if !runtime.modifiers.ctrl && !runtime.modifiers.shift {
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
    update_dragged_group(
        &mut group,
        &runtime.project.borrow(),
        runtime.view,
        position.x,
        position.y,
        &runtime.snap_repository,
    );
    let mut project = runtime.project.borrow_mut();
    if let Some(item_drop) = drop_area::root_item_drop(
        drop_area::DragDropContext {
            project: &project,
            view: runtime.view,
            position,
            collision_mode: runtime.drag_collision_mode,
        },
        &group,
    ) {
        let Some(moved) = item_drop.apply(&mut project) else {
            return true;
        };
        let change =
            project_change_for_kinds(Some(project.duration()), [group.grabbed.kind], true, false);
        commit_and_select_addresses(
            runtime,
            project,
            "move-timeline-item-between-tracks",
            change,
            vec![moved.clone()],
            Some(moved),
        );
        return true;
    }
    if !group.valid_drop {
        return true;
    }
    let focused_id = item_identity(&project, group.grabbed);
    let Some(selection) = move_dragged_group(&mut project, &group) else {
        return true;
    };
    let focused = focused_id.and_then(|id| item_key_for_identity(&project, id));
    let change = project_change_for_kinds(
        Some(project.duration()),
        group.items.iter().map(|i| i.key.kind),
        false,
        false,
    );
    commit_and_select_keys(
        runtime,
        project,
        "move-timeline-items",
        change,
        selection,
        focused,
        false,
    );
    true
}

fn finish_resize(runtime: &mut Scene, position: panko::DVec2) -> bool {
    let Some(mut resize) = runtime.resize_drag.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        return true;
    }
    update_resize_drag(
        &mut resize,
        &runtime.project.borrow(),
        runtime.view,
        position.x,
        &runtime.snap_repository,
    );
    if !resize.valid {
        return true;
    }
    let mut project = runtime.project.borrow_mut();
    let focused_id = item_identity(&project, resize.key);
    let Some(selection) = apply_resize_drag(&mut project, resize) else {
        return true;
    };
    let focused = focused_id.and_then(|id| item_key_for_identity(&project, id));
    let change = project_change_for_kinds(
        Some(project.duration()),
        selection.iter().map(|k| k.kind),
        false,
        false,
    );
    commit_and_select_keys(
        runtime,
        project,
        "resize-timeline-item",
        change,
        selection,
        focused,
        true,
    );
    true
}
