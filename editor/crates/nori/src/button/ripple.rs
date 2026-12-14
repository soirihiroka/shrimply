//! Bounded Material state layer matching AOSP RippleForeground.java.
use super::{Color, Instant, Rect, Vec2};
use panko_interpolation::cubic_bezier;
use std::time::Duration;

// AOSP graphics/java/android/graphics/drawable/RippleForeground.java
const OPACITY_ENTER: Duration = Duration::from_millis(75);
const RIPPLE_ENTER: Duration = Duration::from_millis(225);
const OPACITY_HOLD: Duration = Duration::from_millis(75 + 150);
const OPACITY_EXIT: Duration = Duration::from_millis(150);
const PRESSED_ALPHA: f32 = 0.10;

#[derive(Clone, Copy)]
pub(super) struct Ripple {
    /// Offset from the control center so ripples stay anchored across layer/scroll transforms.
    offset: Vec2,
    start: Instant,
    release: Option<Instant>,
    cancelled: bool,
}

#[derive(Clone, Copy)]
pub struct RippleDraw {
    pub center: Vec2,
    pub radius: f32,
    pub color: Color,
    pub(super) animating: bool,
}

impl Ripple {
    pub(super) fn new(offset: Vec2) -> Self {
        Self {
            offset,
            start: Instant::now(),
            release: None,
            cancelled: false,
        }
    }

    pub(super) fn release(&mut self, now: Instant) {
        if self.release.is_none() {
            self.release = Some(now);
        }
    }

    pub(super) fn cancel(&mut self, now: Instant) {
        if self.release.is_none() {
            self.release = Some(now);
            self.cancelled = true;
        }
    }

    pub(super) fn draw(self, now: Instant, bounds: Rect, color: Color) -> Option<RippleDraw> {
        let elapsed = now.saturating_duration_since(self.start);
        let fade_start = self.release.map(|release| {
            if self.cancelled {
                release
            } else {
                release.max(self.start + OPACITY_HOLD)
            }
        });
        let fade = fade_start.map_or(0.0, |start| {
            fraction(now.saturating_duration_since(start), OPACITY_EXIT)
        });
        if fade >= 1.0 {
            return None;
        }
        // Enter opacity ramps linearly over OPACITY_ENTER; a cancelled ripple fades
        // smoothly from whatever alpha it reached instead of flashing to full opacity.
        let enter_alpha = if let Some(release) = self.release.filter(|_| self.cancelled) {
            fraction(release.saturating_duration_since(self.start), OPACITY_ENTER)
        } else {
            fraction(elapsed, OPACITY_ENTER)
        };
        if self.cancelled && enter_alpha <= 0.0 {
            return None;
        }
        let progress = fraction(elapsed, RIPPLE_ENTER);
        let eased = cubic_bezier(progress, 0.4, 0.0, 0.2, 1.0);
        let size = bounds.size();
        let half = size * 0.5;
        let start_pos = bounds.center() + self.offset.clamp(-half, half);
        let minimum = size.max_element() * 0.3;
        let maximum = size.length() * 0.5 + 10.0;
        Some(RippleDraw {
            center: start_pos.lerp(bounds.center(), eased),
            radius: minimum + (maximum - minimum) * eased,
            color: color.alpha_multiply(PRESSED_ALPHA * enter_alpha * (1.0 - fade)),
            animating: elapsed < RIPPLE_ENTER || self.release.is_some(),
        })
    }
}

fn fraction(elapsed: Duration, duration: Duration) -> f32 {
    elapsed.min(duration).div_duration_f64(duration) as f32
}
