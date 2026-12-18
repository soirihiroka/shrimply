use std::f64::consts::{FRAC_PI_2, LN_2, PI, TAU};

use crate::Interpolation;

const BACK: f64 = 1.70158;
const BACK_IN_OUT: f64 = BACK * 1.525;
const BOUNCE_SCALE: f64 = 7.5625;
const BOUNCE_DIVISOR: f64 = 2.75;
const BOUNCE_FIRST: f64 = 1.0 / BOUNCE_DIVISOR;
const BOUNCE_SECOND: f64 = 2.0 / BOUNCE_DIVISOR;
const BOUNCE_THIRD: f64 = 2.5 / BOUNCE_DIVISOR;
const BOUNCE_IN_FIRST: f64 = 1.0 - BOUNCE_THIRD;
const BOUNCE_IN_SECOND: f64 = 1.0 - BOUNCE_SECOND;
const BOUNCE_IN_THIRD: f64 = 1.0 - BOUNCE_FIRST;
const BOUNCE_IN_OUT_BREAKS: [f64; 6] = [
    BOUNCE_IN_FIRST * 0.5,
    BOUNCE_IN_SECOND * 0.5,
    BOUNCE_IN_THIRD * 0.5,
    (1.0 + BOUNCE_FIRST) * 0.5,
    (1.0 + BOUNCE_SECOND) * 0.5,
    (1.0 + BOUNCE_THIRD) * 0.5,
];
const BOUNCE_IN_BREAKS: [f64; 3] = [BOUNCE_IN_FIRST, BOUNCE_IN_SECOND, BOUNCE_IN_THIRD];
const BOUNCE_OUT_BREAKS: [f64; 3] = [BOUNCE_FIRST, BOUNCE_SECOND, BOUNCE_THIRD];
const JUMP_BREAKS: [f64; 1] = [1.0];
const SPRING_FREQUENCY: f64 = 12.0;
const SPRING_SETTLE_START: f64 = 0.8;
const ANDROID_BOUNCE_STRETCH: f64 = 1.1226;
const ANDROID_BOUNCE_BREAKS: [f64; 4] = [
    0.3535 / ANDROID_BOUNCE_STRETCH,
    0.7408 / ANDROID_BOUNCE_STRETCH,
    0.9644 / ANDROID_BOUNCE_STRETCH,
    1.0,
];
const EMPHASIZED_JOIN: f64 = 0.166666;
const EMPHASIZED_COMPLEMENT_JOIN: f64 = 0.1667;
const ZOOM_FOCAL_LENGTH: f64 = 0.35;

#[derive(Clone, Copy)]
enum EaseDir {
    In,
    Out,
    InOut,
}

#[derive(Clone, Copy)]
enum Family {
    Power(i32),
    Expo,
    Circ,
    Back(f64),
    Bounce,
}

impl Family {
    fn value_in(self, x: f64) -> f64 {
        match self {
            Self::Power(power) => x.powi(power),
            Self::Expo => {
                if x == 0.0 {
                    0.0
                } else {
                    2.0_f64.powf(10.0 * x - 10.0)
                }
            }
            Self::Circ => 1.0 - (1.0 - x * x).max(0.0).sqrt(),
            Self::Back(tension) => x * x * ((tension + 1.0) * x - tension),
            Self::Bounce => 1.0 - bounce_out(1.0 - x),
        }
    }

    fn slope_in(self, x: f64) -> Option<f64> {
        match self {
            Self::Power(power) => Some(power as f64 * x.powi(power - 1)),
            Self::Expo => (x != 0.0).then(|| 10.0 * LN_2 * 2.0_f64.powf(10.0 * x - 10.0)),
            Self::Circ => (x != 1.0).then(|| x / (1.0 - x * x).sqrt()),
            Self::Back(tension) => Some(x * (3.0 * (tension + 1.0) * x - 2.0 * tension)),
            Self::Bounce => bounce_out_derivative(1.0 - x),
        }
    }
}

