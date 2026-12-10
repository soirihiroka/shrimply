use super::Timing;
use std::time::Duration;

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
    let damping = 0.62;
    let frequency = 500.0_f64.sqrt();
    let damped_frequency = frequency * (1.0_f64 - damping * damping).sqrt();
    let elapsed = 0.35 * progress;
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
