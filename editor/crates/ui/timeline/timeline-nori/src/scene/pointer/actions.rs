use super::*;
use crate::selection::commit_rectangle_selection;

fn snapped_selection_point(runtime: &Scene, x: f64, y: f64) -> (Time, f64) {
    let time = Time::from_seconds_f64(x_to_time(x, runtime.view).max(0.0));
    (
        runtime.snap_repository.snap(time).unwrap_or(time),
        content_y(runtime.view, y),
    )
}

fn begin_cut(
    runtime: &mut Scene,
    project: &Project,
    address: project::ItemAddress,
    x: f64,
) -> DragMode {
    let Some(time) =
        cut_time_for_address(project, runtime.view, &address, x, &runtime.snap_repository)
    else {
        runtime.cut_preview = None;
        return DragMode::None;
    };
    let selected = selection_state::selected_item_addresses(&runtime.selection, project);
    runtime.cut_preview = Some(timeline_cut(project, &selected, address, time));
    DragMode::Cut
}

pub(super) fn begin_pointer_action(
    pos: Vec2,
    project: &Project,
    runtime: &mut Scene,
    viewport: TrackViewport,
) {
    let (x, y) = (f64::from(pos.x), f64::from(pos.y));
    viewport.clamp(
        &mut runtime.view,
        min_seconds_per_pixel(frame_step_seconds(project)),
    );
    runtime.view.drag_start_x = x;
    runtime.view.drag_start_y = y;
    runtime.view.drag_start_scroll_seconds = runtime.view.scroll_seconds;
    runtime.view.drag_start_scroll_y = runtime.view.scroll_y;
    runtime.view.drag_start_seconds_per_pixel = runtime.view.seconds_per_pixel;
    runtime.view.drag_moved = false;
    runtime.clear_active_drags();
    runtime.cancel_scrollbars();
    runtime.pressed_track_selection = None;

    use nori::slider::Begin;
    let (horizontal, vertical) = runtime.scrollbars_for(viewport);
    runtime.view.drag_mode = if vertical.is_some_and(|bar| {
        runtime
            .vertical_scrollbar
            .begin(bar, pos, |v| runtime.view.scroll_y = v)
            == Begin::Drag
    }) {
        DragMode::VerticalSliderMove
    } else if runtime
        .horizontal_scrollbar
        .begin(horizontal, pos, |v| runtime.view.scroll_seconds = v)
        == Begin::Drag
    {
        DragMode::SliderMove
    } else if runtime.suppress_double_click_selection
        && let Some(path) = crate::folded_sequence::hit_folded_item(project, runtime.view, x, y)
    {
        runtime.pending_sequence_toggle = Some(path);
        DragMode::None
    } else if let Some(id) = track_button_at(project, runtime.view, x, y) {
        let response = runtime
            .track_buttons
            .entry(id)
            .or_default()
            .event(nori::button::Event::Pressed);
        runtime.track_controls_animating |= response.animating;
        runtime.pressed_track_button = response.handled.then_some(id);
        DragMode::None
    } else if let Some((key, action)) = track_label_action_at(project, runtime.view, x, y) {
        debug_assert_eq!(action, TrackLabelAction::Select);
        runtime.pressed_track_selection = Some(key);
        DragMode::None
    } else if x < timeline_x(runtime.view) || x > timeline_x(runtime.view) + viewport.timeline_width
    {
        DragMode::None
    } else if y < RULER_HEIGHT {
        player_state::set_scrubbing(&runtime.player, true);
        DragMode::Seek
    } else if let Some(gesture) = crate::transitions::Gesture::begin(
        project,
        &runtime.selection,
        runtime.view,
        panko::DVec2::new(x, y),
    ) {
        runtime.clip_transition_drag = gesture.clip;
        runtime.transition_drag = gesture.item;
        if runtime.clip_transition_drag.is_some() || runtime.transition_drag.is_some() {
            runtime.pending_pause_playback = true;
            DragMode::Transition
        } else {
            DragMode::None
        }
    } else if let Some(hit) =
        crate::folded_sequence::hit_projected_item(project, runtime.view, x, y)
    {
        let drag_kind = match projected_resize_edge(runtime.view, hit.start, hit.end, x) {
            Some(ItemEdge::Start) => crate::folded_sequence::FoldedDragKind::ResizeStart,
            Some(ItemEdge::End) => crate::folded_sequence::FoldedDragKind::ResizeEnd,
            None => crate::folded_sequence::FoldedDragKind::Move,
        };
        let context = SequenceTimeline::for_item(project, &hit.key)
            .expect("projected item must have a valid operation scope");
        if select_item_in_context(
            &context,
            project,
            &runtime.selection,
            hit.key.clone(),
            runtime.modifiers.ctrl,
            runtime.modifiers.shift,
        ) {
            if runtime.cut_enabled {
                begin_cut(runtime, project, hit.key, x)
            } else {
                runtime.folded_drag = crate::folded_sequence::begin_drag(
                    project,
                    hit,
                    drag_kind,
                    x_to_time(x, runtime.view),
                    &selection_state::selected_item_addresses(&runtime.selection, project),
                );
                runtime.pending_pause_playback = true;
                if drag_kind == crate::folded_sequence::FoldedDragKind::Move {
                    DragMode::Item
                } else {
                    DragMode::ResizeItem
                }
            }
        } else {
            DragMode::None
        }
    } else if let Some((hit, edge)) =
        hit_resize_handle_at(project, runtime.view, x, y, ITEM_RESIZE_HANDLE_WIDTH)
    {
        let selected_items = selection_state::selected_items(&runtime.selection);
        if !selected_items.contains(&hit) {
            set_selection(project, &runtime.selection, vec![hit], Some(hit), true);
        }
        runtime.resize_drag = resize_drag_for_hit(
            project,
            &selected_items,
            hit,
            edge,
            runtime.drag_collision_mode,
        );
        if runtime.resize_drag.is_some() {
            runtime.pending_pause_playback = true;
            DragMode::ResizeItem
        } else {
            DragMode::None
        }
    } else if runtime.cut_enabled {
        if let Some(hit) = hit_item_at(project, runtime.view, x, y) {
            let address = selection_state::item_address(project, hit)
                .expect("hit-tested root item must have an address");
            begin_cut(runtime, project, address, x)
        } else {
            runtime.cut_preview = None;
            if !runtime.modifiers.ctrl
                && !runtime.modifiers.shift
                && let Some(gap) = hit_gap_at(project, runtime.view, x, y)
            {
                selection_state::set_selected_gap(&runtime.selection, Some(gap));
            }
            DragMode::None
        }
    } else if let Some(hit) = hit_item_at(project, runtime.view, x, y) {
        let address = selection_state::item_address(project, hit)
            .expect("hit-tested root item must have an address");
        if select_item_in_context(
            &SequenceTimeline::root(),
            project,
            &runtime.selection,
            address,
            runtime.modifiers.ctrl,
            runtime.modifiers.shift,
        ) && let Some(group) = dragged_group_for_hit(
            project,
            &selection_state::selected_items(&runtime.selection),
            hit,
            runtime.view,
            x,
            runtime.drag_collision_mode,
        ) {
            runtime.pending_pause_playback = true;
            runtime.dragged_group = Some(group);
            DragMode::Item
        } else {
            DragMode::None
        }
    } else if runtime.suppress_double_click_selection {
        DragMode::None
    } else {
        let (time, cy) = snapped_selection_point(runtime, x, y);
        runtime.view.selection = Some(TimelineSelection {
            start: time,
            end: time,
            start_y: cy,
            end_y: cy,
            add_to_selection: runtime.modifiers.ctrl,
            ignore_grouping: runtime.modifiers.shift,
        });
        DragMode::Select
    };
}

