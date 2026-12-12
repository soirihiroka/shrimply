use super::Timing;
use std::time::Duration;

// AndroidX SwitchCompat ObjectAnimator and MaterialSwitch's pressed vector.
pub(super) const SWITCH_SLIDE: Timing = Timing {
    duration: Duration::from_millis(250),
    easing: |t| (1. - (std::f64::consts::PI * t).cos()) * 0.5,
};
pub(super) const SWITCH_PRESS: Timing = Timing {
    duration: Duration::from_millis(100),
    easing: |t| f64::from(panko_interpolation::cubic_bezier(t as f32, 0.2, 0., 0., 1.)),
};

// Material 3 Expressive's Fast Spatial and Fast Effects springs. The time
// window lets Nori retire the animation after the spring has settled.
const SPATIAL_DURATION: Duration = Duration::from_millis(450);
const EFFECTS_DURATION: Duration = Duration::from_millis(150);

pub(super) const FAST_SPATIAL: Timing = Timing {
    duration: SPATIAL_DURATION,
    easing: |progress| {
        let omega = 800.0_f64.sqrt();
        let damping_ratio = 0.6;
        let seconds = SPATIAL_DURATION.as_secs_f64() * progress;
        let decay = damping_ratio * omega;
        let oscillation = omega * (1.0 - damping_ratio * damping_ratio).sqrt();
        let (sin, cos) = (oscillation * seconds).sin_cos();
        1.0 - (-decay * seconds).exp() * (cos + decay / oscillation * sin)
    },
};

pub(super) const FAST_EFFECTS: Timing = Timing {
    duration: EFFECTS_DURATION,
    easing: |progress| {
        let phase = 3800.0_f64.sqrt() * EFFECTS_DURATION.as_secs_f64() * progress;
        1.0 - (1.0 + phase) * (-phase).exp()
    },
};
// Floating sheet opening spring from libadwaita's adw-floating-sheet.c.
pub(crate) fn adwaita_dialog_open(progress: f64) -> f64 {
    damped_response(0.35 * progress, 500.0_f64.sqrt(), 0.62)
}

// SwiftUI's zero-bounce response. The perceptual duration sets the
// frequency. Continue sampling the tail until subpixel displacement.
pub(crate) const SHEET: Timing = Timing {
    duration: Duration::from_millis(280),
    easing: |t| {
        let phase = std::f64::consts::TAU * t * 280. / 180.;
        1. - (1. + phase) * (-phase).exp()
    },
};

fn damped_response(elapsed: f64, frequency: f64, damping: f64) -> f64 {
    let damped_frequency = frequency * (1.0 - damping * damping).sqrt();
    let phase = damped_frequency * elapsed;
    1.0 - (-damping * frequency * elapsed).exp()
        * (phase.cos() + damping * frequency / damped_frequency * phase.sin())
}
pub(crate) fn material_dialog_enter(progress: f64) -> f64 {
    f64::from(panko_interpolation::cubic_bezier(
        progress as f32,
        0.05,
        0.7,
        0.1,
        1.0,
    ))
}

pub(crate) fn material_dialog_exit(progress: f64) -> f64 {
    f64::from(panko_interpolation::cubic_bezier(
        progress as f32,
        0.3,
        0.0,
        0.8,
        0.15,
    ))
}
