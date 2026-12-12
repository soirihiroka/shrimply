//! Typed in-process drag and drop. A drag borrows its payload during negotiation
//! and transfers ownership exactly once, on a successful drop.
use crate::{Rect, Vec2, math::touch_dragged};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    Copy,
    Move,
    Link,
}

#[derive(Clone, Copy)]
pub struct DropTarget<T> {
    pub id: T,
    pub bounds: Rect,
    pub operation: Operation,
}

pub struct Transfer<S, P, T> {
    pub source: S,
    pub payload: P,
    pub target: T,
    pub operation: Operation,
    pub point: Vec2,
}

#[derive(Default)]
pub enum DragDrop<S, P, T> {
    #[default]
    Idle,
    Armed {
        source: S,
        origin: Vec2,
    },
    Dragging {
        source: S,
        payload: P,
        target: Option<DropTarget<T>>,
    },
}
impl<S, P, T: Copy + Eq> DragDrop<S, P, T> {
    pub fn arm(&mut self, source: S, origin: Vec2) {
        assert!(
            matches!(self, Self::Idle),
            "cancel the previous drag before arming a new source"
        );
        *self = Self::Armed { source, origin };
    }

    /// A click never builds the payload. Rejecting the source before the
    /// threshold leaves click handling to the originating control.
    pub fn start(&mut self, point: Vec2, provide: impl FnOnce(&S) -> Option<P>) -> bool {
        if let Self::Armed { origin, .. } = self
            && touch_dragged(*origin, point)
        {
            let Self::Armed { source, .. } = std::mem::take(self) else {
                unreachable!()
            };
            if let Some(payload) = provide(&source) {
                *self = Self::Dragging {
                    source,
                    payload,
                    target: None,
                };
            }
        }
        matches!(self, Self::Dragging { .. })
    }

    pub fn target(&self) -> Option<T> {
        match self {
            Self::Dragging { target, .. } => target.as_ref().map(|t| t.id),
            _ => None,
        }
    }

    /// Offer to visible targets from front to back. The receiver chooses the
    /// first compatible operation and gets coordinates in its own viewport.
    /// Return the previous target if it must remove its highlight.
    pub fn update(
        &mut self,
        point: Vec2,
        targets: impl IntoIterator<Item = DropTarget<T>>,
        mut accepts: impl FnMut(&P, T, Vec2, Operation) -> bool,
    ) -> Option<T> {
        let Self::Dragging {
            target, payload, ..
        } = self
        else {
            return None;
        };
        let previous = target.take();
        *target = targets.into_iter().find(|zone| {
            zone.bounds.contains(point)
                && accepts(payload, zone.id, point - zone.bounds.min, zone.operation)
        });
        previous
            .filter(|old| target.is_none_or(|new| new.id != old.id))
            .map(|zone| zone.id)
    }

    /// Re-negotiate at pointer-up. A removed, moved or disabled target cannot
    /// receive the payload based on a stale hover.
    pub fn release(
        &mut self,
        point: Vec2,
        targets: impl IntoIterator<Item = DropTarget<T>>,
        accepts: impl FnMut(&P, T, Vec2, Operation) -> bool,
    ) -> Option<Transfer<S, P, T>> {
        self.update(point, targets, accepts);
        let Self::Dragging {
            source,
            payload,
            target: Some(zone),
        } = std::mem::take(self)
        else {
            return None;
        };
        Some(Transfer {
            source,
            payload,
            target: zone.id,
            point: point - zone.bounds.min,
            operation: zone.operation,
        })
    }

    pub fn cancel(&mut self) -> Option<T> {
        std::mem::take(self).target()
    }
}
