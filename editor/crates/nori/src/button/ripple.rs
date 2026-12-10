//! Bounded Material state layer with a press-origin reveal and release fade.
use super::{Color, Instant, Rect, Vec2};
use panko_interpolation::cubic_bezier;
use std::time::Duration;

const FADE_IN: Duration = Duration::from_millis(75);
const EXPAND: Duration = Duration::from_millis(225);
const FADE_OUT: Duration = Duration::from_millis(150);
const PRESSED_ALPHA: f32 = 0.10;

#[derive(Clone, Copy)]
pub(super) struct Ripple {
    origin: Vec2,
    start: Instant,
    release: Option<Instant>,
}

#[derive(Clone, Copy)]
pub struct RippleDraw {
    pub center: Vec2,
    pub radius: f32,
    pub color: Color,
    pub(super) animating: bool,
}

impl Ripple {
    pub(super) fn new(origin: Vec2) -> Self {
        Self {
            origin,
            start: Instant::now(),
            release: None,
        }
    }

    pub(super) fn held(self) -> bool {
        self.release.is_none()
    }

    pub(super) fn release(&mut self, now: Instant) {
        if self.release.is_none() {
            self.release = Some(now);
        }
    }

    pub(super) fn draw(self, now: Instant, bounds: Rect, color: Color) -> Option<RippleDraw> {
        let elapsed = now.saturating_duration_since(self.start);
        let release = self.release.map(|release| release.max(self.start + EXPAND));
        let fade = release.map_or(0.0, |release| {
            fraction(now.saturating_duration_since(release), FADE_OUT)
        });
        if fade >= 1.0 {
            return None;
        }
        // A quick release still shows the expanding state layer before it fades.
        let alpha = if self.release.is_some() {
            1.0
        } else {
            fraction(elapsed, FADE_IN)
        };
        let progress = fraction(elapsed, EXPAND);
        let eased = cubic_bezier(progress, 0.4, 0.0, 0.2, 1.0);
        let size = bounds.size();
        let minimum = size.max_element() * 0.3;
        let maximum = size.length() * 0.5 + 10.0;
        Some(RippleDraw {
            center: self.origin.lerp(bounds.center(), progress),
            radius: minimum + (maximum - minimum) * eased,
            color: color.alpha_multiply(PRESSED_ALPHA * alpha * (1.0 - fade)),
            animating: elapsed < EXPAND || self.release.is_some(),
        })
    }
}

fn fraction(elapsed: Duration, duration: Duration) -> f32 {
    elapsed.min(duration).div_duration_f64(duration) as f32
}
