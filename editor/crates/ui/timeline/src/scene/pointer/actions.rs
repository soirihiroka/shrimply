use super::*;
use crate::selection::commit_rectangle_selection;

fn selection_point(runtime: &Scene, x: f64, y: f64) -> (Time, f64) {
    let view = runtime.presented_view();
    let time = Time::from_seconds_f64(x_to_time(x, view).max(0.0));
    (
        if runtime.in_roll() {
            time
        } else {
            runtime.snap_repository.snap(time).unwrap_or(time)
        },
        content_y(view, y),
    )
}

fn begin_cut(
    runtime: &mut Scene,
    project: &Project,
    address: project::ItemAddress,
    x: f64,
) -> DragMode {
    let Some(time) = cut_time_for_address(
        project,
        runtime.presented_view(),
        &address,
        x,
        &runtime.snap_repository,
    ) else {
        runtime.drags.cut_preview = None;
        return DragMode::None;
    };
    let selected = selection_state::selected_item_addresses(&runtime.selection, project);
    runtime.drags.cut_preview = Some(timeline_cut(project, &selected, address, time));
    DragMode::Cut
}

pub(in crate::scene) fn begin_selection(runtime: &mut Scene, x: f64, y: f64) -> DragMode {
    let (time, cy) = selection_point(runtime, x, y);
    runtime.view.selection = Some(TimelineSelection {
        start: time,
        end: time,
        start_y: cy,
        end_y: cy,
        add_to_selection: runtime.pointer.modifiers.primary(),
        ignore_grouping: runtime.pointer.modifiers.shift || runtime.pointer.modifiers.alt,
    });
    DragMode::Select
}

