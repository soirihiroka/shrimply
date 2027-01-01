use super::decoration::*;
use crate::audio::waveform;
use crate::draw_state::{
    LiveRecordingDraw, NaturalEndMarker, PreviewTimeMode, TimelineDraw, WaveformState,
};
use crate::geometry::rect;
use crate::items::shifted_media_source_offset;
use crate::math::{item_rect, time_to_x};
use crate::metrics::*;
use crate::playback_performance::ClipCacheState;
use crate::project::{
    AudioItem, AudioSource, CanvasSize, CommentColor, ItemAddress, Time, TransitionSide, VideoItem,
    VideoItemContent, generated_item_keyframe_span, generated_item_natural_span, media_real_span,
    video_media_span, video_natural_end_interval, video_natural_end_position,
};
use crate::renderer::{Color, Painter, Rect, Stroke, vec2};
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
        VideoItemContent::Asciinema(_) => "utilities-terminal-symbolic",
        VideoItemContent::Pdf(_) => "rich-text-symbolic",
        VideoItemContent::Manim(_) => "manim-symbolic",
        VideoItemContent::Ebi(_) => "code-symbolic",
        VideoItemContent::Blender(_) => "blender-symbolic",
        VideoItemContent::WebAnimation(_) => "code-symbolic",
        VideoItemContent::Browser { .. } => "network-server-symbolic",
        VideoItemContent::FoldedSequence(_) => "layers-and-objects-symbolic",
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
        rect(clip_x, y, clip_width, draw.view.track_height),
        fill,
        if selected {
            border
        } else {
            draw.theme.sidebar_border
        },
        draw.theme.view_bg,
        text,
    );
}

#[derive(Clone, Copy)]
enum VideoCacheStyle {
    Unstyled,
    Cold,
    State(ClipCacheState),
}

fn uses_preview_cache(content: &VideoItemContent) -> bool {
    matches!(
        content,
        VideoItemContent::Media
            | VideoItemContent::Live(_)
            | VideoItemContent::Image
            | VideoItemContent::LayeredImage(_)
            | VideoItemContent::Background(_)
            | VideoItemContent::Svg
            | VideoItemContent::Pdf(_)
            | VideoItemContent::Gif
            | VideoItemContent::AnimatedImage
            | VideoItemContent::Asciinema(_)
            | VideoItemContent::Ebi(_)
    )
}

fn draw_clip_cache_indicator(
    painter: &Painter<'_>,
    bounds: Rect,
    state: ClipCacheState,
    enabled: bool,
) {
    let inset = f64::from(ITEM_BORDER_STROKE_WIDTH);
    let inner_width = f64::from(bounds.width()) - inset * 2.0;
    let inner_height = f64::from(bounds.height()) - inset * 2.0;
    if inner_width <= 0.0 || inner_height <= 0.0 {
        return;
    }
    let inner_x = f64::from(bounds.min.x) + inset;
    let inner_y = f64::from(bounds.min.y) + inset;
    let (bar_color, bar_height): (Color, f64) = match state {
        ClipCacheState::Warming => (Color::YELLOW3, 2.0),
        ClipCacheState::Cached => (Color::GREEN3, 2.0),
        ClipCacheState::Active => (Color::ACCENT_TEAL_STANDALONE_DARK, 2.5),
    };
    if enabled && state == ClipCacheState::Active {
        painter.rect_filled(
            rect(inner_x, inner_y, inner_width, inner_height),
            0.,
            Color::ACCENT_TEAL_STANDALONE_DARK.alpha_multiply(0.14),
        );
    }
    let bar_color = if enabled {
        bar_color
    } else {
        bar_color.alpha_multiply(0.5)
    };
    painter.rect_filled(
        rect(inner_x, inner_y, inner_width, bar_height.min(inner_height)),
        0.,
        bar_color,
    );
}

fn draw_video_item_styled(
    draw: &TimelineDraw<'_>,
    marker: NaturalEndMarker,
    icon: Icon,
    y: f64,
    selected: bool,
    enabled: bool,
    cache_style: VideoCacheStyle,
) -> (f64, f64) {
    let (clip_x, clip_width) = item_rect(marker.start, marker.end, draw.timeline_x, draw.view);
    let bounds = rect(clip_x, y, clip_width, draw.view.track_height);
    let is_cold = matches!(cache_style, VideoCacheStyle::Cold);
    let (fill, accent) = if enabled {
        let fill = if is_cold {
            Color::BLUE5.alpha_multiply(0.62)
        } else {
            Color::BLUE5
        };
        (fill, Color::BLUE1)
    } else {
        let fill_alpha = if is_cold { 0.32 } else { 0.4 };
        (
            Color::BLUE5.alpha_multiply(fill_alpha),
            Color::BLUE1.alpha_multiply(0.5),
        )
    };
    draw_timed_item_box(draw, marker, bounds, fill, selected, accent);
    if let VideoCacheStyle::State(state) = cache_style {
        draw_clip_cache_indicator(draw.painter, bounds, state, enabled);
    }
    draw_item_icon(draw.painter, bounds, icon, accent);
    (clip_x, clip_width)
}

