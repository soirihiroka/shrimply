/// Firefox's autoscroll acceleration expressed in logical pixels per second.
pub(super) fn scroll_velocity(distance: f32) -> f32 {
    let d = distance.abs() / 12.;
    distance.signum() * (d * d.sqrt() - 1.).max(0.) * 50.
}
