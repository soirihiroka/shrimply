//! Floating alerts measure text and responses before choosing their layout.
use crate::{
    Frame, Modal, Theme,
    canvas::{FontId, Paragraph, Rect, Vec2, sp, vec2},
};
use nori_theme::{AlertStyle, Responses};
use std::hash::Hash;

pub struct AlertDialog {
    pub style: AlertStyle,
    pub size: Vec2,
    title: Paragraph,
    message: Paragraph,
    action_width: f32,
    count: usize,
    stacked: bool,
    extra: f32,
}

impl AlertDialog {
    /// Responses are supplied in logical order, starting with the close action.
    pub fn new<'b>(
        theme: &impl Theme,
        parent: Rect,
        title: &str,
        message: &str,
        responses: impl Iterator<Item = &'b str>,
    ) -> Self {
        let mut style = theme.alert_style(parent.height() <= 360.);
        // AdwAlertDialog uses a fixed minimum and scalable preferred/maximum widths.
        let minimum = style.width[0];
        style.width = style.width.map(|width| sp(width).max(minimum));
        style.response_height = style
            .response_height
            .max(FontId::label().line_height() + 8.);
        let mut count = 0;
        let mut natural = 60_f32;
        for label in responses {
            natural = natural.max(FontId::label().width(label).ceil());
            count += 1;
        }
        assert!(count > 0, "an alert requires a close response");
        natural += style.response_padding * 2.;
        let wide = natural * count as f32 + style.response_gap * (count - 1) as f32;
        let title_font = FontId::proportional(sp(style.title_size)).weight(style.title_weight);
        let body_font = FontId::proportional(sp(style.body_size));
        let padding = style.inset * 2.;
        let preferred = if count > 1 && wide + padding > style.width[1] {
            title_font.width(title).max(natural)
        } else {
            body_font
                .width(message)
                .max(title_font.width(title))
                .max(wide)
        };
        let width = (preferred + padding)
            .ceil()
            .clamp(style.width[0], style.width[1])
            .min((parent.width() - 24.).max(1.));
        let inner = (width - padding).max(1.);
        let stacked = count > 1 && (wide > inner || style.responses == Responses::Stacked);
        let action_width = if stacked {
            inner
        } else {
            let available = (inner - style.response_gap * (count - 1) as f32) / count as f32;
            if style.responses == Responses::Trailing {
                natural.min(available)
            } else {
                available
            }
        };
        let title = Paragraph::new(
            title,
            title_font,
            inner,
            sp(style.title_size * 1.25).ceil(),
            style.centered,
        );
        let message = Paragraph::new(
            message,
            body_font,
            inner,
            sp(style.line_height),
            style.centered,
        );
        let height = style.top
            + if style.icon > 0. {
                style.icon + 12.
            } else {
                0.
            }
            + title.extent()
            + if message.extent() == 0. {
                0.
            } else {
                style.title_gap + message.extent()
            }
            + style.response_inset
            + style.response_height
            + style.inset
            + if stacked {
                (count - 1) as f32 * (style.response_height + style.response_gap)
            } else {
                0.
            };
        Self {
            style,
            size: vec2(width, height),
            title,
            message,
            action_width,
            count,
            stacked,
            extra: 0.,
        }
    }

    pub fn extra(mut self, height: f32) -> Self {
        if height > 0. {
            self.extra = height;
            self.size.y += height + 18.;
        }
        self
    }

    pub fn modal(&self) -> Modal {
        Modal::new(self.size).margin(12.).alert(self.style)
    }

    /// Returns the message and extra child allocations in scrolled coordinates.
    pub fn draw<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        panel: Rect,
        icon: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) -> (Rect, Rect) {
        let s = self.style;
        let inner = crate::math::inset_x(panel, s.inset);
        let mut y = panel.top() + s.top;
        if s.icon > 0. {
            icon(
                ui,
                Rect::from_center_size(
                    vec2(inner.center().x, y + s.icon / 2.),
                    Vec2::splat(s.icon),
                ),
            );
            y += s.icon + 12.;
        }
        let row = |top, h| Rect::from_xywh(inner.left(), top, inner.width(), h);
        ui.window_handle(Rect::from_xywh(
            panel.left(),
            panel.top(),
            panel.width(),
            y + self.title.extent() - panel.top(),
        ));
        self.title
            .draw(&ui.painter, vec2(inner.left(), y), ui.colors().on_dialog);
        y += self.title.extent();
        if self.message.extent() > 0. {
            y += s.title_gap;
        }
        let message = row(y, self.message.extent());
        self.message.draw(&ui.painter, message.min, s.body_color);
        let extra = row(message.bottom() + 18., self.extra);
        (message, extra)
    }

    pub fn response(&self, panel: Rect, index: usize) -> Rect {
        let s = self.style;
        let x = panel.right() - s.inset - self.action_width;
        let y = panel.bottom() - s.inset - s.response_height;
        let (x, y) = if self.stacked {
            (x, y - index as f32 * (s.response_height + s.response_gap))
        } else {
            (
                x - (self.count - 1 - index) as f32 * (self.action_width + s.response_gap),
                y,
            )
        };
        Rect::from_xywh(x, y, self.action_width, s.response_height)
    }
}
