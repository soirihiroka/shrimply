//! Press lifetime for Ika's patterned ripple. AOSP RippleAnimationSession
//! completes the enter phase even for a quick tap, then exits linearly.
use super::{Color, Instant, Rect, Vec2};
use ika::gpu::scene::materials::Ripple;
use std::time::Duration;

const ENTER: Duration = Duration::from_millis(450);
const EXIT: Duration = Duration::from_millis(375);
const CANCEL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy)]
pub(super) struct Press {
    offset: Vec2,
    start: Instant,
    release: Option<Instant>,
    cancelled: bool,
}

impl Press {
    pub(super) fn new(offset: Vec2) -> Self {
        Self {
            offset,
            start: Instant::now(),
            release: None,
            cancelled: false,
        }
    }

    pub(super) fn end(&mut self, now: Instant, cancelled: bool) {
        if self.release.is_none() {
            self.cancelled = cancelled;
            self.release = Some(if cancelled {
                now
            } else {
                now.max(self.start + ENTER)
            });
        }
    }

    pub(super) fn sample(self, now: Instant, bounds: Rect, color: Color) -> Option<(Ripple, bool)> {
        let elapsed = now.saturating_duration_since(self.start);
        let exit = self
            .release
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        let duration = if self.cancelled { CANCEL } else { EXIT };
        if exit >= duration {
            return None;
        }
        // Scrolling cancels the press. Fade the current wave without completing the tap.
        let (phase, opacity) = if self.cancelled {
            (
                elapsed.saturating_sub(exit),
                1. - exit.div_duration_f32(CANCEL),
            )
        } else {
            (elapsed, 1.)
        };
        let progress = crate::math::ripple_progress(
            phase.min(ENTER).div_duration_f32(ENTER),
            if self.cancelled {
                0.
            } else {
                exit.div_duration_f32(EXIT)
            },
        );
        let origin = Vec2::splat(0.5) + self.offset / bounds.size().max(Vec2::ONE);
        let ripple = Ripple {
            tint: color.alpha_multiply(0.10 * opacity),
            origin: origin.to_array(),
            progress,
            elapsed_ms: elapsed.as_millis() as f32,
            grain: 1.,
        };
        Some((ripple, elapsed < ENTER || self.release.is_some()))
    }
}
