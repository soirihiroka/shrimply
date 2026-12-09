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

pub(crate) fn value(interpolation: Interpolation, progress: f64) -> f64 {
    use Interpolation::*;
    let x = progress.clamp(0.0, 1.0);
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
        QuadIn => x * x,
        QuadOut => 1.0 - (1.0 - x).powi(2),
        QuadInOut => power_in_out(x, 2),
        CubicIn => x.powi(3),
        CubicOut => 1.0 - (1.0 - x).powi(3),
        CubicInOut => power_in_out(x, 3),
        QuartIn => x.powi(4),
        QuartOut => 1.0 - (1.0 - x).powi(4),
        QuartInOut => power_in_out(x, 4),
        QuintIn => x.powi(5),
        QuintOut => 1.0 - (1.0 - x).powi(5),
        QuintInOut => power_in_out(x, 5),
        ExpoIn => {
            if x != 0.0 {
                2.0_f64.powf(10.0 * x - 10.0)
            } else {
                0.0
            }
        }
        ExpoOut => {
            if x != 1.0 {
                1.0 - 2.0_f64.powf(-10.0 * x)
            } else {
                1.0
            }
        }
        ExpoInOut => {
            if x == 0.0 || x == 1.0 {
                x
            } else if x < 0.5 {
                2.0_f64.powf(20.0 * x - 10.0) * 0.5
            } else {
                (2.0 - 2.0_f64.powf(-20.0 * x + 10.0)) * 0.5
            }
        }
        CircIn => 1.0 - (1.0 - x * x).max(0.0).sqrt(),
        CircOut => (1.0 - (x - 1.0).powi(2)).max(0.0).sqrt(),
        CircInOut => {
            if x < 0.5 {
                (1.0 - (1.0 - (2.0 * x).powi(2)).max(0.0).sqrt()) * 0.5
            } else {
                ((1.0 - (-2.0 * x + 2.0).powi(2)).max(0.0).sqrt() + 1.0) * 0.5
            }
        }
        BackIn | Anticipate => back(x, back_tension(interpolation)),
        BackOut | Overshoot | Overshoot075 | Overshoot12 | Overshoot17 => {
            1.0 - back(1.0 - x, back_tension(interpolation))
        }
        BackInOut | AnticipateOvershoot => {
            let tension = back_tension(interpolation);
            if x < 0.5 {
                0.5 * back(2.0 * x, tension)
            } else {
                1.0 - 0.5 * back(2.0 * (1.0 - x), tension)
            }
        }
        ElasticIn => {
            if x == 0.0 || x == 1.0 {
                x
            } else {
                -2.0_f64.powf(10.0 * x - 10.0) * ((10.0 * x - 10.75) * (2.0 * PI / 3.0)).sin()
            }
        }
        ElasticOut => {
            if x == 0.0 || x == 1.0 {
                x
            } else {
                2.0_f64.powf(-10.0 * x) * ((10.0 * x - 0.75) * (2.0 * PI / 3.0)).sin() + 1.0
            }
        }
        ElasticInOut => {
            if x == 0.0 || x == 1.0 {
                x
            } else if x < 0.5 {
                -(2.0_f64.powf(20.0 * x - 10.0) * ((20.0 * x - 11.125) * (2.0 * PI / 4.5)).sin())
                    * 0.5
            } else {
                (2.0_f64.powf(-20.0 * x + 10.0) * ((20.0 * x - 11.125) * (2.0 * PI / 4.5)).sin())
                    * 0.5
                    + 1.0
            }
        }
        BounceIn => 1.0 - bounce_out(1.0 - x),
        BounceOut => bounce_out(x),
        BounceInOut => {
            if x < 0.5 {
                (1.0 - bounce_out(1.0 - 2.0 * x)) * 0.5
            } else {
                (1.0 + bounce_out(2.0 * x - 1.0)) * 0.5
            }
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
    match interpolation {
        Linear => Some(1.0),
        Instant => Some(0.0),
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
            let error = sigmoid(-5.0);
            let value = sigmoid(10.0 * (x - 0.5));
            Some(10.0 * value * (1.0 - value) / (1.0 - 2.0 * error))
        }
        SineIn => Some(FRAC_PI_2 * (x * FRAC_PI_2).sin()),
        SineOut => Some(FRAC_PI_2 * (x * FRAC_PI_2).cos()),
        SineInOut => Some(FRAC_PI_2 * (PI * x).sin()),
        QuadIn => Some(2.0 * x),
        QuadOut => Some(2.0 * (1.0 - x)),
        QuadInOut => Some(power_in_out_derivative(x, 2)),
        CubicIn => Some(3.0 * x.powi(2)),
        CubicOut => Some(3.0 * (1.0 - x).powi(2)),
        CubicInOut => Some(power_in_out_derivative(x, 3)),
        QuartIn => Some(4.0 * x.powi(3)),
        QuartOut => Some(4.0 * (1.0 - x).powi(3)),
        QuartInOut => Some(power_in_out_derivative(x, 4)),
        QuintIn => Some(5.0 * x.powi(4)),
        QuintOut => Some(5.0 * (1.0 - x).powi(4)),
        QuintInOut => Some(power_in_out_derivative(x, 5)),
        ExpoIn if x == 0.0 => None,
        ExpoIn => Some(10.0 * LN_2 * 2.0_f64.powf(10.0 * x - 10.0)),
        ExpoOut if x == 1.0 => None,
        ExpoOut => Some(10.0 * LN_2 * 2.0_f64.powf(-10.0 * x)),
        ExpoInOut if x == 0.0 || x == 1.0 => None,
        ExpoInOut if x < 0.5 => Some(10.0 * LN_2 * 2.0_f64.powf(20.0 * x - 10.0)),
        ExpoInOut => Some(10.0 * LN_2 * 2.0_f64.powf(-20.0 * x + 10.0)),
        CircIn if x == 1.0 => None,
        CircIn => Some(x / (1.0 - x * x).sqrt()),
        CircOut if x == 0.0 => None,
        CircOut => Some((1.0 - x) / (1.0 - (x - 1.0).powi(2)).sqrt()),
        CircInOut if x == 0.5 => None,
        CircInOut if x < 0.5 => Some(2.0 * x / (1.0 - 4.0 * x * x).sqrt()),
        CircInOut => Some(2.0 * (1.0 - x) / (1.0 - (-2.0 * x + 2.0).powi(2)).sqrt()),
        BackIn | Anticipate => Some(back_slope(x, back_tension(interpolation))),
        BackOut | Overshoot | Overshoot075 | Overshoot12 | Overshoot17 => {
            Some(back_slope(1.0 - x, back_tension(interpolation)))
        }
        BackInOut | AnticipateOvershoot => Some(back_slope(
            2.0 * x.min(1.0 - x),
            back_tension(interpolation),
        )),
        ElasticIn if x == 0.0 || x == 1.0 => None,
        ElasticIn => {
            let frequency = 2.0 * PI / 3.0;
            let angle = (10.0 * x - 10.75) * frequency;
            let amplitude = 2.0_f64.powf(10.0 * x - 10.0);
            Some(-amplitude * (10.0 * LN_2 * angle.sin() + 10.0 * frequency * angle.cos()))
        }
        ElasticOut if x == 0.0 || x == 1.0 => None,
        ElasticOut => {
            let frequency = 2.0 * PI / 3.0;
            let angle = (10.0 * x - 0.75) * frequency;
            let amplitude = 2.0_f64.powf(-10.0 * x);
            Some(amplitude * (-10.0 * LN_2 * angle.sin() + 10.0 * frequency * angle.cos()))
        }
        ElasticInOut if x == 0.0 || x == 1.0 => None,
        ElasticInOut if x < 0.5 => {
            let frequency = 2.0 * PI / 4.5;
            let angle = (20.0 * x - 11.125) * frequency;
            let amplitude = 2.0_f64.powf(20.0 * x - 10.0);
            Some(-0.5 * amplitude * (20.0 * LN_2 * angle.sin() + 20.0 * frequency * angle.cos()))
        }
        ElasticInOut => {
            let frequency = 2.0 * PI / 4.5;
            let angle = (20.0 * x - 11.125) * frequency;
            let amplitude = 2.0_f64.powf(-20.0 * x + 10.0);
            Some(0.5 * amplitude * (-20.0 * LN_2 * angle.sin() + 20.0 * frequency * angle.cos()))
        }
        BounceIn => bounce_out_derivative(1.0 - x),
        BounceOut => bounce_out_derivative(x),
        BounceInOut if x < 0.5 => bounce_out_derivative(1.0 - 2.0 * x),
        BounceInOut => bounce_out_derivative(2.0 * x - 1.0),
        Spring => {
            let (window, window_slope) = spring_window(x);
            let phase = SPRING_FREQUENCY * x;
            Some(
                (-phase).exp() * (SPRING_FREQUENCY * phase * window - (1.0 + phase) * window_slope),
            )
        }
        Jump => Some(0.0),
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

fn power_in_out(x: f64, power: i32) -> f64 {
    if x < 0.5 {
        (2.0 * x).powi(power) * 0.5
    } else {
        1.0 - (-2.0 * x + 2.0).powi(power) * 0.5
    }
}

fn power_in_out_derivative(x: f64, power: i32) -> f64 {
    let coefficient = power as f64;
    if x < 0.5 {
        coefficient * (2.0 * x).powi(power - 1)
    } else {
        coefficient * (-2.0 * x + 2.0).powi(power - 1)
    }
}

fn bounce_out(mut x: f64) -> f64 {
    if x < BOUNCE_FIRST {
        BOUNCE_SCALE * x * x
    } else if x < BOUNCE_SECOND {
        x -= 1.5 / BOUNCE_DIVISOR;
        BOUNCE_SCALE * x * x + 0.75
    } else if x < BOUNCE_THIRD {
        x -= 2.25 / BOUNCE_DIVISOR;
        BOUNCE_SCALE * x * x + 0.9375
    } else {
        x -= 2.625 / BOUNCE_DIVISOR;
        BOUNCE_SCALE * x * x + 0.984375
    }
}

fn bounce_out_derivative(x: f64) -> Option<f64> {
    if BOUNCE_OUT_BREAKS.contains(&x) {
        return None;
    }
    let offset = if x < BOUNCE_FIRST {
        0.0
    } else if x < BOUNCE_SECOND {
        1.5 / BOUNCE_DIVISOR
    } else if x < BOUNCE_THIRD {
        2.25 / BOUNCE_DIVISOR
    } else {
        2.625 / BOUNCE_DIVISOR
    };
    Some(2.0 * BOUNCE_SCALE * (x - offset))
}

fn back_tension(interpolation: Interpolation) -> f64 {
    match interpolation {
        Interpolation::Anticipate | Interpolation::Overshoot => 2.0,
        Interpolation::AnticipateOvershoot => 3.0,
        Interpolation::Overshoot075 => 0.75,
        Interpolation::Overshoot12 => 1.2,
        Interpolation::Overshoot17 => 1.7,
        Interpolation::BackInOut => BACK_IN_OUT,
        _ => BACK,
    }
}

fn back(x: f64, tension: f64) -> f64 {
    x * x * ((tension + 1.0) * x - tension)
}

fn back_slope(x: f64, tension: f64) -> f64 {
    x * (3.0 * (tension + 1.0) * x - 2.0 * tension)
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
                let dx = self.x[index] - self.x[start];
                let dy = self.y[index] - self.y[start];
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
