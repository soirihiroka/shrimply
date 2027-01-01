use super::*;
mod actions;
mod dragging;
mod scrolling;

use crate::cutting::timeline_cut;
pub(crate) use crate::selection::select_item_in_context;
use crate::track_controls::select_track;
pub(super) use actions::begin_selection;
use actions::*;
use nori::input::PointerDrag;
use scrolling::{handle_scroll, is_zoom_scroll};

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
    let position = playback_state::current_time(&runtime.player);
    match action {
        TrackLabelAction::Toggle => runtime.pending.track_toggle = Some(key),
        TrackLabelAction::AudioRecord | TrackLabelAction::VideoRecord => {
            runtime.pending.track_record = Some(TrackRecordingRequest { key, position });
        }
        TrackLabelAction::Add => {
            let selected_tracks = selection_state::selected_tracks(&runtime.selection);
            let button_bounds = track_controls::track_button_bounds(
                &runtime.project.borrow(),
                runtime.presented_view(),
                (key, action),
            );
            let point = button_bounds.map_or(pos, |b| Vec2::new(b.center().x, b.max.y));
            runtime.pending.track_add = Some(TrackAddMenuRequest {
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
    let hovered_button = hover_pos.and_then(|pos| {
        track_button_at(
            project,
            runtime.presented_view(),
            pos.x.into(),
            pos.y.into(),
        )
    });
    update_track_button_hover(runtime, hovered_button);
    if let Some(pos) = hover_pos {
        update_cut_preview(runtime, project, pos.x.into(), pos.y.into());
    } else {
        runtime.drags.cut_preview = None;
    }
}

fn prepare_pointer(
    runtime: &mut Scene,
    project: &Project,
    released_at: Option<Vec2>,
) -> Option<(TrackViewport, f64, Time)> {
    let (viewport, step) = active_viewport(runtime)?;
    let playhead = playback_state::current_time(&runtime.player);
    if runtime.in_roll() {
        return Some((viewport, step, playhead));
    }
    runtime.update_snapping(project, playhead);
    sync_hover_at(
        runtime,
        project,
        runtime.pointer.hover_position().or(released_at),
    );
    Some((viewport, step, playhead))
}

impl Scene {
    /// Apply device preferences only to user scrolls. Autoscroll already has
    /// a viewport-relative direction, and zoom keeps its original sign.
    pub fn scroll_event(
        &self,
        tracks: Rect,
        input: PointerInput,
        mut delta: Vec2,
        unit: ScrollUnit,
        source: nori_ui::ScrollInput,
    ) -> PointerEvent<'static> {
        use nori_ui::scrollbar::Axis;
        let mut view = nori_ui::ScrollView::new(tracks);
        if source == nori_ui::ScrollInput::Wheel {
            let (axis, direction) = self
                .app_settings
                .snapshot
                .with(|prefs| (prefs.timeline_wheel_axis, prefs.timeline_wheel_direction));
            view = view.wheel_axis(match axis {
                app_settings::WheelAxis::Horizontal => Axis::Horizontal,
                app_settings::WheelAxis::Vertical => Axis::Vertical,
            });
            if direction == app_settings::ScrollDirection::Reversed && !is_zoom_scroll(input, unit)
            {
                delta = -delta;
            }
        } else {
            delta = self.trackpad_pan(delta);
        }
        view.scroll_event(input, delta, unit, source)
    }
}

pub(super) fn on_scroll(
    runtime: &mut Scene,
    input: PointerInput,
    delta: Vec2,
    unit: ScrollUnit,
    source: nori_ui::ScrollInput,
) {
    let point = input.sample.position;
    if (input.modifiers.primary() || input.modifiers.ctrl) && runtime.over_track_labels(point) {
        if let Some(scale) = crate::math::wheel_zoom_scale(delta, unit) {
            runtime.set_track_height(runtime.view.track_height * scale, point.y.into(), 0.);
        }
        return;
    }
    let Some((viewport, frame_step_seconds)) = active_viewport(runtime) else {
        return;
    };
    let zoom = is_zoom_scroll(input, unit);
    if unit == ScrollUnit::Line && !zoom {
        let (horizontal, vertical) = runtime.scrollbars_for(viewport);
        if vertical.is_some_and(|bar| {
            runtime
                .scroll
                .vertical
                .scroll_units_at(bar, Some(point), primary_delta(delta.y, delta.x), |v| {
                    runtime.view.scroll_y = v
                })
                .handled
        }) {
            runtime.scroll.horizontal.cancel_scroll();
            runtime.scroll.cancel_edges();
            return;
        }
        let pages = crate::math::scrollbar_wheel_pages(primary_delta(delta.x, delta.y));
        if runtime
            .scroll
            .horizontal
            .scroll_pages_at(horizontal, Some(point), pages, |v| {
                runtime.view.scroll_seconds = v
            })
            .handled
        {
            runtime.scroll.vertical.cancel_scroll();
            runtime.scroll.cancel_edges();
            return;
        }
    }
    runtime.cancel_scrollbars();
    let scroll_scale = f64::from(
        runtime
            .app_settings
            .snapshot
            .with(|p| p.timeline_scroll_speed_pct),
    ) / 100.0;
    if runtime.scroll.elastic() {
        if !zoom && !runtime.pointer.any_down() {
            let scaled = Vec2::new(delta.x * scroll_scale as f32, delta.y);
            runtime
                .scroll
                .pan(&mut runtime.view, viewport, scaled, source);
            return;
        }
        runtime.scroll.cancel_edges();
    }
    let previous_zoom = runtime.view.seconds_per_pixel;
    let edge = handle_scroll(
        &mut runtime.view,
        input,
        delta,
        zoom,
        viewport,
        frame_step_seconds,
        scroll_scale,
    );
    if runtime.scroll.uses_edge_overshoot() {
        TimelineOverscroll::update(&mut runtime.scroll.overscroll, edge);
    }
    if runtime.view.seconds_per_pixel != previous_zoom {
        runtime.save_zoom();
    }
}

pub(super) fn on_motion(runtime: &mut Scene, pos: Vec2) {
    let project_rc = runtime.project.clone();
    let project = project_rc.borrow();
    let Some((viewport, step, _)) = prepare_pointer(runtime, &project, None) else {
        return;
    };
    let Some(drag) = runtime.pointer.drag().copied() else {
        return;
    };
    if drag.button == PointerButton::Middle && runtime.view.drag_mode == DragMode::MiddlePan {
        runtime.view.pan_to(pos.as_dvec2());
        viewport.clamp(&mut runtime.view, min_seconds_per_pixel(step));
    } else if drag.button == PointerButton::Primary {
        update_pointer_action(drag, &project, runtime, viewport);
    }
}

pub(super) fn on_press(runtime: &mut Scene) {
    let project_rc = runtime.project.clone();
    let project = project_rc.borrow();
    let Some((viewport, _, playhead)) = prepare_pointer(runtime, &project, None) else {
        return;
    };
    let drag = *runtime
        .pointer
        .drag()
        .expect("press must capture a pointer");
    match drag.button {
        PointerButton::Middle => {
            runtime.scroll.cancel_edges();
            runtime.view.begin_pan(drag.position.as_dvec2())
        }
        PointerButton::Primary => {
            begin_pointer_action(drag, &project, runtime, viewport);
            if !runtime.in_roll()
                && matches!(
                    runtime.view.drag_mode,
                    DragMode::Item | DragMode::ResizeItem | DragMode::Seek
                )
            {
                runtime.update_snapping(&project, playhead);
            }
            update_pointer_action(drag, &project, runtime, viewport);
        }
        PointerButton::Secondary => {}
    }
}

pub(super) fn on_release(runtime: &mut Scene, drag: PointerDrag<bool>) {
    let pos = drag.position;
    let project_rc = runtime.project.clone();
    let Some((viewport, _, _)) = prepare_pointer(runtime, &project_rc.borrow(), Some(pos)) else {
        return;
    };
    match drag.button {
        PointerButton::Middle => {
            if runtime.view.drag_mode == DragMode::MiddlePan {
                runtime.view.drag_mode = DragMode::None;
                runtime.view.drag_moved = false;
            }
        }
        PointerButton::Primary => {
            update_pointer_action(drag, &project_rc.borrow(), runtime, viewport);
            if runtime.in_roll() {
                if runtime.view.drag_mode == DragMode::Seek {
                    end_pointer_action(pos, runtime);
                } else {
                    runtime.finish_roll_drag(drag);
                    runtime.pointer_cancelled();
                }
                return;
            }
            let double_click = drag.state;
            if double_click
                && !drag.moved
                && runtime.scrollbar_at(pos).is_none()
                && let Some((key, duration)) = insert_caption_on_double_click(runtime, pos)
            {
                set_timeline_selection(
                    &project_rc.borrow(),
                    &runtime.selection,
                    vec![key],
                    Some(key),
                );
                playback_state::refresh_project(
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
    if runtime.in_roll() {
        return;
    }
    sync_hover_at(
        runtime,
        &project_rc.borrow(),
        runtime.pointer.hover_position(),
    );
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
    if runtime.app_settings.tools.get().cursor != CursorTool::Cut
        || !matches!(runtime.view.drag_mode, DragMode::None | DragMode::Cut)
    {
        runtime.drags.cut_preview = None;
        return;
    }
    runtime.drags.cut_preview = crate::cutting::preview(
        project,
        &selection_state::selected_item_addresses(&runtime.selection, project),
        runtime.drags.cut_preview.as_ref(),
        crate::cutting::PreviewRequest {
            view: runtime.presented_view(),
            position: panko::DVec2::new(x, y),
            active: runtime.view.drag_mode == DragMode::Cut,
            snaps: &runtime.snap_repository,
        },
    );
}

fn insert_caption_on_double_click(runtime: &Scene, pos: Vec2) -> Option<(ItemKey, Time)> {
    let mut project_state = runtime.project.borrow_mut();
    let item_key = crate::caption_creation::insert(
        &mut project_state,
        pos.as_dvec2(),
        runtime.presented_view(),
        &runtime.snap_repository,
        runtime.default_visual_duration(),
    )?;
    let duration = project_state.duration();
    crate::project::commit_edit(&project_state, "create-text-item-on-double-click");
    Some((item_key, duration))
}

impl Scene {
    pub fn set_modifiers(&mut self, modifiers: nori::input::Modifiers) {
        if self.pointer.modifiers == modifiers {
            return;
        }
        self.pointer.modifiers = modifiers;
        if self.view.drag_mode == DragMode::None {
            return;
        }
        let project_rc = self.project.clone();
        let project = project_rc.borrow();
        if self.in_roll() {
            if let Some(drag) = self.pointer.drag().copied()
                && matches!(self.view.drag_mode, DragMode::Item | DragMode::ResizeItem)
            {
                self.update_roll_drag(&project, drag);
                self.media_refresh.redraw.set(true);
            }
            return;
        }
        let playhead = playback_state::current_time(&self.player);
        if let Some(group) = self.drags.dragged_group.as_mut() {
            group.duplicate = modifiers.alt;
        }
        if let Some(resize) = self.drags.resize_drag.as_mut() {
            resize.ripple = modifiers.primary();
        }
        self.update_snapping(&project, playhead);
        if let Some(position) = self.pointer.position {
            if self.view.drag_mode == DragMode::Seek {
                let view = self.presented_view();
                let pos_time = crate::math::time_at_x(view, f64::from(position.x));
                self.pending.seek = Some(
                    self.snap_repository
                        .snap_seek(pos_time)
                        .unwrap_or(pos_time)
                        .snapped(project.frame_step()),
                );
            } else if self.view.drag_moved || self.view.drag_mode == DragMode::ResizeItem {
                dragging::update(self, &project, position.as_dvec2());
            }
        }
        self.media_refresh.redraw.set(true);
    }
}
