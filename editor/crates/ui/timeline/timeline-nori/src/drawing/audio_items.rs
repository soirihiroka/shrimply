use super::super::*;
use super::decoration::*;
use crate::paint::math::preview_media_time_offset;

pub(in crate::drawing) fn draw_audio_item(
    draw: &TimelineDraw<'_>,
    item: &crate::project::AudioItem,
    waveform_start: Time,
    y: f64,
    selected: bool,
) {
    draw_audio_item_into(
        &TimelineDraw {
            waveform_demand: None,
            ..*draw
        },
        item,
        waveform_start,
        y,
        selected,
        true,
    );
    draw_waveform_columns(draw, y, Color::GREEN1);
}

pub(in crate::drawing) fn draw_audio_item_into(
    draw: &TimelineDraw<'_>,
    item: &crate::project::AudioItem,
    waveform_start: Time,
    y: f64,
    selected: bool,
    detailed: bool,
) {
    let waveform = if waveform::supports(item) {
        match draw.waveforms.get(&item.id) {
            Some(value) => WaveformState::Loaded(value.as_ref()),
            None if cfg!(target_arch = "wasm32") => WaveformState::Loaded(None),
            None => {
                if let Some(visible) = draw.waveform_demand {
                    visible.borrow_mut().insert(item.id);
                }
                WaveformState::Loading
            }
        }
    } else {
        WaveformState::Loaded(None)
    };
    let (fill_color, border_color) = match item.live_state() {
        Some(crate::project::LiveClipState::Live) => {
            (Color::RED5.alpha_multiply(0.55), Color::RED1)
        }
        Some(crate::project::LiveClipState::Invalidated) => {
            (Color::ORANGE5.alpha_multiply(0.55), Color::ORANGE1)
        }
        _ => (Color::GREEN5.alpha_multiply(0.55), Color::GREEN1),
    };
    draw_audio_item_with_waveform(
        draw,
        item,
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
    if detailed
        && let Some(progress) = shrimply_editor_state::live_state::recording_progress(item.id)
        && progress > 0.0
    {
        let (clip_x, clip_width) = item_rect(item.start, item.end, draw.timeline_x, draw.view);
        let fill_w = (clip_width * progress.clamp(0.0, 1.0)).max(1.0);
        draw.painter.rect_filled(
            rect(clip_x, y, fill_w, TRACK_HEIGHT),
            4,
            Color::RED4.alpha_multiply(0.45),
        );
    }
}

pub(in crate::drawing) fn draw_live_recording_item(
    draw: &TimelineDraw<'_>,
    recording: &LiveRecordingDraw,
    y: f64,
) {
    draw_audio_item_with_waveform(
        draw,
        &recording.item,
        recording.item.start,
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
pub(in crate::drawing) fn draw_audio_item_with_waveform(
    draw: &TimelineDraw<'_>,
    item: &crate::project::AudioItem,
    waveform_start: Time,
    y: f64,
    waveform: WaveformState<'_>,
    fill_color: Color,
    waveform_color: Color,
    selected: bool,
    selected_border_color: Color,
    detailed: bool,
) {
    let (clip_x, clip_width) = item_rect(item.start, item.end, draw.timeline_x, draw.view);
    if clip_width <= 0.0 || draw.timeline_width <= 0.0 {
        return;
    }

    let clip_end_x = clip_x + clip_width;
    let visible_left = draw.timeline_x;
    let visible_right = draw.timeline_x + draw.timeline_width;
    let visible_clip_x = clip_x.max(visible_left);
    let visible_clip_right = clip_end_x.min(visible_right);
    let visible_clip_width = (visible_clip_right - visible_clip_x).max(0.0);
    if visible_clip_width <= 0.0 || clip_end_x <= visible_left || clip_x >= visible_right {
        return;
    }

    if detailed {
        let marker = if matches!(&item.source, crate::project::AudioSource::Generator(_)) {
            NaturalEndMarker {
                start: item.start,
                end: item.end,
                position: None,
                repeat_interval: None,
                real_start: None,
                real_end: None,
            }
        } else {
            let real_span = media_real_span(
                item.start,
                item.time_offset,
                item.source_duration,
                item.playback_speed,
                item.repeat_strategy,
            );
            NaturalEndMarker {
                start: item.start,
                end: item.end,
                position: media_item_natural_end_position(
                    item.start,
                    item.time_offset,
                    item.source_duration,
                    item.playback_speed,
                    item.repeat_strategy,
                ),
                repeat_interval: media_natural_end_interval(
                    item.source_duration,
                    item.playback_speed,
                    item.repeat_strategy,
                ),
                real_start: real_span.map(|(start, _)| start),
                real_end: real_span.map(|(_, end)| end),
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

pub(in crate::drawing) fn preview_audio_item(
    source: &crate::project::AudioItem,
    start: Time,
    end: Time,
    mode: PreviewTimeMode,
) -> crate::project::AudioItem {
    let mut preview = source.clone();
    if matches!(mode, PreviewTimeMode::Resize) {
        preview.time_offset = preview_media_time_offset(
            source.time_offset,
            source.start,
            start,
            source.playback_speed,
        );
    }
    preview.start = start;
    preview.end = end;
    preview
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_item_waveform(
    draw: &TimelineDraw<'_>,
    waveform: WaveformState<'_>,
    item: &crate::project::AudioItem,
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
    let waveform = match waveform {
        WaveformState::Loading if detailed => {
            batch.animating = true;
            draw_loading_waveform(draw.painter, clip_x, clip_width, y, draw.animation_seconds);
            return;
        }
        WaveformState::Loaded(Some(wave)) if !wave.peaks.is_empty() && wave.max_peak != 0 => {
            Some(wave)
        }
        _ if detailed => {
            draw_empty_waveform(
                draw.painter,
                clip_x,
                clip_width,
                waveform_baseline_y(y),
                color,
            );
            return;
        }
        _ => None,
    };

    // Only touch columns covered by visible clips. All rows and drag previews
    // share one scratch slice, cleared as the painter consumes each batch.
    let timeline_x = draw.timeline_x;
    if batch.columns.is_empty() {
        batch.columns = draw.scratch.slice(draw.timeline_width.ceil() as usize, 0.);
    }
    let first_column = ((clip_x - timeline_x).floor().max(0.0) as usize).min(batch.columns.len());
    let end_column =
        ((clip_x + clip_width - timeline_x).ceil().max(0.0) as usize).min(batch.columns.len());
    if first_column >= end_column {
        return;
    }
    batch.touched = if batch.touched.is_empty() {
        first_column..end_column
    } else {
        batch.touched.start.min(first_column)..batch.touched.end.max(end_column)
    };
    let columns = &mut batch.columns[first_column..end_column];
    let Some(waveform) = waveform else {
        for column in columns {
            *column = (*column).max(1.0);
        }
        return;
    };
    let max_height = TRACK_HEIGHT - 6.0;
    let item_duration_nanos = item.end.as_nanos_i128() - item.start.as_nanos_i128();
    for (column, height) in (first_column..end_column).zip(columns) {
        let bar_left = (timeline_x + column as f64).max(clip_x);
        let bar_right = (timeline_x + column as f64 + 1.0).min(clip_x + clip_width);
        let left_ratio = ((bar_left - item_clip_x) / item_clip_width).clamp(0.0, 1.0);
        let right_ratio = ((bar_right - item_clip_x) / item_clip_width).clamp(0.0, 1.0);
        let left_time = Time::from_nanos_i128(
            item.start.as_nanos_i128() + (item_duration_nanos as f64 * left_ratio).round() as i128,
        );
        let right_time = Time::from_nanos_i128(
            item.start.as_nanos_i128() + (item_duration_nanos as f64 * right_ratio).round() as i128,
        );
        let peak = waveform_peak_for_timeline_range(
            waveform,
            waveform_start,
            left_time,
            right_time,
            draw.waveform_chunks_per_second,
        );
        let midpoint = Time::from_nanos_i128(
            left_time.as_nanos_i128()
                + (right_time.as_nanos_i128() - left_time.as_nanos_i128()) / 2,
        );
        let normalized = absolute_waveform_height(peak * f64::from(item.transition_gain(midpoint)));
        if normalized == 0.0 {
            continue;
        }
        *height = (*height).max((normalized.sqrt() * max_height).max(1.0) as f32);
    }
}

pub(in crate::drawing) fn draw_waveform_columns(draw: &TimelineDraw<'_>, y: f64, color: Color) {
    let mut batch = draw.batch.borrow_mut();
    let touched = std::mem::take(&mut batch.touched);
    if touched.is_empty() {
        return;
    }
    let baseline = waveform_baseline_y(y) as f32;
    let segments = touched
        .clone()
        .zip(&batch.columns[touched.clone()])
        .filter_map(|(column, &height)| {
            if height <= 0.0 {
                return None;
            }
            let x = (draw.timeline_x + column as f64 + 0.5) as f32;
            Some([vec2(x, baseline - height), vec2(x, baseline)])
        });
    draw.painter
        .stroke_segments(segments, Stroke::new(1.0, color));
    batch.columns[touched].fill(0.);
}

pub(in crate::drawing) fn waveform_peak_for_timeline_range(
    waveform: &waveform::Waveform,
    waveform_start: Time,
    timeline_start: Time,
    timeline_end: Time,
    waveform_chunks_per_second: u32,
) -> f64 {
    let item_start = timeline_start.saturating_sub(waveform_start);
    let item_end = timeline_end.saturating_sub(waveform_start);
    let start_index = item_start.as_secs_f64().max(0.0) * f64::from(waveform_chunks_per_second);
    let end_index = item_end.as_secs_f64().max(0.0) * f64::from(waveform_chunks_per_second);
    let left = start_index.min(end_index);
    let right = start_index.max(end_index);
    waveform.range(left, right)
}

pub(in crate::drawing) fn absolute_waveform_height(peak: f64) -> f64 {
    (peak / u8::MAX as f64).clamp(0.0, 1.0)
}

pub(in crate::drawing) fn waveform_baseline_y(y: f64) -> f64 {
    y + TRACK_HEIGHT - 3.0
}

pub(in crate::drawing) fn draw_empty_waveform(
    painter: &TimelinePainter,
    clip_x: f64,
    clip_width: f64,
    baseline_y: f64,
    color: Color,
) {
    painter.rect_filled(
        rect(
            clip_x + ITEM_PADDING_X,
            baseline_y,
            (clip_width - ITEM_PADDING_X * 2.0).max(1.0),
            1.0,
        ),
        0,
        color,
    );
}

pub(in crate::drawing) fn draw_loading_waveform(
    painter: &TimelinePainter,
    clip_x: f64,
    clip_width: f64,
    y: f64,
    animation_seconds: f64,
) {
    let left = clip_x + ITEM_PADDING_X;
    let width = (clip_width - ITEM_PADDING_X * 2.0).max(1.0);
    let baseline_y = waveform_baseline_y(y);
    painter.rect_filled(
        rect(left, baseline_y, width, 1.0),
        0,
        Color::new(0.42, 0.58, 0.48, 1.0),
    );

    let bar_width = 4.0f64.min(width);
    let bar_spacing = 8.0;
    let bar_count = ((width / bar_spacing).ceil() as usize).clamp(8, 240);
    for index in 0..bar_count {
        let mut bar_x = left + index as f64 * bar_spacing;
        if bar_x > left + width - bar_width {
            bar_x = left + width - bar_width;
        }
        if bar_x > left + width {
            break;
        }
        draw_loading_waveform_bar(
            painter,
            bar_x.min(left + width - bar_width),
            bar_width,
            left,
            y,
            animation_seconds,
        );
    }
}

pub(in crate::drawing) fn draw_loading_waveform_bar(
    painter: &TimelinePainter,
    x: f64,
    width: f64,
    wave_origin: f64,
    y: f64,
    animation_seconds: f64,
) {
    let phase = ((x - wave_origin) / 34.0 - animation_seconds * 1.4) * std::f64::consts::TAU;
    let pulse = (phase.sin() + 1.0) * 0.5;
    let height = 3.0 + pulse * (TRACK_HEIGHT - 15.0).max(1.0);
    let baseline_y = waveform_baseline_y(y);
    painter.rect_filled(
        rect(x, baseline_y - height, width.max(1.0), height),
        0,
        Color::new(0.56, 0.78, 0.64, (0.32 + 0.68 * pulse) as f32),
    );
}
