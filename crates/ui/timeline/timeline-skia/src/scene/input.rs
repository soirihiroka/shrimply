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
    Touch(Vec<shrimply_components_skia::input::TouchChange>),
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

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum TouchButtonPhase {
    Pressed,
    Released,
    Cancelled,
}

pub(super) struct TouchButtonFeedback {
    serial: u64,
    pub(super) button: TrackButtonId,
    bounds: Rect,
    origin: Vec2,
    pub(super) phase: TouchButtonPhase,
}

impl Scene {
    /// Hosts may replace only touch indication; Rust retains hit testing and actions.
    pub fn set_native_button_indication(&mut self, native: bool) {
        self.native_button_indication = native;
    }

    pub fn button_feedback(&self) -> serde_json::Value {
        self.touch_button_feedback.as_ref().map_or(serde_json::Value::Null, |feedback| {
            serde_json::json!({
                "owner": self.button_feedback_owner,
                "serial": feedback.serial,
                "bounds": [feedback.bounds.left(), feedback.bounds.top(), feedback.bounds.width(), feedback.bounds.height()],
                "origin": [feedback.origin.x - feedback.bounds.left(), feedback.origin.y - feedback.bounds.top()],
                "radius": shrimply_components_skia::button::DEFAULT_CORNER_RADIUS,
                "clip": [0.0, RULER_HEIGHT as f32, self.viewport.width(), (self.viewport.height() - RULER_HEIGHT as f32).max(0.0)],
                "phase": match feedback.phase {
                    TouchButtonPhase::Pressed => "pressed",
                    TouchButtonPhase::Released => "released",
                    TouchButtonPhase::Cancelled => "cancelled",
                },
            })
        })
    }

    pub fn view(&self) -> TimelineViewState {
        self.view
    }

    pub fn pointer_state(&self) -> PointerState {
        PointerState {
            position: self.pointer_pos,
            modifiers: self.modifiers,
            capture_requested: self.middle_down && self.view.drag_mode == DragMode::MiddlePan,
            software_position: self.software_cursor.as_ref().map(|cursor| cursor.position),
        }
    }

    pub fn begin_relative_pointer(
        &mut self,
        position: Vec2,
        cursor: shrimply_components_skia::cursor::SoftwareCursor,
    ) {
        self.media_refresh.redraw.set(true);
        self.software_cursor = Some(TimelineSoftwareCursor { position, cursor });
    }

    fn relative_motion(&mut self, delta: Vec2) {
        let Some(cursor) = self.software_cursor.as_mut() else {
            return;
        };
        let bounds = Rect::from_min_max(
            vec2(timeline_x(self.view) as f32, 0.0),
            vec2(
                (timeline_x(self.view)
                    + timeline_width(f64::from(self.viewport.width()), self.view))
                    as f32,
                self.viewport.max.y,
            ),
        );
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
        self.software_cursor.take().map(|cursor| cursor.position)
    }

    /// Queue toolkit input for the next update. Native hosts never implement gesture rules.
    pub fn event(&mut self, event: Event) {
        self.process_event(event, false);
    }

