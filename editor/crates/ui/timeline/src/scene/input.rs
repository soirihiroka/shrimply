use super::*;

impl Scene {
    pub fn history_availability(&self) -> (bool, bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let imports = &self.external.imports;
            if imports.pending_drop().is_some() {
                return (true, imports.can_redo_drop());
            }
            if imports.can_redo_drop() {
                return (project::can_undo(), true);
            }
        }
        (project::can_undo(), project::can_redo())
    }

    pub fn change_history(&mut self, redo: bool) {
        let document = || {
            shrimply_editor_state::change_history(
                &self.project,
                &self.player,
                &self.selection,
                redo,
            )
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.external.imports.change_history(redo, document);
        #[cfg(target_arch = "wasm32")]
        document();
    }

    pub fn pointer_state(&self) -> &nori::input::PointerState<bool> {
        &self.pointer
    }

    pub fn capture_requested(&self) -> bool {
        self.pointer.is_down(PointerButton::Middle) && self.view.drag_mode == DragMode::MiddlePan
    }

    pub fn software_cursor_position(&self) -> Option<Vec2> {
        self.touch.software_cursor.as_ref().map(|c| c.position)
    }

    pub fn begin_relative_pointer(
        &mut self,
        position: Vec2,
        cursor: shrimply_nori_components::cursor::SoftwareCursor,
    ) {
        self.media_refresh.redraw.set(true);
        self.touch.software_cursor = Some(TimelineSoftwareCursor { position, cursor });
    }

    fn pan_bounds(&self) -> Rect {
        Rect::from_min_size(
            vec2(self.view.timeline_x() as f32, 0.0),
            vec2(
                timeline_width(self.viewport.width().into(), self.view) as f32,
                self.viewport.height(),
            ),
        )
    }

    pub fn can_pan_at(&self, point: Vec2) -> bool {
        let bounds = self.pan_bounds();
        point.cmpge(bounds.min).all() && point.cmplt(bounds.max).all()
    }

    pub fn relative_motion(&mut self, delta: Vec2) {
        self.prepare_input(None);
        let bounds = self.pan_bounds();
        let Some(cursor) = self.touch.software_cursor.as_mut() else {
            return;
        };
        let unwrapped = cursor.position + delta;
        let wrapped = bounds.wrap_point(unwrapped);
        let wrap_offset = wrapped - unwrapped;
        if self.view.drag_mode == DragMode::MiddlePan {
            self.view.drag_start_x += f64::from(wrap_offset.x);
            self.view.drag_start_y += f64::from(wrap_offset.y);
        }
        self.pointer.position = Some(wrapped);
        cursor.position = wrapped;
        pointer::on_motion(self, wrapped);
    }

    pub fn end_relative_pointer(&mut self) -> Option<Vec2> {
        self.media_refresh.redraw.set(true);
        self.touch.software_cursor.take().map(|c| c.position)
    }

    fn prepare_input(&mut self, hover: Option<Vec2>) {
        self.sync_revision();
        if hover.is_some_and(|point| f64::from(point.x) >= self.view.timeline_x())
            && self.app_settings.tools.get().cursor != CursorTool::Cut
            && self.controls.hovered.is_none()
            && !self.pointer.any_down()
            && self.view.drag_mode == DragMode::None
        {
            self.media_refresh.overlay.set(true);
        } else {
            self.media_refresh.redraw.set(true);
        }
    }

    pub fn pointer_event(&mut self, event: PointerEvent<'_>) {
        self.pointer_event_from(event, nori_ui::ScrollInput::Wheel);
    }

    pub fn pointer_event_from(&mut self, event: PointerEvent<'_>, source: nori_ui::ScrollInput) {
        self.prepare_input(match event {
            PointerEvent::Hover(input) => Some(input.sample.position),
            _ => None,
        });
        self.dispatch_pointer(event, source);
    }

    fn dispatch_pointer(&mut self, event: PointerEvent<'_>, source: nori_ui::ScrollInput) {
        match event {
            PointerEvent::Hover(input) | PointerEvent::Samples { input, .. } => {
                let history = match event {
                    PointerEvent::Samples { samples, .. } => samples,
                    _ => &[],
                };
                self.pointer.move_to(input, history);
                pointer::on_motion(self, input.sample.position);
            }
            PointerEvent::Begin(input) => {
                let point = input.sample.position;
                if input.button == PointerButton::Secondary {
                    if self.in_roll() {
                        self.roll_right_click(point);
                    } else {
                        self.open_context_menu(
                            point,
                            input.tool == nori::input::PointerTool::Touch,
                        );
                    }
                    return;
                }
                if input.button == PointerButton::Middle && !self.can_pan_at(point) {
                    return;
                }
                self.pointer
                    .begin_drag(input, CLICK_DRAG_TOLERANCE, input.click_count == 2);
                pointer::on_press(self);
            }
            PointerEvent::End(input) => {
                if let Some(drag) = self.pointer.end_drag(input) {
                    pointer::on_release(self, drag);
                }
            }
            PointerEvent::Leave => {
                self.pointer.leave();
                self.pointer_exited();
            }
            PointerEvent::Scroll { input, delta, unit } => {
                pointer::on_scroll(self, input, delta, unit, source)
            }
            PointerEvent::Cancel => {
                self.cancel_contacts();
                self.cancel_touch_drag();
            }
        }
        // Dispatch player changes only after pointer handlers release the project borrow.
        if let Some(position) = self.pending.seek.take() {
            #[cfg(not(target_arch = "wasm32"))]
            if self.active_audio_recording.is_some()
                && position < playback_state::snapshot(&self.player).position
            {
                playback_state::set_playing(&self.player, false);
                self.finish_audio_recording();
            }
            playback_state::seek_time(&self.player, position);
        }
    }

    fn open_context_menu(&mut self, point: Vec2, touch: bool) {
        self.pointer_cancelled();
        self.pending.context_menu = self.context_target(point).map(|_| (point, touch));
    }

    pub fn touch_active(&self) -> bool {
        self.touch.input.active()
    }

    pub fn touch(&mut self, changes: &[nori::input::TouchChange]) {
        self.prepare_input(None);
        self.pointer.touch = true;
        use nori::input::{TouchAction, TouchCancelReason};
        let previous = self.touch.input.single_contact();
        // TouchState clears the previous tap when it accepts a new contact.
        let double_tap = changes.iter().any(|c| {
            c.phase == nori::input::TouchPhase::Begin && self.touch.input.double_tap(c.point)
        });
        let actions = self.touch.input.update(changes);
        if let Some((origin, point)) = self.touch.input.single_contact() {
            if previous.is_none() && !self.in_roll() {
                let project = self.project.borrow();
                let view = self.presented_view();
                self.touch.button =
                    track_button_at(&project, view, origin.x.into(), origin.y.into()).and_then(
                        |button| {
                            let bounds =
                                track_controls::track_button_bounds(&project, view, button)?;
                            Some(TouchButtonState {
                                button,
                                bounds,
                                cancelled: false,
                            })
                        },
                    );
            }
            if self
                .touch
                .button
                .is_some_and(|tb| !tb.cancelled && !tb.bounds.contains(point))
            {
                self.pointer_cancelled();
            }
        }
        for action in actions {
            match action {
                TouchAction::History { redo } => {
                    self.cancel_touch_drag();
                    self.change_history(redo);
                }
                TouchAction::Press(point) => {
                    if self.touch.button.is_some_and(|tb| tb.cancelled) {
                        continue;
                    }
                    let player = playback_state::snapshot(&self.player);
                    self.touch.snapshot = Some(TouchSnapshot {
                        selection: selection_state::snapshot(&self.selection),
                        playhead: player.position,
                        playing: player.playing,
                    });
                    let mut input = PointerInput::touch(point);
                    input.click_count = if double_tap { 2 } else { 1 };
                    self.dispatch_pointer(
                        PointerEvent::Begin(input),
                        nori_ui::ScrollInput::Gesture,
                    );
                }
                TouchAction::Move(point) => {
                    self.dispatch_pointer(
                        PointerInput::touch(point).event(nori::input::TouchPhase::Move),
                        nori_ui::ScrollInput::Gesture,
                    );
                }
                TouchAction::Release(point) => {
                    // Buttons require the actual lift inside their bounds, even for a tap.
                    if let Some(button) = self.touch.button
                        && changes.iter().any(|change| {
                            change.phase == nori::input::TouchPhase::End
                                && !button.bounds.contains(change.point)
                        })
                    {
                        self.pointer_cancelled();
                    }
                    if !self.touch.button.is_some_and(|tb| tb.cancelled) {
                        self.dispatch_pointer(
                            PointerEvent::End(PointerInput::touch(point)),
                            nori_ui::ScrollInput::Gesture,
                        );
                    }
                    self.touch.button = None;
                    self.pointer.leave();
                    self.pointer_exited();
                    self.touch.snapshot = None;
                }
                TouchAction::Cancel(reason) => {
                    let playing = (reason == TouchCancelReason::GestureChange)
                        .then_some(self.touch.snapshot.as_ref().map(|s| s.playing))
                        .flatten();
                    self.cancel_touch_drag();
                    if let Some(playing) = playing {
                        playback_state::set_playing(&self.player, playing);
                    }
                }
                TouchAction::Transform(gesture) => self.apply_transform(gesture),
            }
        }
    }

    pub(super) fn trackpad_pan(&self, delta: Vec2) -> Vec2 {
        self.app_settings.snapshot.with(|prefs| {
            let pan = match prefs.timeline_trackpad_axes {
                app_settings::TrackpadAxes::Native => delta,
                app_settings::TrackpadAxes::Swapped => Vec2::new(delta.y, delta.x),
            };
            match prefs.timeline_trackpad_direction {
                app_settings::ScrollDirection::Normal => pan,
                app_settings::ScrollDirection::Reversed => -pan,
            }
        })
    }

    pub fn trackpad_transform(&mut self, mut gesture: nori::input::TransformGesture) {
        self.prepare_input(None);
        gesture.pan = self.trackpad_pan(gesture.pan);
        self.apply_transform(gesture);
    }

    fn apply_transform(&mut self, gesture: nori::input::TransformGesture) {
        use nori::input::{TouchPhase, scroll::ScrollEvent};
        if gesture.phase == TouchPhase::Begin {
            self.scroll_phase(&ScrollEvent::Begin);
            self.scroll.pinch_on_labels = None;
        }
        // Keep the zoom axis fixed if the fingers cross the label boundary.
        let on_labels = self
            .scroll
            .pinch_on_labels
            .unwrap_or_else(|| self.over_track_labels(gesture.anchor));
        self.scroll.pinch_on_labels = Some(on_labels);
        let moved = !gesture.is_noop();
        if moved && on_labels {
            self.set_track_height(
                self.view.track_height * gesture.scale,
                gesture.anchor.y.into(),
                gesture.pan.y.into(),
            );
        } else if moved {
            self.cancel_scrollbars();
            let minimum = min_seconds_per_pixel(frame_step_seconds(&self.project.borrow()));
            let viewport = self.track_viewport();
            if viewport.timeline_width > 0.0 {
                if self.scroll.elastic() && gesture.scale == 1. {
                    viewport.clamp(&mut self.view, minimum);
                    self.scroll.pan(
                        &mut self.view,
                        viewport,
                        -gesture.pan,
                        nori_ui::ScrollInput::Gesture,
                    );
                } else {
                    self.scroll.cancel_edges();
                    crate::math::transform_view(&mut self.view, gesture, minimum);
                    viewport.clamp(&mut self.view, minimum);
                }
            }
        }
        if gesture.phase.finished() {
            self.scroll_phase(&ScrollEvent::End {
                cancelled: gesture.phase == TouchPhase::Cancel,
            });
            self.scroll.pinch_on_labels = None;
            if !on_labels {
                self.save_zoom();
            }
        }
    }

    fn cancel_contacts(&mut self) {
        for action in self.touch.input.cancel() {
            if let nori::input::TouchAction::Transform(gesture) = action {
                self.apply_transform(gesture);
            }
        }
    }

    fn cancel_touch_drag(&mut self) {
        self.pending.pause_playback = false;
        let snapshot = self.touch.snapshot.take();
        let seeking = self.view.drag_mode == DragMode::Seek;
        self.pointer_cancelled();
        if let Some(snapshot) = snapshot {
            selection_state::restore(&self.selection, snapshot.selection);
            if seeking {
                playback_state::seek_time(&self.player, snapshot.playhead);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_recording(&mut self, request: TrackRecordingRequest) -> Result<(), String> {
        let TrackRecordingRequest { key, position } = request;
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        if self.screen_recording.is_some() || key.kind == TrackKind::Video {
            if self.active_audio_recording.is_some() || key.kind != TrackKind::Video {
                return Err("Stop the current track recording first".into());
            }
            return self.toggle_screen_recording(key, position);
        }
        if key.kind != TrackKind::Audio {
            return Err("Recording is unavailable for this track".into());
        }
        if let Some(recording) = self.active_audio_recording.take() {
            playback_state::set_playing(&self.player, false);
            return recording.finish(&self.project, &self.player);
        }
        self.active_audio_recording = Some(crate::recording::AudioRecording::start_at(
            key,
            &self.project.borrow(),
            &self.player,
            position,
            self.audio_source.as_deref(),
        )?);
        Ok(())
    }

    pub fn draw_tracks(
        &mut self,
        painter: &Painter,
        size: Vec2,
        theme: &nori_ui::ResolvedTheme,
        track_controls_progress: f64,
    ) {
        self.scrollbar_layout = nori_ui::Theme::scrollbar_layout(theme);
        self.viewport = Rect::from_min_size(Vec2::ZERO, size);
        self.view.track_controls_progress = track_controls_progress;
        self.sync_revision();
        self.media_refresh.redraw.set(false);
        self.controls.animating = false;
        frame::draw(self, painter, theme);
    }

    /// Apply worker results and recording edits outside tracked paint, even when hidden.
    pub fn poll(&mut self, size: Option<Vec2>) -> bool {
        let mut changed = self.poll_roll();
        if !self.in_roll()
            && let Some(point) = self.touch.input.poll_long_press()
        {
            self.prepare_input(None);
            self.open_context_menu(point, true);
            changed = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(recording) = self.active_audio_recording.as_ref() {
                if playback_state::snapshot(&self.player).playing {
                    recording.maintain_duration(&self.player);
                } else {
                    self.finish_audio_recording();
                    changed = true;
                }
            }
            #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
            {
                changed |= self.poll_screen_recording();
            }
            changed |= self.sync_waveforms();
            if self.media_refresh.beats.replace(false) {
                self.beats
                    .reload(self.project.borrow().clone(), self.wake.clone());
                changed = true;
            }
            changed |= self.beats.poll();
        }
        changed |= self.poll_caption_speech();
        if changed {
            self.media_refresh.redraw.set(true);
        }
        changed |= self.performance.updated();
        let Some(size) = size else {
            return changed;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if self.waveforms.loading() && self.wake.is_none() {
            return true;
        }
        changed || self.overlay_pending() || self.redraw_pending() || self.viewport.size() != size
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_audio_recording(&mut self) {
        let Some(recording) = self.active_audio_recording.take() else {
            return;
        };
        playback_state::set_playing(&self.player, false);
        if let Err(error) = recording.finish(&self.project, &self.player) {
            self.pending_errors.push_back(error);
        }
    }

    fn sync_revision(&mut self) {
        let revision = playback_state::snapshot(&self.player).revision;
        if self.revision != revision {
            let project = self.project.borrow();
            let sequence_changed = self.active_sequence != project.active_sequence();
            if sequence_changed {
                self.active_sequence = project.active_sequence();
                self.view = TimelineViewState {
                    track_controls_progress: self.view.track_controls_progress,
                    track_height: self.view.track_height,
                    ..Default::default()
                };
                self.view.restore_zoom(project.timeline_zoom);
                self.initial_center = self
                    .view
                    .initialized
                    .then_some(project.cursor_position)
                    .flatten();
                self.scroll = Default::default();
                self.context = Default::default();
                self.last_playhead_position = None;
            }
            self.track_layout = None;
            self.media_refresh.redraw.set(true);
            self.view.track_index_width = crate::math::track_index_width(&project);
            self.timeline_end = timeline_end(&project);
            drop(project);
            if sequence_changed {
                self.clear_drop_preview();
            }
            self.revision = revision;
            if sequence_changed || self.view.drag_mode != DragMode::Seek {
                self.cancel_contacts();
                self.touch.snapshot = None;
                self.pointer_cancelled();
            }
        }
    }

    pub fn tracks_animating(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        // The editor wakes on process completion, including detached timelines.
        if self.wake.is_none() && !self.external.imports.is_empty() {
            return true;
        }
        self.touch.input.waiting_long_press()
            || self.controls.animating
            || self.drags.move_preview.animating()
    }

    fn overlay_pending(&self) -> bool {
        self.media_refresh.overlay.get()
            || self.scroll.overscroll.is_some()
            || self.scroll.horizontal.animating()
            || self.scroll.vertical.animating()
            || self
                .next_redraw()
                .is_some_and(|at| at <= nori::animation::Instant::now())
            || !playback_state::collaborators(&self.player).is_empty()
    }

    pub(super) fn pointer_in_viewport(&self, point: Vec2) -> bool {
        self.viewport.contains(point) && point.cmplt(self.viewport.max).all()
    }

    pub fn cursor_at(&self, point: Vec2) -> Cursor {
        if self.scrollbar_at(point).is_some() {
            return Cursor::Default;
        }
        if let Some(cursor) = self.roll_cursor(point) {
            return cursor;
        }
        match self.view.drag_mode {
            DragMode::ResizeItem | DragMode::Cue => Cursor::ResizeHorizontal,
            DragMode::Transition => {
                let transition = &self.drags.transition;
                if transition.clip.as_ref().is_some_and(|d| d.center_resize) {
                    Cursor::ResizeHorizontal
                } else if transition.item.is_some() || transition.clip.is_some() {
                    Cursor::Crosshair
                } else {
                    Cursor::Default
                }
            }
            DragMode::None => items::timeline_cursor(
                &self.project.borrow(),
                self.presented_view(),
                point.x.into(),
                point.y.into(),
            ),
            _ => Cursor::Default,
        }
    }

    fn pointer_exited(&mut self) {
        self.media_refresh.redraw.set(true);
        self.drags.cut_preview = None;
        if let Some(id) = self.controls.hovered.take() {
            self.controls
                .button_event(id, nori::button::Event::PointerLeft);
        }
    }

    pub(super) fn pointer_cancelled(&mut self) {
        self.roll.cancel_drag();
        self.media_refresh.redraw.set(true);
        self.pointer.cancel();
        if let Some(tb) = &mut self.touch.button {
            tb.cancelled = true;
        }
        self.pending.seek = None;
        if self.view.drag_mode == DragMode::Seek {
            playback_state::set_scrubbing(&self.player, false);
        }
        self.scroll.horizontal.end_drag();
        self.scroll.vertical.end_drag();
        self.cancel_scrollbars();
        for id in [self.controls.pressed.take(), self.controls.hovered.take()]
            .into_iter()
            .flatten()
        {
            self.controls
                .button_event(id, nori::button::Event::Cancelled);
        }
        self.controls.pressed_selection = None;
        self.clear_active_drags();
        self.view.drag_mode = DragMode::None;
        self.view.drag_moved = false;
    }

    pub fn take_requests(&mut self) -> Requests {
        if std::mem::take(&mut self.pending.pause_playback) {
            playback_state::set_playing(&self.player, false);
        }
        if let Some(key) = self.pending.track_toggle.take() {
            let mut project = self.project.borrow_mut();
            if track_controls::toggle_track_enabled(&mut project, key) {
                project::commit_edit(&project, "toggle-track-enabled");
                let change =
                    project_change_for_kinds(Some(project.duration()), [key.kind], true, false);
                drop(project);
                playback_state::refresh_project(&self.player, change);
            }
        }
        if let Some(address) = self.pending.open_keyboard.take() {
            self.open_roll(address);
        }
        if let Some((id, cursor)) = self.pending.open_sequence.take()
            && let Err(error) = self.navigate_sequence_at(Some(id), cursor)
        {
            self.pending_errors.push_back(error);
        }
        std::mem::take(&mut self.pending)
    }
}
