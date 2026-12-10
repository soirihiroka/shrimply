use crate::{
    Component, Frame, Theme,
    canvas::{FontId, Rect, vec2},
    layout::{Item, row},
};
pub use nori_theme::{ButtonColor, ButtonStyle, ButtonVariant, Radius};
use std::{hash::Hash, rc::Rc};

const SYMBOL_SIZE: f32 = 16.0;
const SYMBOL_GAP: f32 = 6.0;

/// The action identifies this control and must be unique among visible targets.
#[must_use]
pub struct Button<'a, A> {
    pub(crate) label: &'a str,
    pub(crate) action: A,
    pub(crate) style: ButtonStyle,
    pub(crate) hover_style: Option<ButtonStyle>,
    pub(crate) radius: Radius,
    pub(crate) on_click: Option<Rc<dyn Fn()>>,
    pub(crate) selected: bool,
    pub(crate) disabled: bool,
    font: FontId,
    start_icon: Option<&'a str>,
    end_icon: Option<&'a str>,
}

impl<'a, A> Button<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            action,
            style: ButtonStyle::default(),
            hover_style: None,
            radius: Radius::Style,
            on_click: None,
            selected: false,
            disabled: false,
            font: FontId::label(),
            start_icon: None,
            end_icon: None,
        }
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }
    pub fn hover_style(mut self, style: ButtonStyle) -> Self {
        self.hover_style = Some(style);
        self
    }
    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }
    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.style.variant = variant;
        self
    }
    pub fn color(mut self, color: ButtonColor) -> Self {
        self.style.color = color;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn start_icon(mut self, name: &'a str) -> Self {
        self.start_icon = Some(name);
        self
    }
    pub fn end_icon(mut self, name: &'a str) -> Self {
        self.end_icon = Some(name);
        self
    }

    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }

    pub fn preferred_width(&self) -> f32 {
        let icons = usize::from(self.start_icon.is_some()) + usize::from(self.end_icon.is_some());
        self.font.width(self.label).ceil()
            + 2.0 * nori::button::HORIZONTAL_PADDING
            + icons as f32 * (SYMBOL_SIZE + SYMBOL_GAP)
    }

    pub fn draw_with<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        content: impl FnOnce(&crate::canvas::TimelinePainter<'_>, Rect, panko::Color),
    ) where
        A: Copy + Eq + Hash,
    {
        frame.paint_button(self, bounds, content);
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Button<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let label = self.label;
        let font = self.font;
        let (start, end) = (self.start_icon, self.end_icon);
        self.draw_with(frame, bounds, |painter, content, color| {
            let icon_count = usize::from(start.is_some()) + usize::from(end.is_some());
            if icon_count == 0 {
                let size = vec2(
                    font.width(label).ceil().min(content.width()),
                    content.height(),
                );
                painter.system_text_ellipsized(
                    Rect::from_center_size(content.center(), size),
                    label,
                    font,
                    color,
                );
                return;
            }
            let icon_budget = content.width() / icon_count as f32;
            let icon_side = SYMBOL_SIZE.min(content.height()).min(icon_budget);
            let gap = SYMBOL_GAP.min((icon_budget - icon_side).max(0.0));
            let available = (content.width() - icon_count as f32 * (icon_side + gap)).floor();
            let label_width = font.width(label).ceil().min(available.max(0.0));
            let gap = if label_width == 0.0 { 0.0 } else { gap };
            let adornment = icon_side + gap;
            let adornments = adornment * icon_count as f32;
            let total = label_width + adornments;
            let active = Rect::from_center_size(content.center(), vec2(total, content.height()));
            let [start_slot, text_slot, end_slot] = row(
                active,
                0.0,
                [
                    Item::fixed(vec2(
                        if start.is_some() { adornment } else { 0.0 },
                        icon_side,
                    )),
                    Item::fixed(vec2(label_width, content.height())),
                    Item::fixed(vec2(if end.is_some() { adornment } else { 0.0 }, icon_side)),
                ],
            );
            painter.system_text_ellipsized(text_slot, label, font, color);
            if let Some(name) = start {
                let icon = Rect::from_min_size(start_slot.min, vec2(icon_side, icon_side));
                crate::desktop::icon(painter, name, icon, color);
            }
            if let Some(name) = end {
                let icon =
                    Rect::from_min_size(end_slot.min + vec2(gap, 0.0), vec2(icon_side, icon_side));
                crate::desktop::icon(painter, name, icon, color);
            }
        });
    }
}

pub struct IconButton<'a, A> {
    icon: &'a str,
    button: Button<'a, A>,
}

impl<'a, A> IconButton<'a, A> {
    pub fn new(icon: &'a str, button: Button<'a, A>) -> Self {
        Self { icon, button }
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for IconButton<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let name = self.icon;
        self.button
            .draw_with(frame, bounds, |painter, content, color| {
                let side = bounds.size().min_element().clamp(0.0, 16.0);
                if side > 0.0 {
                    crate::desktop::icon(
                        painter,
                        name,
                        Rect::from_center_size(content.center(), vec2(side, side)),
                        color,
                    );
                }
            });
    }
}
