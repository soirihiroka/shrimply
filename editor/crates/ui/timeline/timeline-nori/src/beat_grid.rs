use crate::audio::beat::{self, BeatMap, BeatState, MarkerKind};
use crate::drawing::decoration::draw_dashed_vertical_line;
use crate::items::TrackKind;
use crate::project::{Project, Time, fraction_as_f64, playback_speed_or_default};
use crate::renderer::{Align2, Color, FontId, Stroke, TimelinePainter, vec2};
use crate::rows::TrackLayout;
use crate::{RULER_HEIGHT, TimelineViewState, row_screen_y, time_to_x, timeline_x};
use std::borrow::Cow;

const BEAT_MIN_SPACING_PX: f64 = 12.0;
const BAR_MIN_SPACING_PX: f64 = 6.0;

#[derive(Clone, Copy)]
struct GridMarker {
    time: Time,
    kind: MarkerKind,
    track_index: usize,
}

pub fn snap_targets(project: &Project, beats: &BeatMap, view: TimelineViewState) -> Vec<Time> {
    markers(project, beats, view, None)
        .into_iter()
        .map(|marker| marker.time)
        .collect()
}

pub(crate) fn draw(
    painter: &TimelinePainter,
    project: &Project,
    layout: &TrackLayout,
    beats: &BeatMap,
    view: TimelineViewState,
    timeline_width: f64,
    content_height: f64,
) {
    let visible_start = Time::from_seconds_f64(view.scroll_seconds.max(0.0));
    let visible_end = Time::from_seconds_f64(
        view.scroll_seconds + timeline_width.max(0.0) * view.seconds_per_pixel,
    );
    let left = timeline_x(view);
    let right = left + timeline_width;
    let bar_stroke = Stroke::new(1.5, Color::new(0.32, 0.90, 0.48, 0.72));
    let beat_stroke = Stroke::new(1.0, Color::new(0.32, 0.90, 0.48, 0.46));
    let dot_color = Color::new(0.42, 0.98, 0.56, 1.0);
    for marker in markers(project, beats, view, Some((visible_start, visible_end))) {
        let x = time_to_x(marker.time.as_secs_f64(), left, view);
        if x < left || x > right {
            continue;
        }
        match marker.kind {
            MarkerKind::Bar => {
                painter.line_segment(
                    [
                        vec2(x as f32, RULER_HEIGHT as f32),
                        vec2(x as f32, content_height as f32),
                    ],
                    bar_stroke,
                );
                if let Some(row) = layout.row_for_track(TrackKind::Audio, marker.track_index) {
                    painter.circle_filled(
                        vec2(x as f32, (row_screen_y(row, view) + 4.0) as f32),
                        2.5,
                        dot_color,
                    );
                }
            }
            MarkerKind::Beat => {
                draw_dashed_vertical_line(
                    painter,
                    x,
                    RULER_HEIGHT,
                    content_height,
                    4.0,
                    4.0,
                    beat_stroke,
                );
            }
        }
    }
    draw_statuses(painter, project, layout, beats, view, left, right);
}

fn markers(
    project: &Project,
    beats: &BeatMap,
    view: TimelineViewState,
    visible_range: Option<(Time, Time)>,
) -> Vec<GridMarker> {
    let mut markers = Vec::new();
    let frame_step =
        panko_core::time_from_frame(1, project.fps).expect("project frame rate must be positive");
    for (track_index, track) in project.audio_tracks.iter().enumerate() {
        for item in &track.items {
            if !item.beat_detection {
                continue;
            }
            let Some(BeatState::Ready(analysis)) = beats.get(&item.id) else {
                continue;
            };
            let speed = fraction_as_f64(playback_speed_or_default(item.playback_speed)).abs();
            if speed <= f64::EPSILON || analysis.sample_rate == 0 {
                continue;
            }
            let beat_spacing_px = analysis.period_frames as f64
                / f64::from(analysis.sample_rate)
                / speed
                / view.seconds_per_pixel;
            let show_beats = beat_spacing_px >= BEAT_MIN_SPACING_PX;
            let show_bars =
                analysis.bar_phase.is_some() && beat_spacing_px * 4.0 >= BAR_MIN_SPACING_PX;
            let (visible_start, visible_end) = visible_range.unwrap_or((item.start, item.end));
            for marker in beat::timeline_markers(item, analysis, visible_start, visible_end) {
                if (marker.kind == MarkerKind::Beat && !show_beats)
                    || (marker.kind == MarkerKind::Bar && !show_bars)
                {
                    continue;
                }
                markers.push(GridMarker {
                    time: marker.time.snapped(frame_step),
                    kind: marker.kind,
                    track_index,
                });
            }
        }
    }
    markers.sort_by(|l, r| {
        l.time
            .cmp(&r.time)
            .then_with(|| priority(r.kind).cmp(&priority(l.kind)))
    });
    markers.dedup_by(|right, left| {
        if right.time == left.time && right.track_index == left.track_index {
            if priority(right.kind) > priority(left.kind) {
                left.kind = right.kind;
            }
            true
        } else {
            false
        }
    });
    markers
}

fn priority(kind: MarkerKind) -> u8 {
    match kind {
        MarkerKind::Beat => 0,
        MarkerKind::Bar => 1,
    }
}

fn draw_statuses(
    painter: &TimelinePainter,
    project: &Project,
    layout: &TrackLayout,
    beats: &BeatMap,
    view: TimelineViewState,
    left: f64,
    right: f64,
) {
    for (track_index, track) in project.audio_tracks.iter().enumerate() {
        let Some(row) = layout.row_for_track(TrackKind::Audio, track_index) else {
            continue;
        };
        let y = row_screen_y(row, view) + 5.0;
        for item in track.items.iter().filter(|item| item.beat_detection) {
            let x = time_to_x(item.start.as_secs_f64(), left, view) + 6.0;
            if x < left || x > right {
                continue;
            }
            let Some((label, color)) = beats.get(&item.id).and_then(|state| match state {
                BeatState::Loading => Some((
                    Cow::Borrowed("Analyzing beats…"),
                    Color::new(0.70, 0.88, 0.74, 1.0),
                )),
                BeatState::LowConfidence => Some((
                    Cow::Borrowed("No reliable beat detected"),
                    Color::new(1.0, 0.70, 0.24, 1.0),
                )),
                BeatState::Failed(error) => Some((
                    Cow::Owned(format!("Beat analysis failed: {error}")),
                    Color::new(1.0, 0.42, 0.34, 1.0),
                )),
                BeatState::Ready(_) => None,
            }) else {
                continue;
            };
            painter.text(
                vec2(x as f32, y as f32),
                Align2::LEFT_TOP,
                label.as_ref(),
                FontId::proportional(10.0),
                color,
            );
        }
    }
}