pub(super) fn update_pointer_action(
    pos: Vec2,
    project: &Project,
    runtime: &mut Scene,
    viewport: TrackViewport,
) {
    let (x, y) = (f64::from(pos.x), f64::from(pos.y));
    let (offset_x, offset_y) = (x - runtime.view.drag_start_x, y - runtime.view.drag_start_y);
    if offset_x.abs().max(offset_y.abs()) > CLICK_DRAG_TOLERANCE {
        runtime.view.drag_moved = true;
    }
    let min_spp = min_seconds_per_pixel(frame_step_seconds(project));
    match runtime.view.drag_mode {
        DragMode::None | DragMode::MiddlePan => {}
        DragMode::Seek => {
            let pos_time = crate::math::time_at_x(runtime.view, x);
            runtime.pending_seek = Some(
                runtime
                    .snap_repository
                    .snap_seek(pos_time)
                    .unwrap_or(pos_time)
                    .snapped(project.frame_step()),
            );
        }
        DragMode::Select => {
            let (end, end_y) = snapped_selection_point(runtime, x, y);
            if let Some(selection) = runtime.view.selection.as_mut() {
                selection.end = end;
                selection.end_y = end_y;
            }
            viewport.clamp(&mut runtime.view, min_spp);
        }
        DragMode::Item if runtime.view.drag_moved => {
            dragging::update(runtime, project, panko::DVec2::new(x, y));
            viewport.clamp(&mut runtime.view, min_spp);
        }
        DragMode::Item => {}
        DragMode::ResizeItem => {
            dragging::update(runtime, project, panko::DVec2::new(x, y));
        }
        DragMode::Transition => {
            let mut gesture = crate::transitions::Gesture {
                clip: runtime.clip_transition_drag.take(),
                item: runtime.transition_drag.take(),
            };
            gesture.update(
                project,
                &runtime.selection,
                runtime.view,
                x,
                &runtime.snap_repository,
            );
            runtime.clip_transition_drag = gesture.clip;
            runtime.transition_drag = gesture.item;
        }
        DragMode::Cut => update_cut_preview(runtime, project, x, y),
        DragMode::SliderMove => {
            runtime
                .horizontal_scrollbar
                .drag_by(offset_x, |v| runtime.view.scroll_seconds = v);
            viewport.clamp(&mut runtime.view, min_spp);
        }
        DragMode::VerticalSliderMove => {
            if viewport.can_scroll_y() {
                runtime
                    .vertical_scrollbar
                    .drag_by(offset_y, |v| runtime.view.scroll_y = v);
                runtime
                    .view
                    .clamp_y(viewport.track_content_height, viewport.height);
            }
        }
    }
}

