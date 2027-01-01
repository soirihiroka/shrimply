/// Firefox's autoscroll acceleration expressed in logical pixels per second.
#[cfg(feature = "dispatch")]
pub(super) fn scroll_velocity(distance: f32) -> f32 {
    let d = distance.abs() / 12.;
    distance.signum() * (d * d.sqrt() - 1.).max(0.) * 50.
}

use panko_geometry::{Rect, Vec2};

/// Range geometry retained with the input target. A press must use the
/// position displayed on screen, even if playback has since advanced.
#[derive(Clone, Copy)]
pub struct Slider {
    pub fraction: f32,
    pub thumb: Rect,
    pub track_length: f32,
    pub start: f32,
    pub travel: f32,
    pub vertical: bool,
    /// Show the live drag value while waiting for the host to update.
    pub follow_pointer: bool,
}

#[derive(Clone, Copy)]
pub struct SliderDrag {
    axis: usize,
    origin: f32,
    start: f32,
    travel: f32,
    fine: bool,
    page: bool,
    /// Value at capture, before absolute movement or fine-adjustment rebasing.
    pub initial_fraction: f32,
    pub live_fraction: Option<f32>,
}

impl Slider {
    pub fn begin(self, position: Vec2, shift: bool, page: f32) -> SliderDrag {
        let axis = usize::from(self.vertical);
        let travel = self.travel;
        let origin = position[axis];
        let on_thumb = self.thumb.size().min_element() > 0. && self.thumb.contains(position);
        // Recover a whole-point grab offset only when it reproduces the
        // stored fraction exactly. Otherwise keep the subpoint offset.
        let distance = origin - self.start - self.fraction * travel;
        let anchor = self.start + distance.round();
        let anchored =
            ((f64::from(origin) - f64::from(anchor)) / f64::from(travel)) as f32 == self.fraction;
        let (origin, start) = if on_thumb && (shift || !anchored) {
            (origin, self.fraction)
        } else if on_thumb {
            (anchor, 0.)
        } else if shift {
            (
                origin,
                (self.fraction + page * distance.signum()).clamp(0., 1.),
            )
        } else {
            (self.start, 0.)
        };
        SliderDrag {
            axis,
            origin,
            start,
            travel,
            fine: shift && on_thumb,
            page: shift && !on_thumb,
            initial_fraction: self.fraction,
            live_fraction: self.follow_pointer.then_some(if on_thumb {
                self.fraction
            } else {
                start
            }),
        }
    }
}

impl SliderDrag {
    pub fn fine(&self) -> bool {
        self.fine
    }

    pub fn update(&mut self, position: Vec2, shift: bool) -> f32 {
        if self.page {
            return self.start;
        }
        // Preserve the grab offset and use quarter speed for fine adjustment.
        let speed = if self.fine { 0.25 } else { 1. };
        let distance = (f64::from(position[self.axis]) - f64::from(self.origin)) * speed;
        let travel = f64::from(self.travel);
        // Preserve exact stops even if projecting the stored fraction back
        // to points loses a bit. Compare in the original fraction's precision.
        let stop = if distance > 0. { 1. } else { 0. };
        let value = if distance == 0. {
            self.start
        } else if ((stop * travel - distance) / travel) as f32 == self.start {
            stop as f32
        } else {
            let grab = f64::from(self.start * self.travel);
            ((grab + distance) / travel).clamp(0., 1.) as f32
        };
        if let Some(fraction) = &mut self.live_fraction {
            *fraction = value;
        }
        if shift != self.fine {
            self.origin = position[self.axis];
            self.start = value;
            self.fine = shift;
        }
        value
    }
}

/// Separate an intentional drag from finger jitter while allowing a second
/// contact to claim the gesture before any single-pointer edit begins.
pub fn touch_dragged(origin: Vec2, point: Vec2) -> bool {
    dragged(origin, point, crate::touch_slop())
}

pub(super) fn dragged(origin: Vec2, point: Vec2, threshold: f32) -> bool {
    let distance = origin.distance_squared(point);
    distance > 0. && distance >= threshold * threshold
}

/// Centroid and RMS diameter keep pinch scaling independent of contact order.
pub(crate) fn touch_geometry(contacts: &[(u64, Vec2)]) -> (Vec2, f32) {
    let count = contacts.len() as f32;
    let center = contacts.iter().map(|(_, point)| *point).sum::<Vec2>() / count;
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
#[cfg(all(feature = "dispatch", not(target_os = "android")))]
pub(crate) fn fling(velocity: &mut Vec2, elapsed: std::time::Duration) -> Vec2 {
    const FRICTION: f32 = 4.;
    let previous = *velocity;
    *velocity *= (-FRICTION * elapsed.as_secs_f32()).exp();
    (previous - *velocity) / FRICTION
}
