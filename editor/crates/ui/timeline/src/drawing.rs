use super::*;
use crate::rows::TrackLayout;
use nori_theme::Theme;
use nori_ui::{ScrollView, scroll_effect::Edge};

pub(crate) mod decoration;
mod items;
mod previews;
pub mod ruler;
mod tracks;

pub use crate::math::{item_rect, row_screen_y, row_y};
use decoration::{Icon, draw_collaborator_selection, draw_framed_rect, draw_icon};
pub(crate) use decoration::{draw_label, draw_playhead};
pub(crate) use items::{audio_colors, video_item_icon};
use previews::*;
pub(crate) use previews::{MovePreview, draw_status_frame};
use tracks::{TrackDrawInput, draw_tracks};

pub(crate) struct TimelineInput<'a, 'b> {
    pub scratch: nori_ui::frame::FrameScratch<'a>,
    pub painter: &'a Painter<'a>,
    pub project: &'a Project,
    pub layout: &'a TrackLayout,
    pub waveforms: &'a WaveformMap,
    pub waveform_demand: &'a std::cell::RefCell<hashbrown::HashSet<uuid::Uuid>>,
    pub performance: &'a playback_performance::Snapshot,
    pub beats: &'a BeatMap,
    pub tools: ToolState,
    pub selected_items: &'a [ItemKey],
    pub selected_tracks: &'a [crate::project::TrackAddress],
    pub selected_gap: Option<TrackGap>,
    pub theme: &'a nori_ui::ResolvedTheme,
    pub track_control_draw: &'a mut TrackControlDraw<'b>,
    pub(crate) drags: &'a mut crate::scene::ActiveDrags,
    pub drag_pointer: Option<Vec2>,
    pub focused_transition: Option<(crate::project::ItemAddress, TransitionSide)>,
    pub import_preview: Option<&'a scene::ImportDrag>,
    pub live_recording: Option<&'a LiveRecordingDraw>,
    pub view: TimelineViewState,
    pub width: f64,
    pub height: f64,
    pub timeline_width: f64,
    pub track_bounds: Rect,
    pub waveform_chunks_per_second: u32,
}

