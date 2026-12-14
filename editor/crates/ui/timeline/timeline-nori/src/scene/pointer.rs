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

fn activate_track_button(runtime: &mut Scene, (key, action): TrackButtonId) {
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
            let point = button_bounds.map_or_else(
                || {
                    runtime
                        .pointer
                        .release_pos
                        .or(runtime.pointer.pos)
                        .unwrap_or(Vec2::ZERO)
                },
                |b| Vec2::new(b.center().x, b.max.y),
            );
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

pub(crate) fn handle_timeline_input(
    runtime: &mut Scene,
    viewport: TrackViewport,
    frame_step_seconds: f64,
) {
    if !runtime.scroll.pending.is_empty() {
        let mut scrolls = std::mem::take(&mut runtime.scroll.pending);
        for scroll in scrolls.drain(..) {
            if !scroll.ctrl && scroll.input == TimelineScrollInput::Wheel {
                let (horizontal, vertical) = runtime.scrollbars_for(viewport);
                let vertical_handled = vertical.is_some_and(|bar| {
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
                });
                if vertical_handled {
                    runtime.scroll.horizontal.cancel_scroll();
                    runtime.scroll.overscroll = None;
                    continue;
                }
                let pages = crate::math::scrollbar_wheel_pages(primary_delta(
                    scroll.delta.x,
                    scroll.delta.y,
                ));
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
                    continue;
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
        runtime.scroll.pending = scrolls;
    }

    let playhead = player_state::current_time(&runtime.player);
    let project_rc = runtime.project.clone();
    runtime.update_snapping(&project_rc.borrow(), playhead);

    let hover_pos = (!runtime.pointer.touch
        || runtime.pointer.primary_down
        || runtime.pointer.primary_released)
        .then_some(runtime.pointer.pos)
        .flatten();
    let hovered_button = hover_pos.and_then(|pos| {
        track_button_at(
            &project_rc.borrow(),
            runtime.view,
            pos.x.into(),
            pos.y.into(),
        )
    });
    update_track_button_hover(runtime, hovered_button);
    if let Some(pos) = hover_pos {
        update_cut_preview(runtime, &project_rc.borrow(), pos.x.into(), pos.y.into());
    } else {
        runtime.drags.cut_preview = None;
    }

    let hovered = hover_pos.is_some_and(|pos| {
        pos.x >= 0.0
            && pos.y >= 0.0
            && pos.x <= runtime.viewport.width()
            && pos.y <= viewport.height as f32
    });
    if !hovered && runtime.view.drag_mode == DragMode::None && runtime.controls.pressed.is_none() {
        return;
    }

    if runtime.pointer.middle_pressed
        && let Some(pos) = runtime.pointer.press_origin.or(runtime.pointer.pos)
    {
        runtime.view.begin_pan(pos.as_dvec2());
    }
    if (runtime.pointer.middle_down || runtime.pointer.middle_released)
        && let Some(pos) = runtime.pointer.pos
        && runtime.view.drag_mode == DragMode::MiddlePan
    {
        runtime.view.pan_to(pos.as_dvec2());
        viewport.clamp(&mut runtime.view, min_seconds_per_pixel(frame_step_seconds));
    }

    if runtime.pointer.primary_pressed
        && let Some(pos) = runtime.pointer.press_origin.or(runtime.pointer.pos)
    {
        let project = project_rc.borrow();
        begin_pointer_action(pos, &project, runtime, viewport);
        if matches!(
            runtime.view.drag_mode,
            DragMode::Item | DragMode::ResizeItem
        ) {
            runtime.update_snapping(&project, playhead);
        }
    }
    if (runtime.pointer.primary_down || runtime.pointer.primary_released)
        && let Some(pos) = runtime.pointer.release_pos.or(runtime.pointer.pos)
    {
        update_pointer_action(pos, &project_rc.borrow(), runtime, viewport);
    }
    if runtime.pointer.primary_released {
        let fallback = vec2(
            runtime.view.drag_start_x as f32,
            runtime.view.drag_start_y as f32,
        );
        let pos = runtime
            .pointer
            .release_pos
            .or(runtime.pointer.pos)
            .unwrap_or(fallback);
        if std::mem::take(&mut runtime.pointer.suppress_double_click_selection)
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
    if runtime.pointer.middle_released && runtime.view.drag_mode == DragMode::MiddlePan {
        runtime.view.drag_mode = DragMode::None;
        runtime.view.drag_moved = false;
    }
}

fn update_track_button_hover(runtime: &mut Scene, hovered: Option<TrackButtonId>) {
    if runtime.controls.hovered == hovered {
        return;
    }
    if let Some(id) = runtime.controls.hovered
        && let Some(button) = runtime.controls.buttons.get_mut(&id)
    {
        runtime.controls.animating |= button.event(nori::button::Event::PointerLeft).animating;
    }
    if let Some(id) = hovered {
        runtime.controls.animating |= runtime
            .controls
            .buttons
            .entry(id)
            .or_default()
            .event(nori::button::Event::PointerEntered)
            .animating;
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
