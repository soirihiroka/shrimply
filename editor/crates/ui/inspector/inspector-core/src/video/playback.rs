use panko_core::{Fraction, fraction_is_finite};
use serde_json::json;
use shrimply_project_document::project::{
    ClipFrameRate, MAX_MOTION_BLUR_SAMPLES, MAX_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
    MAX_MOTION_BLUR_SHUTTER_PHASE_DEGREES, MIN_MOTION_BLUR_SAMPLES,
    MIN_MOTION_BLUR_SHUTTER_ANGLE_DEGREES, MIN_MOTION_BLUR_SHUTTER_PHASE_DEGREES, RepeatStrategy,
    Time, VideoItem, VideoItemContent, VisualMotionBlur, default_playback_speed,
    frame_rate_choices, native_playback_fps,
};

use crate::{
    BasicInspectorAction, ControlKind, InspectorControl, InspectorItem, InspectorSection,
    NumberSpec,
};

use super::VideoReset;

pub(crate) fn card(item: &VideoItem) -> InspectorItem {
    let (mut section, mut fractions, mut values) =
        (InspectorSection::default(), Vec::new(), Vec::new());
    if item.supports_playback_speed() {
        let value =
            shrimply_project_document::project::playback_speed_or_default(item.playback_speed);
        section.add(speed_control(value).live_commit("video-speed"));
        fractions.push(("/playback_speed", default_playback_speed()));
    }
    section.add(frame_rate("/frame_rate_limit", item.frame_rate_limit()));
    fractions.push(("/frame_rate_limit", native_playback_fps()));
    if !matches!(item.content, VideoItemContent::Ebi(_)) {
        section.add(repeat_control(item.repeat_strategy).immediate_commit("video-repeat"));
        values.push(("/repeat_strategy".into(), json!(RepeatStrategy::default())));
    }
    InspectorItem::new("playback", "Playback", section).reset(BasicInspectorAction::ResetVideo(
        VideoReset {
            values,
            fractions,
            commit_name: "reset-video-playback",
            ..Default::default()
        },
    ))
}

pub fn speed_control(value: Fraction) -> InspectorControl {
    InspectorControl::new(ControlKind::Fraction, "/playback_speed", "Speed")
        .components(vec![
            panko_core::fraction_numerator(value).to_string(),
            panko_core::fraction_denominator(value).to_string(),
        ])
        .number(NumberSpec {
            drag_step: 0.05,
            digits: 2,
            unit: "x",
            ..NumberSpec::default()
        })
        .width_characters(9)
}

pub(super) fn set_fraction(
    item: &mut VideoItem,
    path: &str,
    value: Fraction,
) -> Result<bool, String> {
    if !fraction_is_finite(value) {
        return Err("video fraction must be finite".into());
    }
    match path {
        "/playback_speed" => {
            let value = shrimply_project_document::project::playback_speed_or_default(value);
            if item.playback_speed == value {
                return Ok(false);
            }
            let neg = shrimply_project_document::project::playback_speed_is_negative;
            let zero = shrimply_project_document::project::playback_speed_is_zero;
            if !zero(item.playback_speed) && !zero(value) && neg(item.playback_speed) != neg(value)
            {
                item.time_offset =
                    shrimply_project_document::project::video_source_time_at(item, item.end)
                        .unwrap_or(if neg(value) {
                            item.source_duration
                        } else {
                            Time::ZERO
                        });
            }
            item.playback_speed = value;
        }
        "/frame_rate_limit" => {
            if value < native_playback_fps() {
                return Err("video frame rate must be nonnegative".into());
            }
            if item.frame_rate_limit() == value {
                return Ok(false);
            }
            item.frame_rate_limit = Some(ClipFrameRate(value));
        }
        _ => return Err(format!("unsupported video fraction field: {path}")),
    }
    Ok(true)
}

fn frame_rate(path: &str, fps: Fraction) -> InspectorControl {
    let native = native_playback_fps();
    let choices = std::iter::once((fraction_text(native), "Native".into())).chain(
        frame_rate_choices(fps)
            .into_iter()
            .filter(|(rate, _)| *rate != native)
            .map(|(rate, label)| (fraction_text(rate), label)),
    );
    crate::selector::selector(path, "Frame rate", fraction_text(fps), choices)
        .immediate_commit("video-frame-rate")
}

pub fn repeat_control(strategy: RepeatStrategy) -> InspectorControl {
    crate::present::choice(
        "/repeat_strategy",
        "Repeat",
        crate::present::enum_text(strategy),
        &[
            ("repeat", "Repeat"),
            ("ping_pong", "Ping Pong"),
            ("hold", "Hold"),
            ("empty", "Empty"),
        ],
        "",
    )
}

