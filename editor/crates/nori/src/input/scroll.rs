//! Touch scrolling with a fixed gesture owner, click suppression and fling.
//! Trackpads already supply momentum as pixel deltas and bypass this recognizer.
use super::{Instant, Vec2, touch_dragged};
use crate::math::fling;
use std::time::Duration;

// AOSP ViewConfiguration.TAP_TIMEOUT (100ms): delay pressed feedback inside scrolling containers.
const TAP_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct TouchScroll {
    contact: Option<Contact>,
    kinetic: Option<Motion>,
}
struct Contact {
    id: u64,
    last: Vec2,
    dragging: bool,
    pressed: bool,
    started_at: Instant,
    motion: Motion,
}
struct Motion {
    origin: Vec2,
    velocity: Vec2,
    time: Instant,
}

impl TouchScroll {
    pub fn begin(&mut self, id: u64, origin: Vec2, now: Instant) {
        self.kinetic = None;
        self.contact = Some(Contact {
            id,
            last: origin,
            dragging: false,
            pressed: false,
            started_at: now,
            motion: Motion {
                origin,
                velocity: Vec2::ZERO,
                time: now,
            },
        });
    }
    pub fn owner(&self) -> Option<u64> {
        self.contact.as_ref().map(|c| c.id)
    }
    /// Next wake deadline for AOSP View.CheckForTap delayed press feedback.
    pub fn tap_deadline(&self) -> Option<Instant> {
        let contact = self.contact.as_ref()?;
        (!contact.dragging && !contact.pressed).then_some(contact.started_at + TAP_TIMEOUT)
    }
    /// Fires once after TAP_TIMEOUT if the finger stayed inside touch slop.
    pub fn poll_press(&mut self, now: Instant) -> Option<Vec2> {
        let contact = self.contact.as_mut()?;
        if !contact.dragging && !contact.pressed && now >= contact.started_at + TAP_TIMEOUT {
            contact.pressed = true;
            return Some(contact.motion.origin);
        }
        None
    }
    /// Returns true if delayed pressed feedback had already been shown and clears it.
    pub fn take_pressed(&mut self) -> bool {
        self.contact
            .as_mut()
            .is_some_and(|c| std::mem::take(&mut c.pressed))
    }
    /// Before vertical scrolling wins, let a horizontal child claim the
    /// gesture on its first movement outside the tap threshold.
    pub fn horizontal_start(&self, point: Vec2) -> Option<Vec2> {
        let contact = self.contact.as_ref()?;
        let origin = contact.motion.origin;
        let delta = (point - origin).abs();
        (!contact.dragging && delta.x > delta.y && touch_dragged(origin, point)).then_some(origin)
    }

    pub fn motion(&mut self, point: Vec2, now: Instant) -> Option<(Vec2, Vec2)> {
        let contact = self.contact.as_mut()?;
        let motion = &mut contact.motion;
        contact.dragging |= touch_dragged(motion.origin, point);
        if !contact.dragging {
            return None;
        }
        let delta = point - contact.last;
        let elapsed = now.saturating_duration_since(motion.time).as_secs_f32();
        if elapsed > 0. {
            let velocity = delta / elapsed.max(1. / 240.);
            motion.velocity = motion.velocity.lerp(velocity, (elapsed * 30.).min(1.));
        }
        contact.last = point;
        motion.time = now;
        Some((motion.origin, delta))
    }
    /// Velocity in logical pixels per second for a control that claimed the drag.
    pub fn release_velocity(&self, now: Instant) -> Option<Vec2> {
        let contact = self.contact.as_ref()?;
        (contact.dragging
            && now.saturating_duration_since(contact.motion.time) < Duration::from_millis(100))
        .then_some(contact.motion.velocity)
    }

    /// A tap is returned only if the contact never left the slop region.
    pub fn end(&mut self, cancelled: bool, now: Instant) -> Option<Vec2> {
        let fling = self.release_velocity(now).is_some();
        let contact = self.contact.take()?;
        if cancelled {
            return None;
        }
        if !contact.dragging {
            return Some(contact.motion.origin);
        }
        if fling {
            self.kinetic = Some(contact.motion);
        }
        None
    }
    pub fn animating(&self) -> bool {
        self.kinetic.is_some()
    }
    pub fn advance(&mut self, now: Instant) -> Option<(Vec2, Vec2)> {
        let motion = self.kinetic.as_mut()?;
        let delta = fling(
            &mut motion.velocity,
            now.saturating_duration_since(motion.time),
        );
        motion.time = now;
        let origin = motion.origin;
        if motion.velocity.abs().max_element() < 1. {
            self.kinetic = None;
        }
        Some((origin, delta))
    }
}