pub(super) fn begin_pointer_action(
    drag: PointerDrag<bool>,
    project: &Project,
    runtime: &mut Scene,
    viewport: TrackViewport,
) {
    let pos = drag.position;
    let double_click = drag.state;
    let tools = runtime.app_settings.tools.get();
    let (x, y) = (f64::from(pos.x), f64::from(pos.y));
    runtime.view.begin_drag(x, y);
    runtime.clear_active_drags();
    let view = runtime.presented_view();
    runtime.view.drag_start_scroll_seconds = view.scroll_seconds;
    runtime.view.drag_start_scroll_y = view.scroll_y;
    runtime.cancel_scrollbars();
    runtime.controls.pressed_selection = None;

    use nori::slider::Begin;
    let (horizontal, vertical) = runtime.scrollbars_for(viewport);
    let tx = view.timeline_x();
    let open = if !runtime.in_roll() && double_click && tools.cursor == CursorTool::Pointer {
        hit_item_at(project, view, x, y).and_then(|key| selection_state::item_address(project, key))
    } else {
        None
    };
    runtime.view.drag_mode = if vertical.is_some_and(|bar| {
        runtime
            .scroll
            .vertical
            .begin(bar, pos, |v| runtime.view.scroll_y = v)
            == Begin::Drag
    }) {
        DragMode::VerticalSliderMove
    } else if runtime
        .scroll
        .horizontal
        .begin(horizontal, pos, |v| runtime.view.scroll_seconds = v)
        == Begin::Drag
    {
        DragMode::SliderMove
    } else if runtime.in_roll() {
        runtime.begin_roll_drag(project, drag)
    } else if let Some(address) = &open
        && project
            .audio_item(address)
            .is_some_and(|i| matches!(i.source, project::AudioSource::Keyboard(_)))
    {
        runtime.pending.open_keyboard = open;
        DragMode::None
    } else if let Some(address) = open
        && let Some(target) = items::sequence_target(
            project,
            &address,
            playback_state::current_time(&runtime.player),
        )
    {
        runtime.pending.open_sequence = Some(target);
        DragMode::None
    } else if let Some(id) = runtime.controls.hovered {
        let response = runtime
            .controls
            .button_event(id, nori::button::Event::Pressed);
        runtime.controls.pressed = response.handled.then_some(id);
        DragMode::None
    } else if let Some((key, action)) = track_label_action_at(project, view, x, y) {
        debug_assert_eq!(action, TrackLabelAction::Select);
        runtime.controls.pressed_selection = Some(key);
        DragMode::None
    } else if x < tx || x > tx + viewport.timeline_width {
        DragMode::None
    } else if y < RULER_HEIGHT {
        DragMode::Seek
    } else if let Some(gesture) = crate::transitions::Gesture::begin(
        project,
        &runtime.selection,
        view,
        panko::DVec2::new(x, y),
    ) {
        runtime.drags.transition = gesture;
        if runtime.drags.transition.is_active() {
            runtime.pending.pause_playback = true;
            DragMode::Transition
        } else {
            DragMode::None
        }
    } else if tools.cursor == CursorTool::Pointer
        && let Some(cue) = cues::hit(project, view, x, y)
    {
        runtime.pending.pause_playback = true;
        runtime.drags.cue = Some(cue);
        DragMode::Cue
    } else if let Some((hit, edge)) =
        hit_resize_handle_at(project, view, x, y, ITEM_RESIZE_HANDLE_WIDTH)
    {
        let ignore_grouping = runtime.pointer.modifiers.shift || runtime.pointer.modifiers.alt;
        let selected_items = selection_state::selected_items(&runtime.selection);
        if !selected_items.contains(&hit) {
            set_selection(
                project,
                &runtime.selection,
                vec![hit],
                Some(hit),
                !ignore_grouping,
            );
        }
        runtime.drags.resize_drag = resize_drag_for_hit(
            project,
            &selected_items,
            hit,
            edge,
            tools.drag_collision,
            ignore_grouping,
            runtime.pointer.modifiers.primary(),
        );
        if runtime.drags.resize_drag.is_some() {
            runtime.pending.pause_playback = true;
            DragMode::ResizeItem
        } else {
            DragMode::None
        }
    } else if tools.cursor == CursorTool::Cut {
        if let Some(hit) = hit_item_at(project, view, x, y) {
            let address = selection_state::item_address(project, hit)
                .expect("hit-tested root item must have an address");
            begin_cut(runtime, project, address, x)
        } else {
            runtime.drags.cut_preview = None;
            if !runtime.pointer.modifiers.primary()
                && !runtime.pointer.modifiers.shift
                && let Some(gap) = hit_gap_at(project, view, x, y)
            {
                selection_state::set_selected_gap(&runtime.selection, Some(gap));
            }
            DragMode::None
        }
    } else if let Some(hit) = hit_item_at(project, view, x, y) {
        let address = selection_state::item_address(project, hit)
            .expect("hit-tested root item must have an address");
        let already_selected = selection_state::selected_items(&runtime.selection).contains(&hit);
        let ignore_grouping = runtime.pointer.modifiers.shift || runtime.pointer.modifiers.alt;
        let keep_selection = !runtime.pointer.modifiers.primary()
            && runtime.pointer.modifiers.alt
            && already_selected;
        if (keep_selection
            || select_item_in_context(
                &SequenceTimeline::root(),
                project,
                &runtime.selection,
                address,
                runtime.pointer.modifiers.primary(),
                ignore_grouping,
            ))
            && let Some(mut group) = dragged_group_for_hit(
                project,
                &selection_state::selected_items(&runtime.selection),
                hit,
                view,
                x,
                tools.drag_collision,
            )
        {
            group.duplicate = runtime.pointer.modifiers.alt;
            runtime.pending.pause_playback = true;
            runtime.drags.dragged_group = Some(group);
            DragMode::Item
        } else {
            DragMode::None
        }
    } else if double_click {
        DragMode::None
    } else {
        begin_selection(runtime, x, y)
    };
    if runtime.view.drag_mode == DragMode::Seek {
        if runtime
            .app_settings
            .snapshot
            .with(|p| p.timeline_scrub_stops_playback)
        {
            runtime.pending.pause_playback = true;
        }
        playback_state::set_scrubbing(&runtime.player, true);
    }
}