    fn process_event(&mut self, event: Event, touch: bool) {
        self.media_refresh.redraw.set(true);
        self.sync_revision();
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
                self.pointer_release_pos = Some(point);
                self.pointer_touch = touch;
                match button {
                    PointerButton::Primary => {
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
            Event::Cancel => {
                self.touch_input.cancel();
                self.cancel_touch_drag();
            }
        }
    }

    fn touch(&mut self, changes: &[shrimply_components_skia::input::TouchChange]) {
        use shrimply_components_skia::input::{TouchAction, TouchCancelReason};
        let previous = self.touch_input.single_contact();
        let actions = self.touch_input.update(changes);
        if let Some((origin, point)) = self.touch_input.single_contact() {
            if previous.is_none() {
                let project = self.project.borrow();
                self.touch_button_feedback =
                    track_button_at(&project, self.view, origin.x.into(), origin.y.into())
                        .and_then(|button| {
                            let bounds =
                                track_controls::track_button_bounds(&project, self.view, button)?;
                            self.button_feedback_serial = self
                                .button_feedback_serial
                                .checked_add(1)
                                .expect("button feedback serial overflow");
                            Some(TouchButtonFeedback {
                                serial: self.button_feedback_serial,
                                button,
                                bounds,
                                origin,
                                phase: TouchButtonPhase::Pressed,
                            })
                        });
            }
            if self.touch_button_feedback.as_ref().is_some_and(|feedback| {
                feedback.phase == TouchButtonPhase::Pressed && !feedback.bounds.contains(point)
            }) {
                self.pointer_cancelled();
            }
        }
        for action in actions {
            match action {
                TouchAction::History { redo } => {
                    self.cancel_touch_drag();
                    player_state::change_history(
                        &self.project,
                        &self.player,
                        if redo { project::redo } else { project::undo },
                    );
                }
                TouchAction::Press(point) => {
                    if self
                        .touch_button_feedback
                        .as_ref()
                        .is_some_and(|feedback| feedback.phase == TouchButtonPhase::Cancelled)
                    {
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
                        .touch_button_feedback
                        .as_ref()
                        .is_some_and(|feedback| !feedback.bounds.contains(point))
                    {
                        self.pointer_cancelled();
                    }
                    if !self
                        .touch_button_feedback
                        .as_ref()
                        .is_some_and(|feedback| feedback.phase == TouchButtonPhase::Cancelled)
                    {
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
                    if let Some(feedback) = &mut self.touch_button_feedback
                        && feedback.phase == TouchButtonPhase::Pressed
                    {
                        feedback.phase = TouchButtonPhase::Released;
                    }
                    self.pointer_exited();
                    self.touch_selection = None;
                    self.touch_playhead = None;
                    self.touch_playing = None;
                }
                TouchAction::Cancel(reason) => {
                    // Adding a second finger rolls back the first finger's
                    // provisional drag, including its playback pause. Native
                    // cancellation must never resume audio.
                    let playing = if reason == TouchCancelReason::GestureChange {
                        self.touch_playing
                    } else {
                        None
                    };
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
                    self.horizontal_scrollbar.cancel_scroll();
                    self.vertical_scrollbar.cancel_scroll();
                    let minimum = min_seconds_per_pixel(frame_step_seconds(&self.project.borrow()));
                    crate::math::touch_transform(
                        &mut self.view,
                        previous_center,
                        center,
                        scale,
                        minimum,
                    );
                    self.save_zoom();
                }
            }
        }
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

    pub fn draw(&mut self, canvas: &skia_safe::Canvas, size: Vec2) {
        self.draw_frame(
            canvas,
            size,
            Frame {
                before_seek: None,
                accent_color: Color::BLUE3,
                active_audio_recording_key: None,
                active_video_recording_key: None,
                live_recording: None,
                live_video_recording: None,
            },
        );
        self.apply_internal_actions();
    }

    pub fn is_recording(&self) -> bool {
        self.active_audio_recording.is_some() || self.active_video_recording.is_some()
    }

    pub fn toggle_audio_recording(&mut self, key: TrackKey) -> Result<(), String> {
        self.toggle_audio_recording_at(key, player_state::current_time(&self.player))
    }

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

    pub fn draw_frame(&mut self, canvas: &skia_safe::Canvas, size: Vec2, mut frame: Frame<'_>) {
        self.last_frame_at = Instant::now();
        self.media_refresh.redraw.set(false);
        self.suspended = false;
        self.sync_revision();
        self.viewport = Rect::from_min_size(Vec2::ZERO, size);
        self.apply_preferences(&preferences::snapshot(&self.preferences));
        self.update_media();
        self.track_controls_animating = false;
        let before_seek = frame.before_seek.take();
        let chunks = waveform::chunks_per_second(self.project.borrow().fps);
        let live_recording = self
            .active_audio_recording
            .as_ref()
            .and_then(|recording| recording.draw(chunks));
        let (active_video_recording_key, live_video_recording) = self.video_recording_draw();
        frame::draw(
            self,
            &TimelinePainter::new(canvas),
            size,
            Frame {
                before_seek: None,
                accent_color: frame.accent_color,
                active_audio_recording_key: self
                    .active_audio_recording
                    .as_ref()
                    .map(|recording| recording.key),
                active_video_recording_key,
                live_recording: live_recording.as_ref(),
                live_video_recording,
            },
        );
        self.flush_seek(before_seek);
        self.finish_pointer_frame();
    }

    fn flush_seek(&mut self, before_seek: Option<&mut dyn FnMut(Time)>) {
        if let Some(position) = self.pending_seek.take() {
            if self.active_audio_recording.is_some()
                && position < player_state::snapshot(&self.player).position
            {
                player_state::set_playing(&self.player, false);
                self.finish_audio_recording();
            }
            self.stop_video_recording_before_backward_seek(position);
            if let Some(before_seek) = before_seek {
                before_seek(position);
            }
            player_state::seek_time(&self.player, position);
        }
    }

    /// Poll background results without requiring a live graphics context.
    pub fn update_media(&mut self) -> bool {
        if self.suspended {
            return false;
        }
        let playing = player_state::snapshot(&self.player).playing;
        let mut changed = false;
        if let Some(point) = self.touch_input.poll_long_press() {
            self.event(Event::ContextMenu { point, touch: true });
            changed = true;
        }
        if let Some(recording) = self.active_audio_recording.as_ref() {
            if playing {
                recording.maintain_duration(&self.player);
            } else {
                self.finish_audio_recording();
                changed = true;
            }
        }
        changed |= self.maintain_video_recording();
        changed |= self.poll_drop_preview();
        changed |= self.poll_external_content();
        changed |= self.poll_caption_speech();
        changed |= self.poll_transcription();
        changed |= self.performance.updated();
        if let Some(requested) = self.media_refresh.waveforms.get() {
            if std::mem::take(&mut self.waveform_loading) {
                self.waveform_cancel.cancel();
                self.waveform_updates = mpsc::channel().1;
            }
            if requested.elapsed() >= WAVEFORM_RELOAD_DELAY {
                self.media_refresh.waveforms.set(None);
                self.reload_waveforms();
                changed = true;
            }
        }
        if self.media_refresh.beats.replace(false) {
            self.reload_beats();
            changed = true;
        }
        loop {
            match self.waveform_updates.try_recv() {
                Ok(update) => {
                    waveform::apply_update(&mut self.waveforms, update);
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if std::mem::take(&mut self.waveform_loading) {
                        for item in waveform::items(&self.project.borrow()) {
                            let entry = self.waveforms.entry(item.id).or_default();
                            if entry.as_ref().is_some_and(waveform::Waveform::has_pending) {
                                *entry = None;
                            }
                        }
                        changed = true;
                    }
                    break;
                }
            }
        }
        while let Ok((key, update)) = self.beat_updates.try_recv() {
            audio::beat::apply_update(&mut self.beats, key, update);
            changed = true;
        }
        changed
    }

    /// Poll jobs even while idle, but retain the last surface until UI state changes.
    pub fn needs_redraw(&mut self, size: Vec2) -> bool {
        if self.update_media() {
            self.media_refresh.redraw.set(true);
        }
        self.media_refresh.redraw.get()
            || self.suspended
            || self.viewport.size() != size
            || player_state::snapshot(&self.player).playing
            || self.active_audio_recording.is_some()
            || self.active_video_recording.is_some()
            || shrimply_editor_state::live_state::is_recording()
            || (self.waveform_loading && self.wake.is_none())
            || self.animating()
    }

    /// Detach from a native surface while retaining view state for a later realization.
    pub fn suspend(&mut self) {
        self.suspend_capture(false);
    }

    /// A native capture service can keep recording while its editor surface is detached.
    pub fn suspend_while_recording(&mut self) {
        self.suspend_capture(true);
    }

    fn suspend_capture(&mut self, preserve_video: bool) {
        self.touch_input.cancel();
        self.cancel_touch_drag();
        let playing = preserve_video
            && self.video_recording_clock_active()
            && player_state::snapshot(&self.player).playing;
        self.finish_audio_recording();
        if preserve_video {
            if playing {
                player_state::set_playing(&self.player, true);
            }
        } else {
            self.stop_video_recording();
        }
        self.suspended = true;
        self.clear_drop_preview();
        self.text_drop_preview = None;
        self.waveform_cancel.cancel();
        self.waveform_loading = false;
        self.beat_cancel.store(true, Ordering::Relaxed);
        self.waveform_updates = mpsc::channel().1;
        self.beat_updates = mpsc::channel().1;
        self.media_refresh
            .waveforms
            .set(Some(Instant::now() - WAVEFORM_RELOAD_DELAY));
        self.media_refresh.beats.set(true);
    }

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
            self.view.track_index_width =
                shrimply_timeline_paint_skia::math::track_index_width(&project);
            self.timeline_end = folded_sequence::expanded_timeline_end(&project);
            self.expanded_paths
                .clone_from(&project.expanded_sequence_paths);
        }
        if self.revision != revision {
            self.revision = revision;
            // An external project edit invalidates the old selection snapshot.
            self.touch_input.cancel();
            self.touch_selection = None;
            self.touch_playhead = None;
            self.touch_playing = None;
            self.pointer_cancelled();
        }
    }

    pub fn animating(&self) -> bool {
        if !self.external_imports.is_empty() {
            return true;
        }
        !self.pending_scrolls.is_empty()
            || self.touch_input.waiting_long_press()
            || self.track_controls_animating
            || self.controls_animation.is_some()
            || self.horizontal_scrollbar.animating()
            || self.vertical_scrollbar.animating()
            || self.overscroll.is_some_and(|overscroll| {
                shrimply_components_skia::overshoot_distance(
                    overscroll.distance,
                    overscroll.started_at.elapsed(),
                ) > shrimply_components_skia::OVERSHOOT_VISIBLE_DISTANCE
            })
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
                resize_edge: self.resize_drag.as_ref().map(|resize| resize.edge),
                folded_drag: self.folded_drag.as_ref().map(|drag| drag.kind),
                item_transition_drag: self.transition_drag.is_some(),
                clip_transition_center_drag: self
                    .clip_transition_drag
                    .as_ref()
                    .map(|drag| drag.center_resize),
            },
            point.x.into(),
            point.y.into(),
        )
    }

