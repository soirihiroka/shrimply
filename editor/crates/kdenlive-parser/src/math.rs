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
    let (w, h) = (
        bounds.width().max(f32::EPSILON),
        bounds.height().max(f32::EPSILON),
    );
    [
        (crop.top() - bounds.top()) / h,
        (bounds.right() - crop.right()) / w,
        (bounds.bottom() - crop.bottom()) / h,
        (crop.left() - bounds.left()) / w,
    ]
    .map(|v| (v * PERCENT).clamp(0.0, PERCENT))
}

pub fn transformed_crop_percentages(
    crop: Rect,
    source_to_canvas: Mat3,
    source_size: Vec2,
) -> Option<([f32; 4], bool)> {
    let det = source_to_canvas.determinant();
    if !det.is_finite() || det.abs() <= f32::EPSILON {
        return None;
    }
    let inv = source_to_canvas.inverse();
    let corners = [
        crop.min,
        Vec2::new(crop.max.x, crop.min.y),
        crop.max,
        Vec2::new(crop.min.x, crop.max.y),
    ]
    .map(|p| inv.transform_point2(p));
    let min = corners
        .into_iter()
        .fold(Vec2::splat(f32::INFINITY), Vec2::min);
    let max = corners
        .into_iter()
        .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
    let axis_aligned = corners.iter().all(|c| {
        ((c.x - min.x).abs() <= AXIS_ALIGNMENT_EPSILON
            || (c.x - max.x).abs() <= AXIS_ALIGNMENT_EPSILON)
            && ((c.y - min.y).abs() <= AXIS_ALIGNMENT_EPSILON
                || (c.y - max.y).abs() <= AXIS_ALIGNMENT_EPSILON)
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
    let combined = std::array::from_fn(|i| existing[i].max(requested[i]));
    let span = [
        (PERCENT - existing[0] - existing[2]).max(f32::EPSILON),
        (PERCENT - existing[1] - existing[3]).max(f32::EPSILON),
    ];
    let relative = std::array::from_fn(|i| {
        ((combined[i] - existing[i]) / span[i & 1] * PERCENT).clamp(0.0, PERCENT)
    });
    (relative, combined)
}

pub fn qtblend_transform(
    input_size: Vec2,
    rect: Rect,
    rotation_degrees: f32,
    distort: bool,
    rotation_anchor: Vec2,
) -> Mat3 {
    let requested = rect.size() / input_size.max(Vec2::ONE);
    let scale = if distort {
        requested
    } else {
        Vec2::splat(requested.min_element())
    };
    let anchor = rect.min + rect.size() * rotation_anchor;
    Mat3::from_translation(anchor)
        * Mat3::from_angle(rotation_degrees.to_radians())
        * Mat3::from_translation(-anchor)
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

pub fn exact_interpolation<T>(keyframes: &[Keyframe<T>], frame: i64) -> Option<Interpolation> {
    let idx = keyframes.partition_point(|kf| kf.frame < frame);
    keyframes
        .get(idx)
        .filter(|kf| kf.frame == frame)
        .map(|kf| kf.interpolation)
}

pub fn interpolation_at<T>(keyframes: &[Keyframe<T>], frame: i64) -> Interpolation {
    let idx = keyframes.partition_point(|kf| kf.frame <= frame);
    keyframes[idx.saturating_sub(1)].interpolation
}

pub fn scalar_animation(value: &str, fps: Fraction) -> Result<Vec<Keyframe<f32>>, String> {
    animation(value, fps, |v| {
        v.trim()
            .parse()
            .map_err(|e| format!("invalid animated number: {e}"))
    })
}

pub fn scalar_pair_animation(
    first: &str,
    second: &str,
    fps: Fraction,
) -> Result<Vec<Keyframe<Vec2>>, String> {
    let (first, second) = (
        scalar_animation(first, fps)?,
        scalar_animation(second, fps)?,
    );
    let mut frames: Vec<_> = first.iter().chain(&second).map(|kf| kf.frame).collect();
    frames.sort_unstable();
    frames.dedup();
    Ok(frames
        .into_iter()
        .map(|frame| Keyframe {
            frame,
            value: Vec2::new(
                value_at(&first, frame, lerp_f32),
                value_at(&second, frame, lerp_f32),
            ),
            interpolation: exact_interpolation(&first, frame)
                .or_else(|| exact_interpolation(&second, frame))
                .expect("merged animation frame must belong to an input"),
        })
        .collect())
}

pub fn point_animation(value: &str, fps: Fraction) -> Result<Vec<Keyframe<Vec2>>, String> {
    animation(value, fps, |v| {
        let mut it = v.split_whitespace();
        let (Some(x), Some(y)) = (it.next(), it.next()) else {
            return Err("animated point has fewer than two values".to_owned());
        };
        Ok(Vec2::new(
            x.parse()
                .map_err(|e| format!("invalid animated point: {e}"))?,
            y.parse()
                .map_err(|e| format!("invalid animated point: {e}"))?,
        ))
    })
}

pub fn rect_animation(
    value: &str,
    fps: Fraction,
    frame_size: Vec2,
) -> Result<Vec<Keyframe<RectValue>>, String> {
    animation(value, fps, |v| parse_rect(v, frame_size))
}

fn parse_rect(value: &str, frame_size: Vec2) -> Result<RectValue, String> {
    let mut parts = [""; 5];
    let mut len = 0;
    let mut collect_from = |iter: &mut dyn Iterator<Item = &str>| {
        len = 0;
        for token in iter {
            if len < 5 {
                parts[len] = token;
            }
            len += 1;
        }
    };
    collect_from(&mut value.split_whitespace());
    if len < 4 {
        collect_from(
            &mut value
                .split(|c: char| c.is_whitespace() || matches!(c, '/' | ':' | 'x'))
                .filter(|s| !s.is_empty()),
        );
    }
    if len < 4 {
        return Err("animated rectangle has fewer than four values".to_owned());
    }
    let dim = |v: &str, scale: f32| {
        v.strip_suffix('%')
            .map_or_else(
                || v.parse::<f32>(),
                |v| v.parse::<f32>().map(|n| n / PERCENT * scale),
            )
            .map_err(|e| format!("invalid animated rectangle: {e}"))
    };
    Ok(RectValue {
        rect: Rect::from_xywh(
            dim(parts[0], frame_size.x)?,
            dim(parts[1], frame_size.y)?,
            dim(parts[2], frame_size.x)?,
            dim(parts[3], frame_size.y)?,
        ),
        opacity: if len >= 5 {
            parts[4]
                .parse::<f32>()
                .map_err(|e| format!("invalid animated rectangle opacity: {e}"))?
        } else {
            1.0
        },
    })
}

pub fn value_at<T: Copy>(
    keyframes: &[Keyframe<T>],
    frame: i64,
    lerp: impl Fn(T, T, f32) -> T,
) -> T {
    let next = keyframes.partition_point(|kf| kf.frame <= frame);
    if next == 0 {
        return keyframes[0].value;
    }
    if next == keyframes.len() {
        return keyframes[next - 1].value;
    }
    let (from, to) = (keyframes[next - 1], keyframes[next]);
    let progress = (frame - from.frame) as f64 / (to.frame - from.frame).max(1) as f64;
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
    for part in value.split(';').filter(|p| !p.trim().is_empty()) {
        let (marker, val) = part
            .split_once('=')
            .ok_or_else(|| "animation keyframe has no value".to_owned())?;
        let (time, interpolation) = marker_interpolation(marker.trim());
        keyframes.push(Keyframe {
            frame: parse_frame(time, fps)?,
            value: parse_value(val)?,
            interpolation,
        });
    }
    keyframes.sort_by_key(|kf| kf.frame);
    if keyframes.is_empty() {
        return Err("animation has no keyframes".to_owned());
    }
    Ok(keyframes)
}

pub fn parse_frame(value: &str, fps: Fraction) -> Result<i64, String> {
    if !value.contains(':') {
        return value
            .parse()
            .map_err(|e| format!("invalid animation frame: {e}"));
    }
    let mut fields = value.split(':');
    let (Some(h), Some(m), Some(s), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err("invalid animation timestamp".to_owned());
    };
    let hours: u64 = h
        .parse()
        .map_err(|e| format!("invalid animation hour: {e}"))?;
    let minutes: u64 = m
        .parse()
        .map_err(|e| format!("invalid animation minute: {e}"))?;
    let total = Fraction::from(hours * 3600 + minutes * 60) + decimal_fraction(s)?;
    (total * fps)
        .to_f64()
        .map(|frames| frames.round() as i64)
        .ok_or_else(|| "animation timestamp is not finite".to_owned())
}

fn decimal_fraction(value: &str) -> Result<Fraction, String> {
    let Some((whole, frac)) = value.split_once('.') else {
        return value
            .parse::<u64>()
            .map(Fraction::from)
            .map_err(|e| format!("invalid timestamp seconds: {e}"));
    };
    let den = 10_u64.pow(frac.len() as u32);
    let num = whole
        .parse::<u64>()
        .map_err(|e| format!("invalid timestamp seconds: {e}"))?
        * den
        + frac
            .parse::<u64>()
            .map_err(|e| format!("invalid timestamp fraction: {e}"))?;
    Ok(Fraction::new(num, den))
}

const EASING_INTERPOLATIONS: [Interpolation; 30] = {
    use Interpolation::*;
    [
        SineIn,
        SineOut,
        SineInOut,
        QuadIn,
        QuadOut,
        QuadInOut,
        CubicIn,
        CubicOut,
        CubicInOut,
        QuartIn,
        QuartOut,
        QuartInOut,
        QuintIn,
        QuintOut,
        QuintInOut,
        ExpoIn,
        ExpoOut,
        ExpoInOut,
        CircIn,
        CircOut,
        CircInOut,
        BackIn,
        BackOut,
        BackInOut,
        ElasticIn,
        ElasticOut,
        ElasticInOut,
        BounceIn,
        BounceOut,
        BounceInOut,
    ]
};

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
    let project = |t: Time| Time {
        seconds: clip.0.seconds + (t.seconds - source_start.seconds) / speed,
    };
    let clamp_start = |t: Time| {
        t.snapped(frame_step)
            .min(clip.1.signed_sub(frame_step))
            .max(clip.0)
    };
    if marker.0 == marker.1 {
        let point = project(marker.0);
        return (point >= clip.0 && point < clip.1).then(|| {
            let p = clamp_start(point);
            (p, p)
        });
    }
    let (start, end) = if speed < Fraction::from(0_u64) {
        (
            project(marker.1.signed_sub(frame_step)),
            project(marker.0.signed_sub(frame_step)),
        )
    } else {
        (project(marker.0), project(marker.1))
    };
    let (start, end) = (start.max(clip.0), end.min(clip.1));
    if start >= end {
        return None;
    }
    let start = clamp_start(start);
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
    let rgb = rgb
        .to_rgb_array()
        .map(|c| f32::from(c) / f32::from(u8::MAX));
    [
        (CommentColor::Red, Color::RED3),
        (CommentColor::Orange, Color::ORANGE3),
        (CommentColor::Yellow, Color::YELLOW3),
        (CommentColor::Green, Color::GREEN3),
        (CommentColor::Blue, Color::BLUE3),
        (CommentColor::Purple, Color::PURPLE3),
    ]
    .into_iter()
    .min_by(|(_, a), (_, b)| {
        let dist = |c: Color| {
            c.to_rgb_array()
                .into_iter()
                .zip(rgb)
                .map(|(l, r)| (l - r).powi(2))
                .sum::<f32>()
        };
        dist(*a).total_cmp(&dist(*b))
    })
    .expect("comment palette is nonempty")
    .0
}
