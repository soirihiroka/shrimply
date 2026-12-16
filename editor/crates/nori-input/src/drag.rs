//! Typed in-process drag and drop. A drag borrows its payload during negotiation
//! and transfers ownership exactly once, on a successful drop.
use crate::{Rect, Vec2, math::touch_dragged};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    Copy,
    Move,
    Link,
}

type Filter<'a, C, Data, T> = &'a dyn Fn(&mut C, &Data, Vec2) -> Option<T>;

/// Filters run only after hit testing. A target can require data, require a
/// source-only drag, or inspect the whole offer. Borrowing the receiver state
/// per call lets overlapping targets safely use the same retained component.
pub enum Accept<'a, C, S, P, T> {
    Payload(Filter<'a, C, P, T>),
    SourceOnly(Filter<'a, C, S, T>),
    Drag(Filter<'a, C, Drag<S, P>, T>),
}

pub struct DropTarget<'a, C, S, P, T> {
    pub bounds: Rect,
    pub operation: Operation,
    pub accept: Accept<'a, C, S, P, T>,
}

/// Identity is sufficient for a local link or reorder. Data is optional and
/// can be expensive to produce, so it is requested only after the drag starts.
pub struct Drag<S, P> {
    pub source: S,
    pub payload: Option<P>,
}

pub struct Transfer<S, P, T> {
    pub drag: Drag<S, P>,
    pub hit: DropHit<T>,
}

pub struct DropHit<T> {
    pub id: T,
    pub point: Vec2,
    pub operation: Operation,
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
        drag: Drag<S, P>,
        target: Option<DropHit<T>>,
    },
}
impl<S, P, T: Eq> DragDrop<S, P, T> {
    /// An armed control already owns the press, even before it crosses the threshold.
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub fn arm(&mut self, source: S, origin: Vec2) {
        assert!(
            self.is_idle(),
            "cancel the previous drag before arming a new source"
        );
        *self = Self::Armed { source, origin };
    }

    /// A click never builds the payload. Returning None starts a source-only drag.
    pub fn start(
        &mut self,
        point: Vec2,
        provide: impl FnOnce(&S) -> Option<P>,
    ) -> Option<&Drag<S, P>> {
        if let Self::Armed { origin, .. } = self
            && touch_dragged(*origin, point)
        {
            let Self::Armed { source, .. } = std::mem::take(self) else {
                unreachable!()
            };
            let payload = provide(&source);
            *self = Self::Dragging {
                drag: Drag { source, payload },
                target: None,
            };
        }
        self.active()
    }

    pub fn active(&self) -> Option<&Drag<S, P>> {
        match self {
            Self::Dragging { drag, .. } => Some(drag),
            _ => None,
        }
    }

    pub fn target(&self) -> Option<&T> {
        match self {
            Self::Dragging { target, .. } => target.as_ref().map(|t| &t.id),
            _ => None,
        }
    }

    /// Offer to visible regions from front to back, in local coordinates.
    /// A receiver can decline, or resolve its region to a precise target
    /// (for example, an item in a virtual list). Return the departed target.
    pub fn update<'a, C: 'a>(
        &mut self,
        point: Vec2,
        context: &mut C,
        regions: impl IntoIterator<Item = DropTarget<'a, C, S, P, T>>,
    ) -> Option<T>
    where
        S: 'a,
        P: 'a,
        T: 'a,
    {
        let Self::Dragging { target, drag } = self else {
            return None;
        };
        let previous = target.take();
        *target = regions.into_iter().find_map(|zone| {
            if !zone.bounds.contains(point) {
                return None;
            }
            let local = point - zone.bounds.min;
            let id = match zone.accept {
                Accept::Payload(check) => check(context, drag.payload.as_ref()?, local),
                Accept::SourceOnly(check) if drag.payload.is_none() => {
                    check(context, &drag.source, local)
                }
                Accept::SourceOnly(_) => None,
                Accept::Drag(check) => check(context, drag, local),
            }?;
            Some(DropHit {
                id,
                point: local,
                operation: zone.operation,
            })
        });
        previous
            .filter(|old| target.as_ref().is_none_or(|new| new.id != old.id))
            .map(|zone| zone.id)
    }

    /// Re-negotiate at pointer-up. A removed, moved or disabled target cannot
    /// receive the payload based on a stale hover.
    pub fn release<'a, C: 'a>(
        &mut self,
        point: Vec2,
        context: &mut C,
        regions: impl IntoIterator<Item = DropTarget<'a, C, S, P, T>>,
    ) -> Option<Transfer<S, P, T>>
    where
        S: 'a,
        P: 'a,
        T: 'a,
    {
        self.update(point, context, regions);
        let Self::Dragging {
            drag,
            target: Some(zone),
        } = std::mem::take(self)
        else {
            return None;
        };
        Some(Transfer { drag, hit: zone })
    }

    /// Leaving the window clears feedback without ending pointer capture.
    pub fn leave(&mut self) -> Option<T> {
        match self {
            Self::Dragging { target, .. } => target.take().map(|t| t.id),
            _ => None,
        }
    }

    pub fn cancel(&mut self) -> Option<T> {
        std::mem::take(self).leave()
    }
}
