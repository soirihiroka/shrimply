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
    AudioItem, AudioSource, CanvasSize, CommentColor, Time, VideoItem, VideoItemContent,
    generated_item_keyframe_span, generated_item_natural_span, media_item_natural_end_position,
    media_natural_end_interval, media_real_span, video_media_span, video_natural_end_interval,
    video_natural_end_position,
};
use crate::renderer::{Color, Stroke, TimelinePainter, vec2};
use crate::view::TimelineViewState;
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

pub fn draw_labeled_clip(
    painter: &TimelinePainter,
    start: Time,
    end: Time,
    fill: Color,
    border: Color,
    text: &str,
    x: f64,
    y: f64,
    view: TimelineViewState,
    selected: bool,
) {
    let (clip_x, clip_width) = item_rect(start, end, x, view);
    draw_labeled_item_box(
        painter,
        rect(clip_x, y, clip_width, TRACK_HEIGHT),
        fill,
        selected.then_some(border),
        text,
    );
}

pub fn draw_video_item(
    painter: &TimelinePainter,
    marker: NaturalEndMarker,
    icon: Icon,
    x: f64,
    y: f64,
    view: TimelineViewState,
    selected: bool,
) {
    let (clip_x, clip_width) = item_rect(marker.start, marker.end, x, view);
    let bounds = rect(clip_x, y, clip_width, TRACK_HEIGHT);
    draw_timed_item_box(
        painter,
        TimedItemBox {
            marker,
            bounds,
            fill: Color::BLUE5,
            timeline_x: x,
            view,
            selected,
            selected_border_color: Color::BLUE1,
        },
    );
    draw_item_icon(painter, bounds, icon, Color::BLUE1);
    draw_natural_end_marker(painter, marker, x, y, view, Color::BLUE1);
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
            preview_media_time_offset(source.time_offset, source.start, start, source.playback_speed),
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
    range: (Time, Time),
    events: Option<&Events>,
    y: f64,
) {
    let Some(events) = events else {
        return;
    };
    let (start, end) = range;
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
    let stroke = Stroke::new(1.0, Color::BLUE1.alpha_multiply(0.65));
    let mut segments_x = Vec::new();
    while cursor < visible_end {
        let Some(next) =
            crate::project::generated_event_neighbors(timing, &events.index, events.duration, cursor)[1]
        else {
            break;
        };
        if next > visible_end {
            break;
        }
        if next > start && next < end {
            segments_x.push(time_to_x(next.as_secs_f64(), draw.timeline_x, draw.view).floor() + 0.5);
        }
        cursor = next.saturating_add(pixel);
    }
    if !segments_x.is_empty() {
        let top = (y + 2.0) as f32;
        let bottom = (y + TRACK_HEIGHT - 2.0) as f32;
        draw.painter.stroke_segments(
            segments_x
                .into_iter()
                .map(|x| [vec2(x as f32, top), vec2(x as f32, bottom)]),
            stroke,
        );
    }
}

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
    if skip_waveform {
        draw_audio_item_with_waveform(
            draw,
            item,
            range,
            time_offset,
            waveform_start,
            y,
            WaveformState::Loaded(None),
            Color::GREEN5.alpha_multiply(0.55),
            Color::GREEN1,
            selected,
            Color::GREEN1,
            detailed,
        );
    } else {
        draw_audio_item_into(
            draw,
            item,
            range,
            time_offset,
            waveform_start,
            y,
            selected,
            detailed,
        );
    }
    let icon = folder_icon.or_else(|| match &item.source {
        AudioSource::Tts(_) => Some(Icon("font-x-generic-symbolic")),
        AudioSource::Generator(_) => Some(Icon("sound-symbolic")),
        _ => None,
    });
    if let Some(icon) = icon {
        let (x, width) = item_rect(range.0, range.1, draw.timeline_x, draw.view);
        draw_item_icon(draw.painter, rect(x, y, width, TRACK_HEIGHT), icon, Color::GREEN1);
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

#[allow(clippy::too_many_arguments)]
pub fn draw_audio_item_into(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    range: (Time, Time),
    time_offset: Time,
    waveform_start: Time,
    y: f64,
    selected: bool,
    detailed: bool,
) {
    let waveform = if waveform::supports(item) {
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
    let (fill_color, border_color) = match item.live_state() {
        Some(crate::project::LiveClipState::Live) => (Color::RED5.alpha_multiply(0.55), Color::RED1),
        Some(crate::project::LiveClipState::Invalidated) => {
            (Color::ORANGE5.alpha_multiply(0.55), Color::ORANGE1)
        }
        _ => (Color::GREEN5.alpha_multiply(0.55), Color::GREEN1),
    };
    draw_audio_item_with_waveform(
        draw,
        item,
        range,
        time_offset,
        waveform_start,
        y,
        waveform,
        fill_color,
        border_color,
        selected,
        border_color,
        detailed,
    );
    #[cfg(not(target_arch = "wasm32"))]
    if detailed {
        let (clip_x, clip_width) = item_rect(range.0, range.1, draw.timeline_x, draw.view);
        draw_recording_progress(draw.painter, item.id, clip_x, y, clip_width);
    }
}

pub fn draw_live_recording_item(draw: &TimelineDraw<'_>, recording: &LiveRecordingDraw, y: f64) {
    let item = &recording.item;
    draw_audio_item_with_waveform(
        draw,
        item,
        (item.start, item.end),
        item.time_offset,
        item.start,
        y,
        WaveformState::Loaded(Some(&recording.waveform)),
        Color::RED5.alpha_multiply(0.65),
        Color::RED1,
        false,
        Color::RED1,
        true,
    );
    draw_waveform_columns(draw, y, Color::RED1);
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_item_with_waveform(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    (start, end): (Time, Time),
    time_offset: Time,
    waveform_start: Time,
    y: f64,
    waveform: WaveformState<'_>,
    fill_color: Color,
    waveform_color: Color,
    selected: bool,
    selected_border_color: Color,
    detailed: bool,
) {
    let (clip_x, clip_width) = item_rect(start, end, draw.timeline_x, draw.view);
    if clip_width <= 0.0 || draw.timeline_width <= 0.0 {
        return;
    }
    let visible_left = draw.timeline_x;
    let visible_right = draw.timeline_x + draw.timeline_width;
    let visible_clip_x = clip_x.max(visible_left);
    let visible_clip_width = ((clip_x + clip_width).min(visible_right) - visible_clip_x).max(0.0);
    if visible_clip_width <= 0.0 {
        return;
    }

    if detailed {
        let marker = if matches!(&item.source, AudioSource::Generator(_)) {
            NaturalEndMarker::plain(start, end)
        } else {
            let real_span = media_real_span(
                start,
                time_offset,
                item.source_duration,
                item.playback_speed,
                item.repeat_strategy,
            );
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
                real_start: real_span.map(|(s, _)| s),
                real_end: real_span.map(|(_, e)| e),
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
                selected_border_color,
            },
        );
        draw_natural_end_marker(
            draw.painter,
            marker,
            draw.timeline_x,
            y,
            draw.view,
            selected_border_color,
        );
    }

    draw_audio_item_waveform(
        draw,
        waveform,
        item,
        (start, end),
        waveform_start,
        clip_x,
        clip_width,
        visible_clip_x,
        visible_clip_width,
        y,
        waveform_color,
        detailed,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_item_waveform(
    draw: &TimelineDraw<'_>,
    waveform: WaveformState<'_>,
    item: &AudioItem,
    (start, end): (Time, Time),
    waveform_start: Time,
    item_clip_x: f64,
    item_clip_width: f64,
    clip_x: f64,
    clip_width: f64,
    y: f64,
    color: Color,
    detailed: bool,
) {
    let mut batch = draw.batch.borrow_mut();
    let baseline = y + TRACK_HEIGHT - 3.0;
    let waveform = match waveform {
        WaveformState::Loading if detailed => {
            batch.animating = true;
            draw_loading_waveform(draw.painter, clip_x, clip_width, y, baseline, draw.animation_seconds);
            return;
        }
        WaveformState::Loaded(Some(wave)) if !wave.peaks.is_empty() && wave.max_peak != 0 => Some(wave),
        _ if detailed => {
            draw.painter.rect_filled(
                rect(
                    clip_x + ITEM_PADDING_X,
                    baseline,
                    (clip_width - ITEM_PADDING_X * 2.0).max(1.0),
                    1.0,
                ),
                0,
                color,
            );
            return;
        }
        _ => None,
    };

    let timeline_x = draw.timeline_x;
    if batch.columns.is_empty() {
        batch.columns = draw.scratch.slice(draw.timeline_width.ceil() as usize, 0.0);
    }
    let first = ((clip_x - timeline_x).floor().max(0.0) as usize).min(batch.columns.len());
    let end_col = ((clip_x + clip_width - timeline_x).ceil().max(0.0) as usize).min(batch.columns.len());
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
    let start_nanos = start.as_nanos_i128();
    let duration_nanos = end.as_nanos_i128() - start_nanos;
    let cps = f64::from(draw.waveform_chunks_per_second);
    let transition_shift = item.start.signed_sub(start);
    for (column, height) in (first..end_col).zip(columns) {
        let bar_left = (timeline_x + column as f64).max(clip_x);
        let bar_right = (timeline_x + column as f64 + 1.0).min(clip_x + clip_width);
        let left_ratio = ((bar_left - item_clip_x) / item_clip_width).clamp(0.0, 1.0);
        let right_ratio = ((bar_right - item_clip_x) / item_clip_width).clamp(0.0, 1.0);
        let left_time = Time::from_nanos_i128(start_nanos + (duration_nanos as f64 * left_ratio).round() as i128);
        let right_time = Time::from_nanos_i128(start_nanos + (duration_nanos as f64 * right_ratio).round() as i128);
        let s_idx = left_time.saturating_sub(waveform_start).as_secs_f64().max(0.0) * cps;
        let e_idx = right_time.saturating_sub(waveform_start).as_secs_f64().max(0.0) * cps;
        let peak = waveform.range(s_idx.min(e_idx), s_idx.max(e_idx));
        let midpoint = Time::from_nanos_i128(
            left_time.as_nanos_i128() + (right_time.as_nanos_i128() - left_time.as_nanos_i128()) / 2,
        )
        .saturating_add(transition_shift);
        let normalized = (peak * f64::from(item.transition_gain(midpoint)) / u8::MAX as f64).clamp(0.0, 1.0);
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
    draw.painter.stroke_segments(segments, Stroke::new(1.0, color));
    batch.columns[touched].fill(0.0);
}

fn draw_loading_waveform(
    painter: &TimelinePainter,
    clip_x: f64,
    clip_width: f64,
    _y: f64,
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
