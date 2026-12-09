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
