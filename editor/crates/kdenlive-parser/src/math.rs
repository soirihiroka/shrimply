use num_traits::ToPrimitive;
use panko::{Mat3, Vec2};
use panko_core::Fraction;
use panko_geometry::Rect;
use panko_interpolation::Interpolation;
use shrimply_project_document::{CanvasSize, Time};

const FULL_TURN_DEGREES: f32 = 360.0;
const PERCENT: f32 = 100.0;
const AXIS_ALIGNMENT_EPSILON: f32 = 0.001;

#[derive(Clone, Copy, Debug)]
pub struct Keyframe<T> {
    pub frame: i64,
    pub value: T,
    pub interpolation: Interpolation,
}

#[derive(Clone, Copy, Debug)]
pub struct RectValue {
    pub rect: Rect,
    pub opacity: f32,
}

pub fn time(frame: i64, fps: Fraction) -> Time {
    source_time(frame, Fraction::from(1_u64), fps)
}

pub fn source_time(frame: i64, speed: Fraction, fps: Fraction) -> Time {
    let magnitude = Fraction::from(frame.unsigned_abs()) * speed / fps;
    Time {
        seconds: if frame < 0 { -magnitude } else { magnitude },
    }
}

pub fn canvas_vec2(canvas_size: CanvasSize) -> Vec2 {
    Vec2::new(
        canvas_size.width.max(1) as f32,
        canvas_size.height.max(1) as f32,
    )
}

pub fn oriented_size(size: Vec2, rotation_degrees: f32) -> Vec2 {
    if ((rotation_degrees / 90.0).round() as i32).rem_euclid(2) != 0 {
        Vec2::new(size.y, size.x)
    } else {
        size
    }
}

