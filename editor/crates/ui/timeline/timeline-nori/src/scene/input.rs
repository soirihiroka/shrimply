use super::*;

#[derive(Clone, Copy)]
pub enum PointerButton {
    Primary,
    Middle,
}

pub enum Event {
    ContextMenu {
        point: Vec2,
        touch: bool,
    },
    Touch(Vec<nori::input::TouchChange>),
    Modifiers(TimelineModifiers),
    Motion {
        point: Vec2,
        modifiers: TimelineModifiers,
    },
    RelativeMotion {
        delta: Vec2,
    },
    Press {
        point: Vec2,
        button: PointerButton,
        double: bool,
        modifiers: TimelineModifiers,
    },
    Release {
        point: Vec2,
        button: PointerButton,
        modifiers: TimelineModifiers,
    },
    Leave,
    Scroll(TimelineScrollEvent),
    Magnify {
        delta: f64,
        pointer: Vec2,
    },
    Cancel,
}

pub struct Requests {
    pub context_menu: Option<(Vec2, bool)>,
    pub pause_playback: bool,
    pub track_add: Option<TrackAddMenuRequest>,
    pub audio_record: Option<TrackRecordingRequest>,
    pub video_record: Option<TrackRecordingRequest>,
}

#[derive(Clone, Copy)]
pub struct PointerState {
    pub position: Option<Vec2>,
    pub modifiers: TimelineModifiers,
    pub capture_requested: bool,
    pub software_position: Option<Vec2>,
}

impl Scene {
    pub fn pointer_state(&self) -> PointerState {
        PointerState {
            position: self.pointer_pos,
            modifiers: self.modifiers,
            capture_requested: self.middle_down && self.view.drag_mode == DragMode::MiddlePan,
            software_position: self.software_cursor.as_ref().map(|c| c.position),
        }
    }

    pub fn begin_relative_pointer(
        &mut self,
        position: Vec2,
        cursor: shrimply_components_nori::cursor::SoftwareCursor,
    ) {
        self.media_refresh.redraw.set(true);
        self.software_cursor = Some(TimelineSoftwareCursor { position, cursor });
    }

