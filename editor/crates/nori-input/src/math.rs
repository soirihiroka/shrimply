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
}

#[derive(Clone, Copy)]
pub struct SliderDrag {
    axis: usize,
    origin: f32,
    start: f32,
    travel: f32,
    fine: bool,
    page: bool,
}

impl Slider {
    pub fn begin(self, position: Vec2, shift: bool, page: f32) -> SliderDrag {
        let axis = usize::from(self.vertical);
        let travel = self.travel;
        let origin = position[axis];
        let distance = origin - self.start - self.fraction * travel;
        let on_thumb = self.thumb.contains(position);
        let start = if on_thumb {
            self.fraction
        } else if shift {
            self.fraction + page * distance.signum()
        } else {
            self.fraction + distance / travel
        };
        SliderDrag {
            axis,
            origin,
            start: start.clamp(0., 1.),
            travel,
            fine: shift && on_thumb,
            page: shift && !on_thumb,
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
        let delta = (position[self.axis] - self.origin) / self.travel;
        // GtkRange keeps the grab offset and uses quarter speed for scales.
        let value = (self.start + if self.fine { delta * 0.25 } else { delta }).clamp(0., 1.);
        if shift != self.fine {
            self.origin = position[self.axis];
            self.start = value;
            self.fine = shift;
        }
        value
    }
}
