//! Toolkit-independent touch recognition. Hosts forward stable contact IDs and
//! positions in logical pixels; gestures never depend on an operating system.
pub mod drag;
pub mod scroll;
use crate::{
    Vec2,
    math::{touch_dragged, touch_geometry},
};
use std::time::Duration;
use web_time::Instant;

pub const LONG_PRESS_DELAY: Duration = Duration::from_millis(500);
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchCancelReason {
    Native,
    GestureChange,
}

#[derive(Clone, Copy, Debug)]
pub enum TouchAction {
    History {
        redo: bool,
    },
    Press(Vec2),
    Move(Vec2),
    Release(Vec2),
    Cancel(TouchCancelReason),
    Transform {
        previous_center: Vec2,
        center: Vec2,
        scale: f32,
    },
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

pub struct TouchActionsIter {
    items: [Option<TouchAction>; 2],
    index: usize,
    len: usize,
}

impl Iterator for TouchActionsIter {
    type Item = TouchAction;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index < self.len {
            let item = self.items[self.index].take();
            self.index += 1;
            item
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.len - self.index;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for TouchActionsIter {}

impl IntoIterator for TouchActions {
    type Item = TouchAction;
    type IntoIter = TouchActionsIter;

    fn into_iter(self) -> Self::IntoIter {
        TouchActionsIter {
            items: self.items,
            index: 0,
            len: self.len,
        }
    }
}

#[derive(Default)]
pub struct TouchInput {
    contacts: Vec<(u64, Vec2)>,
    tap_origins: Vec<(u64, Vec2)>,
    mode: TouchMode,
    tap: Option<TapGesture>,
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
            && began.elapsed() >= LONG_PRESS_DELAY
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

    pub fn cancel(&mut self) -> TouchActions {
        let active = !matches!(self.mode, TouchMode::Idle);
        self.contacts.clear();
        self.tap = None;
        self.tap_origins.clear();
        self.mode = TouchMode::Idle;
        if active {
            TouchActions::single(TouchAction::Cancel(TouchCancelReason::Native))
        } else {
            TouchActions::default()
        }
    }

    /// Apply a complete native event batch before calculating its gesture. This
    /// prevents artificial pinches when two contacts move in the same frame.
    pub fn update(&mut self, changes: &[TouchChange]) -> TouchActions {
        let cancelled = changes
            .iter()
            .any(|change| change.phase == TouchPhase::Cancel);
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
                        self.contacts.remove(index);
                    }
                }
            }
        }
        if cancelled {
            self.tap = None;
            self.tap_origins.clear();
            self.mode = if self.contacts.is_empty() {
                TouchMode::Idle
            } else {
                TouchMode::AwaitLift
            };
            return TouchActions::single(TouchAction::Cancel(TouchCancelReason::Native));
        }
        self.contacts.sort_unstable_by_key(|(id, _)| *id);
        let previous = std::mem::take(&mut self.mode);
        let mut actions = TouchActions::default();
        match self.contacts.as_slice() {
            [] => {
                if let Some(tap) = self.tap.take() {
                    let origins = self.tap_origins.len();
                    self.tap_origins.clear();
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
                    actions.push(TouchAction::Release(
                        released
                            .filter(|(released, _)| *released == id)
                            .map_or(point, |(_, point)| point),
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
                let (ids, center, span) = match previous {
                    TouchMode::Single { .. } => {
                        actions.push(TouchAction::Cancel(TouchCancelReason::GestureChange));
                        (contacts.iter().map(|(id, _)| *id).collect(), center, span)
                    }
                    TouchMode::Transform {
                        mut ids,
                        center: previous_center,
                        span: previous_span,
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
                                actions.push(TouchAction::Transform {
                                    previous_center,
                                    center,
                                    scale,
                                });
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
                self.mode = TouchMode::Transform { ids, center, span };
            }
        }
        actions
    }
}