fn curve_family(interpolation: Interpolation) -> Option<(Family, EaseDir)> {
    use EaseDir::*;
    use Family::*;
    use Interpolation::*;
    Some(match interpolation {
        QuadIn => (Power(2), In),
        QuadOut => (Power(2), Out),
        QuadInOut => (Power(2), InOut),
        CubicIn => (Power(3), In),
        CubicOut => (Power(3), Out),
        CubicInOut => (Power(3), InOut),
        QuartIn => (Power(4), In),
        QuartOut => (Power(4), Out),
        QuartInOut => (Power(4), InOut),
        QuintIn => (Power(5), In),
        QuintOut => (Power(5), Out),
        QuintInOut => (Power(5), InOut),
        ExpoIn => (Expo, In),
        ExpoOut => (Expo, Out),
        ExpoInOut => (Expo, InOut),
        CircIn => (Circ, In),
        CircOut => (Circ, Out),
        CircInOut => (Circ, InOut),
        BackIn => (Back(BACK), In),
        BackOut => (Back(BACK), Out),
        BackInOut => (Back(BACK_IN_OUT), InOut),
        Anticipate => (Back(2.0), In),
        Overshoot => (Back(2.0), Out),
        AnticipateOvershoot => (Back(3.0), InOut),
        Overshoot075 => (Back(0.75), Out),
        Overshoot12 => (Back(1.2), Out),
        Overshoot17 => (Back(1.7), Out),
        BounceIn => (Family::Bounce, In),
        BounceOut => (Family::Bounce, Out),
        BounceInOut => (Family::Bounce, InOut),
        _ => return None,
    })
}

fn elastic_params(interpolation: Interpolation, x: f64) -> Option<(f64, f64, f64, f64, f64, f64)> {
    use Interpolation::*;
    let (scale, amp, rate, angle, freq, offset) = match interpolation {
        ElasticIn => {
            let freq = TAU / 3.0;
            (
                -1.0,
                2.0_f64.powf(10.0 * x - 10.0),
                10.0,
                (10.0 * x - 10.75) * freq,
                freq,
                0.0,
            )
        }
        ElasticOut => {
            let freq = TAU / 3.0;
            (
                1.0,
                2.0_f64.powf(-10.0 * x),
                -10.0,
                (10.0 * x - 0.75) * freq,
                freq,
                1.0,
            )
        }
        ElasticInOut => {
            let freq = TAU / 4.5;
            let angle = (20.0 * x - 11.125) * freq;
            if x < 0.5 {
                (-0.5, 2.0_f64.powf(20.0 * x - 10.0), 20.0, angle, freq, 0.0)
            } else {
                (0.5, 2.0_f64.powf(-20.0 * x + 10.0), -20.0, angle, freq, 1.0)
            }
        }
        _ => return None,
    };
    Some((scale, amp, rate, angle, freq, offset))
}

pub(crate) fn value(interpolation: Interpolation, progress: f64) -> f64 {
    use Interpolation::*;
    let x = progress.clamp(0.0, 1.0);
    if let Some((family, dir)) = curve_family(interpolation) {
        return match dir {
            EaseDir::In => family.value_in(x),
            EaseDir::Out => 1.0 - family.value_in(1.0 - x),
            EaseDir::InOut if x < 0.5 => 0.5 * family.value_in(2.0 * x),
            EaseDir::InOut => 1.0 - 0.5 * family.value_in(2.0 * (1.0 - x)),
        };
    }
    match interpolation {
        Linear => x,
        Instant => 1.0,
        Accelerate075 => x.powf(1.5),
        Decelerate17 => 1.0 - (1.0 - x).powf(3.4),
        Decelerate3 => 1.0 - (1.0 - x).powi(6),
        ZoomOut => zoom_out(x),
        ZoomIn => 1.0 - zoom_out(1.0 - x).powi(6),
        TouchResponseAccelDeaccel => value(SineInOut, value(TouchResponse, x)),
        Bounce if x == 1.0 => 1.0,
        Bounce => {
            let (offset, height) = android_bounce_segment(x);
            8.0 * offset * offset + height
        }
        Cycle => {
            if x == 1.0 {
                0.0
            } else {
                (TAU * x).sin()
            }
        }
        ManimSmooth => {
            let error = sigmoid(-5.0);
            ((sigmoid(10.0 * (x - 0.5)) - error) / (1.0 - 2.0 * error)).clamp(0.0, 1.0)
        }
        SineIn => 1.0 - (x * FRAC_PI_2).cos(),
        SineOut => (x * FRAC_PI_2).sin(),
        SineInOut => -((PI * x).cos() - 1.0) * 0.5,
        ElasticIn | ElasticOut | ElasticInOut if x == 0.0 || x == 1.0 => x,
        ElasticIn | ElasticOut | ElasticInOut => {
            let (scale, amp, _, angle, _, offset) = elastic_params(interpolation, x).unwrap();
            scale * amp * angle.sin() + offset
        }
        Spring => spring(x, 1.0),
        Jump => (x >= 1.0) as u8 as f64,
        path => path_segment(path, x).value(x),
    }
}