pub(crate) fn draw_timeline(input: TimelineInput<'_, '_>) -> bool {
    let painter = input.painter;
    let project = input.project;
    let view = input.view;
    let timeline_x = view.timeline_x();
    let content_height = input.height.max(0.0);
    let theme = input.theme.colors;
    let glass = input.theme.header_style().glass_actions;
    let underlap = glass && input.theme.glass_style().is_some();
    let track_top = if underlap { 0. } else { RULER_HEIGHT };
    let layout = input.layout;
    let viewport = rect(0., 0., input.width, content_height);
    painter.rect_filled(viewport, 0., theme.view_bg);
    if !glass {
        painter.rect_filled(
            rect(0., RULER_HEIGHT, input.width, 1.),
            0.,
            theme.sidebar_border,
        );
    }

    let timeline_empty = project.caption_tracks.iter().all(|t| t.items.is_empty())
        && project.video_tracks.iter().all(|t| t.items.is_empty())
        && project.audio_tracks.iter().all(|t| t.items.is_empty());
    let ruler = ruler::Ruler::new(
        view,
        project,
        timeline_x,
        input.timeline_width,
        content_height,
        timeline_empty,
        &theme,
    );
    ruler.draw_grid(painter);
    let waveform_animating = {
        let rows = visible_row_range(view, track_top..content_height);
        let (track_view, left, width) =
            crate::math::track_paint_view(view, input.timeline_width, underlap);
        let track_painter =
            painter.with_clip_rect(rect(left, track_top, width, content_height - track_top));
        let batch = std::cell::RefCell::new(WaveformBatch::default());
        let draw = TimelineDraw {
            cue: input.drags.cue.as_ref().map(cues::Drag::preview),
            scratch: input.scratch,
            batch: &batch,
            painter: &track_painter,
            project,
            layout,
            waveforms: input.waveforms,
            waveform_demand: Some(input.waveform_demand),
            performance: input.performance,
            timeline_x,
            timeline_width: input.timeline_width,
            waveform_chunks_per_second: input.waveform_chunks_per_second,
            view,
            track_bounds: input.track_bounds,
            spinner_style: input.theme.spinner_style(),
            theme,
        };
        let drags = input.drags;
        let dragged_group = drags.active_group(view.drag_moved);
        // Expand only the track paint pass. Interaction, labels and drag overlays
        // retain the original timeline origin and scroll range.
        draw_tracks(
            &TimelineDraw {
                view: track_view,
                timeline_x: left,
                timeline_width: width,
                ..draw
            },
            TrackDrawInput {
                selected_items: input.selected_items,
                selected_tracks: input.selected_tracks,
                dragged_group,
                resize_drag: drags.resize_drag.as_ref(),
                transition: &drags.transition,
                focused_transition: input.focused_transition.as_ref(),
                live_recording: input.live_recording,
                visible_times: crate::math::visible_item_times(track_view, width),
            },
            rows,
        );
        if let Some(gap) = input.selected_gap {
            draw_selected_gap(&draw, gap);
        }
        if input.tools.beat_grid {
            beat_grid::draw(&draw, input.beats, content_height);
        }
        if let Some(selection) = view.selection {
            draw_selection(
                draw.painter,
                draw.view,
                selection,
                draw.timeline_width,
                content_height,
                draw.theme.accent_bg,
            );
        }
        if !layout.virtual_tracks.is_empty() {
            draw_virtual_track_ghosts(&draw, content_height);
        }
        let dragged_group = drags.dragged_group.as_ref().filter(|_| view.drag_moved);
        if let Some(group) = dragged_group {
            drags.move_preview.update_pointer(input.drag_pointer);
            draw_dragged_group(&draw, group, &mut drags.move_preview);
        } else if let Some(preview) = input.import_preview {
            draw_import_preview(&draw, preview, &mut drags.move_preview);
        }
        if let Some(resize) = drags.resize_drag.as_ref() {
            draw_resize_drag(&draw, resize);
        }
        if input.tools.cursor == CursorTool::Cut
            && let Some(cut) = drags.cut_preview.as_ref()
        {
            draw_cut_preview(&draw, cut);
        }
        batch.borrow().animating
    };

    track_controls::draw_track_label_pane(
        painter,
        project,
        layout,
        input.selected_tracks,
        input.track_control_draw,
        view,
        track_top..content_height,
        input.theme,
    );

    if glass {
        ScrollView::paint_pinned_edge(
            painter,
            input.theme,
            rect(0., 0., input.width, RULER_HEIGHT.min(content_height)),
            Edge::Top,
            theme.view_bg,
            view.scroll_y as f32,
        );
    } else if timeline_x > 0. {
        painter.rect_filled(
            rect(timeline_x - 1., 0., 1., content_height),
            0.,
            theme.sidebar_border,
        );
        painter.rect_filled(
            rect(0., RULER_HEIGHT, timeline_x, 1.),
            0.,
            theme.sidebar_border,
        );
    }
    ruler.draw_labels(&painter.with_clip_rect(rect(
        timeline_x,
        0.0,
        input.timeline_width,
        RULER_HEIGHT,
    )));
    waveform_animating
}

