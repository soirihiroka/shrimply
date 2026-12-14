use super::decoration::*;
use crate::audio::waveform;
use crate::draw_state::{
    LiveRecordingDraw, NaturalEndMarker, PreviewTimeMode, TimedItemBox, TimelineDraw, WaveformState,
};
use crate::geometry::rect;
use crate::import::VisualMediaKind;
use crate::math::{item_rect, preview_media_time_offset, time_to_x};
use crate::metrics::*;
use crate::project::{
    AudioItem, AudioSource, CanvasSize, CommentColor, ItemAddress, Project, Time, TransitionSide,
    VideoItem, VideoItemContent, generated_item_keyframe_span, generated_item_natural_span,
    media_item_natural_end_position, media_natural_end_interval, media_real_span, video_media_span,
    video_natural_end_interval, video_natural_end_position,
};
use crate::renderer::{Color, Stroke, TimelinePainter, vec2};
use crate::view::TransitionDrag;
use shrimply_project_document::source_events::{self, Events};

pub fn video_item_icon(content: &VideoItemContent) -> Icon {
    Icon(match content {
        VideoItemContent::Gif | VideoItemContent::AnimatedImage => "layers-symbolic",
        VideoItemContent::Media | VideoItemContent::Live(_) => "video-camera-symbolic",
        VideoItemContent::Image | VideoItemContent::LayeredImage(_) => "image-symbolic",
        VideoItemContent::Text(_) => "text-large-symbolic",
        VideoItemContent::Shape(_) => "draw-square-symbolic",
        VideoItemContent::Paint(_) => "applications-graphics-symbolic",
        VideoItemContent::Background(_) => "preferences-desktop-wallpaper-symbolic",
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_) => "3d-box-symbolic",
        VideoItemContent::Svg => "draw-symbolic",
        VideoItemContent::Pdf(_) => "rich-text-symbolic",
        VideoItemContent::Manim(_) => "manim-symbolic",
        VideoItemContent::Ebi(_) => "code-symbolic",
        VideoItemContent::Blender(_) => "blender-symbolic",
        VideoItemContent::FoldedSequence(_) => "folder-symbolic",
    })
}

pub fn visual_media_kind_icon(kind: VisualMediaKind) -> Icon {
    Icon(match kind {
        VisualMediaKind::Video => "video-camera-symbolic",
        VisualMediaKind::Image | VisualMediaKind::LayeredImage => "image-symbolic",
        VisualMediaKind::Gif | VisualMediaKind::AnimatedImage => "layers-symbolic",
        VisualMediaKind::Svg => "draw-symbolic",
        VisualMediaKind::Pdf => "rich-text-symbolic",
        VisualMediaKind::Manim => "manim-symbolic",
        VisualMediaKind::Ebi => "code-symbolic",
        VisualMediaKind::Blender => "blender-symbolic",
        VisualMediaKind::Obj | VisualMediaKind::Gaussian => "3d-box-symbolic",
    })
}