pub(crate) fn derivative(interpolation: Interpolation, progress: f64) -> Option<f64> {
    use Interpolation::*;
    let x = progress.clamp(0.0, 1.0);
    if derivative_breakpoints(interpolation).contains(&x) {
        return None;
    }
    if let Some((family, dir)) = curve_family(interpolation) {
        return match dir {
            EaseDir::In => family.slope_in(x),
            EaseDir::Out => family.slope_in(1.0 - x),
            EaseDir::InOut => family.slope_in(2.0 * x.min(1.0 - x)),
        };
    }
    match interpolation {
        Linear => Some(1.0),
        Instant | Jump => Some(0.0),
        Accelerate075 => Some(1.5 * x.sqrt()),
        Decelerate17 => Some(3.4 * (1.0 - x).powf(2.4)),
        Decelerate3 => Some(6.0 * (1.0 - x).powi(5)),
        ZoomOut => Some(zoom_out_slope(x)),
        ZoomIn => Some(6.0 * zoom_out(1.0 - x).powi(5) * zoom_out_slope(1.0 - x)),
        TouchResponseAccelDeaccel => {
            Some(derivative(SineInOut, value(TouchResponse, x))? * derivative(TouchResponse, x)?)
        }
        Bounce => Some(16.0 * ANDROID_BOUNCE_STRETCH * android_bounce_segment(x).0),
        Cycle => Some(TAU * (TAU * x).cos()),
        ManimSmooth => {
            let s = sigmoid(10.0 * (x - 0.5));
            Some(10.0 * s * (1.0 - s) / (1.0 - 2.0 * sigmoid(-5.0)))
        }
        SineIn => Some(FRAC_PI_2 * (x * FRAC_PI_2).sin()),
        SineOut => Some(FRAC_PI_2 * (x * FRAC_PI_2).cos()),
        SineInOut => Some(FRAC_PI_2 * (PI * x).sin()),
        ElasticIn | ElasticOut | ElasticInOut if x == 0.0 || x == 1.0 => None,
        ElasticIn | ElasticOut | ElasticInOut => {
            let (scale, amp, rate, angle, freq, _) = elastic_params(interpolation, x)?;
            Some(scale * amp * (rate * LN_2 * angle.sin() + rate.abs() * freq * angle.cos()))
        }
        Spring => {
            let (window, window_slope) = spring_window(x);
            let phase = SPRING_FREQUENCY * x;
            Some(
                (-phase).exp() * (SPRING_FREQUENCY * phase * window - (1.0 + phase) * window_slope),
            )
        }
        path => path_segment(path, x).derivative(x),
    }
}

