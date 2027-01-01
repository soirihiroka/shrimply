//! Floating alerts measure text and responses before choosing their layout.
use crate::{
    Frame, Modal, Theme,
    canvas::{FontId, Paragraph, Rect, Vec2, sp, vec2},
    math::{hbar, inset_x, square_at},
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
        Self::with_response_icons(
            theme,
            parent,
            title,
            message,
            0.,
            responses.map(|label| (label, false)),
        )
    }

    /// Include the space taken by a leading icon when deciding whether responses fit.
    pub fn with_response_icons<'b>(
        theme: &impl Theme,
        parent: Rect,
        title: &str,
        message: &str,
        content_width: f32,
        responses: impl Iterator<Item = (&'b str, bool)>,
    ) -> Self {
        let mut style = theme.alert_style(parent.height() <= 360.);
        // AdwAlertDialog uses a fixed minimum and scalable preferred/maximum widths.
        let minimum = style.width[0];
        style.width = style.width.map(|w| sp(w).max(minimum));
        style.response_height = style
            .response_height
            .max(FontId::label().line_height() + 8.);
        let mut label_font = FontId::label();
        if theme.header_style().glass_actions {
            label_font = label_font.glass_action(style.response_height, false);
        }
        let (mut count, mut natural) = (0, 60_f32);
        for (label, icon) in responses {
            let leading = if icon {
                crate::button::SYMBOL_WIDTH
            } else {
                0.
            };
            natural = natural.max(label_font.width(label).ceil() + leading);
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
        let width = (preferred.max(content_width) + padding)
            .ceil()
            .clamp(style.width[0], style.width[1])
            .min((parent.width() - 24.).max(1.));
        let inner = (width - padding).max(1.);
        let paired = style.responses == Responses::Paired;
        let stacked = count > 1
            && (wide > inner || style.responses == Responses::Stacked || (paired && count > 2));
        if stacked && paired {
            style.response_gap = 6.;
        }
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
        let text_width = if paired { (inner - 12.).max(1.) } else { inner };
        if paired
            && (title_font.width(title).max(body_font.width(message)) > text_width
                || title.contains('\n')
                || message.contains('\n'))
        {
            style.centered = false;
        }
        let title = Paragraph::new(
            title,
            title_font,
            text_width,
            if paired {
                sp(style.line_height)
            } else {
                sp(style.title_size * 1.25).ceil()
            },
            style.centered,
        );
        let message = Paragraph::new(
            message,
            body_font,
            text_width,
            sp(style.line_height),
            style.centered,
        );
        let mut height =
            style.top + title.extent() + style.response_inset + style.response_height + style.inset;
        if style.icon > 0. {
            height += style.icon + 12.;
        }
        if message.extent() > 0. {
            height += style.title_gap + message.extent();
        }
        if stacked {
            height += (count - 1) as f32 * (style.response_height + style.response_gap);
        }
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

    pub fn with_input(self) -> Self {
        let height = if self.style.responses == Responses::Paired {
            24.
        } else {
            36.
        };
        self.extra(height)
    }

    fn extra_gap(&self) -> f32 {
        if self.style.responses == Responses::Paired {
            self.style.response_inset
        } else {
            18.
        }
    }

    pub fn extra(mut self, height: f32) -> Self {
        if height > 0. {
            self.extra = height;
            self.size.y += height + self.extra_gap();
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
        let content = inset_x(panel, s.inset);
        let inner = if s.responses == Responses::Paired {
            inset_x(content, 6.)
        } else {
            content
        };
        let mut y = panel.top() + s.top;
        if s.icon > 0. {
            let icon_x = if s.centered {
                inner.center().x
            } else {
                inner.left() + s.icon / 2.
            };
            icon(ui, square_at(vec2(icon_x, y + s.icon / 2.), s.icon));
            y += s.icon + 12.;
        }
        ui.window_handle(hbar(
            panel,
            panel.top(),
            y + self.title.extent() - panel.top(),
        ));
        self.title
            .draw(&ui.painter, vec2(inner.left(), y), ui.colors().on_dialog);
        y += self.title.extent();
        if self.message.extent() > 0. {
            y += s.title_gap;
        }
        let message = hbar(inner, y, self.message.extent());
        self.message.draw(&ui.painter, message.min, s.body_color);
        (
            message,
            hbar(content, message.bottom() + self.extra_gap(), self.extra),
        )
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
