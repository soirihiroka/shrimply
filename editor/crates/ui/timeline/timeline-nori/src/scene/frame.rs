use super::*;
use crate::drawing::{TimelineInput, active_virtual_tracks, draw_timeline};
use crate::timeline_operation::{SequenceTimeline, TimelineOperationContext};
use nori::scrollbar::{ScrollAnimation, animate_scroll};

pub(super) fn draw(scene: &mut Scene, painter: &TimelinePainter) {
    scene.source_events.take();
    if let Some((started, tools, controls, monitor)) = scene.controls_animation {
        let elapsed = started.elapsed();
        let [
            (tools, tools_active),
            (controls, controls_active),
            (monitor, monitor_active),
        ] = [
            (tools, scene.show_tools),
            (controls, scene.show_track_controls),
            (monitor, scene.show_audio_monitor),
        ]
        .map(|(source, visible)| {
            animate_scroll(ScrollAnimation {
                source,
                target: if visible { 1.0 } else { 0.0 },
                elapsed,
            })
        });
        scene.audio_monitor_progress = monitor;
        scene.tools_progress = tools;
        scene.view.track_controls_progress = controls;
        scene.track_controls_animating = tools_active || controls_active || monitor_active;
        if !scene.track_controls_animating {
            scene.controls_animation = None;
        }
    }
    let project = scene.project.clone();
    let player_state = scene.player.clone();
    let selection_state = scene.selection.clone();
    let project = &project;
    let player_state = &player_state;
    let selection_state = &selection_state;
    let runtime = scene;
    let width = f64::from(runtime.viewport.width());
    let viewport = runtime.track_viewport();
    let TrackViewport {
        timeline_width,
        height,
        track_content_height,
        duration_seconds,
    } = viewport;
    if timeline_width <= 0.0 {
        runtime.media_refresh.overlay.set(false);
        runtime.overscroll = None;
        runtime.horizontal_scrollbar = Default::default();
        runtime.vertical_scrollbar = Default::default();
        runtime.pending_scrolls.clear();
        painter.rect_filled(runtime.viewport, 0, crate::theme::current().view_bg);
        return;
    }
    let frame_step_seconds = frame_step_seconds(&project.borrow());
    let min_seconds_per_pixel = min_seconds_per_pixel(frame_step_seconds);
    runtime
        .view
        .initialize(duration_seconds, timeline_width, min_seconds_per_pixel);
    if let Some(time) = runtime.initial_center.take() {
        runtime.view.center_time(
            time,
            duration_seconds,
            timeline_width,
            min_seconds_per_pixel,
            track_content_height,
            height,
        );
    }
    runtime.view.clamp(
        duration_seconds,
        timeline_width,
        min_seconds_per_pixel,
        track_content_height,
        height,
    );

    pointer::handle_timeline_input(
        project,
        player_state,
        selection_state,
        runtime,
        viewport,
        frame_step_seconds,
    );
    apply_scrollbar_scroll_animation(runtime);

    let source_project = project.borrow();
    let preview_project = runtime
        .clip_transition_drag
        .as_ref()
        .filter(|drag| drag.center_resize && drag.target_cut != drag.cut)
        .and_then(|drag| {
            let mut preview = source_project.clone();
            SequenceTimeline::for_item(&preview, &drag.outgoing)?
                .apply_clip_transition_cut(
                    &mut preview,
                    &drag.outgoing,
                    &drag.incoming,
                    drag.target_cut,
                )
                .then_some(preview)
        });
    let project = preview_project.as_ref().unwrap_or(&source_project);
    let virtual_tracks = active_virtual_tracks(
        runtime.dragged_group.as_ref(),
        runtime.import_preview.as_ref(),
    );
    let track_content_height = timeline_track_content_height(project, &virtual_tracks);
    runtime.view.clamp(
        duration_seconds,
        timeline_width,
        min_seconds_per_pixel,
        track_content_height,
        height,
    );
    runtime.track_content_height = track_content_height;
    runtime.follow_playhead();
    let waveform_chunks_per_second = waveform::chunks_per_second(project.fps);
    #[cfg(not(target_arch = "wasm32"))]
    let live_recording = runtime
        .active_audio_recording
        .as_ref()
        .and_then(|recording| recording.draw(waveform_chunks_per_second));
    #[cfg(not(target_arch = "wasm32"))]
    let (active_video_recording_key, live_video_recording) = runtime.video_recording_draw();
    #[cfg(target_arch = "wasm32")]
    let (active_video_recording_key, live_video_recording, live_recording) = (
        runtime
            .recording_key
            .filter(|key| key.kind == TrackKind::Video),
        None,
        None::<LiveRecordingDraw>,
    );
    let mut track_control_draw = TrackControlDraw {
        animation_active: &mut runtime.track_controls_animating,
        buttons: &mut runtime.track_buttons,
        external_indication: runtime.native_button_indication && runtime.pointer_touch,
        touch: runtime.pointer_touch,
        touch_pressed: runtime
            .touch_button_feedback
            .as_ref()
            .filter(|feedback| feedback.phase == TouchButtonPhase::Pressed)
            .map(|feedback| feedback.button),
        #[cfg(not(target_arch = "wasm32"))]
        active_audio_recording_key: runtime
            .active_audio_recording
            .as_ref()
            .map(|recording| recording.key),
        #[cfg(target_arch = "wasm32")]
        active_audio_recording_key: runtime
            .recording_key
            .filter(|key| key.kind == TrackKind::Audio),
        active_video_recording_key,
    };
    let selected_items = selected_timeline_items(selection_state);
    let selected_nested_items = selection_state::selected_nested_items(selection_state);
    let selected_tracks = selection_state::selected_track_addresses(selection_state, project);
    let selected_gap = selection_state::selected_gap(selection_state);
    let waveform_demand = RefCell::new(hashbrown::HashSet::new());
    let _waveform_animating = runtime.scratch.frame(|scratch| {
        draw_timeline(TimelineInput {
            scratch,
            painter,
            project,
            #[cfg(not(target_arch = "wasm32"))]
            waveforms: &runtime.waveforms.values,
            #[cfg(target_arch = "wasm32")]
            waveforms: &runtime.waveforms,
            waveform_demand: &waveform_demand,
            #[cfg(not(target_arch = "wasm32"))]
            beats: &runtime.beats,
            #[cfg(not(target_arch = "wasm32"))]
            beat_grid_enabled: runtime.beat_grid_enabled,
            selected_items: &selected_items,
            selected_nested_items: &selected_nested_items,
            selected_tracks: &selected_tracks,
            selected_gap,
            track_control_draw: &mut track_control_draw,
            ruler_backdrop: runtime.options.ruler_backdrop,
            dragged_group: runtime
                .dragged_group
                .as_ref()
                .filter(|_| runtime.view.drag_moved),
            folded_drag: runtime.folded_drag.as_ref().filter(|drag| {
                runtime.view.drag_moved || drag.kind != folded_sequence::FoldedDragKind::Move
            }),
            move_preview: &mut runtime.move_preview,
            drag_pointer: runtime.pointer_pos,
            snap_moves: runtime.snap_enabled,
            resize_drag: runtime.resize_drag.as_ref(),
            transition_drag: runtime.transition_drag.as_ref(),
            clip_transition_drag: runtime.clip_transition_drag.as_ref(),
            focused_transition: focused_timeline_transition(selection_state, project),
            import_preview: runtime.import_preview.as_ref(),
            #[cfg(not(target_arch = "wasm32"))]
            text_drop_preview: runtime.text_drop_preview.as_ref(),
            cut_preview: runtime.cut_preview.as_ref(),
            live_recording: live_recording.as_ref(),
            live_video_recording,
            view: runtime.view,
            virtual_tracks: &virtual_tracks,
            width,
            height,
            timeline_width,
            animation_seconds: runtime.started_at.elapsed().as_secs_f64(),
            waveform_chunks_per_second,
        })
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let visible = waveform_demand.into_inner();
        runtime
            .waveforms
            .request(&source_project, &visible, runtime.wake.clone());
        runtime.track_controls_animating |= _waveform_animating && runtime.waveforms.loading();
    }
}

fn apply_scrollbar_scroll_animation(runtime: &mut Scene) {
    let mut scroll_seconds = runtime.view.scroll_seconds;
    if runtime.horizontal_scrollbar.apply_scroll(|value| {
        scroll_seconds = value;
    }) {
        runtime.track_controls_animating = true;
    }
    runtime.view.scroll_seconds = scroll_seconds;

    let mut scroll_y = runtime.view.scroll_y;
    if runtime.vertical_scrollbar.apply_scroll(|value| {
        scroll_y = value;
    }) {
        runtime.track_controls_animating = true;
    }
    runtime.view.scroll_y = scroll_y;
}

impl Scene {
    pub(super) fn follow_playhead(&mut self) -> bool {
        let player_snapshot = player_state::snapshot(&self.player);
        let requested = self.media_refresh.overlay.replace(false);
        let current_time = player_snapshot.position;
        let moved = self
            .last_playhead_position
            .replace(current_time)
            .is_some_and(|last| last != current_time);
        if player_snapshot.playing
            || matches!(self.view.drag_mode, DragMode::Seek)
            || (requested && moved)
        {
            self.horizontal_scrollbar.cancel_scroll();
            self.vertical_scrollbar.cancel_scroll();
            let previous = self.view.scroll_seconds;
            self.view.keep_time_visible(
                current_time,
                timeline_width(f64::from(self.viewport.width()), self.view),
            );
            return self.view.scroll_seconds != previous;
        }
        false
    }

    /// Compose live playback indicators above the track surface, in local coordinates.
    pub fn draw_overlay(&mut self, canvas: &ika::gpu::canvas::Canvas, accent_color: Color) {
        use crate::drawing::{draw_collaborators, draw_timeline_overscroll};
        let view = self.view;
        let width = f64::from(self.viewport.width());
        let player = player_state::snapshot(&self.player);
        let viewport = self.viewport_for(player, self.track_content_height);
        let TrackViewport {
            timeline_width,
            height,
            ..
        } = viewport;
        let timeline_x = timeline_x(view);
        if timeline_width <= 0.0 {
            return;
        }
        let painter = &TimelinePainter::new(canvas);
        #[cfg(not(target_arch = "wasm32"))]
        crate::drawing::draw_performance_ranges(
            painter,
            &self.performance.snapshot(),
            view,
            timeline_x,
            timeline_width,
        );

        if view.scroll_y > 0.0 && matches!(self.options.ruler_backdrop, RulerBackdrop::ScrollShadow)
        {
            ruler::draw_scroll_shadow(painter, width, crate::theme::current().shade);
        }

        let playhead_x = time_to_x(player.position.as_secs_f64(), timeline_x, view);
        let playhead_clip = rect(timeline_x, 0.0, timeline_width, height);
        {
            let playhead_painter = painter.with_clip_rect(playhead_clip);
            let collaborators = player_state::collaborators(&self.player);
            if !collaborators.is_empty() {
                let project = self.project.borrow();
                let track_clip = rect(
                    timeline_x,
                    RULER_HEIGHT,
                    timeline_width,
                    visible_track_height(height),
                );
                draw_collaborators(
                    &playhead_painter,
                    &project,
                    &collaborators,
                    &selection_state::selected_item_addresses(&self.selection, &project),
                    &selection_state::selected_track_addresses(&self.selection, &project),
                    view,
                    track_clip,
                );
            }
            crate::paint::draw_playhead(
                &playhead_painter,
                playhead_x,
                frame_width(view, frame_step_seconds(&self.project.borrow())),
                height,
                accent_color,
            );
        }
        let overscroll = self.overscroll.and_then(|overscroll| {
            let distance = shrimply_components_nori::overshoot_distance(
                overscroll.distance,
                overscroll.started_at.elapsed(),
            );
            (distance > shrimply_components_nori::OVERSHOOT_VISIBLE_DISTANCE)
                .then_some((overscroll.edge, distance))
        });
        if overscroll.is_none() {
            self.overscroll = None;
        }
        let (horizontal, vertical) = self.scrollbars_for(viewport);
        let horizontal_scrollbar_frame = self
            .horizontal_scrollbar
            .frame(Some(horizontal), self.pointer_pos);
        let vertical_scrollbar_frame = self.vertical_scrollbar.frame(vertical, self.pointer_pos);
        if let Some((edge, distance)) = overscroll {
            draw_timeline_overscroll(painter, timeline_x, timeline_width, height, edge, distance);
        }
        for frame in [vertical_scrollbar_frame, horizontal_scrollbar_frame] {
            if let Some(bar) = frame.scrollbar {
                if let Some(theme) = &self.theme {
                    nori_ui::ScrollViewBar::new(bar)
                        .opacity(frame.opacity)
                        .paint(canvas, theme);
                } else {
                    shrimply_components_nori::draw_scrollbar(canvas, bar);
                }
            }
        }
        if let Some(software_cursor) = &self.software_cursor {
            software_cursor
                .cursor
                .draw(painter.canvas(), software_cursor.position);
        }
    }
}
