/// Separate an intentional drag from finger jitter while allowing a second
/// contact to claim the gesture before any single-pointer edit begins.
pub(crate) fn touch_dragged(origin: crate::Vec2, point: crate::Vec2) -> bool {
    const TOUCH_DRAG_THRESHOLD: f32 = 8.0;
    origin.distance_squared(point) >= TOUCH_DRAG_THRESHOLD * TOUCH_DRAG_THRESHOLD
}

/// Centroid and RMS diameter keep pinch scaling independent of contact order.
pub(crate) fn touch_geometry(contacts: &[(u64, crate::Vec2)]) -> (crate::Vec2, f32) {
    let count = contacts.len() as f32;
    let center = contacts
        .iter()
        .map(|(_, point)| *point)
        .sum::<crate::Vec2>()
        / count;
    let span = (contacts
        .iter()
        .map(|(_, point)| point.distance_squared(center))
        .sum::<f32>()
        / count)
        .sqrt()
        * 2.0;
    (center, span)
}

/// Integrate exponential deceleration with GtkScrolledWindow's friction.
pub(crate) fn fling(velocity: &mut crate::Vec2, elapsed: std::time::Duration) -> crate::Vec2 {
    const FRICTION: f32 = 4.;
    let previous = *velocity;
    *velocity *= (-FRICTION * elapsed.as_secs_f32()).exp();
    (previous - *velocity) / FRICTION
}

/// AdwClamp's cubic curve has unit slope where tightening begins.
pub fn clamp_size(size: f32, threshold: f32, maximum: f32) -> f32 {
    let lower = threshold.min(maximum);
    if size <= lower || maximum == lower {
        return size.min(maximum);
    }
    let span = maximum - lower;
    let t = ((size - lower) / (3. * span)).min(1.);
    (lower + span * panko_interpolation::ease_out_cubic(f64::from(t)) as f32).floor()
}
