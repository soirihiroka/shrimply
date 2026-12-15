/// Firefox's autoscroll acceleration expressed in logical pixels per second.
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
    /// Track the pointer directly, even if the thumb has stopped at an edge.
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
    pending_track_origin: Option<f32>,
    pub live_fraction: Option<f32>,
}

impl Slider {
    pub fn begin(self, position: Vec2, shift: bool, page: f32) -> SliderDrag {
        let axis = usize::from(self.vertical);
        let travel = self.travel;
        let origin = position[axis];
        let on_thumb = self.thumb.size().min_element() > 0. && self.thumb.contains(position);
        // Absolute drags use the actual track origin, even when the initial
        // press is in the margin just beyond one end of the painted rail.
        let (origin, start) = if on_thumb {
            (origin, self.fraction)
        } else if shift {
            let distance = origin - self.start - self.fraction * travel;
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
            // Merely picking up a clamped thumb must not seek. Switch to
            // the absolute track position when it actually starts moving.
            pending_track_origin: (on_thumb && self.follow_pointer && !shift).then_some(self.start),
            live_fraction: self.follow_pointer.then_some(start),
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
        if let Some(track) = self.pending_track_origin {
            let movement = position[self.axis] - self.origin;
            let from_fill = position[self.axis] - (track + self.start * self.travel);
            // The grab can start ahead of the fill under a stopped thumb.
            // Wait until the pointer crosses it instead of reversing direction.
            if movement * from_fill > 0. {
                self.pending_track_origin = None;
                self.origin = track;
                self.start = 0.;
            } else if !shift {
                return self.start;
            }
        }
        let delta = (position[self.axis] - self.origin) / self.travel;
        // GtkRange keeps the grab offset and uses quarter speed for scales.
        let value = (self.start + if self.fine { delta * 0.25 } else { delta }).clamp(0., 1.);
        if let Some(fraction) = &mut self.live_fraction {
            *fraction = value;
        }
        if shift != self.fine {
            self.pending_track_origin = None;
            self.origin = position[self.axis];
            self.start = value;
            self.fine = shift;
        }
        value
    }
}

/// Separate an intentional drag from finger jitter while allowing a second
/// contact to claim the gesture before any single-pointer edit begins.
pub(crate) fn touch_dragged(origin: Vec2, point: Vec2) -> bool {
    origin.distance_squared(point) >= crate::TOUCH_SLOP * crate::TOUCH_SLOP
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
pub(crate) fn fling(velocity: &mut Vec2, elapsed: std::time::Duration) -> Vec2 {
    const FRICTION: f32 = 4.;
    let previous = *velocity;
    *velocity *= (-FRICTION * elapsed.as_secs_f32()).exp();
    (previous - *velocity) / FRICTION
}
