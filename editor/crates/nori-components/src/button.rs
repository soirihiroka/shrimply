use crate::{
    Component, Frame, Icon, Progress, Role, Theme,
    canvas::{FontId, Painter, Rect, Vec2, ellipsized_layout_font, vec2},
};
use ika::gpu::canvas::GlyphBlend;
pub use nori_theme::{ButtonColor, ButtonStyle, ButtonVariant, Radius};
use panko::Color;
use std::{hash::Hash, rc::Rc};

pub(crate) const HORIZONTAL_PADDING: f32 = 10.;
const SYMBOL_SIZE: f32 = Icon::SIZE;
const SYMBOL_GAP: f32 = 6.0;
pub(crate) const SYMBOL_WIDTH: f32 = SYMBOL_SIZE + SYMBOL_GAP;

pub(crate) fn label_width(label: &str, font: FontId) -> f32 {
    font.width(label).ceil() + 2. * HORIZONTAL_PADDING
}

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
    pub(crate) progress: Option<Progress>,
    pub(crate) tooltip: Option<&'a str>,
    pub(crate) radius: Radius,
    pub(crate) inset: Vec2,
    pub(crate) on_click: Option<Click>,
    pub(crate) role: Role,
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
            inset: Vec2::ZERO,
            on_click: None,
            role: Role::Button,
            toggle: false,
            selected: false,
            disabled: false,
            font: FontId::label(),
        }
    }

    crate::setters!(
        style: ButtonStyle,
        radius: Radius,
        /// Inset the painted button while retaining its entire input and hover area.
        inset: Vec2,
        role: Role,
        disabled: bool,
        font: FontId
    );

    pub fn progress(mut self, progress: Progress) -> Self {
        if let Progress::Fraction(value) = progress {
            assert!((0.0..=1.0).contains(&value), "progress must be in 0..=1");
        }
        self.progress = Some(progress);
        self
    }

    pub fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = (!tooltip.is_empty()).then_some(tooltip);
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

    pub fn selected(mut self, selected: bool) -> Self {
        self.toggle = true;
        self.selected = selected;
        self
    }

    pub fn disclosure(mut self, expanded: bool) -> ButtonContent<'a, A, Icon<'a>> {
        self.role = Role::DisclosureTriangle;
        self.selected = expanded;
        self.leading(Icon::new(if expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        }))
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

    pub fn preferred_width(&self) -> f32 {
        label_width(self.label, self.font)
            + if self.role == Role::ComboBox {
                SYMBOL_WIDTH
            } else {
                0.
            }
    }

    /// Replace the visual label while keeping its accessible name and one
    /// focusable target for the entire button.
    pub fn child<C>(self, child: C) -> ButtonChild<'a, A, C> {
        ButtonChild {
            button: self,
            child,
        }
    }

    pub(crate) fn glass_button<T: Theme>(&self, theme: &T) -> bool {
        matches!(
            self.style.variant,
            ButtonVariant::Action | ButtonVariant::Surface | ButtonVariant::Contained
        ) && theme.header_style().glass_actions
    }

    fn paint_into<T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        paint: impl FnOnce(&mut Frame<'_, A, T>, Rect, Color, FontId),
    ) where
        A: Copy + Eq + Hash,
    {
        let glass = self.glass_button(&frame.theme);
        let alert = frame
            .controls
            .scope
            .alert
            .filter(|_| glass && self.style.variant != ButtonVariant::Action);
        let response = alert.is_some();
        // Losing key status changes the default fill but keeps the
        // original glyph placement through the dismissal.
        let style = self.style;
        if alert.is_some_and(|a| !a.active) && self.style == ButtonStyle::PRIMARY {
            self.style = ButtonStyle::SURFACE;
        }
        let font = if glass {
            self.font.glass_action(
                bounds.height(),
                self.style.variant == ButtonVariant::Contained && !response,
            )
        } else {
            self.font
        };
        let (content, foreground, effects) = frame.paint_button(self, bounds);
        let background = effects.label_background;
        if frame.is_visible(bounds) {
            frame.with_button_effects(effects, |frame| {
                // Custom children may use their own ink or nest another button.
                let previous = frame.painter.label_blend.take();
                if response && style.color != ButtonColor::Neutral {
                    frame.painter.label_blend = Some((foreground, GlyphBlend::Tinted(background)));
                } else if style.variant == ButtonVariant::Action
                    && frame.controls.scope.action_group.is_none()
                    && !frame.theme.glass_settings().reduce_transparency
                {
                    frame.painter.label_blend = match style.color {
                        ButtonColor::Neutral if foreground == Color::BLACK => {
                            Some((foreground, GlyphBlend::PlusDarker))
                        }
                        ButtonColor::Primary if foreground == Color::WHITE => {
                            Some((foreground, GlyphBlend::Prominent))
                        }
                        _ => None,
                    };
                }
                paint(frame, content, foreground, font);
                frame.painter.label_blend = previous;
            });
        }
    }

    pub fn draw_with<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        content: impl FnOnce(&Painter<'_>, Rect, Color),
    ) where
        A: Copy + Eq + Hash,
    {
        self.paint_into(frame, bounds, |frame, rect, fg, _| {
            content(&frame.painter.with_clip_rect(bounds), rect, fg);
        });
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Button<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if self.role == Role::ComboBox {
            return self
                .trailing(Icon::new("pan-down-symbolic"))
                .draw(frame, bounds);
        }
        let label = self.label;
        self.paint_into(frame, bounds, |frame, content, color, font| {
            frame
                .painter
                .draw_ellipsized_clipped(bounds, content, label, font, color, true);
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
        self.button.preferred_width() + SYMBOL_WIDTH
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
        let label = button.label;
        let disclosure = button.role == Role::DisclosureTriangle;
        button.paint_into(frame, bounds, |frame, content, color, font| {
            let side = SYMBOL_SIZE.min(content.size().min_element()).max(0.);
            let max_text = (content.width() - side - SYMBOL_GAP).max(0.);
            let layout = ellipsized_layout_font(label, font, max_text);
            let (width, text_y) = layout.as_ref().map_or((0., 0.), |layout| {
                frame
                    .painter
                    .label_placement(layout, max_text, content.center().y)
            });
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
                frame
                    .painter
                    .draw_text(vec2(text_x, text_y), &layout, color);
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
        button.paint_into(frame, bounds, |frame, _, foreground, _| {
            frame.draw_child(child, bounds, foreground);
        });
    }
}