pub(crate) fn draw_performance_ranges(
    painter: &Painter,
    snapshot: &playback_performance::Snapshot,
    view: TimelineViewState,
    timeline_x: f64,
    timeline_width: f64,
    view_fg: Color,
) {
    let painter = painter.with_clip_rect(rect(timeline_x, 0.0, timeline_width, RULER_HEIGHT));
    let y = RULER_HEIGHT - PERFORMANCE_MARKER_HEIGHT;
    let draw_coalesced = |spans: &mut dyn Iterator<Item = (Time, Time)>, color| {
        let mut active: Option<(f64, f64)> = None;
        for (start, end) in spans {
            let left = time_to_x(start.as_secs_f64(), timeline_x, view);
            let right = time_to_x(end.as_secs_f64(), timeline_x, view);
            if right <= left {
                continue;
            }
            let end_x = left + (right - left).max(1.0);
            match active {
                Some((cur_left, cur_right)) if left <= cur_right + 0.5 => {
                    active = Some((cur_left, cur_right.max(end_x)));
                }
                Some((cur_left, cur_right)) => {
                    painter.rect_filled(
                        rect(cur_left, y, cur_right - cur_left, PERFORMANCE_MARKER_HEIGHT),
                        0.,
                        color,
                    );
                    active = Some((left, end_x));
                }
                None => active = Some((left, end_x)),
            }
        }
        if let Some((cur_left, cur_right)) = active {
            painter.rect_filled(
                rect(cur_left, y, cur_right - cur_left, PERFORMANCE_MARKER_HEIGHT),
                0.,
                color,
            );
        }
    };
    let visual = view_fg.alpha_multiply(PERFORMANCE_VISUAL_ALPHA);
    let mut visual_iter =
        crate::math::visible_markers(&snapshot.visual_ranges, view, timeline_width, |r| {
            (r.start, r.end)
        })
        .iter()
        .map(|r| (r.start, r.end));
    draw_coalesced(&mut visual_iter, visual);
    let ranges =
        crate::math::visible_markers(&snapshot.performance_ranges, view, timeline_width, |r| {
            (r.start, r.end)
        });
    for (level, color) in [
        (playback_performance::PerformanceLevel::Fast, Color::GREEN3),
        (playback_performance::PerformanceLevel::Low, Color::YELLOW3),
        (playback_performance::PerformanceLevel::Slow, Color::RED3),
    ] {
        let mut level_iter = ranges
            .iter()
            .filter(|r| r.level == level)
            .map(|r| (r.start, r.end));
        draw_coalesced(&mut level_iter, color);
    }
}

fn draw_selected_gap(draw: &TimelineDraw<'_>, gap: TrackGap) {
    let Some(row) = draw
        .layout
        .row_for_track(gap.track.kind, gap.track.track_index)
    else {
        return;
    };
    let left = time_to_x(gap.start.as_secs_f64(), draw.timeline_x, draw.view).max(draw.timeline_x);
    let right = time_to_x(gap.end.as_secs_f64(), draw.timeline_x, draw.view)
        .min(draw.timeline_x + draw.timeline_width);
    if right <= left {
        return;
    }
    let color = crate::rows::color(gap.track.kind);
    draw_framed_rect(
        draw.painter,
        rect(
            left,
            row_screen_y(row, draw.view),
            right - left,
            draw.view.track_height - 1.0,
        ),
        0.,
        color.alpha_multiply(0.18),
        Stroke::new(2.0, color.alpha_multiply(0.9)),
    );
}

pub(crate) fn draw_timeline_overscroll(
    painter: &Painter,
    timeline_x: f64,
    timeline_width: f64,
    content_height: f64,
    edge: TimelineOverscrollEdge,
    distance: f64,
    view_fg: Color,
) {
    if timeline_width <= 0.0 || content_height <= RULER_HEIGHT {
        return;
    }
    shrimply_nori_components::draw_overshoot(
        painter.canvas(),
        rect(
            timeline_x,
            RULER_HEIGHT,
            timeline_width,
            content_height - RULER_HEIGHT,
        ),
        edge,
        distance,
        view_fg,
    );
}

pub(crate) fn draw_selection(
    painter: &Painter,
    view: TimelineViewState,
    selection: TimelineSelection,
    width: f64,
    height: f64,
    accent: Color,
) {
    let tx = view.timeline_x();
    let x1 = time_to_x(selection.start.as_secs_f64(), tx, view);
    let x2 = time_to_x(selection.end.as_secs_f64(), tx, view);
    let left = x1.min(x2).max(tx);
    let right = x1.max(x2).min(tx + width);
    let top = (selection.start_y.min(selection.end_y) - view.scroll_y).clamp(RULER_HEIGHT, height);
    let bottom =
        (selection.start_y.max(selection.end_y) - view.scroll_y).clamp(RULER_HEIGHT, height);
    if right <= left || bottom <= top {
        return;
    }
    shrimply_nori_components::theme::draw_selection_rect(
        painter,
        rect(left, top, right - left, bottom - top),
        accent,
    );
}

