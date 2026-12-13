use super::*;
use crate::rows::TrackLayout;
use ika::draw::Corners;
use nori::surface::Background;

pub(crate) mod decoration;
mod folded;
mod items;
mod previews;
pub mod ruler;
mod tracks;

pub use crate::math::{item_rect, row_screen_y, row_y};
use decoration::{Icon, draw_collaborator_selection, draw_icon};
pub(crate) use decoration::{draw_label, draw_playhead};
use previews::*;
pub(crate) use previews::{MovePreview, active_virtual_tracks};
use tracks::{TrackDrawInput, draw_tracks};

pub struct TimelineInput<'a, 'b> {
    pub scratch: nori_ui::frame::FrameScratch<'a>,
    pub painter: &'a TimelinePainter<'a>,
    pub project: &'a Project,
    pub waveforms: &'a WaveformMap,
    pub waveform_demand: &'a std::cell::RefCell<hashbrown::HashSet<uuid::Uuid>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub beats: &'a BeatMap,
    #[cfg(not(target_arch = "wasm32"))]
    pub beat_grid_enabled: bool,
    pub selected_items: &'a [ItemKey],
    pub selected_nested_items: &'a [crate::project::ItemAddress],
    pub selected_tracks: &'a [crate::project::TrackAddress],
    pub selected_gap: Option<TrackGap>,
    pub ruler_backdrop: crate::scene::RulerBackdrop,
    pub track_control_draw: &'a mut TrackControlDraw<'b>,
    pub dragged_group: Option<&'a DraggedGroup>,
    pub folded_drag: Option<&'a folded_sequence::FoldedDrag>,
    pub(crate) move_preview: &'a mut MovePreview,
    pub drag_pointer: Option<Vec2>,
    pub snap_moves: bool,
    pub resize_drag: Option<&'a ResizeDrag>,
    pub transition_drag: Option<&'a TransitionDrag>,
    pub clip_transition_drag: Option<&'a ClipTransitionDrag>,
    pub focused_transition: Option<(crate::project::ItemAddress, TransitionSide)>,
    pub import_preview: Option<&'a TimelineImportPreview>,
    #[cfg(not(target_arch = "wasm32"))]
    pub text_drop_preview: Option<&'a external_content::TextPreview>,
    pub cut_preview: Option<&'a TimelineCut>,
    pub live_recording: Option<&'a LiveRecordingDraw>,
    pub live_video_recording: Option<LiveVideoRecordingDraw>,
    pub view: TimelineViewState,
    pub virtual_tracks: &'a [(TrackKind, usize)],
    pub width: f64,
    pub height: f64,
    pub timeline_width: f64,
    pub animation_seconds: f64,
    pub waveform_chunks_per_second: u32,
}

