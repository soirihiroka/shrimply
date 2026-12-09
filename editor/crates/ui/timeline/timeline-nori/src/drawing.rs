use super::*;
use ika::draw::Corners;
use nori::{scrollbar::Scrollbar, surface::Background};

#[path = "drawing/items.rs"]
mod clip_items;
mod folded;
mod source_events;
use crate::paint::icons;
mod previews;
use crate::paint::track_controls;
mod tracks;

pub use crate::paint::math::item_rect;
use clip_items::*;
pub use clip_items::{row_screen_y, row_y};
use folded::{draw_expanded_audio_tracks, draw_expanded_video_tracks};
use icons::*;
pub(crate) use previews::MovePreview;
pub use previews::active_virtual_tracks;
use previews::*;
use track_controls::{draw_track_label_pane, track_kind_label_color};
use tracks::draw_tracks;

pub struct TimelineInput<'a, 'b> {
    pub painter: &'a TimelinePainter<'a>,
    pub project: &'a Project,
    pub playback_performance: &'a playback_performance::Snapshot,
    pub current_time: Time,
    pub collaborators: &'a [shrimply_player_core::Collaborator],
    pub waveforms: &'a WaveformMap,
    pub waveform_demand: &'a std::cell::RefCell<hashbrown::HashSet<uuid::Uuid>>,
    pub beats: &'a BeatMap,
    pub beat_grid_enabled: bool,
    pub selected_items: &'a [ItemKey],
    pub selected_nested_items: &'a [crate::project::ItemAddress],
    pub selected_item_addresses: &'a [crate::project::ItemAddress],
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
    pub text_drop_preview: Option<&'a external_content::TextPreview>,
    pub cut_preview: Option<&'a TimelineCut>,
    pub live_recording: Option<&'a LiveRecordingDraw>,
    pub live_video_recording: Option<LiveVideoRecordingDraw>,
    pub view: TimelineViewState,
    pub virtual_tracks: &'a [(TrackKind, usize)],
    pub width: f64,
    pub height: f64,
    pub timeline_width: f64,
    pub frame_step_seconds: f64,
    pub animation_seconds: f64,
    pub waveform_chunks_per_second: u32,
    pub accent_color: Color,
    pub overscroll: Option<(TimelineOverscrollEdge, f64)>,
    pub horizontal_scrollbar: Option<Scrollbar>,
    pub vertical_scrollbar: Option<Scrollbar>,
    pub software_cursor: Option<&'a TimelineSoftwareCursor>,
}

