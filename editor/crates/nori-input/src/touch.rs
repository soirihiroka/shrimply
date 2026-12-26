//! Toolkit-independent touch recognition. Hosts forward stable contact IDs and
//! positions in logical pixels; gestures never depend on an operating system.
use crate::{
    Vec2,
    math::{touch_dragged, touch_geometry},
};

use std::time::Duration;
use web_time::Instant;

// AOSP ViewConfiguration.DEFAULT_LONG_PRESS_TIMEOUT (400ms).
pub const LONG_PRESS_DELAY: Duration = Duration::from_millis(400);
pub const DOUBLE_TAP_TIMEOUT: Duration = Duration::from_millis(300);
pub const DOUBLE_TAP_SLOP: f32 = 24.0;
pub const TOUCH_SLOP: f32 = 8.0;

// Hosts with a ViewConfiguration override the defaults on the event loop thread.
thread_local! {
    static TOUCH_SETTINGS: std::cell::Cell<(f32, Duration, Duration)> =
        const { std::cell::Cell::new((TOUCH_SLOP, Duration::from_millis(100), LONG_PRESS_DELAY)) };
}

pub fn set_touch_settings(slop: f32, tap_timeout: Duration, long_press: Duration) {
    TOUCH_SETTINGS.set((slop, tap_timeout, long_press));
}

pub fn long_press_delay() -> Duration {
    TOUCH_SETTINGS.get().2
}

pub fn touch_slop() -> f32 {
    TOUCH_SETTINGS.get().0
}

#[cfg(feature = "dispatch")]
pub(crate) fn tap_timeout() -> Duration {
    TOUCH_SETTINGS.get().1
}

#[derive(Clone, Copy, Debug)]
pub struct Tap {
    pub at: Instant,
    pub point: Vec2,
}

impl Tap {
    pub fn continues(self, now: Instant, point: Vec2) -> bool {
        now.saturating_duration_since(self.at) <= DOUBLE_TAP_TIMEOUT
            && self.point.distance(point) <= DOUBLE_TAP_SLOP
    }
}

pub const HISTORY_TAP_DELAY: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchPhase {
    Begin,
    Move,
    End,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct TouchChange {
    pub id: u64,
    pub point: Vec2,
    pub phase: TouchPhase,
}

impl TouchPhase {
    pub fn finished(self) -> bool {
        matches!(self, Self::End | Self::Cancel)
    }
}

/// Zoom around the previous contact centroid (or cursor), then translate
/// by the logical-pixel pan. Both touch and trackpads use this order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformGesture {
    pub phase: TouchPhase,
    pub anchor: Vec2,
    pub pan: Vec2,
    pub scale: f64,
}

impl TransformGesture {
    pub fn new(phase: TouchPhase, anchor: Vec2, pan: Vec2, scale: f64) -> Self {
        assert!(anchor.is_finite(), "nonfinite gesture anchor");
        let scale = if (scale as f32).is_finite() && scale as f32 > 0. {
            scale
        } else {
            1.
        };
        let pan = if (anchor + pan).is_finite() {
            pan
        } else {
            Vec2::ZERO
        };
        Self {
            phase,
            anchor,
            pan,
            scale,
        }
    }

    pub fn local(self, bounds: crate::Rect) -> Self {
        Self {
            anchor: self.anchor.clamp(bounds.min, bounds.max) - bounds.min,
            ..self
        }
    }

