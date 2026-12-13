//! Component layout backed by Ika's flex engine.
pub use nori::adaptive::{Item, aligned_row, column, row, stack};
use panko_geometry::Rect;

/// Shared content edge for boxed rows. The hit target still spans the whole row.
pub fn row_content(slot: Rect) -> Rect {
    crate::math::inset_x(slot, 12.)
}

/// GTK uses the same spacing between a form label and its controls and
/// between adjacent number fields.
pub const FORM_GAP: f32 = 6.;

pub(crate) const VALUE_GAP: f32 = 10.;

/// Reserve the natural width of the shorter text before truncating the longer one.
pub(crate) fn value_row(
    content: Rect,
    title: &str,
    subtitle: &str,
    value_width: f32,
    suffix: f32,
) -> [Rect; 2] {
    use crate::canvas::{FontId, vec2};
    let body = FontId::body();
    let available = (content.width() - suffix - VALUE_GAP).max(0.);
    let title_width = body
        .width(title)
        .ceil()
        .max(FontId::supporting().width(subtitle).ceil());
    let width = value_width.min(available - title_width.min(available * 0.5));
    row(
        content,
        VALUE_GAP,
        [
            Item::stretch(vec2(0., content.height())),
            Item::fixed(vec2(width + suffix, 30_f32.max(body.line_height()))),
        ],
    )
}

pub(crate) fn split_trailing(field: Rect, pad: f32, gap: f32, trailing_size: f32) -> [Rect; 2] {
    use crate::canvas::vec2;
    row(
        crate::math::inset_x(field, pad),
        gap,
        [
            Item::stretch(vec2(0., field.height())),
            Item::square(trailing_size),
        ],
    )
}

pub(crate) fn stack_vertical(
    bounds: Rect,
    label_h: f32,
    value_h: Option<f32>,
    gap: f32,
) -> [Rect; 2] {
    let top = value_h.map_or(bounds.top(), |h| {
        bounds.center().y - (label_h + gap + h) * 0.5
    });
    let label = Rect::from_xywh(bounds.left(), top, bounds.width(), label_h);
    let value_top = label.bottom() + gap;
    let value = Rect::from_xywh(
        bounds.left(),
        value_top,
        bounds.width(),
        value_h.unwrap_or_else(|| (bounds.bottom() - value_top).max(0.)),
    );
    [label, value]
}

/// A form label and its control share a row until either column would
/// truncate. Measure before allocating, then reuse the same split for paint.
#[derive(Clone, Copy, Default)]
pub struct FormRow {
    label_width: f32,
    pub extra_height: f32,
}

impl FormRow {
    pub fn control_height(theme: &impl crate::Theme) -> f32 {
        theme
            .sheet_style()
            .control_height
            .max(crate::canvas::FontId::body().line_height().ceil())
    }

    pub fn entry(width: f32, title: &str) -> Self {
        Self::columns(width, title, None)
    }

    pub fn measure(width: f32, title: &str, minimum_field: f32) -> Self {
        Self::columns(width, title, Some(minimum_field))
    }

    fn columns(width: f32, title: &str, minimum_field: Option<f32>) -> Self {
        use crate::canvas::FontId;
        if title.is_empty() {
            return Self::default();
        }
        let font = FontId::body();
        let space = (width - FORM_GAP).max(0.);
        // GTK control labels request 13 average character widths.
        let column = (font.width("abcdefghijklmnopqrstuvwxyz") * 0.5).round();
        let natural = font.width(title).ceil() + 1.;
        let label_width = column
            .max(natural)
            .min((space - column).max(natural).min(space * 0.5));
        let stacked =
            label_width < natural || space - label_width < minimum_field.unwrap_or(column);
        Self {
            label_width,
            extra_height: if stacked {
                font.line_height().ceil() + FORM_GAP
            } else {
                0.
            },
        }
    }

    pub fn slots(self, bounds: Rect) -> [Rect; 2] {
        use crate::canvas::vec2;
        // Fixed-height hosts cannot make room for a second line.
        if self.extra_height > 0.
            && bounds.height() >= self.extra_height + crate::canvas::FontId::body().line_height()
        {
            return stack_vertical(bounds, self.extra_height - FORM_GAP, None, FORM_GAP);
        }
        row(
            bounds,
            if self.label_width == 0. {
                0.
            } else {
                FORM_GAP.min(bounds.width())
            },
            [
                Item::fixed(vec2(self.label_width, bounds.height())),
                Item::stretch(vec2(0., bounds.height())),
            ],
        )
    }
}

pub fn form_row(bounds: Rect, title: &str) -> [Rect; 2] {
    FormRow::measure(bounds.width(), title, 0.).slots(bounds)
}

#[derive(Clone, Copy)]
pub enum Direction {
    Row,
    Column,
}

pub struct Stack {
    direction: Direction,
    spacing: f32,
}

