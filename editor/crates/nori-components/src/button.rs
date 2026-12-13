use crate::{
    Component, Frame, Theme,
    canvas::{FontId, Rect},
};
pub use nori_theme::{ButtonColor, ButtonStyle, ButtonVariant, Radius};
use std::{hash::Hash, rc::Rc};

const SYMBOL_SIZE: f32 = crate::Icon::SIZE;
const SYMBOL_GAP: f32 = 6.0;

pub(crate) enum Click {
    Sync(Rc<dyn Fn()>),
    Async(Rc<dyn Fn(&nori_signals::AsyncAction)>),
}

/// The action identifies this control and must be unique among visible targets.
#[must_use]
pub struct Button<'a, A> {
    pub(crate) label: &'a str,
    pub(crate) action: A,
    pub(crate) style: ButtonStyle,
    pub(crate) progress: Option<crate::Progress>,
    pub(crate) tooltip: Option<&'a str>,
    pub(crate) radius: Radius,
    pub(crate) inset: crate::canvas::Vec2,
    pub(crate) on_click: Option<Click>,
    pub(crate) role: crate::Role,
    pub(crate) toggle: bool,
    pub(crate) selected: bool,
    pub(crate) disabled: bool,
    font: FontId,
}

impl<'a, A> Button<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            action,
            style: ButtonStyle::default(),
            progress: None,
            tooltip: None,
            radius: Radius::Style,
            inset: crate::canvas::Vec2::ZERO,
            on_click: None,
            role: crate::Role::Button,
            toggle: false,
            selected: false,
            disabled: false,
            font: FontId::label(),
        }
    }

    pub fn progress(mut self, progress: crate::Progress) -> Self {
        if let crate::Progress::Fraction(value) = progress {
            assert!((0.0..=1.0).contains(&value), "progress must be in 0..=1");
        }
        self.progress = Some(progress);
        self
    }

    pub fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = (!tooltip.is_empty()).then_some(tooltip);
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }
    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }
    /// Inset the painted button while retaining its entire input and hover area.
    pub fn inset(mut self, inset: crate::canvas::Vec2) -> Self {
        self.inset = inset;
        self
    }
    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Click::Sync(Rc::new(handler)));
        self
    }
    /// Start a UI-local future on pointer, keyboard or accessibility activation.
    /// The button owns one operation across repaints. While pending it exposes
    /// progress and ignores repeat activation. Removing it cancels the future.
    pub fn on_click_async(mut self, handler: impl AsyncFn() + 'static) -> Self {
        let handler = Rc::new(handler);
        self.on_click = Some(Click::Async(Rc::new(move |action| {
            let handler = handler.clone();
            action.run(async move { handler().await });
        })));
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
    pub fn role(mut self, role: crate::Role) -> Self {
        self.role = role;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.toggle = true;
        self.selected = selected;
        self
    }
    pub fn disclosure(mut self, expanded: bool) -> ButtonContent<'a, A, crate::Icon<'a>> {
        self.role = crate::Role::DisclosureTriangle;
        self.selected = expanded;
        self.leading(crate::Icon::new(if expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        }))
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Compose an arbitrary leading or trailing visual with the text label.
    pub fn leading<C>(self, child: C) -> ButtonContent<'a, A, C> {
        ButtonContent {
            button: self,
            child,
            leading: true,
        }
    }
    pub fn trailing<C>(self, child: C) -> ButtonContent<'a, A, C> {
        ButtonContent {
            button: self,
            child,
            leading: false,
        }
    }

    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }

    pub fn preferred_width(&self) -> f32 {
        self.font.width(self.label).ceil() + 2.0 * nori::button::HORIZONTAL_PADDING
    }

    /// Replace the visual label while keeping its accessible name and one
    /// focusable target for the entire button.
    pub fn child<C>(self, child: C) -> ButtonChild<'a, A, C> {
        ButtonChild {
            button: self,
            child,
        }
    }

    fn paint_into<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        paint: impl FnOnce(&mut Frame<'_, A, T>, Rect, panko::Color),
    ) where
        A: Copy + Eq + Hash,
    {
        let (content, foreground) = frame.paint_button(self, bounds);
        if frame.is_visible(bounds) {
            paint(frame, content, foreground);
        }
    }

    pub fn draw_with<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        content: impl FnOnce(&crate::canvas::TimelinePainter<'_>, Rect, panko::Color),
    ) where
        A: Copy + Eq + Hash,
    {
        self.paint_into(frame, bounds, |frame, rect, fg| {
            content(&frame.painter.with_clip_rect(bounds), rect, fg);
        });
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Button<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let (label, font) = (self.label, self.font);
        self.paint_into(frame, bounds, |frame, content, color| {
            frame
                .painter
                .draw_centered_ellipsized_clipped(bounds, content, label, font, color);
        });
    }
}

#[must_use]
pub struct ButtonContent<'a, A, C> {
    button: Button<'a, A>,
    child: C,
    leading: bool,
}

impl<'a, A, C> ButtonContent<'a, A, C> {
    pub fn icon_only(self) -> ButtonChild<'a, A, C> {
        self.button.child(self.child)
    }

    pub fn preferred_width(&self) -> f32 {
        self.button.preferred_width() + SYMBOL_SIZE + SYMBOL_GAP
    }
}

impl<A: Copy + Eq + Hash, T: Theme, C: Component<A, T>> Component<A, T>
    for ButtonContent<'_, A, C>
{
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let Self {
            button,
            child,
            leading,
        } = self;
        let (label, font, disclosure) = (
            button.label,
            button.font,
            button.role == crate::Role::DisclosureTriangle,
        );
        button.paint_into(frame, bounds, |frame, content, color| {
            let side = SYMBOL_SIZE.min(content.size().min_element()).max(0.);
            let max_text = (content.width() - side - SYMBOL_GAP).max(0.);
            let layout = (!label.is_empty() && max_text > 0.)
                .then(|| crate::canvas::ellipsized_layout_font(label, font, max_text));
            let width = layout
                .as_ref()
                .map_or(0., |l| l.size.x.ceil().min(max_text));
            let gap = if width > 0. { SYMBOL_GAP } else { 0. };
            let x = if disclosure {
                content.left()
            } else {
                content.center().x - (side + gap + width) * 0.5
            };
            let (text_x, symbol_x) = if leading {
                (x + side + gap, x)
            } else {
                (x, x + width + gap)
            };
            let symbol = Rect::from_xywh(symbol_x, content.center().y - side * 0.5, side, side);
            frame.draw_child(child, symbol, color);
            if let Some(layout) = layout {
                frame.painter.draw_text(
                    crate::canvas::vec2(text_x, content.center().y - layout.size.y * 0.5),
                    &layout,
                    color,
                );
            }
        });
    }
}

#[must_use]
pub struct ButtonChild<'a, A, C> {
    button: Button<'a, A>,
    child: C,
}
impl<A: Copy + Eq + Hash, T: Theme, C: Component<A, T>> Component<A, T> for ButtonChild<'_, A, C> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let Self { button, child } = self;
        button.paint_into(frame, bounds, |frame, _, foreground| {
            frame.draw_child(child, bounds, foreground);
        });
    }
}