    pub fn is_noop(self) -> bool {
        self.pan == Vec2::ZERO && (self.scale - 1.0).abs() <= f64::EPSILON
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchCancelReason {
    Native,
    GestureChange,
}

#[derive(Clone, Copy, Debug)]
pub enum TouchAction {
    History { redo: bool },
    Press(Vec2),
    Move(Vec2),
    Release(Vec2),
    Cancel(TouchCancelReason),
    Transform(TransformGesture),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TouchActions {
    items: [Option<TouchAction>; 2],
    len: usize,
}

impl TouchActions {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn len(&self) -> usize {
        self.len
    }

    fn push(&mut self, action: TouchAction) {
        self.items[self.len] = Some(action);
        self.len += 1;
    }

    fn single(action: TouchAction) -> Self {
        Self {
            items: [Some(action), None],
            len: 1,
        }
    }
}

impl IntoIterator for TouchActions {
    type Item = TouchAction;
    type IntoIter = std::iter::Flatten<std::array::IntoIter<Option<TouchAction>, 2>>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter().flatten()
    }
}

#[derive(Default)]
pub struct TouchInput {
    contacts: Vec<(u64, Vec2)>,
    tap_origins: Vec<(u64, Vec2)>,
    mode: TouchMode,
    tap: Option<TapGesture>,
    last_tap: Option<Tap>,
}

struct TapGesture {
    began: Instant,
    maximum_contacts: usize,
    moved: bool,
}

#[derive(Default)]
enum TouchMode {
    #[default]
    Idle,
    Single {
        id: u64,
        origin: Vec2,
        point: Vec2,
        pressed: bool,
        began: Instant,
    },
    Transform {
        ids: Vec<u64>,
        center: Vec2,
        span: f32,
        active: bool,
    },
    // A finger remaining after a multi-touch gesture cannot start an item drag.
    AwaitLift,
}

impl TouchInput {
    /// The provisional single contact, before it becomes a drag or long press.
    /// Visual feedback can follow it without performing the deferred action.
    pub fn single_contact(&self) -> Option<(Vec2, Vec2)> {
        match self.mode {
            TouchMode::Single { origin, point, .. } => Some((origin, point)),
            _ => None,
        }
    }

    pub fn waiting_long_press(&self) -> bool {
        matches!(self.mode, TouchMode::Single { pressed: false, .. })
    }

    pub fn poll_long_press(&mut self) -> Option<Vec2> {
        self.poll_long_press_with(|_| false)
    }

    /// Keep forwarding moves and the release when the long press starts a drag.
    pub fn poll_long_press_with(
        &mut self,
        continue_drag: impl FnOnce(Vec2) -> bool,
    ) -> Option<Vec2> {
        if let TouchMode::Single {
            origin,
            ref mut pressed,
            began,
            ..
        } = self.mode
            && !*pressed
            && began.elapsed() >= long_press_delay()
        {
            self.tap = None;
            self.tap_origins.clear();
            if continue_drag(origin) {
                *pressed = true;
            } else {
                self.mode = TouchMode::AwaitLift;
            }
            return Some(origin);
        }
        None
    }
    pub fn active(&self) -> bool {
        !self.contacts.is_empty()
    }

    pub fn double_tap(&mut self, point: Vec2) -> bool {
        self.last_tap
            .take()
            .is_some_and(|tap| tap.continues(Instant::now(), point))
    }

    pub fn cancel(&mut self) -> TouchActions {
        self.last_tap = None;
        let actions = self.cancel_actions();
        self.contacts.clear();
        self.tap = None;
        self.tap_origins.clear();
        self.mode = TouchMode::Idle;
        actions
    }

    fn cancel_actions(&self) -> TouchActions {
        if matches!(self.mode, TouchMode::Idle) {
            return TouchActions::default();
        }
        let mut actions = TouchActions::single(TouchAction::Cancel(TouchCancelReason::Native));
        if let TouchMode::Transform {
            active: true,
            center,
            ..
        } = self.mode
        {
            actions.push(TouchAction::Transform(TransformGesture::new(
                TouchPhase::Cancel,
                center,
                Vec2::ZERO,
                1.,
            )));
        }
        actions
    }

    /// Apply a complete native event batch before calculating its gesture. This
    /// prevents artificial pinches when two contacts move in the same frame.
    pub fn update(&mut self, changes: &[TouchChange]) -> TouchActions {
        let mut cancelled = false;
        let mut released = None;
        for change in changes {
            assert!(change.point.is_finite(), "nonfinite touch position");
            let index = self.contacts.iter().position(|(id, _)| *id == change.id);
            if let Some(tap) = &mut self.tap
                && let Some((_, origin)) = self.tap_origins.iter().find(|(id, _)| *id == change.id)
                && touch_dragged(*origin, change.point)
            {
                tap.moved = true;
            }
            match change.phase {
                TouchPhase::Begin => {
                    self.last_tap = None;
                    assert!(index.is_none(), "touch contact began twice");
                    if self.contacts.is_empty() && self.tap.is_none() {
                        self.tap_origins.clear();
                        self.tap = Some(TapGesture {
                            began: Instant::now(),
                            maximum_contacts: 0,
                            moved: false,
                        });
                    }
                    self.contacts.push((change.id, change.point));
                    if let Some(tap) = &mut self.tap {
                        if self.tap_origins.iter().any(|(id, _)| *id == change.id) {
                            tap.moved = true;
                        }
                        self.tap_origins.push((change.id, change.point));
                        tap.maximum_contacts = tap.maximum_contacts.max(self.contacts.len());
                    }
                }
                TouchPhase::Move => {
                    // Native queues can outlive a focus/lifecycle cancellation.
                    // A new begin, not queued motion, starts the next gesture.
                    let Some(index) = index else {
                        continue;
                    };
                    self.contacts[index].1 = change.point;
                }
                TouchPhase::End => {
                    let Some(index) = index else {
                        continue;
                    };
                    self.contacts.remove(index);
                    released = Some((change.id, change.point));
                }
                TouchPhase::Cancel => {
                    if let Some(index) = index {
                        cancelled = true;
                        self.contacts.remove(index);
                    }
                }
            }
        }
        if cancelled {
            self.last_tap = None;
            let actions = self.cancel_actions();
            self.tap = None;
            self.tap_origins.clear();
            self.mode = if self.contacts.is_empty() {
                TouchMode::Idle
            } else {
                TouchMode::AwaitLift
            };
            return actions;
        }
        self.contacts.sort_unstable_by_key(|(id, _)| *id);
        let previous = std::mem::take(&mut self.mode);
        let mut actions = TouchActions::default();
        if self.contacts.len() < 2
            && let TouchMode::Transform {
                center,
                active: true,
                ..
            } = previous
        {
            actions.push(TouchAction::Transform(TransformGesture::new(
                TouchPhase::End,
                center,
                Vec2::ZERO,
                1.,
            )));
        }
        match self.contacts.as_slice() {
            [] => {
                if let Some(tap) = self.tap.take() {
                    let origins = self.tap_origins.len();
                    self.tap_origins.clear();
                    if !tap.moved
                        && tap.maximum_contacts == 1
                        && tap.began.elapsed() < long_press_delay()
                        && let TouchMode::Single {
                            origin,
                            pressed: false,
                            ..
                        } = previous
                    {
                        self.last_tap = Some(Tap {
                            at: Instant::now(),
                            point: origin,
                        });
                    }
                    if !tap.moved
                        && tap.began.elapsed() <= HISTORY_TAP_DELAY
                        && origins == tap.maximum_contacts
                        && matches!(tap.maximum_contacts, 2 | 3)
                    {
                        actions.push(TouchAction::History {
                            redo: tap.maximum_contacts == 3,
                        });
                        return actions;
                    }
                }
                if let TouchMode::Single {
                    id,
                    origin,
                    point,
                    pressed,
                    ..
                } = previous
                {
                    if !pressed {
                        actions.push(TouchAction::Press(origin));
                    }
                    let end = released
                        .filter(|(released, _)| *released == id)
                        .map_or(point, |(_, point)| point);
                    // A deferred tap stays at its press position. A drag may
                    // cross the movement threshold for the first time on lift.
                    actions.push(TouchAction::Release(
                        if !pressed && !touch_dragged(origin, end) {
                            origin
                        } else {
                            end
                        },
                    ));
                }
            }
            [(id, point)] => {
                self.mode = match previous {
                    TouchMode::Idle => {
                        // A second contact must be able to start a pan without
                        // selecting a clip, seeking or pausing playback first.
                        actions.push(TouchAction::Move(*point));
                        TouchMode::Single {
                            id: *id,
                            origin: *point,
                            point: *point,
                            pressed: false,
                            began: Instant::now(),
                        }
                    }
                    TouchMode::Single {
                        id: previous_id,
                        origin,
                        point: previous_point,
                        mut pressed,
                        began,
                    } if previous_id == *id => {
                        if !pressed && touch_dragged(origin, *point) {
                            actions.push(TouchAction::Press(origin));
                            pressed = true;
                        }
                        if previous_point != *point {
                            actions.push(TouchAction::Move(*point));
                        }
                        TouchMode::Single {
                            id: *id,
                            origin,
                            point: *point,
                            pressed,
                            began,
                        }
                    }
                    TouchMode::Single { .. } => {
                        actions.push(TouchAction::Cancel(TouchCancelReason::GestureChange));
                        TouchMode::AwaitLift
                    }
                    TouchMode::Transform { .. } | TouchMode::AwaitLift => TouchMode::AwaitLift,
                };
            }
            contacts => {
                let (center, span) = touch_geometry(contacts);
                let mut active = matches!(previous, TouchMode::Transform { active: true, .. });
                let (ids, center, span) = match previous {
                    TouchMode::Single { .. } => {
                        actions.push(TouchAction::Cancel(TouchCancelReason::GestureChange));
                        (contacts.iter().map(|(id, _)| *id).collect(), center, span)
                    }
                    TouchMode::Transform {
                        mut ids,
                        center: previous_center,
                        span: previous_span,
                        ..
                    } => {
                        if ids.len() == contacts.len()
                            && ids.iter().zip(contacts).all(|(a, (b, _))| *a == *b)
                        {
                            let scale = if previous_span > f32::EPSILON && span > f32::EPSILON {
                                span / previous_span
                            } else {
                                1.0
                            };
                            if self.tap.as_ref().is_none_or(|tap| tap.moved)
                                && (center != previous_center || scale != 1.0)
                            {
                                actions.push(TouchAction::Transform(TransformGesture::new(
                                    if active {
                                        TouchPhase::Move
                                    } else {
                                        TouchPhase::Begin
                                    },
                                    previous_center,
                                    center - previous_center,
                                    scale.into(),
                                )));
                                active = true;
                            }
                            if self.tap.as_ref().is_some_and(|tap| !tap.moved) {
                                (ids, previous_center, previous_span)
                            } else {
                                (ids, center, span)
                            }
                        } else {
                            ids.clear();
                            ids.extend(contacts.iter().map(|(id, _)| *id));
                            (ids, center, span)
                        }
                    }
                    TouchMode::Idle | TouchMode::AwaitLift => {
                        (contacts.iter().map(|(id, _)| *id).collect(), center, span)
                    }
                };
                self.mode = TouchMode::Transform {
                    ids,
                    center,
                    span,
                    active,
                };
            }
        }
        actions
    }
}
