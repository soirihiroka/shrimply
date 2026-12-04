use crate::{drawing::row_screen_y, geometry::ruler_scale, view::TimelineViewState};
use panko_core::{Fraction, fraction_as_f64};

const TARGET_TICK_PIXELS: f64 = 120.0;

pub fn track_index_width(project: &super::Project) -> f64 {
    use super::TrackKind::{Audio, Caption, Comment, Video};

    let font = super::FontId::proportional(super::LABEL_FONT_SIZE).skia_font();
    let glyph_width = |character: char| {
        let (advance, bounds) = font.measure_str(character.encode_utf8(&mut [0; 4]), None);
        advance.max(bounds.right) - bounds.left.min(0.0)
    };
    let digit_width = "0123456789"
        .chars()
        .map(glyph_width)
        .fold(0.0_f32, f32::max);
    [
        (Video, project.video_tracks.len()),
        (Audio, project.audio_tracks.len()),
        (Caption, project.caption_tracks.len()),
        (Comment, project.comment_tracks.len()),
    ]
    .into_iter()
    .filter_map(|(kind, count)| {
        let index = count.checked_sub(1)?;
        let digits = index.checked_ilog10().unwrap_or(0) + 1;
        let prefix = super::track_controls::track_index_prefix(kind);
        let prefix_width = glyph_width(prefix);
        Some(
            2.0 * super::TRACK_INDEX_PADDING
                + f64::from((prefix_width + digits as f32 * digit_width).ceil()),
        )
    })
    .fold(super::MIN_TRACK_INDEX_WIDTH, f64::max)
}

pub fn track_label_width(index_width: f64, controls_progress: f64) -> f64 {
    index_width
        + super::TRACK_LABEL_BUTTON_GAP
        + super::TRACK_LABEL_BUTTON_STRIDE * (1.0 + 2.0 * controls_progress)
}

pub fn track_button_bounds(
    view: TimelineViewState,
    row: usize,
    action: super::TrackLabelAction,
) -> Option<super::canvas::Rect> {
    use super::TrackLabelAction;
    let progress = view.track_controls_progress;
    let slot = match action {
        TrackLabelAction::Toggle if progress >= 1.0 => 0.0,
        TrackLabelAction::Add if progress >= 1.0 => 1.0,
        TrackLabelAction::AudioRecord | TrackLabelAction::VideoRecord => 2.0 * progress,
        _ => return None,
    };
    Some(super::rect(
        view.track_index_width
            + super::TRACK_LABEL_BUTTON_GAP
            + slot * super::TRACK_LABEL_BUTTON_STRIDE,
        track_label_button_y(row_screen_y(row, view)),
        super::TRACK_LABEL_BUTTON_SIZE,
        super::TRACK_LABEL_BUTTON_SIZE,
    ))
}

pub fn nice_tick_step(seconds_per_pixel: Fraction) -> Fraction {
    // Preserve the desktop ruler's rounding at visual zoom thresholds. Only
    // spacing selection uses drawing coordinates; tick timestamps stay exact.
    let raw = (fraction_as_f64(seconds_per_pixel) * TARGET_TICK_PIXELS).max(0.001);
    let magnitude = 10_f64.powf(raw.log10().floor());
    for multiplier in [1.0, 2.0, 5.0, 10.0] {
        let step = magnitude * multiplier;
        if step >= raw {
            return Fraction::from(step);
        }
    }
    Fraction::from(magnitude * 10.0)
}

pub fn item_rect(
    start: panko_core::Time,
    end: panko_core::Time,
    x: f64,
    view: TimelineViewState,
) -> (f64, f64) {
    let scale = ruler_scale(view);
    let left = scale.time_to_x(start, x);
    let right = scale.time_to_x(end, x);
    (left, (right - left).max(super::MIN_ITEM_PIXEL_WIDTH))
}

pub fn preview_media_time_offset(
    offset: panko_core::Time,
    old_start: panko_core::Time,
    new_start: panko_core::Time,
    playback_speed: Fraction,
) -> panko_core::Time {
    offset.saturating_add(super::project::scaled_time_delta(
        new_start.signed_sub(old_start),
        playback_speed,
    ))
}

fn track_label_button_y(row_y: f64) -> f64 {
    row_y + ((super::TRACK_HEIGHT - super::TRACK_LABEL_BUTTON_SIZE) / 2.0).max(0.0)
}