impl Stack {
    pub fn new(direction: Direction) -> Self {
        Self {
            direction,
            spacing: 0.0,
        }
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn resolve<const N: usize>(self, bounds: Rect, items: [Item; N]) -> [Rect; N] {
        match self.direction {
            Direction::Row => row(bounds, self.spacing, items),
            Direction::Column => column(bounds, self.spacing, items),
        }
    }
}

/// Slide a fixed-size child into a column, clipping both paint and input.
/// Returns the remaining column. Reversing a reveal preserves its current position.
#[derive(Default)]
pub struct Revealer(nori::animation::Transition);

impl Revealer {
    pub fn new(open: bool) -> Self {
        Self(nori::animation::Transition::new(f64::from(open)))
    }

    pub fn progress(
        &mut self,
        animating: &mut bool,
        open: bool,
        duration: std::time::Duration,
    ) -> f32 {
        use nori::animation::{Instant, Timing, ease_out_cubic};
        let motion = Timing {
            duration,
            easing: ease_out_cubic,
        };
        *animating |= self.0.advance(Instant::now(), f64::from(open), motion);
        self.0.value() as f32
    }

    pub fn show<A: Copy + Eq + std::hash::Hash, T: crate::Theme>(
        &mut self,
        frame: &mut crate::Frame<'_, A, T>,
        area: Rect,
        height: f32,
        open: bool,
        draw: impl FnOnce(&mut crate::Frame<'_, A, T>, Rect),
    ) -> Rect {
        self.progress(
            &mut frame.controls.animating,
            open,
            std::time::Duration::from_millis(250),
        );
        self.place(frame, area, height, open, draw)
    }

    fn place<A: Copy + Eq + std::hash::Hash, T: crate::Theme>(
        &self,
        frame: &mut crate::Frame<'_, A, T>,
        area: Rect,
        height: f32,
        open: bool,
        draw: impl FnOnce(&mut crate::Frame<'_, A, T>, Rect),
    ) -> Rect {
        let mut rest = area;
        rest.min.y += self.height(height, open).min(area.height());
        let mut clip = area;
        clip.max.y = rest.min.y;
        if clip.height() <= 0. {
            return rest;
        }
        let mut child = clip;
        child.min.y = child.bottom() - height;
        frame.with_clip(clip, |frame| {
            frame.with_input(open, |frame| draw(frame, child))
        });
        rest
    }

    /// The layout pass and the paint pass must use the same transition sample.
    fn height(&self, height: f32, open: bool) -> f32 {
        // The first pixel mounts the child's focus and accessibility target
        // on the same frame as the key that opened the revealer.
        (height * self.0.value() as f32)
            .round()
            .max(f32::from(u8::from(open)))
    }
}

/// Keyed children can finish sliding out after removal from the live model.
/// Only live entries take input. Sampling once before measuring keeps layout,
/// clipping and hit testing in sync when the animation reverses.
pub struct RevealedList<K, T> {
    pub active: std::collections::HashMap<K, T>,
    motion: std::collections::HashMap<K, (Revealer, Option<T>)>,
}

impl<K, T> Default for RevealedList<K, T> {
    fn default() -> Self {
        Self {
            active: Default::default(),
            motion: Default::default(),
        }
    }
}

impl<K: Copy + Eq + std::hash::Hash, T> RevealedList<K, T> {
    /// Call before replacing the active children, for the keys to animate.
    pub fn transition(&mut self, key: K) {
        self.motion
            .entry(key)
            .or_insert_with(|| (Revealer::new(self.active.contains_key(&key)), None));
    }

    pub fn retire(&mut self, key: K, value: T) {
        if let Some((_, leaving)) = self.motion.get_mut(&key) {
            *leaving = Some(value);
        }
    }

    pub fn settle(&mut self) {
        self.motion.clear();
    }

    pub fn advance(&mut self, animating: &mut bool, duration: std::time::Duration) {
        self.motion.retain(|key, (reveal, leaving)| {
            let open = self.active.contains_key(key);
            if open {
                *leaving = None;
            }
            let mut moving = false;
            reveal.progress(&mut moving, open, duration);
            *animating |= moving;
            moving
        });
    }

    pub fn height(&self, key: K, measure: impl FnOnce(&T) -> f32) -> f32 {
        let active = self.active.get(&key);
        let Some((reveal, leaving)) = self.motion.get(&key) else {
            return active.map_or(0., measure);
        };
        active
            .or(leaving.as_ref())
            .map_or(0., |child| reveal.height(measure(child), active.is_some()))
    }

    pub fn show<A: Copy + Eq + std::hash::Hash, S: crate::Theme>(
        &mut self,
        key: K,
        frame: &mut crate::Frame<'_, A, S>,
        area: Rect,
        measure: impl FnOnce(&T) -> f32,
        draw: impl FnOnce(&mut crate::Frame<'_, A, S>, Rect, &mut T),
    ) -> Rect {
        let active = self.active.get_mut(&key);
        let open = active.is_some();
        let settled = Revealer::new(true);
        let (reveal, child) = match self.motion.get_mut(&key) {
            Some((reveal, leaving)) => (&*reveal, active.or(leaving.as_mut())),
            None => (&settled, active),
        };
        let Some(child) = child else { return area };
        reveal.place(frame, area, measure(child), open, |ui, r| {
            draw(ui, r, child)
        })
    }
}
