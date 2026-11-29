use super::*;

pub(super) fn schedule_live_base(
    player_state: &SharedPlayerState,
    state: &Rc<RefCell<VideoSurfaceState>>,
) {
    if !state.borrow_mut().surface.take_live_base_request() {
        return;
    }
    player_state::refresh_project(
        player_state,
        player_state::ProjectChange {
            video: true,
            live_preview: true,
            ..Default::default()
        },
    );
    state
        .borrow_mut()
        .surface
        .live_base_requested(player_state::snapshot(player_state).revision);
}

pub(super) fn attach_frame_scheduler(
    area: &gtk::GLArea,
    player_state: SharedPlayerState,
    state: Rc<RefCell<VideoSurfaceState>>,
) {
    area.add_tick_callback(move |area, _| {
        let (frame_pending, context_point) = {
            let mut state = state.borrow_mut();
            (
                state.surface.take_frame_pending(),
                state.surface.poll_context(),
            )
        };
        if let Some(point) = context_point {
            area.activate_action(
                "preview-context.open",
                Some(&(f64::from(point.x), f64::from(point.y), true).to_variant()),
            )
            .expect("preview context menu is installed");
        }
        schedule_live_base(&player_state, &state);
        if frame_pending {
            area.queue_render();
        }
        glib::ControlFlow::Continue
    });
}

pub(super) fn apply_response(
    area: &gtk::GLArea,
    player_state: &SharedPlayerState,
    state: &Rc<RefCell<VideoSurfaceState>>,
    response: PreviewResponse,
) {
    match response.cursor {
        CursorUpdate::Keep => {}
        CursorUpdate::Set(value) => area.set_cursor_from_name(Some(cursor_name(value))),
        CursorUpdate::Clear => area.set_cursor_from_name(None),
    }
    let _ = state.borrow_mut().surface.take_committed();
    if response.edit.refresh != PreviewRefresh::NONE {
        player_state::refresh_project(
            player_state,
            player_state::ProjectChange {
                video: response.edit.refresh.contains(PreviewRefresh::PREVIEW),
                live_preview: response.edit.is_live(),
                inspector: response.edit.refresh.contains(PreviewRefresh::INSPECTOR),
                ..Default::default()
            },
        );
    }
    if response.edit.commits() {
        state
            .borrow_mut()
            .surface
            .project_committed(player_state::snapshot(player_state).revision);
    }
    schedule_live_base(player_state, state);
    if response.redraw {
        area.queue_render();
    }
}

pub(super) fn caption_split_at_pointer(
    area: &gtk::GLArea,
    project: &Rc<RefCell<Project>>,
    player_state: &SharedPlayerState,
    selection_state: &SharedSelectionState,
    state: &Rc<RefCell<VideoSurfaceState>>,
    point: GlamVec2,
) -> Option<(ItemAddress, usize)> {
    let project = project.borrow();
    let address = selection_state::focused_item_address(selection_state, &project)?;
    let player = player_state::snapshot(player_state);
    let state = state.borrow();
    let preview_rect = Rect::from_min_size(
        vec2(0.0, 0.0),
        vec2(area.width().max(1) as f32, area.height().max(1) as f32),
    );
    let text_byte = captions::split_at_position(
        &project,
        &address,
        player.position,
        CaptionAppearance {
            preview_rect,
            font_size: state.caption_font_size,
            background_color: state.caption_background_color,
            bottom_inset: state.caption_bottom_inset,
        },
        point,
    )?;
    Some((address, text_byte))
}

pub(super) fn split_caption_at_pointer(
    area: &gtk::GLArea,
    project: &Rc<RefCell<Project>>,
    player_state: &SharedPlayerState,
    selection_state: &SharedSelectionState,
    state: &Rc<RefCell<VideoSurfaceState>>,
    point: GlamVec2,
) -> bool {
    let Some((address, text_byte)) =
        caption_split_at_pointer(area, project, player_state, selection_state, state, point)
    else {
        return false;
    };
    let cut = player_state::snapshot(player_state).position;
    let right = {
        let mut project = project.borrow_mut();
        let (_, right) =
            shrimply_timeline_edit::edit::split_caption(&mut project, &address, cut, text_byte)
                .expect("previewed caption split must remain valid");
        crate::project::commit_edit(&project, "split-preview-caption");
        right
    };
    {
        let project = project.borrow();
        selection_state::set_selected_item_addresses(
            selection_state,
            &project,
            vec![right.clone()],
            Some(right),
        );
    }
    player_state::refresh_project(
        player_state,
        player_state::ProjectChange {
            captions: true,
            inspector: true,
            ..Default::default()
        },
    );
    area.queue_render();
    true
}