pub fn lerp_f32(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

pub fn fit_scale(container: Vec2, content: Vec2) -> f32 {
    (container / content.max(Vec2::ONE)).min_element()
}

pub fn crop_percentages(crop: Rect, bounds: Rect) -> [f32; 4] {
    let width = bounds.width().max(f32::EPSILON);
    let height = bounds.height().max(f32::EPSILON);
    [
        ((crop.top() - bounds.top()) / height * PERCENT).clamp(0.0, PERCENT),
        ((bounds.right() - crop.right()) / width * PERCENT).clamp(0.0, PERCENT),
        ((bounds.bottom() - crop.bottom()) / height * PERCENT).clamp(0.0, PERCENT),
        ((crop.left() - bounds.left()) / width * PERCENT).clamp(0.0, PERCENT),
    ]
}

pub fn transformed_crop_percentages(
    crop: Rect,
    source_to_canvas: Mat3,
    source_size: Vec2,
) -> Option<([f32; 4], bool)> {
    let determinant = source_to_canvas.determinant();
    if !determinant.is_finite() || determinant.abs() <= f32::EPSILON {
        return None;
    }
    let canvas_to_source = source_to_canvas.inverse();
    let corners = [
        canvas_to_source.transform_point2(crop.min),
        canvas_to_source.transform_point2(Vec2::new(crop.max.x, crop.min.y)),
        canvas_to_source.transform_point2(crop.max),
        canvas_to_source.transform_point2(Vec2::new(crop.min.x, crop.max.y)),
    ];
    let min = corners
        .iter()
        .copied()
        .fold(Vec2::splat(f32::INFINITY), Vec2::min);
    let max = corners
        .iter()
        .copied()
        .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
    let axis_aligned = corners.iter().all(|corner| {
        ((corner.x - min.x).abs() <= AXIS_ALIGNMENT_EPSILON
            || (corner.x - max.x).abs() <= AXIS_ALIGNMENT_EPSILON)
            && ((corner.y - min.y).abs() <= AXIS_ALIGNMENT_EPSILON
                || (corner.y - max.y).abs() <= AXIS_ALIGNMENT_EPSILON)
    });
    Some((
        crop_percentages(
            Rect::from_min_max(min, max),
            Rect::from_xywh(0.0, 0.0, source_size.x, source_size.y),
        ),
        axis_aligned,
    ))
}

pub fn relative_crop(existing: [f32; 4], requested: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    let combined = std::array::from_fn(|index| existing[index].max(requested[index]));
    let vertical = (PERCENT - existing[0] - existing[2]).max(f32::EPSILON);
    let horizontal = (PERCENT - existing[1] - existing[3]).max(f32::EPSILON);
    (
        [
            ((combined[0] - existing[0]) / vertical * PERCENT).clamp(0.0, PERCENT),
            ((combined[1] - existing[1]) / horizontal * PERCENT).clamp(0.0, PERCENT),
            ((combined[2] - existing[2]) / vertical * PERCENT).clamp(0.0, PERCENT),
            ((combined[3] - existing[3]) / horizontal * PERCENT).clamp(0.0, PERCENT),
        ],
        combined,
    )
}

pub fn qtblend_transform(
    input_size: Vec2,
    rect: Rect,
    rotation_degrees: f32,
    distort: bool,
    rotation_anchor: Vec2,
) -> Mat3 {
    let requested_scale = rect.size() / input_size.max(Vec2::ONE);
    let scale = if distort {
        requested_scale
    } else {
        Vec2::splat(requested_scale.min_element())
    };
    let rotation_anchor = rect.min + rect.size() * rotation_anchor;
    Mat3::from_translation(rotation_anchor)
        * Mat3::from_angle(rotation_degrees.to_radians())
        * Mat3::from_translation(-rotation_anchor)
        * Mat3::from_translation(rect.center())
        * Mat3::from_scale(scale)
        * Mat3::from_translation(input_size * -0.5)
}

pub fn equivalent_angle_near(angle: f32, reference: f32) -> f32 {
    angle + ((reference - angle) / FULL_TURN_DEGREES).round() * FULL_TURN_DEGREES
}

pub fn frei0r_parameter_index(value: f32, option_count: u32) -> u32 {
    assert!(option_count > 0, "frei0r parameters require an option");
    ((value.clamp(0.0, 1.0) * option_count as f32).floor() as u32).min(option_count - 1)
}

pub fn frei0r_tilt_degrees(value: f32) -> f32 {
    (value - 0.5) * FULL_TURN_DEGREES
}

pub fn scalar_animation(value: &str, fps: Fraction) -> Result<Vec<Keyframe<f32>>, String> {
    animation(value, fps, |value| {
        value
            .trim()
            .parse()
            .map_err(|error| format!("invalid animated number: {error}"))
    })
}

pub fn scalar_pair_animation(
    first: &str,
    second: &str,
    fps: Fraction,
) -> Result<Vec<Keyframe<Vec2>>, String> {
    let first = scalar_animation(first, fps)?;
    let second = scalar_animation(second, fps)?;
    let mut frames = first
        .iter()
        .chain(&second)
        .map(|keyframe| keyframe.frame)
        .collect::<Vec<_>>();
    frames.sort_unstable();
    frames.dedup();
    Ok(frames
        .into_iter()
        .map(|frame| {
            let x = value_at(&first, frame, lerp_f32);
            let y = value_at(&second, frame, lerp_f32);
            let interpolation = first
                .iter()
                .find(|keyframe| keyframe.frame == frame)
                .or_else(|| second.iter().find(|keyframe| keyframe.frame == frame))
                .expect("merged animation frame must belong to an input")
                .interpolation;
            Keyframe {
                frame,
                value: Vec2::new(x, y),
                interpolation,
            }
        })
        .collect())
}

pub fn point_animation(value: &str, fps: Fraction) -> Result<Vec<Keyframe<Vec2>>, String> {
    animation(value, fps, |value| {
        let mut values = value.split_whitespace();
        let (Some(x), Some(y)) = (values.next(), values.next()) else {
            return Err("animated point has fewer than two values".to_owned());
        };
        Ok(Vec2::new(
            x.parse()
                .map_err(|error| format!("invalid animated point: {error}"))?,
            y.parse()
                .map_err(|error| format!("invalid animated point: {error}"))?,
        ))
    })
}

pub fn rect_animation(
    value: &str,
    fps: Fraction,
    frame_size: Vec2,
) -> Result<Vec<Keyframe<RectValue>>, String> {
    animation(value, fps, |value| parse_rect(value, frame_size))
}

fn parse_rect(value: &str, frame_size: Vec2) -> Result<RectValue, String> {
    let geometry = if value.split_whitespace().count() >= 4 {
        value.to_owned()
    } else {
        value.replace(['/', ':', 'x'], " ")
    };
    let values = geometry.split_whitespace().collect::<Vec<_>>();
    if values.len() < 4 {
        return Err("animated rectangle has fewer than four values".to_owned());
    }
    let dimension = |value: &str, scale: f32| {
        value
            .strip_suffix('%')
            .map_or_else(
                || value.parse::<f32>(),
                |value| value.parse::<f32>().map(|value| value / PERCENT * scale),
            )
            .map_err(|error| format!("invalid animated rectangle: {error}"))
    };
    Ok(RectValue {
        rect: Rect::from_xywh(
            dimension(values[0], frame_size.x)?,
            dimension(values[1], frame_size.y)?,
            dimension(values[2], frame_size.x)?,
            dimension(values[3], frame_size.y)?,
        ),
        opacity: values
            .get(4)
            .map_or(Ok(1.0), |value| value.parse::<f32>())
            .map_err(|error| format!("invalid animated rectangle opacity: {error}"))?,
    })
}

pub fn value_at<T: Copy>(
    keyframes: &[Keyframe<T>],
    frame: i64,
    lerp: impl Fn(T, T, f32) -> T,
) -> T {
    let next = keyframes.partition_point(|keyframe| keyframe.frame <= frame);
    if next == 0 {
        return keyframes[0].value;
    }
    if next == keyframes.len() {
        return keyframes[next - 1].value;
    }
    let from = keyframes[next - 1];
    let to = keyframes[next];
    let span = (to.frame - from.frame).max(1) as f64;
    let progress = (frame - from.frame) as f64 / span;
    lerp(
        from.value,
        to.value,
        from.interpolation.value(progress) as f32,
    )
}

fn animation<T>(
    value: &str,
    fps: Fraction,
    parse_value: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<Keyframe<T>>, String> {
    if !value.contains('=') {
        return Ok(vec![Keyframe {
            frame: 0,
            value: parse_value(value)?,
            interpolation: Interpolation::Linear,
        }]);
    }
    let mut keyframes = Vec::new();
    for part in value.split(';').filter(|part| !part.trim().is_empty()) {
        let (marker, value) = part
            .split_once('=')
            .ok_or_else(|| "animation keyframe has no value".to_owned())?;
        let (time, interpolation) = marker_interpolation(marker.trim());
        keyframes.push(Keyframe {
            frame: parse_frame(time, fps)?,
            value: parse_value(value)?,
            interpolation,
        });
    }
    keyframes.sort_by_key(|keyframe| keyframe.frame);
    if keyframes.is_empty() {
        return Err("animation has no keyframes".to_owned());
    }
    Ok(keyframes)
}

pub fn parse_frame(value: &str, fps: Fraction) -> Result<i64, String> {
    if !value.contains(':') {
        return value
            .parse()
            .map_err(|error| format!("invalid animation frame: {error}"));
    }
    let mut fields = value.split(':');
    let (Some(h), Some(m), Some(s), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err("invalid animation timestamp".to_owned());
    };
    let hours = h
        .parse::<u64>()
        .map_err(|error| format!("invalid animation hour: {error}"))?;
    let minutes = m
        .parse::<u64>()
        .map_err(|error| format!("invalid animation minute: {error}"))?;
    let seconds = decimal_fraction(s)?;
    let total = Fraction::from(hours * 3600 + minutes * 60) + seconds;
    (total * fps)
        .to_f64()
        .map(|frames| frames.round() as i64)
        .ok_or_else(|| "animation timestamp is not finite".to_owned())
}

fn decimal_fraction(value: &str) -> Result<Fraction, String> {
    if let Some((whole, fractional)) = value.split_once('.') {
        let denominator = 10_u64.pow(fractional.len() as u32);
        let numerator = whole
            .parse::<u64>()
            .map_err(|error| format!("invalid timestamp seconds: {error}"))?
            * denominator
            + fractional
                .parse::<u64>()
                .map_err(|error| format!("invalid timestamp fraction: {error}"))?;
        Ok(Fraction::new(numerator, denominator))
    } else {
        value
            .parse::<u64>()
            .map(Fraction::from)
            .map_err(|error| format!("invalid timestamp seconds: {error}"))
    }
}

const EASING_INTERPOLATIONS: [Interpolation; 30] = [
    Interpolation::SineIn,
    Interpolation::SineOut,
    Interpolation::SineInOut,
    Interpolation::QuadIn,
    Interpolation::QuadOut,
    Interpolation::QuadInOut,
    Interpolation::CubicIn,
    Interpolation::CubicOut,
    Interpolation::CubicInOut,
    Interpolation::QuartIn,
    Interpolation::QuartOut,
    Interpolation::QuartInOut,
    Interpolation::QuintIn,
    Interpolation::QuintOut,
    Interpolation::QuintInOut,
    Interpolation::ExpoIn,
    Interpolation::ExpoOut,
    Interpolation::ExpoInOut,
    Interpolation::CircIn,
    Interpolation::CircOut,
    Interpolation::CircInOut,
    Interpolation::BackIn,
    Interpolation::BackOut,
    Interpolation::BackInOut,
    Interpolation::ElasticIn,
    Interpolation::ElasticOut,
    Interpolation::ElasticInOut,
    Interpolation::BounceIn,
    Interpolation::BounceOut,
    Interpolation::BounceInOut,
];

fn marker_interpolation(marker: &str) -> (&str, Interpolation) {
    let Some(last) = marker.chars().last() else {
        return (marker, Interpolation::Linear);
    };
    let interpolation = match last {
        '|' | '!' => Interpolation::Jump,
        '~' | '$' | '-' => Interpolation::ManimSmooth,
        'a'..='z' => EASING_INTERPOLATIONS[(last as u8 - b'a') as usize],
        'A'..='D' => EASING_INTERPOLATIONS[(26 + last as u8 - b'A') as usize],
        _ => return (marker, Interpolation::Linear),
    };
    (&marker[..marker.len() - last.len_utf8()], interpolation)
}

/// Project source markers through the clip trim and constant playback speed.
/// Points stay points until the final conversion to editable comment ranges.
pub fn project_marker_range(
    marker: (Time, Time),
    clip: (Time, Time),
    source_start: Time,
    speed: Fraction,
    frame_step: Time,
) -> Option<(Time, Time)> {
    let project = |time: Time| Time {
        seconds: clip.0.seconds + (time.seconds - source_start.seconds) / speed,
    };
    if marker.0 == marker.1 {
        let point = project(marker.0);
        if point < clip.0 || point >= clip.1 {
            return None;
        }
        let point = point
            .snapped(frame_step)
            .min(clip.1.signed_sub(frame_step))
            .max(clip.0);
        return Some((point, point));
    }
    let (start, end) = if speed < Fraction::from(0_u64) {
        // Reverse playback samples the last included source frame first.
        (
            project(marker.1.signed_sub(frame_step)),
            project(marker.0.signed_sub(frame_step)),
        )
    } else {
        (project(marker.0), project(marker.1))
    };
    let start = start.max(clip.0);
    let end = end.min(clip.1);
    if start >= end {
        return None;
    }
    let start = start
        .snapped(frame_step)
        .min(clip.1.signed_sub(frame_step))
        .max(clip.0);
    let end = end
        .snapped(frame_step)
        .max(start.saturating_add(frame_step))
        .min(clip.1);
    Some((start, end))
}

pub fn comment_color(
    rgb: shrimply_project_document::Color<u8>,
) -> shrimply_project_document::CommentColor {
    use shrimply_project_document::{Color, CommentColor};
    let palette = [
        (CommentColor::Red, Color::RED3),
        (CommentColor::Orange, Color::ORANGE3),
        (CommentColor::Yellow, Color::YELLOW3),
        (CommentColor::Green, Color::GREEN3),
        (CommentColor::Blue, Color::BLUE3),
        (CommentColor::Purple, Color::PURPLE3),
    ];
    let rgb = rgb
        .to_rgb_array()
        .map(|channel| f32::from(channel) / f32::from(u8::MAX));
    palette
        .into_iter()
        .min_by(|(_, left), (_, right)| {
            let distance = |color: Color| {
                color
                    .to_rgb_array()
                    .into_iter()
                    .zip(rgb)
                    .map(|(left, right)| (left - right).powi(2))
                    .sum::<f32>()
            };
            distance(*left).total_cmp(&distance(*right))
        })
        .expect("comment palette is nonempty")
        .0
}
