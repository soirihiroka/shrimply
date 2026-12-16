use super::*;
use crate::drawing::{TimelineInput, draw_timeline};
use crate::rows::TrackLayout;
use crate::timeline_operation::SequenceTimeline;

pub(super) fn draw(scene: &mut Scene, painter: &Painter, theme: &nori_ui::ResolvedTheme) {
    scene.source_events.take();
    let width = f64::from(scene.viewport.width());
    let virtual_tracks = scene.virtual_tracks();
    if scene
        .track_layout
        .as_ref()
        .is_none_or(|layout| layout.virtual_tracks.as_ref() != virtual_tracks)
    {
        scene.track_layout = Some(TrackLayout::build(&scene.project.borrow(), virtual_tracks));
    }
    let viewport = scene.track_viewport();
    if viewport.timeline_width <= 0.0 {
        scene.media_refresh.overlay.set(false);
        scene.scroll = Default::default();
        painter.rect_filled(scene.viewport, 0., theme.colors.view_bg);
        return;
    }

    let frame_step_seconds = frame_step_seconds(&scene.project.borrow());
    let min_spp = min_seconds_per_pixel(frame_step_seconds);
    scene
        .view
        .initialize(viewport.duration_seconds, viewport.timeline_width, min_spp);
    if let Some(time) = scene.initial_center.take() {
        scene.view.center_time(time, viewport.timeline_width);
    }

    for (bar, value) in [
        (&mut scene.scroll.horizontal, &mut scene.view.scroll_seconds),
        (&mut scene.scroll.vertical, &mut scene.view.scroll_y),
    ] {
        scene.controls.animating |= bar.apply_scroll(|v| *value = v);
    }

    viewport.clamp(&mut scene.view, min_spp);
    scene.follow_playhead();
    scene.controls.animating |= scene.scroll.advance(nori_ui::Theme::scroll_behavior(theme));
    let view = scene.presented_view();
    let effects = nori_ui::ScrollView::new(scene.viewport);

    let source_project = scene.project.borrow();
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
    let layout = scene
        .track_layout
        .as_ref()
        .expect("timeline layout prepared");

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

    let waveform_animating = effects.stretch_layer(
        painter.canvas(),
        viewport.track_bounds(view),
        scene.scroll.stretch,
        || {
            scene.scratch.frame(|scratch| {
                draw_timeline(TimelineInput {
                    scratch,
                    painter,
                    project,
                    layout,
                    #[cfg(not(target_arch = "wasm32"))]
                    waveforms: &scene.waveforms.values,
                    #[cfg(target_arch = "wasm32")]
                    waveforms: &scene.waveforms,
                    waveform_demand: &scene.waveform_demand,
                    beats: &scene.beats.map,
                    tools: scene.preferences.tools.get(),
                    selected_items: &selected_items,
                    selected_nested_items: &selected_nested_items,
                    selected_tracks: &selected_tracks,
                    selected_gap,
                    track_control_draw: &mut track_control_draw,
                    theme,
                    drags: &mut scene.drags,
                    drag_pointer: scene.pointer.position,
                    focused_transition,
                    import_preview: scene.import_preview.as_ref(),
                    live_recording: live_recording.as_ref(),
                    view,
                    width,
                    height: viewport.height,
                    timeline_width: viewport.timeline_width,
                    animation_seconds: scene.started_at.elapsed().as_secs_f64(),
                    waveform_chunks_per_second,
                })
            })
        },
    );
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

    pub fn draw_overlay(
        &mut self,
        painter: &Painter,
        resolved: &nori_ui::ResolvedTheme,
        drop_clip: Option<&project::ItemAddress>,
    ) {
        use crate::drawing::{draw_collaborators, draw_playhead, draw_timeline_overscroll};
        let view = self.presented_view();
        let width = f64::from(self.viewport.width());
        let player = player_state::snapshot(&self.player);
        let Some(layout) = &self.track_layout else {
            return;
        };
        let viewport = self.viewport_for(player, layout.entries.len());
        let TrackViewport {
            timeline_width,
            height,
            ..
        } = viewport;
        let timeline_x = view.timeline_x();
        if timeline_width <= 0.0 {
            return;
        }
        let canvas = painter.canvas();
        let theme = resolved.colors;
        let track_clip = viewport.track_bounds(view);
        nori_ui::ScrollView::new(self.viewport).stretch_layer(
            canvas,
            track_clip,
            self.scroll.stretch,
            || {
                crate::drawing::draw_performance_ranges(
                    painter,
                    &self.performance.snapshot(),
                    view,
                    timeline_x,
                    timeline_width,
                    theme.view_fg,
                );
                if view.scroll_y > 0.0 && resolved.style != nori_ui::Style::LiquidGlass {
                    ruler::draw_scroll_shadow(painter, width, theme.shade);
                }

                let playhead_x = time_to_x(player.position.as_secs_f64(), timeline_x, view);
                {
                    let playhead_painter =
                        painter.with_clip_rect(rect(timeline_x, 0.0, timeline_width, height));
                    if let Some(address) = drop_clip
                        && let Some(bounds) = crate::drawing::clip_bounds(
                            &self.project.borrow(),
                            layout,
                            view,
                            address,
                        )
                    {
                        crate::drawing::decoration::draw_item_border(
                            &playhead_painter.with_clip_rect(track_clip),
                            bounds,
                            theme.accent_bg,
                        );
                    }
                    let collaborators = player_state::collaborators(&self.player);
                    if !collaborators.is_empty() {
                        let project = self.project.borrow();
                        draw_collaborators(
                            &playhead_painter,
                            &project,
                            &collaborators,
                            layout,
                            &self.selection,
                            view,
                            track_clip,
                        );
                    }
                    draw_playhead(
                        &playhead_painter,
                        playhead_x,
                        frame_width(view, frame_step_seconds(&self.project.borrow())),
                        height,
                        theme.accent_bg,
                    );
                }
            },
        );
        let overscroll = TimelineOverscroll::sample(&mut self.scroll.overscroll);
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
            frame.paint(canvas, resolved);
        }
        if let Some(cursor) = &self.touch.software_cursor {
            cursor.cursor.draw(painter.canvas(), cursor.position);
        }
    }
}