    pub fn pointer_cursor(&self) -> TimelineCursor {
        self.pointer_pos
            .map_or(TimelineCursor::Default, |point| self.cursor_at(point))
    }

    pub fn pointer_moved(&mut self, point: Vec2) {
        self.pointer_pos = Some(point);
        self.update_input();
    }

    pub fn pointer_exited(&mut self) {
        self.media_refresh.redraw.set(true);
        self.pointer_pos = None;
        self.cut_preview = None;
        if let Some(id) = self.hovered_track_button.take() {
            self.track_buttons
                .entry(id)
                .or_default()
                .event(shrimply_components_skia::button::Event::PointerLeft);
        }
    }

    pub fn pointer_cancelled(&mut self) {
        self.media_refresh.redraw.set(true);
        self.pointer_pos = None;
        if let Some(feedback) = &mut self.touch_button_feedback
            && feedback.phase == TouchButtonPhase::Pressed
        {
            feedback.phase = TouchButtonPhase::Cancelled;
        }
        self.pending_seek = None;
        if self.view.drag_mode == DragMode::Seek {
            player_state::set_scrubbing(&self.player, false);
        }
        self.horizontal_scrollbar.end_drag();
        self.vertical_scrollbar.end_drag();
        self.horizontal_scrollbar.cancel_scroll();
        self.vertical_scrollbar.cancel_scroll();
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
                .event(shrimply_components_skia::button::Event::Cancelled);
        }
        self.pressed_track_selection = None;
        self.dragged_group = None;
        self.folded_drag = None;
        self.resize_drag = None;
        self.transition_drag = None;
        self.clip_transition_drag = None;
        self.cut_preview = None;
        self.view.selection = None;
        self.view.drag_mode = DragMode::None;
        self.view.drag_moved = false;
        self.primary_down = false;
        self.middle_down = false;
        self.suppress_double_click_selection = false;
        self.finish_pointer_frame();
    }

    pub fn double_click_down(&mut self, point: Vec2, toggle: bool, extend: bool) {
        self.pointer_down_with_count(point, toggle, extend, true);
    }

    pub fn pointer_down(&mut self, point: Vec2, toggle: bool, extend: bool) {
        self.pointer_down_with_count(point, toggle, extend, false);
    }

    fn pointer_down_with_count(&mut self, point: Vec2, toggle: bool, extend: bool, double: bool) {
        self.pointer_cancelled();
        self.event(Event::Press {
            point,
            button: PointerButton::Primary,
            double,
            modifiers: TimelineModifiers {
                ctrl: toggle,
                shift: extend,
            },
        });
        self.update_input();
        self.apply_internal_actions();
    }

    pub fn pointer_dragged(&mut self, point: Vec2, toggle: bool, extend: bool) {
        self.event(Event::Motion {
            point,
            modifiers: TimelineModifiers {
                ctrl: toggle,
                shift: extend,
            },
        });
        self.update_input();
    }

    pub fn pointer_up(
        &mut self,
        point: Vec2,
        toggle: bool,
        extend: bool,
    ) -> Result<Option<TrackButtonId>, String> {
        self.event(Event::Release {
            point,
            button: PointerButton::Primary,
            modifiers: TimelineModifiers {
                ctrl: toggle,
                shift: extend,
            },
        });
        self.update_input();
        self.apply_internal_actions();
        Ok(self
            .pending_track_add_menu
            .take()
            .map(|request| (request.key, TrackLabelAction::Add))
            .or_else(|| {
                self.pending_audio_record
                    .take()
                    .map(|request| (request.key, TrackLabelAction::AudioRecord))
            })
            .or_else(|| {
                self.pending_video_record
                    .take()
                    .map(|request| (request.key, TrackLabelAction::VideoRecord))
            }))
    }

    fn apply_internal_actions(&mut self) {
        self.flush_seek(None);
        if std::mem::take(&mut self.pending_pause_playback) {
            player_state::set_playing(&self.player, false);
        }
        if let Some(key) = self.pending_track_toggle.take() {
            let mut project = self.project.borrow_mut();
            if track_controls::toggle_track_enabled(&mut project, key) {
                project::commit_edit(&project, "toggle-track-enabled");
                let change = ProjectChange {
                    duration: Some(project.duration()),
                    audio: key.kind == TrackKind::Audio,
                    video: key.kind == TrackKind::Video,
                    captions: key.kind == TrackKind::Caption,
                    inspector: true,
                    ..Default::default()
                };
                drop(project);
                player_state::refresh_project(&self.player, change);
            }
        }
        if let Some(path) = self.pending_sequence_toggle.take() {
            folded_sequence::toggle_sequence(&self.project, &self.selection, path);
        }
    }

    /// Apply completed shared edits and return only operations requiring a native service.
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
        self.apply_preferences(&preferences::snapshot(&self.preferences));
        let project = self.project.clone();
        let player = self.player.clone();
        let selection = self.selection.clone();
        let (duration, step, track_height) = {
            let project = project.borrow();
            let player = player_state::snapshot(&player);
            crate::snapping::update(
                &project,
                self.revision,
                &mut self.snapping_cache,
                &mut self.snap_repository,
                crate::snapping::Request {
                    folded_drag: self.folded_drag.as_ref(),
                    dragged_group: self.dragged_group.as_ref(),
                    resize_drag: self.resize_drag.as_ref(),
                    beats: if self.beat_grid_enabled {
                        beat_grid::snap_targets(&project, &self.beats, self.view)
                    } else {
                        Vec::new()
                    },
                    playhead: player.position,
                    distance: self
                        .snap_enabled
                        .then(|| crate::math::snap_distance(self.view, self.snap_radius_px)),
                },
            );
            let virtual_tracks = drawing::active_virtual_tracks(
                self.dragged_group.as_ref(),
                self.import_preview.as_ref(),
            );
            (
                self.timeline_end
                    .max(player.duration)
                    .max(player.position)
                    .max(Time::from_seconds(1))
                    .as_secs_f64(),
                frame_step_seconds(&project),
                timeline_track_content_height(&project, &virtual_tracks),
            )
        };
        let width = f64::from(self.viewport.width());
        let height = f64::from(self.viewport.height());
        pointer::handle_timeline_input(
            &project,
            &player,
            &selection,
            self,
            width,
            timeline_width(width, self.view),
            height,
            track_height,
            duration,
            step,
        );
        self.finish_pointer_frame();
    }

    /// Queue scroll input for the next frame. Deltas use native input units and content
    /// motion coordinates; wheel direction is translated by the host.
    pub fn scroll(&mut self, point: Vec2, delta: Vec2, zoom: bool, input: TimelineScrollInput) {
        self.pointer_pos = Some(point);
        self.pending_scrolls.push(TimelineScrollEvent {
            delta: -delta,
            ctrl: zoom,
            pointer: Some(point),
            input,
        });
    }

    pub fn magnify(&mut self, point: Vec2, magnification: f64) {
        if f64::from(point.x) < timeline_x(self.view) {
            return;
        }
        self.media_refresh.redraw.set(true);
        self.horizontal_scrollbar.cancel_scroll();
        self.vertical_scrollbar.cancel_scroll();
        let minimum = min_seconds_per_pixel(frame_step_seconds(&self.project.borrow()));
        crate::math::zoom_at_x(
            &mut self.view,
            point.x.into(),
            crate::math::pinch_zoom_factor(magnification),
            minimum,
        );
        self.save_zoom();
    }
}
