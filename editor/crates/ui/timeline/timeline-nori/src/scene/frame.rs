use super::*;
use crate::drawing::{TimelineInput, active_virtual_tracks, draw_timeline};
use crate::rows::TrackLayout;
use crate::timeline_operation::SequenceTimeline;
use nori::scrollbar::{ScrollAnimation, animate_scroll};

pub(super) fn draw(scene: &mut Scene, painter: &TimelinePainter) {
    scene.source_events.take();
    if let Some((started, tools, controls, monitor)) = scene.controls_animation {
        let elapsed = started.elapsed();
        let [(tools, t_act), (controls, c_act), (monitor, m_act)] = [
            (tools, scene.show_tools),
            (controls, scene.show_track_controls),
            (monitor, scene.show_audio_monitor),
        ]
        .map(|(source, visible)| {
            animate_scroll(ScrollAnimation {
                source,
                target: f64::from(u8::from(visible)),
                elapsed,
            })
        });
        scene.audio_monitor_progress = monitor;
        scene.tools_progress = tools;
        scene.view.track_controls_progress = controls;
        scene.controls.animating = t_act || c_act || m_act;
        if !scene.controls.animating {
            scene.controls_animation = None;
        }
    }

    let width = f64::from(scene.viewport.width());
    let viewport = scene.track_viewport();
    if viewport.timeline_width <= 0.0 {
        scene.media_refresh.overlay.set(false);
        scene.scroll = Default::default();
        painter.rect_filled(scene.viewport, 0, crate::theme::current().view_bg);
        return;
    }

    let frame_step_seconds = frame_step_seconds(&scene.project.borrow());
    let min_spp = min_seconds_per_pixel(frame_step_seconds);
    scene
        .view
        .initialize(viewport.duration_seconds, viewport.timeline_width, min_spp);
    if let Some(time) = scene.initial_center.take() {
        scene.view.center_time(
            time,
            viewport.duration_seconds,
            viewport.timeline_width,
            min_spp,
            viewport.track_content_height,
            viewport.height,
        );
    }
    viewport.clamp(&mut scene.view, min_spp);

    for (bar, value) in [
        (&mut scene.scroll.horizontal, &mut scene.view.scroll_seconds),
        (&mut scene.scroll.vertical, &mut scene.view.scroll_y),
    ] {
        let mut next = *value;
        if bar.apply_scroll(|v| next = v) {
            scene.controls.animating = true;
        }
        *value = next;
    }

    let project_rc = scene.project.clone();
    let source_project = project_rc.borrow();
    let preview_project = scene
        .drags
        .transition
        .clip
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
        scene.drags.dragged_group.as_ref(),
        scene.import_preview.as_ref(),
    );
    let layout = TrackLayout::build(project, &virtual_tracks);
    let track_content_height = (layout.entries.len() + 1).max(1) as f64 * TRACK_HEIGHT;
    let mut final_viewport = viewport;
    final_viewport.track_content_height = track_content_height;
    final_viewport.clamp(&mut scene.view, min_spp);
    scene.track_content_height = track_content_height;
    scene.follow_playhead();

    let waveform_chunks_per_second = waveform::chunks_per_second(project.fps);
    #[cfg(not(target_arch = "wasm32"))]
    let (live_recording, active_audio_recording_key, active_video_recording_key) = (
        scene
            .active_audio_recording
            .as_ref()
            .and_then(|r| r.draw(waveform_chunks_per_second)),
        scene.active_audio_recording.as_ref().map(|r| r.key),
        None,
    );
    #[cfg(target_arch = "wasm32")]
    let (live_recording, active_audio_recording_key, active_video_recording_key) = (
        None::<LiveRecordingDraw>,
        scene.recording_key.filter(|k| k.kind == TrackKind::Audio),
        scene.recording_key.filter(|k| k.kind == TrackKind::Video),
    );

    let mut track_control_draw = TrackControlDraw {
        animation_active: &mut scene.controls.animating,
        buttons: &mut scene.controls.buttons,
        touch: scene.pointer.touch,
        touch_pressed: scene
            .touch
            .button
            .filter(|tb| !tb.cancelled)
            .map(|tb| tb.button),
        active_audio_recording_key,
        active_video_recording_key,
    };
    let selected_items = selection_state::selected_items(&scene.selection);
    let selected_nested_items = selection_state::selected_nested_items(&scene.selection);
    let selected_tracks = selection_state::selected_track_addresses(&scene.selection, project);
    let selected_gap = selection_state::selected_gap(&scene.selection);
    let focused_transition = selection_state::focused_transition_address(&scene.selection, project);
    scene.waveform_demand.borrow_mut().clear();

    let waveform_animating = scene.scratch.frame(|scratch| {
        draw_timeline(TimelineInput {
            scratch,
            painter,
            project,
            layout: &layout,
            #[cfg(not(target_arch = "wasm32"))]
            waveforms: &scene.waveforms.values,
            #[cfg(target_arch = "wasm32")]
            waveforms: &scene.waveforms,
            waveform_demand: &scene.waveform_demand,
            #[cfg(not(target_arch = "wasm32"))]
            beats: &scene.beats.map,
            #[cfg(not(target_arch = "wasm32"))]
            beat_grid_enabled: scene.beat_grid_enabled,
            selected_items: &selected_items,
            selected_nested_items: &selected_nested_items,
            selected_tracks: &selected_tracks,
            selected_gap,
            track_control_draw: &mut track_control_draw,
            ruler_backdrop: scene.ruler_backdrop,
            drags: &mut scene.drags,
            drag_pointer: scene.pointer.position,
            snap_moves: scene.snap_enabled,
            focused_transition,
            import_preview: scene.import_preview.as_ref(),
            live_recording: live_recording.as_ref(),
            view: scene.view,
            virtual_tracks: &virtual_tracks,
            width,
            height: viewport.height,
            timeline_width: viewport.timeline_width,
            animation_seconds: scene.started_at.elapsed().as_secs_f64(),
            waveform_chunks_per_second,
        })
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let visible = scene.waveform_demand.borrow();
        scene
            .waveforms
            .request(&source_project, &visible, scene.wake.clone());
        scene.controls.animating |= waveform_animating && scene.waveforms.loading();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = waveform_animating;
}

impl Scene {
    pub(super) fn follow_playhead(&mut self) -> bool {
        let player = player_state::snapshot(&self.player);
        let requested = self.media_refresh.overlay.replace(false);
        let moved = self
            .last_playhead_position
            .replace(player.position)
            .is_some_and(|last| last != player.position);
        if player.playing || matches!(self.view.drag_mode, DragMode::Seek) || (requested && moved) {
            self.cancel_scrollbars();
            let previous = self.view.scroll_seconds;
            self.view.keep_time_visible(
                player.position,
                timeline_width(f64::from(self.viewport.width()), self.view),
            );
            return self.view.scroll_seconds != previous;
        }
        false
    }

    pub fn overlay_key(&self) -> [u64; 10] {
        let player = player_state::snapshot(&self.player);
        let pos_bits = self.pointer.position.map_or(u64::MAX, |p| {
            (u64::from(p.x.to_bits()) << 32) | u64::from(p.y.to_bits())
        });
        let cursor_bits = self.touch.software_cursor.as_ref().map_or(u64::MAX, |c| {
            (u64::from(c.position.x.to_bits()) << 32) | u64::from(c.position.y.to_bits())
        });
        let flags = u64::from(self.scroll.overscroll.is_some())
            | (u64::from(self.scroll.horizontal.animating()) << 1)
            | (u64::from(self.scroll.vertical.animating()) << 2)
            | (u64::from(matches!(self.ruler_backdrop, RulerBackdrop::ScrollShadow)) << 3);
        [
            player.revision,
            player.position.as_secs_f64().to_bits(),
            self.view.scroll_seconds.to_bits(),
            self.view.scroll_y.to_bits(),
            self.view.seconds_per_pixel.to_bits(),
            self.track_content_height.to_bits(),
            pos_bits,
            cursor_bits,
            flags ^ self.view.track_controls_progress.to_bits().rotate_left(13),
            {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    Arc::as_ptr(&self.performance.snapshot()) as usize as u64
                }
                #[cfg(target_arch = "wasm32")]
                {
                    0
                }
            },
        ]
    }

    pub fn draw_overlay(&mut self, canvas: &ika::gpu::canvas::Canvas, accent_color: Color) {
        use crate::drawing::{draw_collaborators, draw_playhead, draw_timeline_overscroll};
        let view = self.view;
        let width = f64::from(self.viewport.width());
        let player = player_state::snapshot(&self.player);
        let viewport = self.viewport_for(player, self.track_content_height);
        let TrackViewport {
            timeline_width,
            height,
            ..
        } = viewport;
        let timeline_x = view.timeline_x();
        if timeline_width <= 0.0 {
            return;
        }
        let painter = &TimelinePainter::new(canvas);
        let theme = crate::theme::current();
        #[cfg(not(target_arch = "wasm32"))]
        crate::drawing::draw_performance_ranges(
            painter,
            &self.performance.snapshot(),
            view,
            timeline_x,
            timeline_width,
            theme.view_fg,
        );
        if view.scroll_y > 0.0 && matches!(self.ruler_backdrop, RulerBackdrop::ScrollShadow) {
            ruler::draw_scroll_shadow(painter, width, theme.shade);
        }

        let playhead_x = time_to_x(player.position.as_secs_f64(), timeline_x, view);
        {
            let playhead_painter =
                painter.with_clip_rect(rect(timeline_x, 0.0, timeline_width, height));
            let collaborators = player_state::collaborators(&self.player);
            if !collaborators.is_empty() {
                let project = self.project.borrow();
                draw_collaborators(
                    &playhead_painter,
                    &project,
                    &collaborators,
                    &selection_state::selected_item_addresses(&self.selection, &project),
                    &selection_state::selected_track_addresses(&self.selection, &project),
                    view,
                    rect(
                        timeline_x,
                        RULER_HEIGHT,
                        timeline_width,
                        visible_track_height(height),
                    ),
                );
            }
            draw_playhead(
                &playhead_painter,
                playhead_x,
                frame_width(view, frame_step_seconds(&self.project.borrow())),
                height,
                accent_color,
            );
        }

        let overscroll = self.scroll.overscroll.and_then(|o| {
            let d =
                shrimply_components_nori::overshoot_distance(o.distance, o.started_at.elapsed());
            (d > shrimply_components_nori::OVERSHOOT_VISIBLE_DISTANCE).then_some((o.edge, d))
        });
        if overscroll.is_none() {
            self.scroll.overscroll = None;
        }
        let (horizontal, vertical) = self.scrollbars_for(viewport);
        let h_frame = self
            .scroll
            .horizontal
            .frame(Some(horizontal), self.pointer.position);
        let v_frame = self.scroll.vertical.frame(vertical, self.pointer.position);
        if let Some((edge, distance)) = overscroll {
            draw_timeline_overscroll(
                painter,
                timeline_x,
                timeline_width,
                height,
                edge,
                distance,
                theme.view_fg,
            );
        }
        for frame in [v_frame, h_frame] {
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
        if let Some(cursor) = &self.touch.software_cursor {
            cursor.cursor.draw(painter.canvas(), cursor.position);
        }
    }
}
