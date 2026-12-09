//! Retargetable transitions for frame-driven controls.

use std::time::Duration;

pub use panko_interpolation::ease_out_cubic;
pub use web_time::Instant;

#[derive(Clone, Copy)]
pub struct Timing {
    pub duration: Duration,
    pub easing: fn(f64) -> f64,
}

impl Timing {
    pub fn sample(self, from: f64, to: f64, elapsed: Duration) -> (f64, bool) {
        if elapsed >= self.duration {
            return (to, false);
        }
        let progress = elapsed.div_duration_f64(self.duration);
        (from + (to - from) * (self.easing)(progress), true)
    }
}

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

    /// Apply direct motion to the value and its in-flight transition.
    pub fn translate(&mut self, delta: f64) {
        self.value += delta;
        if let Some(motion) = &mut self.motion {
            motion.from += delta;
            motion.to += delta;
        }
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