pub(crate) fn derivative_breakpoints(interpolation: Interpolation) -> &'static [f64] {
    match interpolation {
        Interpolation::Bounce => &ANDROID_BOUNCE_BREAKS,
        Interpolation::Emphasized | Interpolation::ExaggeratedEase => &[EMPHASIZED_JOIN],
        Interpolation::EmphasizedComplement => &[EMPHASIZED_COMPLEMENT_JOIN],
        Interpolation::StandardDecelerate => &[0.0],
        Interpolation::BounceIn => &BOUNCE_IN_BREAKS,
        Interpolation::BounceOut => &BOUNCE_OUT_BREAKS,
        Interpolation::BounceInOut => &BOUNCE_IN_OUT_BREAKS,
        Interpolation::Jump => &JUMP_BREAKS,
        _ => &[],
    }
}

const GAUSS_LEGENDRE_16: [(f64, f64); 8] = [
    (0.09501250983763744, 0.18945061045506847),
    (0.28160355077925892, 0.18260341504492361),
    (0.45801677765722737, 0.16915651939500256),
    (0.61787624440264377, 0.14959598881657682),
    (0.75540440835500300, 0.12462897125553395),
    (0.86563120238783176, 0.09515851168249290),
    (0.94457502307323260, 0.06225352393864778),
    (0.98940093499164994, 0.02715245941175406),
];

const BOUNCE_IN_OUT_INTEGRAL_SPLITS: [f64; 7] = [
    BOUNCE_IN_FIRST * 0.5,
    BOUNCE_IN_SECOND * 0.5,
    BOUNCE_IN_THIRD * 0.5,
    0.5,
    (1.0 + BOUNCE_FIRST) * 0.5,
    (1.0 + BOUNCE_SECOND) * 0.5,
    (1.0 + BOUNCE_THIRD) * 0.5,
];

fn integral_splits(interpolation: Interpolation) -> &'static [f64] {
    use Interpolation::*;
    match interpolation {
        QuadInOut | CubicInOut | QuartInOut | QuintInOut | ExpoInOut | CircInOut | BackInOut
        | AnticipateOvershoot => &[0.5],
        BounceInOut => &BOUNCE_IN_OUT_INTEGRAL_SPLITS,
        ElasticIn | ElasticOut | ElasticInOut | Cycle => &[0.25, 0.5, 0.75],
        Spring => &[SPRING_SETTLE_START],
        other => derivative_breakpoints(other),
    }
}

fn integrate_smooth(interpolation: Interpolation, lo: f64, hi: f64) -> f64 {
    let half = 0.5 * (hi - lo);
    let mid = 0.5 * (lo + hi);
    let sum: f64 = GAUSS_LEGENDRE_16
        .iter()
        .map(|&(node, weight)| {
            let offset = half * node;
            weight * (value(interpolation, mid - offset) + value(interpolation, mid + offset))
        })
        .sum();
    half * sum
}

pub(crate) fn integral(interpolation: Interpolation, from: f64, to: f64) -> f64 {
    let a = from.clamp(0.0, 1.0);
    let b = to.clamp(0.0, 1.0);
    if a == b {
        return 0.0;
    }
    let (lo, hi, sign) = if a < b { (a, b, 1.0) } else { (b, a, -1.0) };
    let area = match interpolation {
        Interpolation::Linear => 0.5 * (hi * hi - lo * lo),
        Interpolation::Jump => 0.0,
        Interpolation::Instant => hi - lo,
        _ => {
            let mut cursor = lo;
            let mut total = 0.0;
            for &split in integral_splits(interpolation) {
                if split > cursor && split < hi {
                    total += integrate_smooth(interpolation, cursor, split);
                    cursor = split;
                }
            }
            total + integrate_smooth(interpolation, cursor, hi)
        }
    };
    sign * area
}

pub(crate) fn spring(time: f64, damping_ratio: f64) -> f64 {
    let phase = SPRING_FREQUENCY * time;
    let residual = if damping_ratio == 1.0 {
        (-phase).exp() * (1.0 + phase)
    } else {
        let oscillation = (1.0 - damping_ratio * damping_ratio).sqrt();
        let angle = phase * oscillation;
        (-damping_ratio * phase).exp() * (angle.cos() + damping_ratio / oscillation * angle.sin())
    };
    1.0 - residual * spring_window(time).0
}