pub fn motion_blur(item: &VideoItem) -> InspectorItem {
    let mb = &item.motion_blur;
    let mut section = InspectorSection::default();
    section.add(crate::present::toggle(
        "/motion_blur/enabled",
        "Enabled",
        mb.enabled,
        "motion-blur-enabled",
    ));
    for (path, label, val, min, max, unit, commit) in [
        (
            "/motion_blur/shutter_angle_degrees",
            "Angle",
            mb.shutter_angle_degrees.to_string(),
            f64::from(MIN_MOTION_BLUR_SHUTTER_ANGLE_DEGREES),
            f64::from(MAX_MOTION_BLUR_SHUTTER_ANGLE_DEGREES),
            "°",
            "motion-blur-angle",
        ),
        (
            "/motion_blur/shutter_phase_degrees",
            "Phase",
            mb.shutter_phase_degrees.to_string(),
            f64::from(MIN_MOTION_BLUR_SHUTTER_PHASE_DEGREES),
            f64::from(MAX_MOTION_BLUR_SHUTTER_PHASE_DEGREES),
            "°",
            "motion-blur-phase",
        ),
        (
            "/motion_blur/samples",
            "Samples",
            mb.samples.to_string(),
            f64::from(MIN_MOTION_BLUR_SAMPLES),
            f64::from(MAX_MOTION_BLUR_SAMPLES),
            "",
            "motion-blur-samples",
        ),
    ] {
        section.add(
            InspectorControl::new(ControlKind::Number, path, label)
                .value(val)
                .number(crate::present::int_range(min, max, unit))
                .sensitive(mb.enabled)
                .immediate_commit(commit),
        );
    }
    InspectorItem::new("motion-blur", "Motion blur", section).reset_video_field(
        "/motion_blur",
        crate::present::json(&VisualMotionBlur::default()),
        "reset-motion-blur",
    )
}

pub(super) fn set_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    Some(match path {
        "/frame_rate_limit" => (|| {
            let (n, d) = text
                .split_once('/')
                .ok_or_else(|| format!("invalid video frame rate: {text}"))?;
            let n = n
                .parse::<i64>()
                .map_err(|_| format!("invalid video frame-rate numerator: {n}"))?;
            let d = d
                .parse::<i64>()
                .map_err(|_| format!("invalid video frame-rate denominator: {d}"))?;
            if d <= 0 {
                return Err("video frame-rate denominator must be positive".into());
            }
            set_fraction(item, path, panko_core::fraction_new(n, d))
        })(),
        "/repeat_strategy" if matches!(item.content, VideoItemContent::Ebi(_)) => {
            Err("Ebi repetition is defined in the source animation".into())
        }
        "/repeat_strategy" => crate::present::parse_enum(text, "video repeat strategy")
            .map(|v| replace(&mut item.repeat_strategy, v)),
        "/motion_blur/enabled" => text
            .parse()
            .map_err(|_| "motion blur enabled state must be true or false".into())
            .map(|v| replace(&mut item.motion_blur.enabled, v)),
        "/motion_blur/shutter_angle_degrees" => parse_bounded(
            text,
            MIN_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
            MAX_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
        )
        .map(|v| replace(&mut item.motion_blur.shutter_angle_degrees, v)),
        "/motion_blur/shutter_phase_degrees" => parse_bounded(
            text,
            MIN_MOTION_BLUR_SHUTTER_PHASE_DEGREES,
            MAX_MOTION_BLUR_SHUTTER_PHASE_DEGREES,
        )
        .map(|v| replace(&mut item.motion_blur.shutter_phase_degrees, v)),
        "/motion_blur/samples" => {
            parse_bounded(text, MIN_MOTION_BLUR_SAMPLES, MAX_MOTION_BLUR_SAMPLES)
                .map(|v| replace(&mut item.motion_blur.samples, v))
        }
        _ => return None,
    })
}

fn parse_bounded<T: Copy + Ord + std::str::FromStr>(
    text: &str,
    min: T,
    max: T,
) -> Result<T, String> {
    let v = text
        .parse::<T>()
        .map_err(|_| format!("invalid integer video playback value: {text}"))?;
    (min..=max)
        .contains(&v)
        .then_some(v)
        .ok_or_else(|| format!("video playback value is out of range: {text}"))
}

fn replace<T: PartialEq>(current: &mut T, value: T) -> bool {
    let changed = *current != value;
    if changed {
        *current = value;
    }
    changed
}

fn fraction_text(value: panko_core::Fraction) -> String {
    format!(
        "{}/{}",
        panko_core::fraction_numerator(value),
        panko_core::fraction_denominator(value)
    )
}
