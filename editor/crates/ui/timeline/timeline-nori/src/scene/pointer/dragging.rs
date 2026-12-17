use super::*;

pub(super) fn update(runtime: &mut Scene, project: &Project, position: panko::DVec2) {
    let view = runtime.presented_view();
    if let Some(group) = runtime.drags.dragged_group.as_mut() {
        update_dragged_group(
            group,
            project,
            view,
            position.x,
            position.y,
            &runtime.snap_repository,
        );
    } else if let Some(resize) = runtime.drags.resize_drag.as_mut() {
        update_resize_drag(resize, project, view, position.x, &runtime.snap_repository);
    }
}

pub(super) fn finish(runtime: &mut Scene) -> bool {
    finish_root(runtime) || finish_resize(runtime)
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
    project.normalize_clip_transitions();
    crate::project::commit_edit(&project, label);
    drop(project);
    set_selection(
        &runtime.project.borrow(),
        &runtime.selection,
        selection,
        focused,
        expand_groups,
    );
    player_state::refresh_project(&runtime.player, change);
}

fn finish_root(runtime: &mut Scene) -> bool {
    let Some(group) = runtime.drags.dragged_group.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        if !runtime.pointer.modifiers.primary() && !runtime.pointer.modifiers.shift {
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
    let project = runtime.project.borrow_mut();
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

fn finish_resize(runtime: &mut Scene) -> bool {
    let Some(resize) = runtime.drags.resize_drag.take() else {
        return false;
    };
    if !runtime.view.drag_moved {
        return true;
    }
    if resize.valid {
        let project = runtime.project.borrow_mut();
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