fn spring_window(time: f64) -> (f64, f64) {
    let remaining = 1.0 - SPRING_SETTLE_START;
    let t = ((time - SPRING_SETTLE_START) / remaining).clamp(0.0, 1.0);
    (
        1.0 - t.powi(3) * (10.0 + t * (-15.0 + 6.0 * t)),
        -30.0 * t.powi(2) * (1.0 - t).powi(2) / remaining,
    )
}

fn sigmoid(value: f64) -> f64 {
    1.0 / (1.0 + (-value).exp())
}

fn bounce_segment(x: f64) -> (f64, f64) {
    if x < BOUNCE_FIRST {
        (0.0, 0.0)
    } else if x < BOUNCE_SECOND {
        (1.5 / BOUNCE_DIVISOR, 0.75)
    } else if x < BOUNCE_THIRD {
        (2.25 / BOUNCE_DIVISOR, 0.9375)
    } else {
        (2.625 / BOUNCE_DIVISOR, 0.984375)
    }
}

fn bounce_out(x: f64) -> f64 {
    let (offset, height) = bounce_segment(x);
    let t = x - offset;
    BOUNCE_SCALE * t * t + height
}

fn bounce_out_derivative(x: f64) -> Option<f64> {
    (!BOUNCE_OUT_BREAKS.contains(&x)).then(|| 2.0 * BOUNCE_SCALE * (x - bounce_segment(x).0))
}

fn zoom_out(x: f64) -> f64 {
    (1.0 + ZOOM_FOCAL_LENGTH) * x / (ZOOM_FOCAL_LENGTH + x)
}

fn zoom_out_slope(x: f64) -> f64 {
    (1.0 + ZOOM_FOCAL_LENGTH) * ZOOM_FOCAL_LENGTH / (ZOOM_FOCAL_LENGTH + x).powi(2)
}

fn android_bounce_segment(x: f64) -> (f64, f64) {
    let index = ANDROID_BOUNCE_BREAKS.partition_point(|&end| end <= x);
    let (center, height) = [(0.0, 0.0), (0.54719, 0.7), (0.8526, 0.9), (1.0435, 0.95)][index];
    (x * ANDROID_BOUNCE_STRETCH - center, height)
}

fn path_segment(interpolation: Interpolation, x: f64) -> Bezier {
    use Interpolation::*;
    // Android framework, SystemUI, and WindowManager Shell interpolator presets.
    let controls = match interpolation {
        FastOutSlowIn => [0.4, 0.0, 0.2, 1.0],
        FastOutLinearIn => [0.4, 0.0, 1.0, 1.0],
        LinearOutSlowIn => [0.0, 0.0, 0.2, 1.0],
        EmphasizedAccelerate => [0.3, 0.0, 0.8, 0.15],
        EmphasizedDecelerate => [0.05, 0.7, 0.1, 1.0],
        Standard => [0.2, 0.0, 0.0, 1.0],
        StandardAccelerate => [0.3, 0.0, 1.0, 1.0],
        StandardDecelerate => [0.0, 0.0, 0.0, 1.0],
        FastOutSlowInReverse => [0.8, 0.0, 0.6, 1.0],
        SlowOutLinearIn => [0.8, 0.0, 1.0, 1.0],
        AggressiveEaseInOut => [0.6, 0.0, 0.4, 1.0],
        AlphaOut => [0.0, 0.0, 0.8, 1.0],
        Custom4040 => [0.4, 0.0, 0.6, 1.0],
        IconOvershot => [0.4, 0.0, 0.2, 1.4],
        IconOvershotLess => [0.4, 0.0, 0.2, 1.1],
        PanelCloseAccelerated => [0.3, 0.0, 0.5, 1.0],
        TouchResponse => [0.3, 0.0, 0.1, 1.0],
        TouchResponseReverse => [0.9, 0.0, 0.7, 1.0],
        BackGesture => [0.1, 0.1, 0.0, 1.0],
        SlowdownInterpolator => [0.5, 1.0, 0.5, 1.0],
        DimInterpolator => [0.23, 0.87, 0.52, -0.11],
        FastDimInterpolator => [0.23, 0.87, 0.83, 0.83],
        Emphasized | ExaggeratedEase | EmphasizedComplement => {
            let (join, first, second) = match interpolation {
                Emphasized => (
                    [EMPHASIZED_JOIN, 0.4],
                    [0.05, 0.0, 0.133333, 0.06],
                    [0.208333, 0.82, 0.25, 1.0],
                ),
                ExaggeratedEase => (
                    [EMPHASIZED_JOIN, 0.4],
                    [0.05, 0.0, 0.133333, 0.08],
                    [0.225, 0.94, 0.5, 1.0],
                ),
                _ => (
                    [EMPHASIZED_COMPLEMENT_JOIN, 0.66],
                    [0.1217, 0.0462, 0.15, 0.4686],
                    [0.1834, 0.8878, EMPHASIZED_COMPLEMENT_JOIN, 1.0],
                ),
            };
            return if x < join[0] {
                Bezier::new([0.0, 0.0], join, first)
            } else {
                Bezier::new(join, [1.0, 1.0], second)
            };
        }
        _ => unreachable!("interpolation has no Bézier path"),
    };
    Bezier::new([0.0, 0.0], [1.0, 1.0], controls)
}