    fn pan_bounds(&self) -> Rect {
        Rect::from_min_size(
            vec2(self.timeline_x() as f32, 0.0),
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

    fn relative_motion(&mut self, delta: Vec2) {
        let bounds = self.pan_bounds();
        let Some(cursor) = self.software_cursor.as_mut() else {
            return;
        };
        let unwrapped = cursor.position + delta;
        let wrapped = bounds.wrap_point(unwrapped);
        let wrap_offset = wrapped - unwrapped;
        if self.view.drag_mode == DragMode::MiddlePan {
            self.view.drag_start_x += f64::from(wrap_offset.x);
            self.view.drag_start_y += f64::from(wrap_offset.y);
        }
        self.pointer_pos = Some(wrapped);
        cursor.position = wrapped;
    }

    pub fn end_relative_pointer(&mut self) -> Option<Vec2> {
        self.media_refresh.redraw.set(true);
        self.software_cursor.take().map(|c| c.position)
    }

    pub fn event(&mut self, event: Event) {
        self.process_event(event, false);
    }

    fn process_event(&mut self, event: Event, touch: bool) {
        self.sync_revision();
        if matches!(event, Event::Motion { point, .. } if f64::from(point.x) >= timeline_x(self.view))
            && !touch
            && !self.cut_enabled
            && self.hovered_track_button.is_none()
            && !self.primary_down
            && !self.middle_down
            && self.view.drag_mode == DragMode::None
        {
            self.media_refresh.overlay.set(true);
        } else {
            self.media_refresh.redraw.set(true);
        }
        match event {
            Event::ContextMenu { point, touch } => {
                self.pointer_cancelled();
                self.pending_context_menu = self.context_target(point).map(|_| (point, touch));
            }
            Event::Touch(changes) => {
                self.pointer_touch = true;
                self.touch(&changes);
            }
            Event::Modifiers(modifiers) => self.modifiers = modifiers,
            Event::Motion { point, modifiers } => {
                self.pointer_pos = Some(point);
                self.pointer_touch = touch;
                self.modifiers = modifiers;
            }
            Event::RelativeMotion { delta } => self.relative_motion(delta),
            Event::Press {
                point,
                button,
                double,
                modifiers,
            } => {
                if matches!(button, PointerButton::Middle) && !self.can_pan_at(point) {
                    return;
                }
                self.modifiers = modifiers;
                self.pointer_pos = Some(point);
                self.pointer_press_origin = Some(point);
                self.pointer_touch = touch;
                self.pointer_release_pos = None;
                match button {
                    PointerButton::Primary => {
                        self.suppress_double_click_selection = double;
                        self.primary_pressed = true;
                        self.primary_down = true;
                    }
                    PointerButton::Middle => {
                        self.middle_pressed = true;
                        self.middle_down = true;
                    }
                }
            }
            Event::Release {
                point,
                button,
                modifiers,
            } => {
                self.modifiers = modifiers;
                self.pointer_pos = Some(point);
                self.pointer_touch = touch;
                match button {
                    PointerButton::Primary => {
                        self.pointer_release_pos = Some(point);
                        self.primary_released = true;
                        self.primary_down = false;
                    }
                    PointerButton::Middle => {
                        self.middle_released = true;
                        self.middle_down = false;
                    }
                }
            }
            Event::Leave => self.pointer_exited(),
            Event::Scroll(scroll) => self.pending_scrolls.push(scroll),
            Event::Magnify { delta, pointer } => {
                let factor = crate::math::pinch_zoom_factor(delta);
                self.apply_gesture_zoom(|view, min| {
                    crate::math::zoom_at_x(view, f64::from(pointer.x), factor, min);
                });
            }
            Event::Cancel => {
                self.touch_input.cancel();
                self.cancel_touch_drag();
            }
        }
    }

    fn touch(&mut self, changes: &[nori::input::TouchChange]) {
        use nori::input::{TouchAction, TouchCancelReason};
        let previous = self.touch_input.single_contact();
        let actions = self.touch_input.update(changes);
        if let Some((origin, point)) = self.touch_input.single_contact() {
            if previous.is_none() {
                let project = self.project.borrow();
                self.touch_button =
                    track_button_at(&project, self.view, origin.x.into(), origin.y.into())
                        .and_then(|button| {
                            let bounds =
                                track_controls::track_button_bounds(&project, self.view, button)?;
                            Some(TouchButtonState {
                                button,
                                bounds,
                                cancelled: false,
                            })
                        });
            }
            if self
                .touch_button
                .is_some_and(|tb| !tb.cancelled && !tb.bounds.contains(point))
            {
                self.pointer_cancelled();
            }
        }
        for action in actions {
            match action {
                TouchAction::History { redo } => {
                    self.cancel_touch_drag();
                    shrimply_editor_state::change_history(
                        &self.project,
                        &self.player,
                        &self.selection,
                        redo,
                    );
                }
                TouchAction::Press(point) => {
                    if self.touch_button.is_some_and(|tb| tb.cancelled) {
                        continue;
                    }
                    self.touch_selection = Some(selection_state::snapshot(&self.selection));
                    let player = player_state::snapshot(&self.player);
                    self.touch_playhead = Some(player.position);
                    self.touch_playing = Some(player.playing);
                    self.process_event(
                        Event::Press {
                            point,
                            button: PointerButton::Primary,
                            double: false,
                            modifiers: self.modifiers,
                        },
                        true,
                    );
                    self.update_input();
                }
                TouchAction::Move(point) => {
                    self.process_event(
                        Event::Motion {
                            point,
                            modifiers: self.modifiers,
                        },
                        true,
                    );
                    self.update_input();
                }
                TouchAction::Release(point) => {
                    if self
                        .touch_button
                        .is_some_and(|tb| !tb.bounds.contains(point))
                    {
                        self.pointer_cancelled();
                    }
                    if !self.touch_button.is_some_and(|tb| tb.cancelled) {
                        self.process_event(
                            Event::Release {
                                point,
                                button: PointerButton::Primary,
                                modifiers: self.modifiers,
                            },
                            true,
                        );
                        self.update_input();
                    }
                    self.touch_button = None;
                    self.pointer_exited();
                    self.clear_touch_snapshot();
                }
                TouchAction::Cancel(reason) => {
                    let playing = (reason == TouchCancelReason::GestureChange)
                        .then_some(self.touch_playing)
                        .flatten();
                    self.cancel_touch_drag();
                    if let Some(playing) = playing {
                        player_state::set_playing(&self.player, playing);
                    }
                }
                TouchAction::Transform {
                    previous_center,
                    center,
                    scale,
                } => {
                    self.apply_gesture_zoom(|view, min| {
                        crate::math::touch_transform(view, previous_center, center, scale, min);
                    });
                }
            }
        }
    }

    fn apply_gesture_zoom(&mut self, update: impl FnOnce(&mut TimelineViewState, f64)) {
        self.cancel_scrollbars();
        let minimum = min_seconds_per_pixel(frame_step_seconds(&self.project.borrow()));
        update(&mut self.view, minimum);
        let viewport = self.track_viewport();
        if viewport.timeline_width > 0.0 {
            viewport.clamp(&mut self.view, minimum);
        }
        self.save_zoom();
    }

    fn cancel_touch_drag(&mut self) {
        self.pending_pause_playback = false;
        self.touch_playing = None;
        let seeking = self.view.drag_mode == DragMode::Seek;
        self.pointer_cancelled();
        if let Some(snapshot) = self.touch_selection.take() {
            selection_state::restore(&self.selection, snapshot);
        }
        if let Some(position) = self.touch_playhead.take().filter(|_| seeking) {
            player_state::seek_time(&self.player, position);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_audio_recording_at(
        &mut self,
        key: TrackKey,
        position: Time,
    ) -> Result<(), String> {
        if !self.recording_available.0 {
            return Err("Microphone recording is unavailable".into());
        }
        if key.kind != TrackKind::Audio {
            return Err("Microphone recording requires an audio track".into());
        }
        if let Some(recording) = self.active_audio_recording.take() {
            player_state::set_playing(&self.player, false);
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

    pub fn draw_tracks(&mut self, canvas: &ika::gpu::canvas::Canvas, size: Vec2) {
        self.sync_revision();
        self.viewport = Rect::from_min_size(Vec2::ZERO, size);
        self.sync_preferences();
        self.update_media();
        self.media_refresh.redraw.set(false);
        self.track_controls_animating = false;
        frame::draw(self, &TimelinePainter::new(canvas));
        self.flush_seek();
        self.finish_pointer_frame();
    }

    fn flush_seek(&mut self) {
        if let Some(position) = self.pending_seek.take() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                if self.active_audio_recording.is_some()
                    && position < player_state::snapshot(&self.player).position
                {
                    player_state::set_playing(&self.player, false);
                    self.finish_audio_recording();
                }
                self.stop_video_recording_before_backward_seek(position);
            }
            player_state::seek_time(&self.player, position);
        }
    }

    pub fn update_media(&mut self) -> bool {
        let mut changed = false;
        if let Some(point) = self.touch_input.poll_long_press() {
            self.event(Event::ContextMenu { point, touch: true });
            changed = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            changed |= self.maintain_recording();
            changed |= self.poll_drop_preview();
            changed |= self.poll_transcription();
            changed |= self.sync_waveforms();
            if self.media_refresh.beats.replace(false) {
                self.reload_beats();
                changed = true;
            }
            while let Ok((key, update)) = self.beat_updates.try_recv() {
                audio::beat::apply_update(&mut self.beats, key, update);
                changed = true;
            }
        }
        changed |= self.poll_caption_speech();
        if changed {
            self.media_refresh.redraw.set(true);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            changed | self.performance.updated()
        }
        #[cfg(target_arch = "wasm32")]
        {
            changed
        }
    }

    pub fn needs_redraw(&mut self, size: Vec2) -> bool {
        let changed = self.update_media()
            || self.overlay_pending()
            || self.redraw_pending()
            || self.viewport.size() != size;
        #[cfg(not(target_arch = "wasm32"))]
        if self.waveforms.loading() && self.wake.is_none() {
            return true;
        }
        changed
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn maintain_recording(&mut self) -> bool {
        let mut changed = false;
        if let Some(recording) = self.active_audio_recording.as_ref() {
            if player_state::snapshot(&self.player).playing {
                recording.maintain_duration(&self.player);
            } else {
                self.finish_audio_recording();
                changed = true;
            }
        }
        changed | self.maintain_video_recording()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn finish_audio_recording(&mut self) {
        let Some(recording) = self.active_audio_recording.take() else {
            return;
        };
        player_state::set_playing(&self.player, false);
        if let Err(error) = recording.finish(&self.project, &self.player) {
            self.pending_errors.push_back(error);
        }
    }

    fn sync_revision(&mut self) {
        let revision = player_state::snapshot(&self.player).revision;
        if self.revision != revision
            || self.expanded_paths != self.project.borrow().expanded_sequence_paths
        {
            let project = self.project.borrow();
            self.view.track_index_width = crate::math::track_index_width(&project);
            self.timeline_end = folded_sequence::expanded_timeline_end(&project);
            self.expanded_paths
                .clone_from(&project.expanded_sequence_paths);
        }
        if self.revision != revision {
            self.revision = revision;
            self.touch_input.cancel();
            self.clear_touch_snapshot();
            self.pointer_cancelled();
        }
    }

    pub(super) fn tracks_animating(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.external_imports.is_empty() {
            return true;
        }
        !self.pending_scrolls.is_empty()
            || self.touch_input.waiting_long_press()
            || self.track_controls_animating
            || self.move_preview.animating()
            || self.controls_animation.is_some()
    }

    pub(super) fn overlay_pending(&self) -> bool {
        self.media_refresh.overlay.get()
            || self.overscroll.is_some()
            || self.horizontal_scrollbar.animating()
            || self.vertical_scrollbar.animating()
    }

    pub(super) fn pointer_in_viewport(&self, point: Vec2) -> bool {
        self.viewport.contains(point) && point.cmplt(self.viewport.max).all()
    }

    pub fn cursor_at(&self, point: Vec2) -> TimelineCursor {
        items::timeline_cursor(
            &self.project.borrow(),
            items::CursorState {
                view: self.view,
                drag_mode: self.view.drag_mode,
                resize_edge: self.resize_drag.as_ref().map(|r| r.edge),
                folded_drag: self.folded_drag.as_ref().map(|d| d.kind),
                item_transition_drag: self.transition_drag.is_some(),
                clip_transition_center_drag: self
                    .clip_transition_drag
                    .as_ref()
                    .map(|d| d.center_resize),
            },
            point.x.into(),
            point.y.into(),
        )
    }

    fn pointer_exited(&mut self) {
        self.media_refresh.redraw.set(true);
        self.pointer_pos = None;
        self.cut_preview = None;
        if let Some(id) = self.hovered_track_button.take() {
            self.track_buttons
                .entry(id)
                .or_default()
                .event(nori::button::Event::PointerLeft);
        }
    }

    pub(super) fn pointer_cancelled(&mut self) {
        self.media_refresh.redraw.set(true);
        self.pointer_pos = None;
        if let Some(tb) = &mut self.touch_button {
            tb.cancelled = true;
        }
        self.pending_seek = None;
        if self.view.drag_mode == DragMode::Seek {
            player_state::set_scrubbing(&self.player, false);
        }
        self.horizontal_scrollbar.end_drag();
        self.vertical_scrollbar.end_drag();
        self.cancel_scrollbars();
        for id in [
            self.pressed_track_button.take(),
            self.hovered_track_button.take(),
        ]
        .into_iter()
        .flatten()
        {
            self.track_buttons
                .entry(id)
                .or_default()
                .event(nori::button::Event::Cancelled);
        }
        self.pressed_track_selection = None;
        self.clear_active_drags();
        self.view.drag_mode = DragMode::None;
        self.view.drag_moved = false;
        self.primary_down = false;
        self.middle_down = false;
        self.suppress_double_click_selection = false;
        self.finish_pointer_frame();
    }

    fn apply_internal_actions(&mut self) {
        self.flush_seek();
        if std::mem::take(&mut self.pending_pause_playback) {
            player_state::set_playing(&self.player, false);
        }
        if let Some(key) = self.pending_track_toggle.take() {
            let mut project = self.project.borrow_mut();
            if track_controls::toggle_track_enabled(&mut project, key) {
                project::commit_edit(&project, "toggle-track-enabled");
                let change =
                    project_change_for_kinds(Some(project.duration()), [key.kind], true, false);
                drop(project);
                player_state::refresh_project(&self.player, change);
            }
        }
        if let Some(path) = self.pending_sequence_toggle.take() {
            folded_sequence::toggle_sequence(&self.project, &self.selection, path);
            self.media_refresh.redraw.set(true);
        }
    }

    pub fn take_requests(&mut self) -> Requests {
        let pause_playback = std::mem::take(&mut self.pending_pause_playback);
        self.apply_internal_actions();
        Requests {
            context_menu: self.pending_context_menu.take(),
            pause_playback,
            track_add: self.pending_track_add_menu.take(),
            audio_record: self.pending_audio_record.take(),
            video_record: self.pending_video_record.take(),
        }
    }

    pub(super) fn update_input(&mut self) {
        self.media_refresh.redraw.set(true);
        self.sync_revision();
        self.sync_preferences();
        let viewport = self.track_viewport();
        let step = frame_step_seconds(&self.project.borrow());
        pointer::handle_timeline_input(self, viewport, step);
        self.finish_pointer_frame();
    }
}