pub fn draw_timeline(input: TimelineInput<'_, '_>) {
    let TimelineInput {
        painter,
        project,
        playback_performance,
        current_time,
        collaborators,
        waveforms,
        waveform_demand,
        beats,
        beat_grid_enabled,
        selected_items,
        selected_nested_items,
        selected_item_addresses,
        selected_tracks,
        selected_gap,
        track_control_draw,
        ruler_backdrop,
        dragged_group,
        folded_drag,
        move_preview,
        drag_pointer,
        snap_moves,
        resize_drag,
        transition_drag,
        clip_transition_drag,
        focused_transition,
        import_preview,
        text_drop_preview,
        cut_preview,
        live_recording,
        live_video_recording,
        view,
        virtual_tracks,
        width,
        height,
        timeline_width,
        frame_step_seconds,
        animation_seconds,
        waveform_chunks_per_second,
        accent_color,
        overscroll,
        horizontal_scrollbar,
        vertical_scrollbar,
        software_cursor,
    } = input;
    let timeline_x = timeline_x(view);
    let content_height = height.max(0.0);
    let visible_track_height = (height - RULER_HEIGHT).max(0.0);
    let track_clip = rect(
        timeline_x,
        RULER_HEIGHT,
        timeline_width,
        visible_track_height,
    );

    let theme = crate::theme::current();
    use crate::scene::RulerBackdrop;
    let scrolled = view.scroll_y > 0.0;
    let blur_ruler = matches!(ruler_backdrop, RulerBackdrop::GaussianBlur) && scrolled;
    let track_top = if blur_ruler { 0.0 } else { RULER_HEIGHT };
    Background::Fill(theme.view_bg).draw(
        painter.canvas(),
        rect(0.0, 0.0, width, height),
        Corners::Round(0.0),
    );
    painter.rect_filled(rect(0.0, RULER_HEIGHT, width, 1.0), 0, theme.sidebar_border);

    let timeline_empty = project
        .caption_tracks
        .iter()
        .all(|track| track.items.is_empty())
        && project
            .video_tracks
            .iter()
            .all(|track| track.items.is_empty())
        && project
            .audio_tracks
            .iter()
            .all(|track| track.items.is_empty());
    let ruler = ruler::Ruler::new(ruler::RulerDraw {
        scale: ruler_scale(view),
        timeline_x,
        timeline_width,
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
    draw_track_label_pane(
        painter,
        project,
        virtual_tracks,
        selected_tracks,
        track_control_draw,
        view,
        track_top..content_height,
    );

    {
        let rows = visible_row_range(view, track_top..content_height);
        let track_painter = painter.with_clip_rect(rect(
            timeline_x,
            track_top,
            timeline_width,
            content_height - track_top,
        ));
        let draw = TimelineDraw {
            painter: &track_painter,
            waveforms,
            waveform_demand: Some(waveform_demand),
            timeline_x,
            timeline_width,
            waveform_chunks_per_second,
            view,
            animation_seconds,
        };

        draw_tracks(
            &draw,
            project,
            selected_items,
            selected_nested_items,
            folded_drag,
            move_preview,
            selected_tracks,
            dragged_group,
            resize_drag,
            transition_drag,
            clip_transition_drag,
            focused_transition.as_ref(),
            live_recording,
            live_video_recording,
            virtual_tracks,
            rows,
        );
        if let Some(gap) = selected_gap {
            draw_selected_gap(
                &track_painter,
                project,
                gap,
                timeline_x,
                timeline_width,
                view,
            );
        }

        if beat_grid_enabled {
            beat_grid::draw(
                &track_painter,
                project,
                beats,
                view,
                timeline_width,
                content_height,
            );
        }

        if let Some(selection) = view.selection {
            draw_selection(
                &track_painter,
                selection,
                timeline_x,
                timeline_width,
                content_height,
                view,
            );
        }
        if let Some(preview) = import_preview {
            draw_import_preview(&draw, project, preview, virtual_tracks);
        }
        if let Some(preview) = text_drop_preview {
            draw_text_drop_preview(&draw, project, preview);
        }
        if !virtual_tracks.is_empty() {
            draw_virtual_track_ghosts(
                &track_painter,
                project,
                virtual_tracks,
                timeline_x,
                timeline_width,
                content_height,
                view,
            );
        }
        if dragged_group.is_some()
            || folded_drag.is_some_and(|drag| drag.kind == folded_sequence::FoldedDragKind::Move)
        {
            move_preview.update_pointer(drag_pointer);
        }
        if let Some(group) = dragged_group {
            draw_dragged_group(
                &draw,
                project,
                group,
                virtual_tracks,
                move_preview,
                snap_moves,
            );
        }
        if let Some(drag) =
            folded_drag.filter(|drag| drag.kind == folded_sequence::FoldedDragKind::Move)
        {
            draw_dragged_folded_items(&draw, project, drag, move_preview, snap_moves);
        }
        if let Some(resize) = resize_drag {
            draw_resize_drag(&draw, project, virtual_tracks, resize);
        }
        if let Some(cut) = cut_preview {
            draw_cut_preview(draw.painter, project, view, cut, timeline_x, timeline_width);
        }
    }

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
            rect(0.0, 0.0, width, RULER_HEIGHT.min(content_height)),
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
    ruler.draw_labels(&painter.with_clip_rect(rect(timeline_x, 0.0, timeline_width, RULER_HEIGHT)));
    draw_performance_ranges(
        painter,
        playback_performance,
        view,
        timeline_x,
        timeline_width,
    );

    if scrolled && matches!(ruler_backdrop, RulerBackdrop::ScrollShadow) {
        ruler::draw_scroll_shadow(painter, width, theme.shade);
    }

    let playhead_x = time_to_x(current_time.as_secs_f64(), timeline_x, view);
    let playhead_clip = rect(timeline_x, 0.0, timeline_width, content_height);
    {
        let playhead_painter = painter.with_clip_rect(playhead_clip);
        draw_collaborators(
            &playhead_painter,
            project,
            collaborators,
            selected_item_addresses,
            selected_tracks,
            view,
            track_clip,
        );
        draw_playhead(
            &playhead_painter,
            playhead_x,
            frame_width(view, frame_step_seconds),
            content_height,
            accent_color,
        );
    }
    if let Some((edge, distance)) = overscroll {
        draw_timeline_overscroll(
            painter,
            timeline_x,
            timeline_width,
            content_height,
            edge,
            distance,
        );
    }
    for scrollbar in [vertical_scrollbar, horizontal_scrollbar]
        .into_iter()
        .flatten()
    {
        shrimply_components_nori::draw_scrollbar(painter.canvas(), scrollbar);
    }
    if let Some(software_cursor) = software_cursor {
        software_cursor
            .cursor
            .draw(painter.canvas(), software_cursor.position);
    }
}

fn draw_performance_ranges(
    painter: &TimelinePainter,
    snapshot: &playback_performance::Snapshot,
    view: TimelineViewState,
    timeline_x: f64,
    timeline_width: f64,
) {
    let painter = painter.with_clip_rect(rect(timeline_x, 0.0, timeline_width, RULER_HEIGHT));
    let y = RULER_HEIGHT - PERFORMANCE_MARKER_HEIGHT;
    for range in &snapshot.visual_ranges {
        draw_performance_range(
            &painter,
            range.start,
            range.end,
            view,
            timeline_x,
            y,
            crate::theme::current()
                .view_fg
                .alpha_multiply(PERFORMANCE_VISUAL_ALPHA),
        );
    }
    for (level, color) in [
        (playback_performance::PerformanceLevel::Fast, Color::GREEN3),
        (playback_performance::PerformanceLevel::Low, Color::YELLOW3),
        (playback_performance::PerformanceLevel::Slow, Color::RED3),
    ] {
        for range in snapshot
            .performance_ranges
            .iter()
            .filter(|range| range.level == level)
        {
            draw_performance_range(&painter, range.start, range.end, view, timeline_x, y, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_performance_range(
    painter: &TimelinePainter,
    start: Time,
    end: Time,
    view: TimelineViewState,
    timeline_x: f64,
    y: f64,
    color: Color,
) {
    let left = time_to_x(start.as_secs_f64(), timeline_x, view);
    let right = time_to_x(end.as_secs_f64(), timeline_x, view);
    if right > left {
        painter.rect_filled(
            rect(left, y, (right - left).max(1.0), PERFORMANCE_MARKER_HEIGHT),
            0,
            color,
        );
    }
}

fn draw_selected_gap(
    painter: &TimelinePainter,
    project: &Project,
    gap: TrackGap,
    timeline_x: f64,
    timeline_width: f64,
    view: TimelineViewState,
) {
    let Some(row) = row_for_track(project, gap.track.kind, gap.track.track_index) else {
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
    let color = crate::items::track_color(gap.track.kind);
    painter.rect_filled(selected, 0, color.alpha_multiply(0.18));
    painter.rect_stroke(
        selected,
        0,
        Stroke::new(2.0, color.alpha_multiply(0.9)),
        StrokeKind::Inside,
    );
}

fn draw_timeline_overscroll(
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
        shrimply_components_nori::Rect::from_xywh(
            timeline_x as f32,
            RULER_HEIGHT as f32,
            timeline_width as f32,
            (content_height - RULER_HEIGHT) as f32,
        ),
        edge,
        distance,
        Color::<f32>::WHITE,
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

    let rect = rect(left, top, right - left, bottom - top);
    painter.rect_filled(rect, 0, Color::new(0.38, 0.62, 0.98, 0.18));
    painter.rect_stroke(
        rect,
        0,
        Stroke::new(1.0, Color::new(0.50, 0.72, 1.0, 0.78)),
        StrokeKind::Inside,
    );
}

fn draw_collaborators(
    painter: &TimelinePainter,
    project: &Project,
    collaborators: &[shrimply_player_core::Collaborator],
    local_items: &[crate::project::ItemAddress],
    local_tracks: &[crate::project::TrackAddress],
    view: TimelineViewState,
    track_clip: Rect,
) {
    use crate::paint::decoration::draw_collaborator_selection;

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
    for peer in collaborators {
        let color = COLORS[(peer.id % COLORS.len() as u128) as usize];
        let tracks = painter.with_clip_rect(track_clip);
        for selected in &peer.selected_tracks {
            if let Some(row) = items::row_for_address(project, selected) {
                let track = rect(
                    origin,
                    row_screen_y(row, view),
                    right - origin,
                    TRACK_HEIGHT - 1.0,
                );
                draw_collaborator_selection(
                    &tracks,
                    track,
                    color,
                    TRACK_SELECTION_ALPHA,
                    local_tracks.contains(selected),
                );
            }
        }
        for selected in &peer.selected {
            let Some(row) = items::row_for_address(project, &selected.track()) else {
                continue;
            };
            let Some((start, end)) = project.timeline_item_times(selected) else {
                continue;
            };
            let (left, width) = item_rect(start, end, origin, view);
            let clip = rect(left, row_screen_y(row, view), width, TRACK_HEIGHT - 1.0);
            draw_collaborator_selection(
                &tracks,
                clip,
                color,
                CLIP_SELECTION_ALPHA,
                local_items.contains(selected),
            );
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
        crate::paint::draw_label(painter, name_bounds, &name, Color::BLACK);
    }
}

fn draw_playhead(
    painter: &TimelinePainter,
    playhead_x: f64,
    frame_width: f64,
    height: f64,
    color: Color,
) {
    crate::paint::draw_playhead(painter, playhead_x, frame_width, height, color);
}
