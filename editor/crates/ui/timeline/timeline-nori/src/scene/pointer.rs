use super::*;
use crate::snapping::SnapRepo;
mod actions;
mod dragging;
mod scrolling;

use crate::cutting::timeline_cut;
pub(crate) use crate::selection::select_item_in_context;
use crate::track_controls::select_track;
use actions::*;
use scrolling::handle_scroll;

pub fn content_y(view: TimelineViewState, y: f64) -> f64 {
    y.max(RULER_HEIGHT) + view.scroll_y
}

pub fn set_timeline_selection(
    project: &Project,
    selection_state: &SharedSelectionState,
    selected_items: Vec<ItemKey>,
    focused_item: Option<ItemKey>,
) {
    set_selection(project, selection_state, selected_items, focused_item, true);
}

pub(super) fn set_selection(
    project: &Project,
    selection_state: &SharedSelectionState,
    selected_items: Vec<ItemKey>,
    focused_item: Option<ItemKey>,
    expand_groups: bool,
) {
    let mut selected = if expand_groups {
        expand_grouped_selection(project, &selected_items)
    } else {
        selected_items
    };
    selected.sort_by_key(item_key_sort_key);
    selected.dedup();
    let focused = focused_item.filter(|item| selected.contains(item));
    selection_state::set_selected_items(selection_state, selected, focused);
}

fn activate_track_button(runtime: &mut Scene, (key, action): TrackButtonId, pos: Vec2) {
    let position = player_state::current_time(&runtime.player);
    match action {
        TrackLabelAction::Toggle => runtime.pending.track_toggle = Some(key),
        TrackLabelAction::AudioRecord => {
            runtime.pending.audio_record = Some(TrackRecordingRequest { key, position });
        }
        TrackLabelAction::VideoRecord => {
            runtime.pending.video_record = Some(TrackRecordingRequest { key, position });
        }
        TrackLabelAction::Add => {
            let selected_tracks = selection_state::selected_tracks(&runtime.selection);
            let button_bounds = track_controls::track_button_bounds(
                &runtime.project.borrow(),
                runtime.view,
                (key, action),
            );
            let point = button_bounds.map_or(pos, |b| Vec2::new(b.center().x, b.max.y));
            runtime.pending.track_add_menu = Some(TrackAddMenuRequest {
                key,
                touch: runtime.pointer.touch,
                point,
                button_bounds,
                position,
                import_targets: if selected_tracks.contains(&key) {
                    selected_tracks
                } else {
                    vec![key]
                },
            });
        }
        TrackLabelAction::Select => unreachable!("track selection is not a button"),
    }
}

fn primary_delta(primary: f32, fallback: f32) -> f64 {
    f64::from(if primary.abs() > f32::EPSILON {
        primary
    } else {
        fallback
    })
}

fn active_viewport(runtime: &mut Scene) -> Option<(TrackViewport, f64)> {
    let viewport = runtime.track_viewport();
    if viewport.timeline_width <= 0.0 {
        return None;
    }
    let step = frame_step_seconds(&runtime.project.borrow());
    let min_spp = min_seconds_per_pixel(step);
    runtime
        .view
        .initialize(viewport.duration_seconds, viewport.timeline_width, min_spp);
    viewport.clamp(&mut runtime.view, min_spp);
    Some((viewport, step))
}

fn sync_hover_at(runtime: &mut Scene, project: &Project, hover_pos: Option<Vec2>) {
    let hovered_button = hover_pos
        .and_then(|pos| track_button_at(project, runtime.view, pos.x.into(), pos.y.into()));
    update_track_button_hover(runtime, hovered_button);
    if let Some(pos) = hover_pos {
        update_cut_preview(runtime, project, pos.x.into(), pos.y.into());
    } else {
        runtime.drags.cut_preview = None;
    }
}

fn sync_hover(runtime: &mut Scene, project: &Project) {
    sync_hover_at(runtime, project, runtime.pointer.hover_position());
}

pub(super) fn on_scroll(runtime: &mut Scene, scroll: TimelineScrollEvent) {
    let Some((viewport, frame_step_seconds)) = active_viewport(runtime) else {
        return;
    };
    if !scroll.ctrl && scroll.input == TimelineScrollInput::Wheel {
        let (horizontal, vertical) = runtime.scrollbars_for(viewport);
        if vertical.is_some_and(|bar| {
            runtime
                .scroll
                .vertical
                .scroll_units_at(
                    bar,
                    scroll.pointer,
                    primary_delta(scroll.delta.y, scroll.delta.x),
                    |v| runtime.view.scroll_y = v,
                )
                .handled
        }) {
            runtime.scroll.horizontal.cancel_scroll();
            runtime.scroll.overscroll = None;
            return;
        }
        let pages =
            crate::math::scrollbar_wheel_pages(primary_delta(scroll.delta.x, scroll.delta.y));
        if runtime
            .scroll
            .horizontal
            .scroll_pages_at(horizontal, scroll.pointer, pages, |v| {
                runtime.view.scroll_seconds = v
            })
            .handled
        {
            runtime.scroll.vertical.cancel_scroll();
            runtime.scroll.overscroll = None;
            return;
        }
    }
    runtime.cancel_scrollbars();
    let previous_zoom = runtime.view.seconds_per_pixel;
    runtime.scroll.overscroll =
        handle_scroll(&mut runtime.view, scroll, viewport, frame_step_seconds).map(
            |(edge, distance)| TimelineOverscroll {
                edge,
                started_at: Instant::now(),
                distance,
            },
        );
    if runtime.view.seconds_per_pixel != previous_zoom {
        runtime.save_zoom();
    }
}

