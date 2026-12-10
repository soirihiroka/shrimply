/// Underdamped response for the Material button's spatial transition.
pub(super) fn expressive_spring(progress: f64) -> f64 {
    let damping = 7.0;
    let frequency = 10.0;
    let phase = frequency * progress;
    1.0 - (-damping * progress).exp() * (phase.cos() + damping / frequency * phase.sin())
}
