//! Retargetable transitions for frame-driven controls.

pub use panko_interpolation::{cubic_bezier, ease_in_out_sine, ease_out_cubic};
pub use web_time::Instant;

pub use nori_theme::Timing;

#[derive(Clone, Copy, Default)]
pub struct Transition {
    value: f64,
    motion: Option<Motion>,
}

#[derive(Clone, Copy)]
struct Motion {
    from: f64,
    to: f64,
    start: Instant,
    timing: Timing,
}

impl Transition {
    pub fn new(value: f64) -> Self {
        Self {
            value,
            motion: None,
        }
    }

    pub fn value(self) -> f64 {
        self.value
    }

    /// Stay pending until the caller samples the final value and paints it.
    pub fn pending(self) -> bool {
        self.motion.is_some()
    }

    pub fn is_settled(self, target: f64) -> bool {
        self.motion.is_none() && self.value == target
    }

    /// Sample at `now`, continuing from that value if the target changed.
    pub fn advance(&mut self, now: Instant, target: f64, timing: Timing) -> bool {
        if timing.duration.is_zero() {
            *self = Self::new(target);
            return false;
        }

        let previous_target = self.motion.map_or(self.value, |motion| motion.to);
        if let Some(motion) = self.motion {
            let (value, active) = motion.timing.sample(
                motion.from,
                motion.to,
                now.saturating_duration_since(motion.start),
            );
            self.value = value;
            if !active {
                self.motion = None;
            }
        }
        if target != previous_target {
            self.motion = (self.value != target).then_some(Motion {
                from: self.value,
                to: target,
                start: now,
                timing,
            });
        }
        self.pending()
    }
}