struct Bezier {
    x: [f64; 4],
    y: [f64; 4],
}

impl Bezier {
    fn new(start: [f64; 2], end: [f64; 2], [x1, y1, x2, y2]: [f64; 4]) -> Self {
        Self {
            x: [start[0], x1, x2, end[0]],
            y: [start[1], y1, y2, end[1]],
        }
    }

    fn parameter(&self, progress: f64) -> f64 {
        if progress <= self.x[0] {
            return 0.0;
        }
        if progress >= self.x[3] {
            return 1.0;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..30 {
            let t = (low + high) * 0.5;
            if cubic(t, self.x) < progress {
                low = t;
            } else {
                high = t;
            }
        }
        (low + high) * 0.5
    }

    fn value(&self, progress: f64) -> f64 {
        cubic(self.parameter(progress), self.y)
    }

    fn derivative(&self, progress: f64) -> Option<f64> {
        let t = self.parameter(progress);
        if t == 0.0 || t == 1.0 {
            let indices = if t == 0.0 { [0, 1, 2, 3] } else { [3, 2, 1, 0] };
            let start = indices[0];
            for index in indices.into_iter().skip(1) {
                let (dx, dy) = (self.x[index] - self.x[start], self.y[index] - self.y[start]);
                if dx != 0.0 || dy != 0.0 {
                    return (dx != 0.0).then_some(dy / dx);
                }
            }
        }
        Some(cubic_slope(t, self.y) / cubic_slope(t, self.x))
    }
}

fn cubic(t: f64, [start, first, second, end]: [f64; 4]) -> f64 {
    let u = 1.0 - t;
    u.powi(3) * start + 3.0 * u * t * (u * first + t * second) + t.powi(3) * end
}

fn cubic_slope(t: f64, [start, first, second, end]: [f64; 4]) -> f64 {
    let u = 1.0 - t;
    3.0 * (u * u * (first - start) + 2.0 * u * t * (second - first) + t * t * (end - second))
}

/// Sample a cubic Bézier timing curve at normalized progress.
pub fn cubic_bezier(progress: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    Bezier::new([0.0, 0.0], [1.0, 1.0], [x1, y1, x2, y2].map(f64::from)).value(f64::from(progress))
        as f32
}

/// Sample the cubic-out curve at normalized progress.
pub fn ease_out_cubic(progress: f64) -> f64 {
    1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3)
}

/// Sample the sinusoidal in-out curve at normalized progress.
pub fn ease_in_out_sine(progress: f32) -> f32 {
    (1.0 - (std::f32::consts::PI * progress.clamp(0.0, 1.0)).cos()) * 0.5
}
