//! Pointer state, modifiers, and DOM-style drag capture shared across Nori views.
use crate::{Instant, Modifiers, TouchPhase, Vec2};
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
pub enum PointerTool {
    #[default]
    Mouse,
    Pen,
    Eraser,
    Touch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerSample {
    pub position: Vec2,
    pub pressure: Option<f32>,
    pub tilt: Option<Vec2>,
    pub time_millis: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerInput {
    pub sample: PointerSample,
    pub tool: PointerTool,
    pub button: PointerButton,
    pub modifiers: Modifiers,
    pub click_count: u32,
}

impl PointerInput {
    pub fn new(position: Vec2, modifiers: Modifiers) -> Self {
        thread_local! { static START: Instant = Instant::now(); }
        Self {
            sample: PointerSample {
                position,
                time_millis: START.with(|start| start.elapsed().as_millis() as u32),
                ..Default::default()
            },
            modifiers,
            ..Default::default()
        }
    }

    pub fn touch(position: Vec2) -> Self {
        Self {
            tool: PointerTool::Touch,
            ..Self::new(position, Modifiers::default())
        }
    }

    pub fn event(self, phase: TouchPhase) -> PointerEvent<'static> {
        match phase {
            TouchPhase::Begin => PointerEvent::Begin(self),
            TouchPhase::Move => PointerEvent::Samples {
                input: self,
                samples: &[],
            },
            TouchPhase::End => PointerEvent::End(self),
            TouchPhase::Cancel => PointerEvent::Cancel,
        }
    }
}

/// Wheel steps and continuous motion use different scaling, independent of momentum.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScrollUnit {
    Line,
    Pixel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerEvent<'a> {
    Hover(PointerInput),
    Leave,
    Scroll {
        input: PointerInput,
        delta: Vec2,
        unit: ScrollUnit,
    },
    Begin(PointerInput),
    /// `input.sample` is current. Coalesced samples are ordered oldest first
    /// and may include the current sample as their final entry.
    Samples {
        input: PointerInput,
        samples: &'a [PointerSample],
    },
    End(PointerInput),
    Cancel,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    Text,
    ResizeHorizontal,
    ResizeVertical,
    ResizeDiagonalDown,
    ResizeDiagonalUp,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CursorUpdate {
    #[default]
    Keep,
    Set(Cursor),
    Clear,
}

/// Active pointer capture tracking origin, current position, drag threshold,
/// and caller-owned drag state `T`.
#[derive(Clone, Copy, Debug)]
pub struct PointerDrag<T> {
    pub button: PointerButton,
    /// Modifiers held when this drag started.
    pub modifiers: Modifiers,
    pub origin: Vec2,
    pub position: Vec2,
    pub moved: bool,
    pub threshold: f32,
    pub state: T,
}

impl<T> PointerDrag<T> {
    pub fn new(input: PointerInput, threshold: f32, state: T) -> Self {
        Self {
            button: input.button,
            modifiers: input.modifiers,
            origin: input.sample.position,
            position: input.sample.position,
            moved: false,
            threshold,
            state,
        }
    }

    pub fn delta(&self) -> Vec2 {
        self.position - self.origin
    }

    pub fn update(&mut self, position: Vec2, samples: &[PointerSample]) -> bool {
        self.position = position;
        let moved = |point| crate::math::dragged(self.origin, point, self.threshold);
        self.moved = self.moved || moved(position) || samples.iter().any(|s| moved(s.position));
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

    fn update(&mut self, input: PointerInput) {
        self.position = Some(input.sample.position);
        self.modifiers = input.modifiers;
        self.touch = input.tool == PointerTool::Touch;
    }

    pub fn move_to(&mut self, input: PointerInput, samples: &[PointerSample]) {
        self.update(input);
        if let Some(drag) = self.drag.as_mut() {
            drag.update(input.sample.position, samples);
        }
    }

    pub fn begin_drag(&mut self, input: PointerInput, threshold: f32, state: T) {
        self.update(input);
        self.drag = Some(PointerDrag::new(input, threshold, state));
    }

    pub fn end_drag(&mut self, input: PointerInput) -> Option<PointerDrag<T>> {
        self.update(input);
        let mut drag = self.drag.take_if(|d| d.button == input.button)?;
        drag.update(input.sample.position, &[]);
        Some(drag)
    }

    pub fn cancel(&mut self) -> Option<PointerDrag<T>> {
        self.position = None;
        self.drag.take()
    }

    pub fn leave(&mut self) {
        self.position = None;
    }
}
