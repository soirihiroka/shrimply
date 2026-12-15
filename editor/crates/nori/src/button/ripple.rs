//! Press lifetime for Ika's patterned ripple. AOSP RippleAnimationSession
//! finishes entering before the linear exit, even when a scroll cancels the press.
use super::{Color, Instant, Rect, Vec2};
use ika::gpu::scene::materials::Ripple;
use std::time::Duration;

// RippleDrawable.drawPatterned allows MAX_RIPPLES exiting waves plus the current press.
pub(super) const MAX_RIPPLES: usize = 10;
const ENTER: Duration = Duration::from_millis(450);
const EXIT: Duration = Duration::from_millis(375);

#[derive(Clone, Copy)]
pub(super) struct Press {
    offset: Vec2,
    start: Instant,
    release: Option<Instant>,
}

impl Press {
    pub(super) fn new(offset: Vec2) -> Self {
        Self {
            offset,
            start: Instant::now(),
            release: None,
        }
    }

    pub(super) fn end(&mut self, now: Instant) {
        self.release.get_or_insert(now.max(self.start + ENTER));
    }

    pub(super) fn expired(self, now: Instant) -> bool {
        self.release
            .is_some_and(|at| now.saturating_duration_since(at) >= EXIT)
    }

    pub(super) fn animating(self, now: Instant) -> bool {
        self.release.is_some() || now.saturating_duration_since(self.start) < ENTER
    }

    pub(super) fn sample(self, now: Instant, bounds: Rect, color: Color) -> Ripple {
        let elapsed = now.saturating_duration_since(self.start);
        let exit = self
            .release
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        let progress = crate::math::ripple_progress(
            elapsed.min(ENTER).div_duration_f32(ENTER),
            exit.div_duration_f32(EXIT),
        );
        let origin = Vec2::splat(0.5) + self.offset / bounds.size().max(Vec2::ONE);
        Ripple {
            tint: color.alpha_multiply(0.10),
            origin: origin.to_array(),
            progress,
            elapsed_ms: elapsed.as_millis() as f32,
            grain: 1.,
        }
    }
}