pub(crate) fn draw_timeline(input: TimelineInput<'_, '_>) -> bool {
    let painter = input.painter;
    let project = input.project;
    let view = input.view;
    let timeline_x = timeline_x(view);
    let content_height = input.height.max(0.0);
    let theme = crate::theme::current();
    let blur_ruler = matches!(
        input.ruler_backdrop,
        crate::scene::RulerBackdrop::GaussianBlur
    ) && view.scroll_y > 0.0;
    let track_top = if blur_ruler { 0.0 } else { RULER_HEIGHT };
    let layout = TrackLayout::build(project, input.virtual_tracks);

    Background::Fill(theme.view_bg).draw(
        painter.canvas(),
        rect(0.0, 0.0, input.width, input.height),
        Corners::Round(0.0),
    );
    painter.rect_filled(
        rect(0.0, RULER_HEIGHT, input.width, 1.0),
        0,
        theme.sidebar_border,
    );

    let timeline_empty = project.caption_tracks.iter().all(|t| t.items.is_empty())
        && project.video_tracks.iter().all(|t| t.items.is_empty())
        && project.audio_tracks.iter().all(|t| t.items.is_empty());
    let ruler = ruler::Ruler::new(ruler::RulerDraw {
        scale: ruler_scale(view),
        timeline_x,
        timeline_width: input.timeline_width,
        content_height,
        frame_step_seconds: project.frame_step(),
        frame_rate: project.fps,
        hide_zero_label: timeline_empty,
        style: ruler::RulerStyle {
            height: RULER_HEIGHT,
            frame_tick_min_width: FRAME_TICK_MIN_WIDTH,
            grid_color: theme.sidebar_shade,
            label_color: theme.view_fg.alpha_multiply(RULER_LABEL_ALPHA),
        },
    });
    ruler.draw_grid(painter);
    track_controls::draw_track_label_pane(
        painter,
        project,
        &layout,
        input.virtual_tracks,
        input.selected_tracks,
        input.track_control_draw,
        view,
        track_top..content_height,
    );

    let waveform_animating = {
        let rows = visible_row_range(view, track_top..content_height);
        let track_painter = painter.with_clip_rect(rect(
            timeline_x,
            track_top,
            input.timeline_width,
            content_height - track_top,
        ));
        let batch = std::cell::RefCell::new(WaveformBatch::default());
        let draw = TimelineDraw {
            scratch: input.scratch,
            batch: &batch,
            painter: &track_painter,
            waveforms: input.waveforms,
            waveform_demand: Some(input.waveform_demand),
            timeline_x,
            timeline_width: input.timeline_width,
            waveform_chunks_per_second: input.waveform_chunks_per_second,
            view,
            animation_seconds: input.animation_seconds,
        };
        draw_tracks(
            &draw,
            TrackDrawInput {
                project,
                layout: &layout,
                selected_items: input.selected_items,
                selected_nested_items: input.selected_nested_items,
                move_preview: input.move_preview,
                folded_drag: input.folded_drag,
                selected_tracks: input.selected_tracks,
                dragged_group: input.dragged_group,
                resize_drag: input.resize_drag,
                transition_drag: input.transition_drag,
                clip_transition_drag: input.clip_transition_drag,
                focused_transition: input.focused_transition.as_ref(),
                live_recording: input.live_recording,
                live_video_recording: input.live_video_recording,
                visible_times: crate::math::visible_item_times(view, input.timeline_width),
            },
            rows,
        );
        if let Some(gap) = input.selected_gap {
            draw_selected_gap(
                &track_painter,
                &layout,
                gap,
                timeline_x,
                input.timeline_width,
                view,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        if input.beat_grid_enabled {
            beat_grid::draw(
                &track_painter,
                project,
                &layout,
                input.beats,
                view,
                input.timeline_width,
                content_height,
            );
        }
        if let Some(selection) = view.selection {
            draw_selection(
                &track_painter,
                selection,
                timeline_x,
                input.timeline_width,
                content_height,
                view,
            );
        }
        if let Some(preview) = input.import_preview {
            draw_import_preview(&draw, &layout, preview, input.virtual_tracks);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(preview) = input.text_drop_preview {
            draw_text_drop_preview(&draw, &layout, preview);
        }
        if !input.virtual_tracks.is_empty() {
            draw_virtual_track_ghosts(
                &track_painter,
                &layout,
                timeline_x,
                input.timeline_width,
                content_height,
                view,
            );
        }
        if input.dragged_group.is_some()
            || input
                .folded_drag
                .is_some_and(|d| d.kind == folded_sequence::FoldedDragKind::Move)
        {
            input.move_preview.update_pointer(input.drag_pointer);
        }
        if let Some(group) = input.dragged_group {
            draw_dragged_group(
                &draw,
                project,
                &layout,
                group,
                input.virtual_tracks,
                input.move_preview,
                input.snap_moves,
            );
        }
        if let Some(drag) = input
            .folded_drag
            .filter(|d| d.kind == folded_sequence::FoldedDragKind::Move)
        {
            draw_dragged_folded_items(
                &draw,
                project,
                &layout,
                drag,
                input.move_preview,
                input.snap_moves,
            );
        }
        if let Some(resize) = input.resize_drag {
            draw_resize_drag(&draw, project, &layout, input.virtual_tracks, resize);
        }
        if let Some(cut) = input.cut_preview {
            draw_cut_preview(
                &track_painter,
                &layout,
                view,
                cut,
                timeline_x,
                input.timeline_width,
            );
        }
        batch.borrow().animating
    };

    if blur_ruler {
        const BLUR_SIGMA: f32 = 9.0;
        const TINT_ALPHA: f32 = 0.82;
        let scrolled = (view.scroll_y / f64::from(BLUR_SIGMA)).min(1.0) as f32;
        Background::Gaussian {
            tint: theme
                .view_bg
                .alpha_multiply(1.0 - (1.0 - TINT_ALPHA) * scrolled),
            sigma: BLUR_SIGMA,
        }
        .draw(
            painter.canvas(),
            rect(0.0, 0.0, input.width, RULER_HEIGHT.min(content_height)),
            Corners::Round(0.0),
        );
    }
    if timeline_x > 0.0 {
        painter.rect_filled(
            rect(timeline_x - 1.0, 0.0, 1.0, content_height),
            0,
            theme.sidebar_border,
        );
        painter.rect_filled(
            rect(0.0, RULER_HEIGHT, timeline_x, 1.0),
            0,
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn draw_performance_ranges(
    painter: &TimelinePainter,
    snapshot: &playback_performance::Snapshot,
    view: TimelineViewState,
    timeline_x: f64,
    timeline_width: f64,
) {
    let painter = painter.with_clip_rect(rect(timeline_x, 0.0, timeline_width, RULER_HEIGHT));
    let y = RULER_HEIGHT - PERFORMANCE_MARKER_HEIGHT;
    let draw = |start: Time, end: Time, color| {
        let left = time_to_x(start.as_secs_f64(), timeline_x, view);
        let right = time_to_x(end.as_secs_f64(), timeline_x, view);
        if right > left {
            painter.rect_filled(
                rect(left, y, (right - left).max(1.0), PERFORMANCE_MARKER_HEIGHT),
                0,
                color,
            );
        }
    };
    let visual = crate::theme::current()
        .view_fg
        .alpha_multiply(PERFORMANCE_VISUAL_ALPHA);
    for range in crate::math::visible_markers(&snapshot.visual_ranges, view, timeline_width, |r| {
        (r.start, r.end)
    }) {
        draw(range.start, range.end, visual);
    }
    let ranges =
        crate::math::visible_markers(&snapshot.performance_ranges, view, timeline_width, |r| {
            (r.start, r.end)
        });
    for (level, color) in [
        (playback_performance::PerformanceLevel::Fast, Color::GREEN3),
        (playback_performance::PerformanceLevel::Low, Color::YELLOW3),
        (playback_performance::PerformanceLevel::Slow, Color::RED3),
    ] {
        for range in ranges.iter().filter(|r| r.level == level) {
            draw(range.start, range.end, color);
        }
    }
}

fn draw_selected_gap(
    painter: &TimelinePainter,
    layout: &TrackLayout,
    gap: TrackGap,
    timeline_x: f64,
    timeline_width: f64,
    view: TimelineViewState,
) {
    let Some(row) = layout.row_for_track(gap.track.kind, gap.track.track_index) else {
        return;
    };
    let left = time_to_x(gap.start.as_secs_f64(), timeline_x, view).max(timeline_x);
    let right = time_to_x(gap.end.as_secs_f64(), timeline_x, view).min(timeline_x + timeline_width);
    if right <= left {
        return;
    }
    let selected = rect(
        left,
        row_screen_y(row, view),
        right - left,
        (TRACK_HEIGHT - 1.0).max(1.0),
    );
    let color = crate::rows::color(gap.track.kind);
    painter.rect_filled(selected, 0, color.alpha_multiply(0.18));
    painter.rect_stroke(
        selected,
        0,
        Stroke::new(2.0, color.alpha_multiply(0.9)),
        StrokeKind::Inside,
    );
}

pub(crate) fn draw_timeline_overscroll(
    painter: &TimelinePainter,
    timeline_x: f64,
    timeline_width: f64,
    content_height: f64,
    edge: TimelineOverscrollEdge,
    distance: f64,
) {
    if timeline_width <= 0.0 || content_height <= RULER_HEIGHT {
        return;
    }
    shrimply_components_nori::draw_overshoot(
        painter.canvas(),
        rect(
            timeline_x,
            RULER_HEIGHT,
            timeline_width,
            content_height - RULER_HEIGHT,
        ),
        edge,
        distance,
        crate::theme::current().view_fg,
    );
}

fn draw_selection(
    painter: &TimelinePainter,
    selection: TimelineSelection,
    timeline_x: f64,
    timeline_width: f64,
    height: f64,
    view: TimelineViewState,
) {
    let x1 = time_to_x(selection.start.as_secs_f64(), timeline_x, view);
    let x2 = time_to_x(selection.end.as_secs_f64(), timeline_x, view);
    let left = x1.min(x2).max(timeline_x);
    let right = x1.max(x2).min(timeline_x + timeline_width);
    let top = (selection.start_y.min(selection.end_y) - view.scroll_y).clamp(RULER_HEIGHT, height);
    let bottom =
        (selection.start_y.max(selection.end_y) - view.scroll_y).clamp(RULER_HEIGHT, height);
    if right <= left || bottom <= top {
        return;
    }
    let bounds = rect(left, top, right - left, bottom - top);
    painter.rect_filled(bounds, 0, Color::new(0.38, 0.62, 0.98, 0.18));
    painter.rect_stroke(
        bounds,
        0,
        Stroke::new(1.0, Color::new(0.50, 0.72, 1.0, 0.78)),
        StrokeKind::Inside,
    );
}

pub(crate) fn draw_collaborators(
    painter: &TimelinePainter,
    project: &Project,
    collaborators: &[shrimply_player_core::Collaborator],
    local_items: &[crate::project::ItemAddress],
    local_tracks: &[crate::project::TrackAddress],
    view: TimelineViewState,
    track_clip: Rect,
) {
    const TRACK_SELECTION_ALPHA: f32 = 0.14;
    const CLIP_SELECTION_ALPHA: f32 = 0.32;
    const COLORS: [Color; 6] = [
        Color::new(0.23, 0.75, 0.80, 1.0),
        Color::new(0.98, 0.68, 0.28, 1.0),
        Color::new(0.85, 0.54, 0.89, 1.0),
        Color::new(0.47, 0.84, 0.52, 1.0),
        Color::new(0.96, 0.51, 0.58, 1.0),
        Color::new(0.55, 0.69, 1.0, 1.0),
    ];
    let origin = timeline_x(view);
    let right = f64::from(track_clip.max.x);
    let layout = TrackLayout::build(project, &[]);
    for peer in collaborators {
        let color = COLORS[(peer.id % COLORS.len() as u128) as usize];
        let tracks = painter.with_clip_rect(track_clip);
        for selected in &peer.selected_tracks {
            if let Some(row) = layout.row_for_address(selected) {
                let bounds = rect(
                    origin,
                    row_screen_y(row, view),
                    right - origin,
                    TRACK_HEIGHT - 1.0,
                );
                draw_collaborator_selection(
                    &tracks,
                    bounds,
                    color,
                    TRACK_SELECTION_ALPHA,
                    local_tracks.contains(selected),
                );
            }
        }
        for selected in &peer.selected {
            if let Some(row) = layout.row_for_address(&selected.track())
                && let Some((start, end)) = project.timeline_item_times(selected)
            {
                let (left, width) = item_rect(start, end, origin, view);
                let bounds = rect(left, row_screen_y(row, view), width, TRACK_HEIGHT - 1.0);
                draw_collaborator_selection(
                    &tracks,
                    bounds,
                    color,
                    CLIP_SELECTION_ALPHA,
                    local_items.contains(selected),
                );
            }
        }
        drop(tracks);
        let x = time_to_x(peer.position.as_secs_f64(), origin, view);
        if x < origin || x > right {
            continue;
        }
        painter.rect_filled(rect(x, 0.0, 1.0, f64::from(track_clip.max.y)), 0, color);
        let in_sequence = project
            .sequence_id_for_scope(&peer.scope)
            .flatten()
            .is_some();
        let label_width = if in_sequence { 180.0_f64 } else { 110.0 }.min(right - origin);
        let label = rect(x.min(right - label_width), 2.0, label_width, 17.0);
        painter.rect_filled(label, 2, color);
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
            format!("{} · {}", peer.name, shrimply_i18n::text("Folded Sequence")).into()
        } else {
            std::borrow::Cow::Borrowed(peer.name.as_str())
        };
        draw_label(painter, name_bounds, &name, Color::BLACK);
    }
}
