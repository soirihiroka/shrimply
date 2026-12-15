//! Pointer state, modifiers, and DOM-style drag capture shared across Nori views.
use crate::{Instant, Vec2};
use std::time::Duration;

/// Counts consecutive presses inside the platform's double-click bounds.
#[derive(Clone, Copy, Default)]
pub struct ClickSequence(Option<(Instant, Vec2, u8)>);

impl ClickSequence {
    pub fn press(&mut self, point: Vec2, timeout: Duration, slop: f32, limit: u8) -> u8 {
        let now = Instant::now();
        let count = self
            .0
            .filter(|&(last, origin, _)| {
                now.saturating_duration_since(last) <= timeout
                    && (origin - point).abs().max_element() <= slop
            })
            .map_or(1, |(_, _, count)| count + 1);
        self.0 = (count < limit).then_some((now, point, count));
        count
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PointerButton {
    #[default]
    Primary,
    Middle,
    Secondary,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Active pointer capture tracking origin, current position, drag threshold,
/// and caller-owned drag state `T`.
#[derive(Clone, Copy, Debug)]
pub struct PointerDrag<T> {
    pub button: PointerButton,
    pub origin: Vec2,
    pub position: Vec2,
    pub moved: bool,
    pub threshold: f32,
    pub state: T,
}

impl<T> PointerDrag<T> {
    pub fn delta(&self) -> Vec2 {
        self.position - self.origin
    }

    pub fn update(&mut self, position: Vec2) -> bool {
        self.position = position;
        if !self.moved && (position - self.origin).abs().max_element() > self.threshold {
            self.moved = true;
        }
        self.moved
    }
}

/// Shared Nori pointer state: hover position, modifiers, touch flag, and active drag capture.
pub struct PointerState<T = ()> {
    pub position: Option<Vec2>,
    pub modifiers: Modifiers,
    pub touch: bool,
    drag: Option<PointerDrag<T>>,
}

impl<T> Default for PointerState<T> {
    fn default() -> Self {
        Self {
            position: None,
            modifiers: Modifiers::default(),
            touch: false,
            drag: None,
        }
    }
}

impl<T> PointerState<T> {
    pub fn drag(&self) -> Option<&PointerDrag<T>> {
        self.drag.as_ref()
    }

    pub fn drag_mut(&mut self) -> Option<&mut PointerDrag<T>> {
        self.drag.as_mut()
    }

    pub fn is_down(&self, button: PointerButton) -> bool {
        self.drag.as_ref().is_some_and(|d| d.button == button)
    }

    pub fn any_down(&self) -> bool {
        self.drag.is_some()
    }

    pub fn hover_position(&self) -> Option<Vec2> {
        (!self.touch || self.drag.is_some())
            .then_some(self.position)
            .flatten()
    }

    pub fn move_to(
        &mut self,
        position: Vec2,
        modifiers: Modifiers,
        touch: bool,
    ) -> Option<&mut PointerDrag<T>> {
        self.position = Some(position);
        self.modifiers = modifiers;
        self.touch = touch;
        let drag = self.drag.as_mut()?;
        drag.update(position);
        Some(drag)
    }

    pub fn begin_drag(
        &mut self,
        button: PointerButton,
        origin: Vec2,
        threshold: f32,
        modifiers: Modifiers,
        touch: bool,
        state: T,
    ) -> &mut PointerDrag<T> {
        self.position = Some(origin);
        self.modifiers = modifiers;
        self.touch = touch;
        self.drag.insert(PointerDrag {
            button,
            origin,
            position: origin,
            moved: false,
            threshold,
            state,
        })
    }

    pub fn end_drag(
        &mut self,
        button: PointerButton,
        position: Vec2,
        modifiers: Modifiers,
        touch: bool,
    ) -> Option<PointerDrag<T>> {
        self.position = Some(position);
        self.modifiers = modifiers;
        self.touch = touch;
        if self.drag.as_ref().is_some_and(|d| d.button == button) {
            let mut drag = self.drag.take()?;
            drag.update(position);
            Some(drag)
        } else {
            None
        }
    }

    pub fn cancel(&mut self) -> Option<PointerDrag<T>> {
        self.position = None;
        self.drag.take()
    }

    pub fn leave(&mut self) {
        self.position = None;
    }
}