pub(super) fn end_pointer_action(pos: Vec2, runtime: &mut Scene) {
    let (x, y) = (f64::from(pos.x), f64::from(pos.y));
    let seeking = runtime.view.drag_mode == DragMode::Seek;
    if let Some(id) = runtime.pressed_track_button.take() {
        let response = runtime
            .track_buttons
            .entry(id)
            .or_default()
            .event(nori::button::Event::Released);
        runtime.track_controls_animating |= response.animating;
        if response.clicked {
            activate_track_button(runtime, id);
        }
    }
    if let Some(pressed_key) = runtime.pressed_track_selection.take()
        && !runtime.view.drag_moved
        && track_label_action_at(&runtime.project.borrow(), runtime.view, x, y)
            == Some((pressed_key, TrackLabelAction::Select))
    {
        select_track(
            &runtime.selection,
            pressed_key,
            runtime.modifiers.ctrl,
            runtime.modifiers.shift,
        );
    }
    if matches!(
        runtime.view.drag_mode,
        DragMode::Item | DragMode::ResizeItem
    ) && dragging::finish(runtime, panko::DVec2::new(x, y))
    {
        runtime.view.drag_mode = DragMode::None;
    }
    match runtime.view.drag_mode {
        DragMode::Select => {
            let (end, end_y) = snapped_selection_point(runtime, x, y);
            if let Some(mut selection) = runtime.view.selection {
                selection.end = end;
                selection.end_y = end_y;
                let project = runtime.project.borrow();
                if runtime.view.drag_moved {
                    let context = crate::math::track_row_at_y(selection.start_y)
                        .and_then(|row| crate::rows::rows(&project).into_iter().nth(row))
                        .filter(|r| r.root_key.is_none())
                        .and_then(|r| SequenceTimeline::for_track(&project, &r.address))
                        .unwrap_or_else(SequenceTimeline::root);
                    commit_rectangle_selection(&context, &project, &runtime.selection, selection);
                } else if !selection.add_to_selection {
                    if !selection.ignore_grouping
                        && let Some(gap) = hit_gap_at(&project, runtime.view, x, y)
                    {
                        selection_state::set_selected_gap(&runtime.selection, Some(gap));
                    } else {
                        set_selection(&project, &runtime.selection, Vec::new(), None, true);
                    }
                }
            }
        }
        DragMode::Transition => {
            let mut gesture = crate::transitions::Gesture {
                clip: runtime.clip_transition_drag.take(),
                item: runtime.transition_drag.take(),
            };
            if runtime.view.drag_moved {
                gesture.update(
                    &runtime.project.borrow(),
                    &runtime.selection,
                    runtime.view,
                    x,
                    &runtime.snap_repository,
                );
            }
            let mut project_state = runtime.project.borrow_mut();
            if let Some(applied) = gesture.finish(&mut project_state, runtime.view.drag_moved) {
                project_state.normalize_clip_transitions();
                crate::project::commit_edit(&project_state, applied.message);
                drop(project_state);
                if let Some(side) = applied.focus {
                    selection_state::set_focused_transition(&runtime.selection, side);
                } else {
                    selection_state::clear_focused_transition(&runtime.selection);
                }
                player_state::refresh_project(
                    &runtime.player,
                    project_change_for_kinds(None, [applied.kind], true, applied.rolling),
                );
            }
        }
        DragMode::Cut => {
            if !runtime.view.drag_moved
                && let Some(cut) = runtime.cut_preview.take()
            {
                let mut project_state = runtime.project.borrow_mut();
                let context = SequenceTimeline::for_item(&project_state, &cut.key)
                    .expect("cut item must have a valid operation scope");
                let (changed, _) =
                    split_item_addresses(&context, &mut project_state, &cut.keys, cut.time);
                if !changed.is_empty() {
                    project_state.normalize_clip_transitions();
                    let focused = changed
                        .iter()
                        .find(|i| i.item_id() == cut.key.item_id())
                        .cloned();
                    let change = project_change_for_kinds(
                        Some(project_state.duration()),
                        cut.keys.iter().map(project::ItemAddress::kind),
                        false,
                        true,
                    );
                    crate::project::commit_edit(&project_state, "split-timeline-item");
                    drop(project_state);
                    selection_state::set_selected_item_addresses(
                        &runtime.selection,
                        &runtime.project.borrow(),
                        changed,
                        focused,
                    );
                    player_state::refresh_project(&runtime.player, change);
                }
            }
        }
        _ => {}
    }
    runtime.clear_active_drags();
    runtime.horizontal_scrollbar.end_drag();
    runtime.vertical_scrollbar.end_drag();
    if seeking {
        player_state::set_scrubbing(&runtime.player, false);
    }
    runtime.view.drag_mode = DragMode::None;
    runtime.view.drag_moved = false;
}
