//! Touch scrolling with a fixed gesture owner, click suppression and fling.
//! Trackpads already supply momentum as pixel deltas and bypass this recognizer.
use crate::{Instant, Rect, Vec2, touch_slop};
use std::time::Duration;

// NativeActivity receives input through its NDK queue. Preserve the physical
// coordinates and event timestamps even when several moves arrive in one frame.
#[cfg(target_os = "android")]
thread_local! {
    static PRIMARY: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    static RELEASE: std::cell::Cell<Option<Vec2>> = const { std::cell::Cell::new(None) };
}

#[cfg(target_os = "android")]
pub fn sample(id: u64, phase: crate::TouchPhase, nanos: i64, y: f32) {
    use crate::TouchPhase;
    if phase == TouchPhase::Begin && PRIMARY.get().is_none() {
        PRIMARY.set(Some(id));
    }
    if PRIMARY.get() != Some(id) {
        return;
    }
    if phase.finished() {
        PRIMARY.set(None);
    }
    RELEASE.set(None);
    if phase != TouchPhase::Cancel {
        let velocity = nori_sys::android::sample_motion(
            phase == TouchPhase::Begin,
            phase == TouchPhase::End,
            nanos,
            y,
        );
        if velocity != 0. {
            RELEASE.set(Some(Vec2::Y * velocity));
        }
    }
}

/// Use the native spline's instantaneous speed when a fling reaches an edge.
pub fn fling_speed() -> Option<f32> {
    #[cfg(target_os = "android")]
    {
        Some(nori_sys::android::fling_speed())
    }
    #[cfg(not(target_os = "android"))]
    None
}

#[derive(Default)]
pub struct TouchScroll {
    contact: Option<Contact>,
    kinetic: Option<Motion>,
}
struct Contact {
    id: u64,
    last: Vec2,
    dragging: bool,
    pan: bool,
    pressed: bool,
    press_at: Instant,
    tap_bounds: Option<Rect>,
    motion: Motion,
}
impl Contact {
    fn can_tap(&self, point: Vec2) -> bool {
        !self.dragging
            // Background taps have no row bounds to constrain horizontal travel.
            && if self.pan || self.tap_bounds.is_none() {
                !crate::touch_dragged(self.motion.origin, point)
            } else {
                (point.y - self.motion.origin.y).abs() <= touch_slop()
            }
            && self.tap_bounds.is_none_or(|bounds| bounds.contains(point))
    }
}

struct Motion {
    origin: Vec2,
    #[cfg(not(target_os = "android"))]
    velocity: Vec2,
    time: Instant,
}

impl TouchScroll {
    pub fn begin(&mut self, id: u64, origin: Vec2, now: Instant, target: Option<Rect>) {
        self.kinetic = None;
        self.contact = Some(Contact {
            id,
            last: origin,
            dragging: false,
            pan: false,
            pressed: false,
            press_at: now + crate::tap_timeout(),
            tap_bounds: target.map(|bounds| bounds.expand(touch_slop())),
            motion: Motion {
                origin,
                #[cfg(not(target_os = "android"))]
                velocity: Vec2::ZERO,
                time: now,
            },
        });
    }
    /// A two-axis document pans in either direction. Defer its press so a
    /// stationary finger can open a context menu without moving the caret.
    pub fn begin_pan(&mut self, id: u64, origin: Vec2, now: Instant, bounds: Rect) {
        self.begin(id, origin, now, Some(bounds));
        let contact = self.contact.as_mut().unwrap();
        contact.pan = true;
        contact.press_at = now + crate::long_press_delay();
    }
    pub fn owner(&self) -> Option<u64> {
        self.contact.as_ref().map(|c| c.id)
    }
    /// Next wake deadline for AOSP View.CheckForTap delayed press feedback.
    pub fn tap_deadline(&self) -> Option<Instant> {
        let contact = self.contact.as_ref()?;
        (!contact.dragging && !contact.pressed && contact.tap_bounds.is_some())
            .then_some(contact.press_at)
    }
    /// Fires once while a tap is still possible.
    pub fn poll_press(&mut self, now: Instant) -> Option<Vec2> {
        if now < self.tap_deadline()? {
            return None;
        }
        let contact = self.contact.as_mut()?;
        contact.pressed = true;
        Some(contact.motion.origin)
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
        (!contact.dragging && delta.x > delta.y && delta.x > touch_slop()).then_some(origin)
    }

