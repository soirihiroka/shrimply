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
            position: self.pointer.pos,
            modifiers: self.pointer.modifiers,
            capture_requested: self.pointer.middle_down
                && self.view.drag_mode == DragMode::MiddlePan,
            software_position: self.pointer.software_cursor.as_ref().map(|c| c.position),
        }
    }

    pub fn begin_relative_pointer(
        &mut self,
        position: Vec2,
        cursor: shrimply_components_nori::cursor::SoftwareCursor,
    ) {
        self.media_refresh.redraw.set(true);
        self.pointer.software_cursor = Some(TimelineSoftwareCursor { position, cursor });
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

    fn relative_motion(&mut self, delta: Vec2) {
        let bounds = self.pan_bounds();
        let Some(cursor) = self.pointer.software_cursor.as_mut() else {
            return;
        };
        let unwrapped = cursor.position + delta;
        let wrapped = bounds.wrap_point(unwrapped);
        let wrap_offset = wrapped - unwrapped;
        if self.view.drag_mode == DragMode::MiddlePan {
            self.view.drag_start_x += f64::from(wrap_offset.x);
            self.view.drag_start_y += f64::from(wrap_offset.y);
        }
        self.pointer.pos = Some(wrapped);
        cursor.position = wrapped;
    }

    pub fn end_relative_pointer(&mut self) -> Option<Vec2> {
        self.media_refresh.redraw.set(true);
        self.pointer.software_cursor.take().map(|c| c.position)
    }

    pub fn event(&mut self, event: Event) {
        self.process_event(event, false);
    }

    fn process_event(&mut self, event: Event, touch: bool) {
        self.sync_revision();
        if matches!(event, Event::Motion { point, .. } if f64::from(point.x) >= self.view.timeline_x())
            && !touch
            && !self.cut_enabled
            && self.controls.hovered.is_none()
            && !self.pointer.primary_down
            && !self.pointer.middle_down
            && self.view.drag_mode == DragMode::None
        {
            self.media_refresh.overlay.set(true);
        } else {
            self.media_refresh.redraw.set(true);
        }
        match event {
            Event::ContextMenu { point, touch } => {
                self.pointer_cancelled();
                self.pending.context_menu = self.context_target(point).map(|_| (point, touch));
            }
            Event::Touch(changes) => {
                self.pointer.touch = true;
                self.touch(&changes);
            }
            Event::Modifiers(modifiers) => self.pointer.modifiers = modifiers,
            Event::Motion { point, modifiers } => {
                self.pointer.pos = Some(point);
                self.pointer.touch = touch;
                self.pointer.modifiers = modifiers;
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
                self.pointer.modifiers = modifiers;
                self.pointer.pos = Some(point);
                self.pointer.press_origin = Some(point);
                self.pointer.touch = touch;
                self.pointer.release_pos = None;
                match button {
                    PointerButton::Primary => {
                        self.pointer.suppress_double_click_selection = double;
                        self.pointer.primary_pressed = true;
                        self.pointer.primary_down = true;
                    }
                    PointerButton::Middle => {
                        self.pointer.middle_pressed = true;
                        self.pointer.middle_down = true;
                    }
                }
            }
            Event::Release {
                point,
                button,
                modifiers,
            } => {
                self.pointer.modifiers = modifiers;
                self.pointer.pos = Some(point);
                self.pointer.touch = touch;
                match button {
                    PointerButton::Primary => {
                        self.pointer.release_pos = Some(point);
                        self.pointer.primary_released = true;
                        self.pointer.primary_down = false;
                    }
                    PointerButton::Middle => {
                        self.pointer.middle_released = true;
                        self.pointer.middle_down = false;
                    }
                }
            }
            Event::Leave => self.pointer_exited(),
            Event::Scroll(scroll) => self.scroll.pending.push(scroll),
            Event::Magnify { delta, pointer } => {
                let factor = crate::math::pinch_zoom_factor(delta);
                self.apply_gesture_zoom(|view, min| {
                    crate::math::zoom_at_x(view, f64::from(pointer.x), factor, min);
                });
            }
            Event::Cancel => {
                self.pointer.touch_input.cancel();
                self.cancel_touch_drag();
            }
        }
    }

    fn touch(&mut self, changes: &[nori::input::TouchChange]) {
        use nori::input::{TouchAction, TouchCancelReason};
        let previous = self.pointer.touch_input.single_contact();
        let actions = self.pointer.touch_input.update(changes);
        if let Some((origin, point)) = self.pointer.touch_input.single_contact() {
            if previous.is_none() {
                let project = self.project.borrow();
                self.pointer.touch_button =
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
                .pointer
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
                    if self.pointer.touch_button.is_some_and(|tb| tb.cancelled) {
                        continue;
                    }
                    self.pointer.touch_selection = Some(selection_state::snapshot(&self.selection));
                    let player = player_state::snapshot(&self.player);
                    self.pointer.touch_playhead = Some(player.position);
                    self.pointer.touch_playing = Some(player.playing);
                    self.process_event(
                        Event::Press {
                            point,
                            button: PointerButton::Primary,
                            double: false,
                            modifiers: self.pointer.modifiers,
                        },
                        true,
                    );
                    self.update_input();
                }
                TouchAction::Move(point) => {
                    self.process_event(
                        Event::Motion {
                            point,
                            modifiers: self.pointer.modifiers,
                        },
                        true,
                    );
                    self.update_input();
                }
                TouchAction::Release(point) => {
                    if self
                        .pointer
                        .touch_button
                        .is_some_and(|tb| !tb.bounds.contains(point))
                    {
                        self.pointer_cancelled();
                    }
                    if !self.pointer.touch_button.is_some_and(|tb| tb.cancelled) {
                        self.process_event(
                            Event::Release {
                                point,
                                button: PointerButton::Primary,
                                modifiers: self.pointer.modifiers,
                            },
                            true,
                        );
                        self.update_input();
                    }
                    self.pointer.touch_button = None;
                    self.pointer_exited();
                    self.pointer.clear_touch_snapshot();
                }
                TouchAction::Cancel(reason) => {
                    let playing = (reason == TouchCancelReason::GestureChange)
                        .then_some(self.pointer.touch_playing)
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
        self.pending.pause_playback = false;
        self.pointer.touch_playing = None;
        let seeking = self.view.drag_mode == DragMode::Seek;
        self.pointer_cancelled();
        if let Some(snapshot) = self.pointer.touch_selection.take() {
            selection_state::restore(&self.selection, snapshot);
        }
        if let Some(position) = self.pointer.touch_playhead.take().filter(|_| seeking) {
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
        self.controls.animating = false;
        frame::draw(self, &TimelinePainter::new(canvas));
        self.flush_seek();
        self.pointer.finish_frame();
    }

    fn flush_seek(&mut self) {
        if let Some(position) = self.pending.seek.take() {
            #[cfg(not(target_arch = "wasm32"))]
            if self.active_audio_recording.is_some()
                && position < player_state::snapshot(&self.player).position
            {
                player_state::set_playing(&self.player, false);
                self.finish_audio_recording();
            }
            player_state::seek_time(&self.player, position);
        }
    }

    pub fn update_media(&mut self) -> bool {
        let mut changed = false;
        if let Some(point) = self.pointer.touch_input.poll_long_press() {
            self.event(Event::ContextMenu { point, touch: true });
            changed = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(recording) = self.active_audio_recording.as_ref() {
                if player_state::snapshot(&self.player).playing {
                    recording.maintain_duration(&self.player);
                } else {
                    self.finish_audio_recording();
                    changed = true;
                }
            }
            changed |= self.poll_drop_preview();
            changed |= self.sync_waveforms();
            if self.media_refresh.beats.replace(false) {
                self.reload_beats();
                changed = true;
            }
            while let Ok((key, update)) = self.beat_updates.try_recv() {
                audio::beat::apply_update(&mut self.beats, key, update);
                self.beats_revision = self.beats_revision.wrapping_add(1);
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
    fn finish_audio_recording(&mut self) {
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
            self.pointer.touch_input.cancel();
            self.pointer.clear_touch_snapshot();
            self.pointer_cancelled();
        }
    }

    pub(super) fn tracks_animating(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.external_imports.is_empty() {
            return true;
        }
        !self.scroll.pending.is_empty()
            || self.pointer.touch_input.waiting_long_press()
            || self.controls.animating
            || self.drags.move_preview.animating()
            || self.controls_animation.is_some()
    }

    pub(super) fn overlay_pending(&self) -> bool {
        self.media_refresh.overlay.get()
            || self.scroll.overscroll.is_some()
            || self.scroll.horizontal.animating()
            || self.scroll.vertical.animating()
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
                resize_edge: self.drags.resize_drag.as_ref().map(|r| r.edge),
                folded_drag: self.drags.folded_drag.as_ref().map(|d| d.kind),
                item_transition_drag: self.drags.transition_drag.is_some(),
                clip_transition_center_drag: self
                    .drags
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
        self.pointer.pos = None;
        self.drags.cut_preview = None;
        if let Some(id) = self.controls.hovered.take() {
            self.controls
                .buttons
                .entry(id)
                .or_default()
                .event(nori::button::Event::PointerLeft);
        }
    }

    pub(super) fn pointer_cancelled(&mut self) {
        self.media_refresh.redraw.set(true);
        self.pointer.pos = None;
        if let Some(tb) = &mut self.pointer.touch_button {
            tb.cancelled = true;
        }
        self.pending.seek = None;
        if self.view.drag_mode == DragMode::Seek {
            player_state::set_scrubbing(&self.player, false);
        }
        self.scroll.horizontal.end_drag();
        self.scroll.vertical.end_drag();
        self.cancel_scrollbars();
        for id in [self.controls.pressed.take(), self.controls.hovered.take()]
            .into_iter()
            .flatten()
        {
            self.controls
                .buttons
                .entry(id)
                .or_default()
                .event(nori::button::Event::Cancelled);
        }
        self.controls.pressed_selection = None;
        self.clear_active_drags();
        self.view.drag_mode = DragMode::None;
        self.view.drag_moved = false;
        self.pointer.primary_down = false;
        self.pointer.middle_down = false;
        self.pointer.suppress_double_click_selection = false;
        self.pointer.finish_frame();
    }

    fn apply_internal_actions(&mut self) {
        self.flush_seek();
        if std::mem::take(&mut self.pending.pause_playback) {
            player_state::set_playing(&self.player, false);
        }
        if let Some(key) = self.pending.track_toggle.take() {
            let mut project = self.project.borrow_mut();
            if track_controls::toggle_track_enabled(&mut project, key) {
                project::commit_edit(&project, "toggle-track-enabled");
                let change =
                    project_change_for_kinds(Some(project.duration()), [key.kind], true, false);
                drop(project);
                player_state::refresh_project(&self.player, change);
            }
        }
        if let Some(path) = self.pending.sequence_toggle.take() {
            folded_sequence::toggle_sequence(&self.project, &self.selection, path);
            self.media_refresh.redraw.set(true);
        }
    }

    pub fn take_requests(&mut self) -> Requests {
        let pause_playback = std::mem::take(&mut self.pending.pause_playback);
        self.apply_internal_actions();
        Requests {
            context_menu: self.pending.context_menu.take(),
            pause_playback,
            track_add: self.pending.track_add_menu.take(),
            audio_record: self.pending.audio_record.take(),
            video_record: self.pending.video_record.take(),
        }
    }

    pub(super) fn update_input(&mut self) {
        self.media_refresh.redraw.set(true);
        self.sync_revision();
        self.sync_preferences();
        let viewport = self.track_viewport();
        let step = frame_step_seconds(&self.project.borrow());
        pointer::handle_timeline_input(self, viewport, step);
        self.pointer.finish_frame();
    }
}