pub fn draw_video_item(
    draw: &TimelineDraw<'_>,
    marker: NaturalEndMarker,
    icon: Icon,
    y: f64,
    selected: bool,
    enabled: bool,
) -> (f64, f64) {
    draw_video_item_styled(
        draw,
        marker,
        icon,
        y,
        selected,
        enabled,
        VideoCacheStyle::Unstyled,
    )
}

const SEQUENCE_HEADER: f32 = ITEM_ICON_SIZE + ITEM_BORDER_STROKE_WIDTH;

fn draw_sequence_name(draw: &TimelineDraw<'_>, id: uuid::Uuid, mut bounds: Rect, color: Color) {
    if let Some(name) = draw.project.sequence_name(id) {
        bounds.min.x += ITEM_ICON_SIZE + ITEM_ICON_PADDING;
        draw_label(draw.painter, bounds, &name, color);
    }
}

pub fn draw_video_clip(
    draw: &TimelineDraw<'_>,
    item: &VideoItem,
    address: &ItemAddress,
    y: f64,
    selected: bool,
    focused_transition: Option<&(ItemAddress, TransitionSide)>,
    transition_drag: Option<&TransitionDrag>,
) {
    let events = source_events::for_item(item, draw.project.canvas_size);
    let source_dur = events
        .as_deref()
        .map_or(item.source_duration, |e| e.source_duration());
    let enabled = crate::items::video_item_enabled(item);
    let cache_style = if cfg!(not(target_arch = "wasm32")) && uses_preview_cache(&item.content) {
        match draw.performance.clip_cache_state(item.id) {
            Some(state) => VideoCacheStyle::State(state),
            None => VideoCacheStyle::Cold,
        }
    } else {
        VideoCacheStyle::Unstyled
    };
    let span = draw_video_item_styled(
        draw,
        video_marker(item, source_dur),
        video_item_icon(&item.content),
        y,
        selected,
        enabled,
        cache_style,
    );
    let bounds = rect(span.0, y, span.1, draw.view.track_height);
    #[cfg(not(target_arch = "wasm32"))]
    draw_live_playback_lock(draw.painter, item, bounds);
    if item.is_live() {
        draw_recording_progress(draw.painter, item.id, bounds);
    }
    if let VideoItemContent::FoldedSequence(reference) = item.content {
        let color = if enabled {
            Color::BLUE1
        } else {
            Color::BLUE1.alpha_multiply(0.5)
        };
        draw_sequence_name(draw, reference.sequence_id, bounds, color);
    }
    if let Some(events) = events {
        draw_source_events(draw, item, &events, y);
        crate::cues::draw(draw, item.id, item.into(), &events.index.cues, y);
    }
    if !item.markers.is_empty() {
        draw_clip_markers(
            draw,
            item.start,
            item.end,
            item.time_offset,
            item.animation_time_offset,
            &item.playback_speed,
            &item.markers,
            y,
        );
    }
    if !matches!(
        item.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
    ) {
        draw_item_transitions(
            draw,
            address,
            (item.start, item.end),
            (
                item.transitions.intro.as_ref().map(|v| v.duration),
                item.transitions.outro.as_ref().map(|v| v.duration),
            ),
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
            shifted_media_source_offset(
                source.time_offset,
                source.start,
                start,
                source.animation_time_offset,
                &source.playback_speed,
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
            animation_offset,
            source_duration,
            &source.playback_speed,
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

fn draw_source_events(draw: &TimelineDraw<'_>, item: &VideoItem, events: &Events, y: f64) {
    let (start, end) = (item.start, item.end);
    let (from, to) = crate::math::visible_item_times(draw.view, draw.timeline_width);
    let mut cursor = from.max(start);
    let visible_end = to.min(end);
    let pixel = Time {
        seconds: panko_core::fraction_from_f64(draw.view.seconds_per_pixel),
    };
    if pixel <= Time::ZERO {
        return;
    }
    let timing = crate::project::GeneratedEventTiming::from(item);
    let top = (y + 2.0) as f32;
    let bottom = (y + draw.view.track_height - 2.0) as f32;
    let segments = std::iter::from_fn(|| {
        while cursor < visible_end {
            let next = crate::project::generated_event_neighbors(
                &timing,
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
    draw.painter.stroke_segments(
        segments,
        Stroke::new(1.0, Color::BLUE1.alpha_multiply(0.65)),
    );
}

pub(crate) fn audio_colors(item: &AudioItem) -> (Color, Color) {
    let (fill, accent) = match item.live_state() {
        Some(crate::project::LiveClipState::Live) => (Color::RED5, Color::RED1),
        Some(crate::project::LiveClipState::Invalidated) => (Color::ORANGE5, Color::ORANGE1),
        _ => (Color::GREEN5, Color::GREEN1),
    };
    let fill_color = fill.alpha_multiply(0.55);
    if item.enabled {
        (fill_color, accent)
    } else {
        (fill_color.alpha_multiply(0.4), accent.alpha_multiply(0.5))
    }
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
) {
    let waveform = if waveform::supports(item) {
        let sequence = item.needs_project_mix();
        let state = if sequence && !draw.waveforms.contains_key(&item.id) {
            WaveformState::Loading
        } else {
            WaveformState::lookup(draw.waveforms, item.id)
        };
        if (matches!(state, WaveformState::Loading)
            || (sequence && cfg!(not(target_arch = "wasm32"))))
            && let Some(visible) = draw.waveform_demand
        {
            visible.borrow_mut().insert(item.id);
        }
        state
    } else {
        WaveformState::Loaded(None)
    };
    let (fill_color, accent) = audio_colors(item);
    let (clip_x, clip_width) = draw_audio_body(
        draw,
        item,
        range,
        time_offset,
        waveform_start,
        y,
        waveform,
        fill_color,
        accent,
        selected,
        detailed,
    );
    let bounds = rect(clip_x, y, clip_width, draw.view.track_height);
    let mut label = bounds;
    if let AudioSource::Keyboard(k) = &item.source {
        label.max.y = label.top() + SEQUENCE_HEADER;
        let mut title = label;
        if k.notes.is_empty() {
            title.min.x += ITEM_ICON_SIZE + ITEM_ICON_PADDING;
        }
        draw_label(draw.painter, title, k.title(), accent);
        if !k.notes.is_empty() {
            let low = k.notes.iter().map(|n| n.pitch).min().unwrap();
            let high = k.notes.iter().map(|n| n.pitch).max().unwrap();
            let rows = f64::from(high - low);
            let step = (draw.view.track_height - f64::from(SEQUENCE_HEADER) - 5.) / rows.max(8.);
            let scale = clip_width
                / range
                    .1
                    .saturating_sub(range.0)
                    .as_secs_f64()
                    .max(f64::EPSILON);
            let start = clip_x - time_offset.as_secs_f64() * scale;
            let painter = draw.painter.with_clip_rect(bounds);
            for n in &k.notes {
                let x = start + k.time(n.start).as_secs_f64() * scale;
                let w = k.time(n.length).as_secs_f64() * scale;
                let top = y
                    + (draw.view.track_height + f64::from(SEQUENCE_HEADER)) / 2.
                    + (f64::from(high - n.pitch) - rows / 2.) * step;
                painter.rect_filled(
                    rect(x, top - 1., (w - 1.).max(1.), step.clamp(1.5, 3.)),
                    0.75,
                    accent,
                );
            }
        }
    } else if let AudioSource::FoldedSequence(reference) = item.source {
        label.max.y = label.top() + SEQUENCE_HEADER;
        draw_sequence_name(draw, reference.sequence_id, label, accent);
    } else if detailed {
        draw_recording_progress(draw.painter, item.id, bounds);
    }
    let icon = if detailed
        && matches!(waveform, WaveformState::Loading)
        && !matches!(item.source, AudioSource::FoldedSequence(_))
    {
        None
    } else if item.audio_generation.is_some() {
        Some(Icon("magic-wand-symbolic"))
    } else {
        match &item.source {
            AudioSource::FoldedSequence(_) => Some(Icon("layers-and-objects-symbolic")),
            AudioSource::Tts(_) => Some(Icon("font-x-generic-symbolic")),
            AudioSource::Keyboard(k) if k.notes.is_empty() => Some(Icon("sound-symbolic")),
            AudioSource::Generator(_) | AudioSource::Ebi(_) => Some(Icon("sound-symbolic")),
            _ => None,
        }
    };
    if let Some(icon) = icon {
        draw_item_icon(draw.painter, label, icon, accent);
    }
    if !item.markers.is_empty() {
        draw_clip_markers(
            draw,
            range.0,
            range.1,
            time_offset,
            range.0.signed_sub(waveform_start),
            &item.playback_speed,
            &item.markers,
            y,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clip_markers(
    draw: &TimelineDraw<'_>,
    start: Time,
    end: Time,
    time_offset: Time,
    keyframe_origin: Time,
    playback_speed: &crate::project::PlaybackSpeed,
    markers: &[crate::project::ClipMarker],
    y: f64,
) {
    let origin = draw.view.timeline_x();
    for marker in markers {
        for at in crate::project::clip_marker_timeline_times(
            start,
            end,
            time_offset,
            keyframe_origin,
            playback_speed,
            marker.at,
        ) {
            let x = time_to_x(at.as_secs_f64(), origin, draw.view) as f32;
            if x < origin as f32 - 8.0 || x > (origin + draw.timeline_width) as f32 + 8.0 {
                continue;
            }
            let (_, accent) = comment_colors(marker.color);
            let top = (y + 3.0) as f32;
            draw.painter
                .rect_filled(Rect::from_xywh(x - 3.0, top, 6.0, 7.0), 1.5, accent);
            draw.painter.stroke_segments(
                [[
                    panko::vec2(x, top + 7.0),
                    panko::vec2(x, (y + draw.view.track_height - 3.0) as f32),
                ]],
                nori_ui::canvas::Stroke::new(1.0, accent.alpha_multiply(0.55)),
            );
        }
    }
}

pub fn draw_audio_preview(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    range: (Time, Time),
    mode: PreviewTimeMode,
    y: f64,
) {
    let (time_offset, waveform_start) = match mode {
        PreviewTimeMode::Move => (item.time_offset, range.0),
        PreviewTimeMode::Resize => (
            shifted_media_source_offset(
                item.time_offset,
                item.start,
                range.0,
                Time::ZERO,
                &item.playback_speed,
            ),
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
        false,
        true,
    );
    draw_waveform_columns(draw, y, Color::GREEN1);
}

pub fn draw_live_recording_item(draw: &TimelineDraw<'_>, recording: &LiveRecordingDraw, y: f64) {
    let item = &recording.item;
    draw_audio_body(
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
        true,
    );
    draw_waveform_columns(draw, y, Color::RED1);
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_body(
    draw: &TimelineDraw<'_>,
    item: &AudioItem,
    (start, end): (Time, Time),
    time_offset: Time,
    waveform_start: Time,
    y: f64,
    waveform: WaveformState<'_>,
    fill_color: Color,
    accent: Color,
    selected: bool,
    detailed: bool,
) -> (f64, f64) {
    let (clip_x, clip_width) = item_rect(start, end, draw.timeline_x, draw.view);
    if clip_width <= 0.0 || draw.timeline_width <= 0.0 {
        return (clip_x, clip_width);
    }
    let visible_clip_x = clip_x.max(draw.timeline_x);
    let visible_clip_width = ((clip_x + clip_width).min(draw.timeline_x + draw.timeline_width)
        - visible_clip_x)
        .max(0.0);
    if visible_clip_width <= 0.0 {
        return (clip_x, clip_width);
    }

    if detailed {
        draw_timed_item_box(
            draw,
            NaturalEndMarker::for_audio(
                item,
                start,
                end,
                time_offset,
                start.signed_sub(waveform_start),
            ),
            rect(clip_x, y, clip_width, draw.view.track_height),
            fill_color,
            selected,
            accent,
        );
    }

    if matches!(item.source, AudioSource::Keyboard(_)) {
        return (clip_x, clip_width);
    }
    let mut batch = draw.batch.borrow_mut();
    let baseline = y + draw.view.track_height - 3.0;
    let header = if matches!(item.source, AudioSource::FoldedSequence(_)) {
        SEQUENCE_HEADER
    } else {
        0.
    };
    let waveform = match waveform {
        WaveformState::Loading if detailed => {
            let mut body = rect(
                visible_clip_x,
                y,
                visible_clip_width,
                draw.view.track_height,
            );
            body.min.y += header;
            if let Some(bounds) = crate::math::waveform_spinner_bounds(body, draw.track_bounds) {
                batch.animating = true;
                nori_ui::spinner::draw_styled(
                    draw.painter.canvas(),
                    bounds,
                    draw.theme.view_fg,
                    nori_ui::Spinner::default().0,
                    draw.spinner_style,
                );
            }
            return (clip_x, clip_width);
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
                0.,
                accent,
            );
            return (clip_x, clip_width);
        }
        _ => None,
    };

    let Some(waveform) = waveform else {
        batch.draws.push(crate::draw_state::WaveformDraw::Flat {
            x: visible_clip_x,
            width: visible_clip_width,
        });
        return (clip_x, clip_width);
    };
    let start_secs = start.as_secs_f64();
    let dur_over_width = end.signed_sub(start).as_secs_f64() / clip_width;
    let wave_start_secs = waveform_start.as_secs_f64();
    let cps = f64::from(draw.waveform_chunks_per_second);
    let vis_right = visible_clip_x + visible_clip_width;
    let left_secs = start_secs + (visible_clip_x - clip_x).clamp(0.0, clip_width) * dur_over_width;
    let right_secs = start_secs + (vis_right - clip_x).clamp(0.0, clip_width) * dur_over_width;
    let bin_start = ((left_secs - wave_start_secs) * cps) as f32;
    let bin_end = ((right_secs - wave_start_secs) * cps) as f32;
    let vis_span = right_secs - left_secs;
    let shift = item.start.signed_sub(start).as_secs_f64();
    let time_to_u = |t: Time| {
        if vis_span.abs() <= 1e-12 {
            0.0
        } else {
            ((t.as_secs_f64() - shift - left_secs) / vis_span) as f32
        }
    };
    let fade_curve = |interp: crate::project::Interpolation| {
        if interp == crate::project::Interpolation::Linear {
            0.0
        } else {
            let mid = interp.value(0.5);
            if mid < 0.4 {
                1.0
            } else if mid > 0.6 {
                2.0
            } else {
                3.0
            }
        }
    };
    let (in_start, in_end, in_curve) =
        item.transitions
            .intro
            .as_ref()
            .map_or((0.0, 0.0, 0.0), |t| {
                (
                    time_to_u(item.start),
                    time_to_u(item.start.saturating_add(t.duration)),
                    fade_curve(t.interpolation),
                )
            });
    let (out_start, out_end, out_curve) =
        item.transitions
            .outro
            .as_ref()
            .map_or((1.0, 1.0, 0.0), |t| {
                (
                    time_to_u(item.end.saturating_sub(t.duration)),
                    time_to_u(item.end),
                    fade_curve(t.interpolation),
                )
            });
    let (key, samples) = waveform.gpu_pyramid();
    batch.draws.push(crate::draw_state::WaveformDraw::Gpu {
        top: y as f32 + header,
        x: visible_clip_x,
        width: visible_clip_width,
        values: ika::gpu::scene::LayerValues::with_key(
            std::sync::Arc::clone(key),
            std::sync::Arc::clone(samples),
        ),
        bin_count: waveform.peaks.len() as u32,
        bin_range: [bin_start, bin_end],
        fades: [in_start, in_end, out_start, out_end],
        fade_curves: [in_curve, out_curve],
    });
    (clip_x, clip_width)
}

pub fn draw_waveform_columns(draw: &TimelineDraw<'_>, y: f64, color: Color) {
    let mut batch = draw.batch.borrow_mut();
    if batch.draws.is_empty() {
        return;
    }
    let baseline = y + draw.view.track_height - 3.0;
    for item in batch.draws.drain(..) {
        match item {
            crate::draw_state::WaveformDraw::Flat { x, width } => {
                draw.painter
                    .rect_filled(rect(x, baseline - 1.0, width.max(1.0), 1.0), 0., color);
            }
            crate::draw_state::WaveformDraw::Gpu {
                top,
                x,
                width,
                values,
                bin_count,
                bin_range,
                fades,
                fade_curves,
            } => {
                draw.painter.canvas().audio_waveform(
                    ika::draw::rect([
                        x as f32,
                        top,
                        (x + width) as f32,
                        (y + draw.view.track_height) as f32,
                    ]),
                    ika::gpu::canvas::AudioWaveform {
                        values,
                        bin_count,
                        bin_range,
                        color,
                        style: ika::gpu::canvas::AudioWaveformStyle::Timeline {
                            fades,
                            fade_curves,
                        },
                    },
                );
            }
        }
    }
}
