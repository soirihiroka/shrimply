use super::*;
use crate::drawing::{TimelineInput, draw_timeline};
use crate::rows::TrackLayout;
use crate::timeline_operation::SequenceTimeline;

pub(super) fn draw(scene: &mut Scene, painter: &Painter, theme: &nori_ui::ResolvedTheme) {
    scene.source_events.take();
    if !scene.in_roll() {
        #[cfg(not(target_arch = "wasm32"))]
        if scene
            .import_preview
            .as_ref()
            .is_none_or(|drag| drag.point.is_none())
        {
            scene.import_preview = scene.external.imports.preview(&scene.project.borrow());
        }
        let virtual_tracks = scene.virtual_tracks();
        if scene
            .track_layout
            .as_ref()
            .is_none_or(|layout| layout.virtual_tracks.as_ref() != virtual_tracks)
        {
            scene.track_layout = Some(TrackLayout::build(&scene.project.borrow(), virtual_tracks));
            // Row numbers from the previous layout can now refer to different tracks.
            scene.drags.move_preview.ghosts.clear();
        }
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
    if !scene.in_roll()
        && let Some(time) = scene.initial_center.take()
    {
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

    if scene.draw_roll(painter, theme, false) {
        return;
    }

    let width = f64::from(scene.viewport.width());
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
        })
        .or_else(|| {
            let resize = scene.drags.resize_drag.as_ref()?;
            (resize.ripple && resize.valid).then(|| {
                let mut preview = source_project.clone();
                if crate::items::apply_resize_drag(&mut preview, resize.clone()).is_some() {
                    preview.normalize_clip_transitions();
                    Some(preview)
                } else {
                    None
                }
            })?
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
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        scene
            .screen_recording
            .as_ref()
            .and_then(|r| selection_state::track_key(project, &r.track)),
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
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
    let selected_tracks = selection_state::selected_track_addresses(&scene.selection, project);
    let selected_gap = selection_state::selected_gap(&scene.selection);
    let focused_transition = selection_state::focused_transition_address(&scene.selection, project);
    scene.waveform_demand.borrow_mut().clear();

    let performance = scene.performance.snapshot();
    scene
        .performance
        .mark_clip_cache_drawn(&performance.clip_cache);
    let track_bounds = viewport.track_bounds(view);
    let waveform_animating =
        effects.stretch_layer(painter.canvas(), track_bounds, scene.scroll.stretch, || {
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
                    performance: &performance,
                    beats: &scene.beats.map,
                    tools: scene.app_settings.tools.get(),
                    selected_items: &selected_items,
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
                    track_bounds,
                    waveform_chunks_per_second,
                })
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
    {
        scene.controls.animating |=
            waveform_animating && !scene.waveform_demand.borrow().is_empty();
    }
}

impl Scene {
    pub(super) fn follow_playhead(&mut self) -> bool {
        let player = playback_state::snapshot(&self.player);
        let requested = self.media_refresh.overlay.replace(false);
        let moved = self
            .last_playhead_position
            .replace(player.position)
            .is_some_and(|last| last != player.position);
        let roll_start = self
            .roll_item(&self.project.borrow())
            .map(|(item, _, _)| item.start);
        let position = player
            .position
            .saturating_sub(roll_start.unwrap_or_default());
        let (follow_mode, selection_follows) = self.app_settings.snapshot.with(|p| {
            (
                p.timeline_playhead_follow,
                p.timeline_selection_follows_playhead,
            )
        });
        let selection_changed = if selection_follows
            && roll_start.is_none()
            && (moved || requested)
            && !player.playing
            && matches!(self.view.drag_mode, DragMode::None | DragMode::Seek)
        {
            self.sync_selection_to_playhead(player.position)
        } else {
            false
        };
        let seeking = matches!(self.view.drag_mode, DragMode::Seek);
        let should_scroll = match follow_mode {
            app_settings::PlayheadFollowMode::Off => seeking,
            _ => player.playing || seeking || (requested && moved),
        };
        let mut scrolled = false;
        if should_scroll {
            self.cancel_scrollbars();
            let previous = self.view.scroll_seconds;
            let width = timeline_width(f64::from(self.viewport.width()), self.view);
            match follow_mode {
                app_settings::PlayheadFollowMode::Page if !seeking => {
                    self.view.page_time_visible(position, width);
                }
                app_settings::PlayheadFollowMode::Center if !seeking => {
                    self.view.center_time(position, width);
                }
                _ => self.view.keep_time_visible(position, width),
            }
            let max_scroll = crate::math::max_horizontal_scroll_seconds(
                self.track_viewport().duration_seconds,
                width,
                self.view.seconds_per_pixel,
            );
            self.view.scroll_seconds = self.view.scroll_seconds.clamp(0.0, max_scroll);
            scrolled = self.view.scroll_seconds != previous;
        }
        scrolled || selection_changed
    }

    fn sync_selection_to_playhead(&self, position: Time) -> bool {
        let project = self.project.borrow();
        let scope = SequenceTimeline::root();
        let hit = project
            .video_tracks
            .iter()
            .rev()
            .filter(|t| t.enabled)
            .find_map(|t| {
                t.items
                    .iter()
                    .find(|i| i.start <= position && position < i.end)
                    .map(|i| project::ItemAddress::Video {
                        sequence_path: Vec::new(),
                        track_id: t.id,
                        item_id: i.id,
                    })
            })
            .or_else(|| {
                project
                    .audio_tracks
                    .iter()
                    .filter(|t| t.enabled)
                    .find_map(|t| {
                        t.items
                            .iter()
                            .find(|i| i.start <= position && position < i.end)
                            .map(|i| project::ItemAddress::Audio {
                                sequence_path: Vec::new(),
                                track_id: t.id,
                                item_id: i.id,
                            })
                    })
            });
        let next = match hit {
            Some(address) => items::expand_grouped_item_addresses(
                &scope,
                &project,
                std::slice::from_ref(&address),
            ),
            None => Vec::new(),
        };
        let current = selection_state::selected_item_addresses(&self.selection, &project);
        if current != next {
            let focus = next.first().cloned();
            selection_state::set_selected_item_addresses(&self.selection, &project, next, focus);
            true
        } else {
            false
        }
    }

    pub fn draw_overlay(
        &mut self,
        painter: &Painter,
        resolved: &nori_ui::ResolvedTheme,
        drop_clip: Option<&project::ItemAddress>,
    ) {
        if self.draw_roll(painter, resolved, true) {
            self.draw_navigation(painter, resolved, self.track_viewport());
            return;
        }
        use crate::drawing::{draw_collaborators, draw_playhead};
        let view = self.presented_view();
        let width = f64::from(self.viewport.width());
        let player = playback_state::snapshot(&self.player);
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
        let performance = self.performance.snapshot();
        if self.performance.clip_cache_changed(&performance) {
            self.media_refresh.redraw.set(true);
            self.controls.animating = true;
            if let Some(wake) = &self.wake {
                wake();
            }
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
                    &performance,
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
                    let collaborators = playback_state::collaborators(&self.player);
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
        self.draw_navigation(painter, resolved, viewport);
    }

    fn draw_navigation(
        &mut self,
        painter: &Painter,
        resolved: &nori_ui::ResolvedTheme,
        viewport: TrackViewport,
    ) {
        let canvas = painter.canvas();
        let overscroll = TimelineOverscroll::sample(&mut self.scroll.overscroll);
        let (horizontal, vertical) = self.scrollbars_for(viewport);
        let h_frame = self
            .scroll
            .horizontal
            .frame(Some(horizontal), self.pointer.position);
        let v_frame = self.scroll.vertical.frame(vertical, self.pointer.position);
        if let Some((edge, distance)) = overscroll {
            crate::drawing::draw_timeline_overscroll(
                painter,
                self.view.timeline_x(),
                viewport.timeline_width,
                viewport.height,
                edge,
                distance,
                resolved.colors.view_fg,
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