pub(super) fn on_motion(runtime: &mut Scene, pos: Vec2) {
    let Some((viewport, frame_step_seconds)) = active_viewport(runtime) else {
        return;
    };
    let project_rc = runtime.project.clone();
    let playhead = player_state::current_time(&runtime.player);
    runtime.update_snapping(&project_rc.borrow(), playhead);
    sync_hover(runtime, &project_rc.borrow());
    if runtime.pointer.is_down(PointerButton::Middle)
        && runtime.view.drag_mode == DragMode::MiddlePan
    {
        runtime.view.pan_to(pos.as_dvec2());
        viewport.clamp(&mut runtime.view, min_seconds_per_pixel(frame_step_seconds));
    } else if runtime.pointer.is_down(PointerButton::Primary) {
        update_pointer_action(pos, &project_rc.borrow(), runtime, viewport);
    }
}

pub(super) fn on_press(runtime: &mut Scene, button: PointerButton, pos: Vec2) {
    let Some((viewport, _)) = active_viewport(runtime) else {
        return;
    };
    let project_rc = runtime.project.clone();
    let playhead = player_state::current_time(&runtime.player);
    runtime.update_snapping(&project_rc.borrow(), playhead);
    sync_hover(runtime, &project_rc.borrow());
    match button {
        PointerButton::Middle => runtime.view.begin_pan(pos.as_dvec2()),
        PointerButton::Primary => {
            let project = project_rc.borrow();
            begin_pointer_action(pos, &project, runtime, viewport);
            if matches!(
                runtime.view.drag_mode,
                DragMode::Item | DragMode::ResizeItem
            ) {
                runtime.update_snapping(&project, playhead);
            }
            update_pointer_action(pos, &project, runtime, viewport);
        }
        PointerButton::Secondary => {}
    }
}

pub(super) fn on_release(
    runtime: &mut Scene,
    button: PointerButton,
    pos: Vec2,
    drag_moved: Option<bool>,
) {
    let Some((viewport, _)) = active_viewport(runtime) else {
        return;
    };
    let project_rc = runtime.project.clone();
    let playhead = player_state::current_time(&runtime.player);
    runtime.update_snapping(&project_rc.borrow(), playhead);
    sync_hover_at(
        runtime,
        &project_rc.borrow(),
        runtime.pointer.hover_position().or(Some(pos)),
    );
    match button {
        PointerButton::Middle => {
            if runtime.view.drag_mode == DragMode::MiddlePan {
                runtime.view.drag_mode = DragMode::None;
                runtime.view.drag_moved = false;
            }
        }
        PointerButton::Primary => {
            if let Some(moved) = drag_moved {
                runtime.view.drag_moved |= moved;
                update_pointer_action(pos, &project_rc.borrow(), runtime, viewport);
            }
            if std::mem::take(&mut runtime.touch.suppress_double_click_selection)
                && runtime.scrollbar_at(pos).is_none()
                && let Some((key, duration)) = insert_caption_on_double_click(
                    &project_rc,
                    pos.x.into(),
                    pos.y.into(),
                    runtime.view,
                    &runtime.snap_repository,
                    runtime.default_visual_duration,
                )
            {
                set_timeline_selection(
                    &project_rc.borrow(),
                    &runtime.selection,
                    vec![key],
                    Some(key),
                );
                player_state::refresh_project(
                    &runtime.player,
                    project_change_for_kinds(Some(duration), [key.kind], false, false),
                );
                runtime.pointer_cancelled();
                return;
            }
            end_pointer_action(pos, runtime);
        }
        PointerButton::Secondary => {}
    }
    sync_hover(runtime, &project_rc.borrow());
}

fn update_track_button_hover(runtime: &mut Scene, hovered: Option<TrackButtonId>) {
    if runtime.controls.hovered == hovered {
        return;
    }
    if let Some(id) = runtime.controls.hovered {
        runtime
            .controls
            .button_event(id, nori::button::Event::PointerLeft);
    }
    if let Some(id) = hovered {
        runtime
            .controls
            .button_event(id, nori::button::Event::PointerEntered);
    }
    runtime.controls.hovered = hovered;
}

fn update_cut_preview(runtime: &mut Scene, project: &Project, x: f64, y: f64) {
    if !runtime.cut_enabled || !matches!(runtime.view.drag_mode, DragMode::None | DragMode::Cut) {
        runtime.drags.cut_preview = None;
        return;
    }
    runtime.drags.cut_preview = crate::cutting::preview(
        project,
        &selection_state::selected_item_addresses(&runtime.selection, project),
        runtime.drags.cut_preview.as_ref(),
        crate::cutting::PreviewRequest {
            view: runtime.view,
            position: panko::DVec2::new(x, y),
            active: runtime.view.drag_mode == DragMode::Cut,
            snaps: &runtime.snap_repository,
        },
    );
}

pub fn insert_caption_on_double_click(
    project: &Rc<RefCell<Project>>,
    x: f64,
    y: f64,
    view: TimelineViewState,
    snap_repository: &SnapRepo,
    default_duration: Time,
) -> Option<(ItemKey, Time)> {
    let mut project_state = project.borrow_mut();
    let item_key = crate::caption_creation::insert(
        &mut project_state,
        panko::DVec2::new(x, y),
        view,
        snap_repository,
        default_duration,
    )?;
    let duration = project_state.duration();
    crate::project::commit_edit(&project_state, "create-text-item-on-double-click");
    Some((item_key, duration))
}