    pub fn motion(&mut self, point: Vec2, now: Instant) -> Option<(Vec2, Vec2)> {
        let contact = self.contact.as_mut()?;
        // ScrollView intercepts on its own axis. Horizontal motion within
        // a row remains a tap unless a draggable child has claimed it.
        if contact.can_tap(point) {
            return None;
        }
        let motion = &mut contact.motion;
        let mut delta = point - contact.last;
        if !contact.dragging {
            let slop = touch_slop();
            contact.dragging = true;
            if contact.pan {
                delta -= delta.normalize_or_zero() * slop.min(delta.length());
            } else {
                delta.y -= delta.y.clamp(-slop, slop);
            }
        }
        if !contact.pan {
            delta.x = 0.;
        }
        #[cfg(not(target_os = "android"))]
        {
            let elapsed = now.saturating_duration_since(motion.time).as_secs_f32();
            if elapsed > 0. {
                let velocity = delta / elapsed.max(1. / 240.);
                motion.velocity = motion.velocity.lerp(velocity, (elapsed * 30.).min(1.));
            }
        }
        contact.last = point;
        motion.time = now;
        Some((motion.origin, delta))
    }
    /// Velocity in logical pixels per second for a control that claimed the drag.
    pub fn release_velocity(&self, now: Instant) -> Option<Vec2> {
        let contact = self.contact.as_ref()?;
        if !contact.dragging {
            return None;
        }
        #[cfg(target_os = "android")]
        {
            let _ = now;
            RELEASE.get()
        }
        #[cfg(not(target_os = "android"))]
        (now.saturating_duration_since(contact.motion.time) < Duration::from_millis(100))
            .then_some(contact.motion.velocity)
    }

    /// The final sample may arrive without a preceding move.
    pub fn end(&mut self, point: Vec2, cancelled: bool, now: Instant) -> Option<Vec2> {
        let fling = !cancelled && self.release_velocity(now).is_some();
        let contact = self.contact.take()?;
        if cancelled {
            return None;
        }
        if contact.can_tap(point) {
            return Some(contact.motion.origin);
        }
        if fling {
            #[cfg(target_os = "android")]
            nori_sys::android::fling();
            self.kinetic = Some(contact.motion);
        }
        None
    }
    pub fn animating(&self) -> bool {
        self.kinetic.is_some()
    }
    #[cfg(target_os = "android")]
    pub fn advance(&mut self, _: Instant) -> Option<(Vec2, Vec2)> {
        let origin = self.kinetic.as_ref()?.origin;
        let dy = nori_sys::android::fling_delta().unwrap_or_else(|| {
            self.kinetic = None;
            0.
        });
        Some((origin, Vec2::Y * dy))
    }

    #[cfg(not(target_os = "android"))]
    pub fn advance(&mut self, now: Instant) -> Option<(Vec2, Vec2)> {
        let motion = self.kinetic.as_mut()?;
        let delta = crate::math::fling(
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollInput {
    /// Active finger drag on a trackpad or touchscreen.
    Gesture,
    /// Post-release trackpad inertia.
    Momentum,
    /// Mouse wheel or non-phased scroll wheel.
    Wheel,
}

/// A phase may carry a final delta. Apply the events in order so the
/// captured view receives that delta before being released.
pub enum ScrollEvent {
    Begin,
    Delta(ScrollInput),
    End { cancelled: bool },
    EndMomentum,
}

#[derive(Default)]
pub struct ScrollSession {
    active: Option<ScrollInput>,
    released: Option<Instant>,
}

impl ScrollSession {
    pub fn cancel(&mut self) -> Option<ScrollEvent> {
        self.released = None;
        match self.active.take()? {
            ScrollInput::Gesture => Some(ScrollEvent::End { cancelled: true }),
            ScrollInput::Momentum => Some(ScrollEvent::EndMomentum),
            ScrollInput::Wheel => None,
        }
    }

    pub fn update(
        &mut self,
        phase: crate::TouchPhase,
        source: Option<ScrollInput>,
        momentum_window: Duration,
    ) -> impl Iterator<Item = ScrollEvent> + use<> {
        use crate::TouchPhase;
        use ScrollEvent::*;
        use ScrollInput::*;
        let input = source.unwrap_or_else(|| {
            if phase == TouchPhase::Begin {
                if self
                    .released
                    .is_some_and(|at| at.elapsed() <= momentum_window)
                {
                    Momentum
                } else {
                    Gesture
                }
            } else {
                self.active.unwrap_or(Wheel)
            }
        });
        let transition = match (self.active, input) {
            (Some(Gesture), Momentum) => Some(End { cancelled: false }),
            (Some(Gesture), Wheel) => Some(End { cancelled: true }),
            (Some(Momentum), Wheel) => Some(EndMomentum),
            (Some(Gesture), Gesture) if phase != TouchPhase::Begin => None,
            (_, Gesture) if !phase.finished() => Some(Begin),
            _ => None,
        };
        self.active = (!phase.finished() && input != Wheel).then_some(input);
        self.released = (phase == TouchPhase::End && input == Gesture).then(Instant::now);
        let delta = (phase != TouchPhase::Cancel).then_some(Delta(input));
        let end = match input {
            Gesture if phase.finished() => Some(End {
                cancelled: phase == TouchPhase::Cancel,
            }),
            Momentum if phase.finished() => Some(EndMomentum),
            _ => None,
        };
        [transition, delta, end].into_iter().flatten()
    }
}
