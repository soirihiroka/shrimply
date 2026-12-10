//! Input dispatch shared by native window events and UI automation.

use panko_geometry::Vec2;
use std::time::{Duration, Instant};

pub struct AutoScroll {
    origin: Vec2,
    last: Instant,
}

impl AutoScroll {
    pub fn new(origin: Vec2, now: Instant) -> Self {
        Self { origin, last: now }
    }

    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    pub fn advance(&mut self, position: Option<Vec2>, now: Instant) -> Vec2 {
        let elapsed = now
            .saturating_duration_since(self.last)
            .min(Duration::from_millis(50));
        self.last = now;
        let delta = position.map_or(Vec2::ZERO, |position| position - self.origin);
        let velocity = |distance: f32| {
            let outside = (distance.abs() - 8.0).max(0.0);
            distance.signum() * (outside * (4.0 + outside * 0.06)).min(1800.0)
        };
        Vec2::new(velocity(delta.x), velocity(delta.y)) * elapsed.as_secs_f32()
    }
}

#[derive(Clone, Copy)]
pub enum ControlEvent<A> {
    Press(Vec2),
    Release(Vec2),
    Cancel,
    FocusNext { reverse: bool },
    Activate(A),
}

#[derive(Clone, Copy)]
pub enum Dispatch<A> {
    Ignored,
    Handled,
    Activate(A),
}

use panko_geometry::Rect;

#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub position: Option<Vec2>,
    pub pressed: bool,
}

pub struct Target<A> {
    pub bounds: Rect,
    pub action: A,
    pub label: String,
    pub selected: bool,
    pub disabled: bool,
}

pub struct Dispatcher<A> {
    focused: Option<A>,
    captured: Option<A>,
}

impl<A> Default for Dispatcher<A> {
    fn default() -> Self {
        Self {
            focused: None,
            captured: None,
        }
    }
}

impl<A: Copy + Eq> Dispatcher<A> {
    pub fn focus(&mut self, action: Option<A>) {
        self.focused = action;
    }

    pub fn focused(&self) -> Option<A> {
        self.focused
    }

    pub fn captured(&self) -> Option<A> {
        self.captured
    }

    fn target_at(targets: &[Target<A>], position: Vec2) -> Option<&Target<A>> {
        targets
            .iter()
            .rev()
            .find(|target| target.bounds.contains(position))
    }

    pub fn hit(targets: &[Target<A>], position: Vec2) -> Option<A> {
        Self::target_at(targets, position)
            .filter(|target| !target.disabled)
            .map(|target| target.action)
    }

    pub fn reconcile(&mut self, targets: &[Target<A>]) {
        let enabled = |action| {
            targets
                .iter()
                .any(|target| target.action == action && !target.disabled)
        };
        self.focused = self.focused.filter(|&action| enabled(action));
        self.captured = self.captured.filter(|&action| enabled(action));
    }

    pub fn dispatch(&mut self, event: ControlEvent<A>, targets: &[Target<A>]) -> Dispatch<A> {
        match event {
            ControlEvent::Press(position) => {
                self.focused = None;
                let target = Self::target_at(targets, position);
                self.captured = target
                    .filter(|target| !target.disabled)
                    .map(|target| target.action);
                if target.is_some() {
                    Dispatch::Handled
                } else {
                    Dispatch::Ignored
                }
            }
            ControlEvent::Release(position) => match self.captured.take() {
                Some(action) if Self::hit(targets, position) == Some(action) => {
                    Dispatch::Activate(action)
                }
                Some(_) => Dispatch::Handled,
                None => Dispatch::Ignored,
            },
            ControlEvent::Cancel => {
                self.captured = None;
                Dispatch::Handled
            }
            ControlEvent::FocusNext { reverse } => {
                let available = targets
                    .iter()
                    .filter(|target| !target.disabled)
                    .map(|target| target.action);
                self.focused = if reverse {
                    next(available.rev(), self.focused)
                } else {
                    next(available, self.focused)
                };
                Dispatch::Handled
            }
            ControlEvent::Activate(action) => {
                if targets
                    .iter()
                    .any(|target| target.action == action && !target.disabled)
                {
                    Dispatch::Activate(action)
                } else {
                    Dispatch::Ignored
                }
            }
        }
    }
}

fn next<A: Copy + Eq>(mut available: impl Iterator<Item = A>, focused: Option<A>) -> Option<A> {
    let first = available.next()?;
    match focused {
        Some(action) if action == first => available.next().or(Some(first)),
        Some(action) => {
            available.find(|&value| value == action);
            available.next().or(Some(first))
        }
        None => Some(first),
    }
}