pub(crate) fn clip_bounds(
    project: &Project,
    layout: &TrackLayout,
    view: TimelineViewState,
    address: &project::ItemAddress,
) -> Option<Rect> {
    let row = layout.row_for_address(&address.track())?;
    let (start, end) = project.timeline_item_times(address)?;
    let (left, width) = item_rect(start, end, view.timeline_x(), view);
    Some(rect(
        left,
        row_screen_y(row, view),
        width,
        view.track_height - 1.0,
    ))
}

pub(crate) fn draw_collaborators(
    painter: &Painter,
    project: &Project,
    collaborators: &[shrimply_playback::Collaborator],
    layout: &TrackLayout,
    selection: &selection_state::SharedSelectionState,
    view: TimelineViewState,
    track_clip: Rect,
) {
    const TRACK_SELECTION_ALPHA: f32 = 0.14;
    const CLIP_SELECTION_ALPHA: f32 = 0.32;
    const COLORS: [Color; 6] = [
        Color::ACCENT_TEAL_STANDALONE_DARK,
        Color::ORANGE2,
        Color::PURPLE1,
        Color::GREEN2,
        Color::ACCENT_PINK_STANDALONE_DARK,
        Color::BLUE1,
    ];
    let origin = view.timeline_x();
    let right = f64::from(track_clip.max.x);
    let local_items = selection_state::selected_item_addresses(selection, project);
    let local_tracks = selection_state::selected_track_addresses(selection, project);
    for peer in collaborators {
        let color = COLORS[(peer.id % COLORS.len() as u128) as usize];
        if !peer.selected_tracks.is_empty() || !peer.selected.is_empty() {
            let tracks = painter.with_clip_rect(track_clip);
            for selected in &peer.selected_tracks {
                if let Some(row) = layout.row_for_address(selected) {
                    draw_collaborator_selection(
                        &tracks,
                        rect(
                            origin,
                            row_screen_y(row, view),
                            right - origin,
                            view.track_height - 1.0,
                        ),
                        color,
                        TRACK_SELECTION_ALPHA,
                        local_tracks.contains(selected),
                    );
                }
            }
            for selected in &peer.selected {
                if let Some(bounds) = clip_bounds(project, layout, view, selected) {
                    draw_collaborator_selection(
                        &tracks,
                        bounds,
                        color,
                        CLIP_SELECTION_ALPHA,
                        local_items.contains(selected),
                    );
                }
            }
        }
        let x = time_to_x(peer.position.as_secs_f64(), origin, view);
        if x < origin || x > right {
            continue;
        }
        painter.rect_filled(rect(x, 0.0, 1.0, f64::from(track_clip.max.y)), 0., color);
        let in_sequence = project
            .sequence_id_for_scope(&peer.scope)
            .flatten()
            .is_some();
        let label_width = if in_sequence { 180.0_f64 } else { 110.0 }.min(right - origin);
        let label = rect(x.min(right - label_width), 2.0, label_width, 17.0);
        painter.rect_filled(label, 2., color);
        let mut name_bounds = label;
        const PLAY_ICON_SIZE: f32 = 10.0;
        const PLAY_ICON_PADDING: f32 = 4.0;
        if peer.playing && label.width() >= PLAY_ICON_SIZE + 2.0 * PLAY_ICON_PADDING {
            let icon = Rect::from_min_size(
                vec2(
                    label.min.x + PLAY_ICON_PADDING,
                    label.center().y - PLAY_ICON_SIZE * 0.5,
                ),
                vec2(PLAY_ICON_SIZE, PLAY_ICON_SIZE),
            );
            draw_icon(
                painter,
                icon,
                Icon("media-playback-start-symbolic"),
                Color::BLACK,
            );
            name_bounds.min.x = icon.max.x;
        }
        let name = if in_sequence {
            format!("{} · {}", peer.name, shrimply_i18n::text("Sequence")).into()
        } else {
            std::borrow::Cow::Borrowed(peer.name.as_str())
        };
        draw_label(painter, name_bounds, &name, Color::BLACK);
    }
}