pub(super) fn update_pointer_action(
    drag: PointerDrag<bool>,
    project: &Project,
    runtime: &mut Scene,
    viewport: TrackViewport,
) {
    let [x, y] = drag.position.to_array().map(f64::from);
    runtime.view.drag_moved = drag.moved;
    let view = runtime.presented_view();
    match runtime.view.drag_mode {
        DragMode::None | DragMode::Item | DragMode::ResizeItem if runtime.in_roll() => {
            runtime.update_roll_drag(project, drag)
        }
        DragMode::None | DragMode::MiddlePan | DragMode::Cut => {}
        DragMode::Seek => {
            let pos_time = crate::math::time_at_x(view, x);
            runtime.pending.seek = Some(if let Some((item, _, _)) = runtime.roll_item(project) {
                // The roll ruler starts at the clip's visible in-point.
                item.start.saturating_add(pos_time)
            } else {
                runtime
                    .snap_repository
                    .snap_seek(pos_time)
                    .unwrap_or(pos_time)
                    .snapped(project.frame_step())
            });
        }
        DragMode::Select => {
            let (end, end_y) = selection_point(runtime, x, y);
            if let Some(selection) = runtime.view.selection.as_mut() {
                selection.end = end;
                selection.end_y = end_y;
            }
        }
        DragMode::Cue => {
            if drag.moved
                && let Some(cue) = runtime.drags.cue.as_mut()
            {
                cue.update(view, x, project.frame_step());
            }
        }
        DragMode::Item if !drag.moved => {}
        DragMode::Item | DragMode::ResizeItem => {
            dragging::update(runtime, project, drag.position.as_dvec2());
        }
        DragMode::Transition => runtime.drags.transition.update(
            project,
            &runtime.selection,
            view,
            x,
            &runtime.snap_repository,
        ),
        DragMode::SliderMove => {
            runtime
                .scroll
                .horizontal
                .drag_by(f64::from(drag.delta().x), |v| {
                    runtime.view.scroll_seconds = v
                });
            viewport.clamp(
                &mut runtime.view,
                min_seconds_per_pixel(frame_step_seconds(project)),
            );
        }
        DragMode::VerticalSliderMove => {
            if viewport.can_scroll_y() {
                runtime
                    .scroll
                    .vertical
                    .drag_by(f64::from(drag.delta().y), |v| runtime.view.scroll_y = v);
                runtime
                    .view
                    .clamp_y(viewport.track_content_height, viewport.height);
            }
        }
    }
}

pub(super) fn end_pointer_action(pos: Vec2, runtime: &mut Scene) {
    let (x, y) = (f64::from(pos.x), f64::from(pos.y));
    let view = runtime.presented_view();
    let seeking = runtime.view.drag_mode == DragMode::Seek;
    if let Some(id) = runtime.controls.pressed.take()
        && runtime
            .controls
            .button_event(id, nori::button::Event::Released)
            .clicked
    {
        activate_track_button(runtime, id, pos);
    }
    if let Some(pressed_key) = runtime.controls.pressed_selection.take()
        && !runtime.view.drag_moved
        && track_label_action_at(&runtime.project.borrow(), view, x, y)
            == Some((pressed_key, TrackLabelAction::Select))
    {
        select_track(
            &runtime.selection,
            pressed_key,
            runtime.pointer.modifiers.primary(),
            runtime.pointer.modifiers.shift,
        );
    }
    if matches!(
        runtime.view.drag_mode,
        DragMode::Item | DragMode::ResizeItem
    ) && dragging::finish(runtime)
    {
        runtime.view.drag_mode = DragMode::None;
    }
    match runtime.view.drag_mode {
        DragMode::Select => {
            if let Some(selection) = runtime.view.selection {
                let project = runtime.project.borrow();
                if runtime.view.drag_moved {
                    let context = SequenceTimeline::root();
                    commit_rectangle_selection(
                        &context,
                        &project,
                        &runtime.selection,
                        selection,
                        view.track_height,
                    );
                } else if !selection.add_to_selection {
                    if !selection.ignore_grouping
                        && let Some(gap) = hit_gap_at(&project, view, x, y)
                    {
                        selection_state::set_selected_gap(&runtime.selection, Some(gap));
                    } else {
                        set_selection(&project, &runtime.selection, Vec::new(), None, true);
                    }
                }
            }
        }
        DragMode::Cue => {
            let edit = runtime
                .drags
                .cue
                .take()
                .and_then(|cue| cue.finish(&runtime.project.borrow()));
            if let Some(edited) = edit
                && let Err(error) = runtime.commit_project_edit(
                    edited,
                    "move-ebi-cue",
                    project_change_for_kinds(None, [TrackKind::Video], true, false),
                )
            {
                runtime.pending_errors.push_back(error);
            }
        }
        DragMode::Transition => {
            let gesture = std::mem::take(&mut runtime.drags.transition);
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
                playback_state::refresh_project(
                    &runtime.player,
                    project_change_for_kinds(None, [applied.kind], true, applied.rolling),
                );
            }
        }
        DragMode::Cut => {
            if !runtime.view.drag_moved
                && let Some(cut) = runtime.drags.cut_preview.take()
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
                    playback_state::refresh_project(&runtime.player, change);
                }
            }
        }
        _ => {}
    }
    runtime.clear_active_drags();
    runtime.scroll.horizontal.end_drag();
    runtime.scroll.vertical.end_drag();
    if seeking {
        playback_state::set_scrubbing(&runtime.player, false);
    }
    runtime.view.drag_mode = DragMode::None;
    runtime.view.drag_moved = false;
}