pub fn comment_colors(color: CommentColor) -> (Color, Color) {
    match color {
        CommentColor::Red => (Color::RED5, Color::RED1),
        CommentColor::Orange => (Color::ORANGE5, Color::ORANGE1),
        CommentColor::Yellow => (Color::YELLOW5, Color::YELLOW1),
        CommentColor::Green => (Color::GREEN5, Color::GREEN1),
        CommentColor::Blue => (Color::BLUE5, Color::BLUE1),
        CommentColor::Purple => (Color::PURPLE5, Color::PURPLE1),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_labeled_clip(
    draw: &TimelineDraw<'_>,
    start: Time,
    end: Time,
    fill: Color,
    border: Color,
    text: &str,
    y: f64,
    selected: bool,
) {
    let (clip_x, clip_width) = item_rect(start, end, draw.timeline_x, draw.view);
    draw_labeled_item_box(
        draw.painter,
        rect(clip_x, y, clip_width, TRACK_HEIGHT),
        fill,
        if selected { border } else { draw.border_color },
        text,
    );
}

pub fn draw_video_item(
    draw: &TimelineDraw<'_>,
    marker: NaturalEndMarker,
    icon: Icon,
    y: f64,
    selected: bool,
) -> (f64, f64) {
    let (clip_x, clip_width) = item_rect(marker.start, marker.end, draw.timeline_x, draw.view);
    let bounds = rect(clip_x, y, clip_width, TRACK_HEIGHT);
    draw_timed_item_box(
        draw.painter,
        TimedItemBox {
            marker,
            bounds,
            fill: Color::BLUE5,
            timeline_x: draw.timeline_x,
            view: draw.view,
            selected,
            selected_border_color: Color::BLUE1,
        },
        draw.border_color,
    );
    draw_item_icon(draw.painter, bounds, icon, Color::BLUE1);
    draw_natural_end_marker(draw.painter, marker, draw.timeline_x, y, draw.view, Color::BLUE1);
    (clip_x, clip_width)
}

/// Shared video clip renderer for both root and expanded folded-sequence tracks.
#[allow(clippy::too_many_arguments)]
pub fn draw_video_clip_full(
    draw: &TimelineDraw<'_>,
    project: &Project,
    item: &VideoItem,
    source_for_events: Option<&VideoItem>,
    address: &ItemAddress,
    icon: Icon,
    y: f64,
    selected: bool,
    transitions: (Option<Time>, Option<Time>),
    focused_transition: Option<&(ItemAddress, TransitionSide)>,
    transition_drag: Option<&TransitionDrag>,
) {
    let events =
        source_for_events.and_then(|src| source_events::for_item(src, project.canvas_size));
    let source_dur = events
        .as_deref()
        .map_or(item.source_duration, |e| e.source_duration());
    let span = draw_video_item(draw, video_marker(item, source_dur), icon, y, selected);
    #[cfg(not(target_arch = "wasm32"))]
    {
        draw_live_playback_lock(draw.painter, item, rect(span.0, y, span.1, TRACK_HEIGHT));
        if item.is_live() {
            draw_recording_progress(draw.painter, item.id, span.0, y, span.1);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = span;
    draw_source_events(draw, item, (item.start, item.end), events.as_deref(), y);
    if !matches!(
        item.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
    ) {
        draw_item_transitions(
            draw,
            address,
            (item.start, item.end),
            transitions,
            focused_transition,
            transition_drag,
            y,
            Color::BLUE1,
        );
    }
}

pub fn video_marker(item: &VideoItem, source_duration: Time) -> NaturalEndMarker {
    let (position, real_start, real_end) = if item.repeats_keyframes() {
        (
            video_natural_end_position(item, source_duration),
            generated_item_natural_span(item).map(|(start, _)| start),
            generated_item_keyframe_span(item).map(|(_, end)| {
                item.start.saturating_add(Time {
                    seconds: end.seconds - item.animation_time_offset.seconds,
                })
            }),
        )
    } else {
        let (start, end) = video_media_span(item, source_duration).unzip();
        (end, start, end)
    };
    NaturalEndMarker {
        start: item.start,
        end: item.end,
        position,
        repeat_interval: video_natural_end_interval(item),
        real_start,
        real_end,
    }
}

pub fn preview_video_marker(
    source: &VideoItem,
    canvas: CanvasSize,
    start: Time,
    end: Time,
    mode: PreviewTimeMode,
) -> NaturalEndMarker {
    let source_duration = source_events::duration_for_item(source, canvas);
    let (time_offset, animation_offset) = match mode {
        PreviewTimeMode::Move => (source.time_offset, source.animation_time_offset),
        PreviewTimeMode::Resize => (
            preview_media_time_offset(
                source.time_offset,
                source.start,
                start,
                source.playback_speed,
            ),
            source
                .animation_time_offset
                .saturating_add(start.signed_sub(source.start)),
        ),
    };
    let delta = start.signed_sub(source.start);
    let (position, real_start, real_end) = if source.repeats_keyframes() {
        let base = video_marker(source, source_duration);
        let shift = |t: Time| {
            t.saturating_add(delta)
                .saturating_add(source.animation_time_offset.signed_sub(animation_offset))
        };
        (
            base.position.map(shift),
            base.real_start.map(shift),
            base.real_end.map(shift),
        )
    } else {
        let effective_offset = if matches!(source.content, VideoItemContent::Ebi(_)) {
            animation_offset
        } else {
            time_offset
        };
        let (rs, re) = media_real_span(
            start,
            effective_offset,
            source_duration,
            source.playback_speed,
            source.playback_repeat_strategy(),
        )
        .unzip();
        (re, rs, re)
    };
    NaturalEndMarker {
        start,
        end,
        position,
        repeat_interval: video_natural_end_interval(source),
        real_start,
        real_end,
    }
}

pub fn draw_source_events(
    draw: &TimelineDraw<'_>,
    item: &VideoItem,
    (start, end): (Time, Time),
    events: Option<&Events>,
    y: f64,
) {
    let Some(events) = events else {
        return;
    };
    let (from, to) = crate::math::visible_item_times(draw.view, draw.timeline_width);
    let mut cursor = from.max(start);
    let visible_end = to.min(end);
    let pixel = Time {
        seconds: panko_core::fraction_from_f64(draw.view.seconds_per_pixel),
    };
    if pixel <= Time::ZERO {
        return;
    }
    let mut timing = crate::project::GeneratedEventTiming::from(item);
    timing.start = start;
    timing.end = end;
    let top = (y + 2.0) as f32;
    let bottom = (y + TRACK_HEIGHT - 2.0) as f32;
    let segments = std::iter::from_fn(|| {
        while cursor < visible_end {
            let next = crate::project::generated_event_neighbors(
                timing,
                &events.index,
                events.duration,
                cursor,
            )[1]?;
            if next > visible_end {
                return None;
            }
            cursor = next.saturating_add(pixel);
            if next > start && next < end {
                let x = (time_to_x(next.as_secs_f64(), draw.timeline_x, draw.view).floor() + 0.5)
                    as f32;
                return Some([vec2(x, top), vec2(x, bottom)]);
            }
        }
        None
    });
    draw.painter
        .stroke_segments(segments, Stroke::new(1.0, Color::BLUE1.alpha_multiply(0.65)));
}

#[allow(clippy::too_many_arguments)]
pub fn draw_audio_clip(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    range: (Time, Time),
    time_offset: Time,
    waveform_start: Time,
    y: f64,
    selected: bool,
    detailed: bool,
    folder_icon: Option<Icon>,
) {
    let skip_waveform = folder_icon.is_some()
        || (matches!(&item.source, AudioSource::Tts(_)) && item.file.as_os_str().is_empty());
    let (waveform, fill_color, accent) = if skip_waveform {
        (
            WaveformState::Loaded(None),
            Color::GREEN5.alpha_multiply(0.55),
            Color::GREEN1,
        )
    } else {
        let wave = if waveform::supports(item) {
            let state = WaveformState::lookup(draw.waveforms, item.id);
            if matches!(state, WaveformState::Loading)
                && let Some(visible) = draw.waveform_demand
            {
                visible.borrow_mut().insert(item.id);
            }
            state
        } else {
            WaveformState::Loaded(None)
        };
        let (fill, border) = match item.live_state() {
            Some(crate::project::LiveClipState::Live) => {
                (Color::RED5.alpha_multiply(0.55), Color::RED1)
            }
            Some(crate::project::LiveClipState::Invalidated) => {
                (Color::ORANGE5.alpha_multiply(0.55), Color::ORANGE1)
            }
            _ => (Color::GREEN5.alpha_multiply(0.55), Color::GREEN1),
        };
        (wave, fill, border)
    };
    let (clip_x, clip_width) = item_rect(range.0, range.1, draw.timeline_x, draw.view);
    draw_audio_body(
        draw,
        item,
        range,
        (clip_x, clip_width),
        time_offset,
        waveform_start,
        y,
        waveform,
        fill_color,
        accent,
        selected,
        detailed,
    );
    #[cfg(not(target_arch = "wasm32"))]
    if !skip_waveform && detailed {
        draw_recording_progress(draw.painter, item.id, clip_x, y, clip_width);
    }
    let icon = folder_icon.or_else(|| match &item.source {
        AudioSource::Tts(_) => Some(Icon("font-x-generic-symbolic")),
        AudioSource::Generator(_) => Some(Icon("sound-symbolic")),
        _ => None,
    });
    if let Some(icon) = icon {
        draw_item_icon(
            draw.painter,
            rect(clip_x, y, clip_width, TRACK_HEIGHT),
            icon,
            Color::GREEN1,
        );
    }
}

pub fn draw_audio_preview(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    range: (Time, Time),
    mode: PreviewTimeMode,
    y: f64,
    selected: bool,
    folder_icon: Option<Icon>,
) {
    let (time_offset, waveform_start) = match mode {
        PreviewTimeMode::Move => (item.time_offset, range.0),
        PreviewTimeMode::Resize => (
            preview_media_time_offset(item.time_offset, item.start, range.0, item.playback_speed),
            item.start,
        ),
    };
    let preview_draw = TimelineDraw {
        waveform_demand: None,
        ..*draw
    };
    draw_audio_clip(
        &preview_draw,
        item,
        range,
        time_offset,
        waveform_start,
        y,
        selected,
        true,
        folder_icon,
    );
    draw_waveform_columns(draw, y, Color::GREEN1);
}

pub fn draw_live_recording_item(draw: &TimelineDraw<'_>, recording: &LiveRecordingDraw, y: f64) {
    let item = &recording.item;
    let span = item_rect(item.start, item.end, draw.timeline_x, draw.view);
    draw_audio_body(
        draw,
        item,
        (item.start, item.end),
        span,
        item.time_offset,
        item.start,
        y,
        WaveformState::Loaded(Some(&recording.waveform)),
        Color::RED5.alpha_multiply(0.65),
        Color::RED1,
        false,
        true,
    );
    draw_waveform_columns(draw, y, Color::RED1);
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_body(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    (start, end): (Time, Time),
    (clip_x, clip_width): (f64, f64),
    time_offset: Time,
    waveform_start: Time,
    y: f64,
    waveform: WaveformState<'_>,
    fill_color: Color,
    accent: Color,
    selected: bool,
    detailed: bool,
) {
    if clip_width <= 0.0 || draw.timeline_width <= 0.0 {
        return;
    }
    let visible_clip_x = clip_x.max(draw.timeline_x);
    let visible_clip_width = ((clip_x + clip_width).min(draw.timeline_x + draw.timeline_width)
        - visible_clip_x)
        .max(0.0);
    if visible_clip_width <= 0.0 {
        return;
    }

    if detailed {
        let marker = if matches!(&item.source, AudioSource::Generator(_)) {
            NaturalEndMarker::plain(start, end)
        } else {
            let (real_start, real_end) = media_real_span(
                start,
                time_offset,
                item.source_duration,
                item.playback_speed,
                item.repeat_strategy,
            )
            .unzip();
            NaturalEndMarker {
                start,
                end,
                position: media_item_natural_end_position(
                    start,
                    time_offset,
                    item.source_duration,
                    item.playback_speed,
                    item.repeat_strategy,
                ),
                repeat_interval: media_natural_end_interval(
                    item.source_duration,
                    item.playback_speed,
                    item.repeat_strategy,
                ),
                real_start,
                real_end,
            }
        };
        draw_timed_item_box(
            draw.painter,
            TimedItemBox {
                marker,
                bounds: rect(clip_x, y, clip_width, TRACK_HEIGHT),
                fill: fill_color,
                timeline_x: draw.timeline_x,
                view: draw.view,
                selected,
                selected_border_color: accent,
            },
            draw.border_color,
        );
        draw_natural_end_marker(draw.painter, marker, draw.timeline_x, y, draw.view, accent);
    }

    let mut batch = draw.batch.borrow_mut();
    let baseline = y + TRACK_HEIGHT - 3.0;
    let waveform = match waveform {
        WaveformState::Loading if detailed => {
            batch.animating = true;
            draw_loading_waveform(
                draw.painter,
                visible_clip_x,
                visible_clip_width,
                baseline,
                draw.animation_seconds,
            );
            return;
        }
        WaveformState::Loaded(Some(wave)) if !wave.peaks.is_empty() && wave.max_peak != 0 => {
            Some(wave)
        }
        _ if detailed => {
            draw.painter.rect_filled(
                rect(
                    visible_clip_x + ITEM_PADDING_X,
                    baseline,
                    (visible_clip_width - ITEM_PADDING_X * 2.0).max(1.0),
                    1.0,
                ),
                0,
                accent,
            );
            return;
        }
        _ => None,
    };

    if batch.columns.is_empty() {
        batch.columns = draw.scratch.slice(draw.timeline_width.ceil() as usize, 0.0);
    }
    let first =
        ((visible_clip_x - draw.timeline_x).floor().max(0.0) as usize).min(batch.columns.len());
    let end_col = ((visible_clip_x + visible_clip_width - draw.timeline_x)
        .ceil()
        .max(0.0) as usize)
        .min(batch.columns.len());
    if first >= end_col {
        return;
    }
    batch.touched = if batch.touched.is_empty() {
        first..end_col
    } else {
        batch.touched.start.min(first)..batch.touched.end.max(end_col)
    };
    let columns = &mut batch.columns[first..end_col];
    let Some(waveform) = waveform else {
        for column in columns {
            *column = (*column).max(1.0);
        }
        return;
    };
    let max_height = TRACK_HEIGHT - 6.0;
    let start_secs = start.as_secs_f64();
    let dur_over_width = end.signed_sub(start).as_secs_f64() / clip_width;
    let wave_start_secs = waveform_start.as_secs_f64();
    let cps = f64::from(draw.waveform_chunks_per_second);
    let inv_u8 = 1.0 / f64::from(u8::MAX);
    let has_transitions = item.transitions.intro.is_some() || item.transitions.outro.is_some();
    let transition_shift_secs = item.start.signed_sub(start).as_secs_f64();
    let intro_end_secs = item
        .transitions
        .intro
        .as_ref()
        .map_or(f64::NEG_INFINITY, |t| {
            item.start.saturating_add(t.duration).as_secs_f64()
        });
    let outro_start_secs = item
        .transitions
        .outro
        .as_ref()
        .map_or(f64::INFINITY, |t| {
            item.end.saturating_sub(t.duration).as_secs_f64()
        });
    let vis_right = visible_clip_x + visible_clip_width;
    for (column, height) in (first..end_col).zip(columns) {
        let bar_left = (draw.timeline_x + column as f64).max(visible_clip_x);
        let bar_right = (draw.timeline_x + column as f64 + 1.0).min(vis_right);
        let left_secs = start_secs + (bar_left - clip_x).clamp(0.0, clip_width) * dur_over_width;
        let right_secs = start_secs + (bar_right - clip_x).clamp(0.0, clip_width) * dur_over_width;
        let s_idx = (left_secs - wave_start_secs).max(0.0) * cps;
        let e_idx = (right_secs - wave_start_secs).max(0.0) * cps;
        let peak = waveform.range(s_idx.min(e_idx), s_idx.max(e_idx));
        let gain = if has_transitions {
            let mid_secs = 0.5 * (left_secs + right_secs) + transition_shift_secs;
            if mid_secs < intro_end_secs || mid_secs > outro_start_secs {
                f64::from(item.transition_gain(Time::from_seconds_f64(mid_secs)))
            } else {
                1.0
            }
        } else {
            1.0
        };
        let normalized = (peak * gain * inv_u8).clamp(0.0, 1.0);
        if normalized > 0.0 {
            *height = (*height).max((normalized.sqrt() * max_height).max(1.0) as f32);
        }
    }
}

pub fn draw_waveform_columns(draw: &TimelineDraw<'_>, y: f64, color: Color) {
    let mut batch = draw.batch.borrow_mut();
    let touched = std::mem::take(&mut batch.touched);
    if touched.is_empty() {
        return;
    }
    let baseline = (y + TRACK_HEIGHT - 3.0) as f32;
    let segments = touched
        .clone()
        .zip(&batch.columns[touched.clone()])
        .filter_map(|(col, &h)| {
            (h > 0.0).then(|| {
                let x = (draw.timeline_x + col as f64 + 0.5) as f32;
                [vec2(x, baseline - h), vec2(x, baseline)]
            })
        });
    draw.painter
        .stroke_segments(segments, Stroke::new(1.0, color));
    batch.columns[touched].fill(0.0);
}

fn draw_loading_waveform(
    painter: &TimelinePainter,
    clip_x: f64,
    clip_width: f64,
    baseline_y: f64,
    animation_seconds: f64,
) {
    let left = clip_x + ITEM_PADDING_X;
    let width = (clip_width - ITEM_PADDING_X * 2.0).max(1.0);
    painter.rect_filled(
        rect(left, baseline_y, width, 1.0),
        0,
        Color::new(0.42, 0.58, 0.48, 1.0),
    );
    let bar_width = 4.0f64.min(width);
    let bar_spacing = 8.0;
    let bar_count = ((width / bar_spacing).ceil() as usize).clamp(8, 240);
    let max_bar_h = (TRACK_HEIGHT - 15.0).max(1.0);
    for index in 0..bar_count {
        let bar_x = (left + index as f64 * bar_spacing).min(left + width - bar_width);
        let phase = ((bar_x - left) / 34.0 - animation_seconds * 1.4) * std::f64::consts::TAU;
        let pulse = (phase.sin() + 1.0) * 0.5;
        let height = 3.0 + pulse * max_bar_h;
        painter.rect_filled(
            rect(bar_x, baseline_y - height, bar_width.max(1.0), height),
            0,
            Color::new(0.56, 0.78, 0.64, (0.32 + 0.68 * pulse) as f32),
        );
    }
}
