//! Header, drag region and dismissal for a single pane or split sheet.
use crate::{
    Button, Frame, Icon, Theme,
    canvas::{Align2, Color, FontId, Rect, Vec2, vec2},
};
use ika_fonts::typography::HeadingLevel;
use nori_theme::DismissPlacement;
use std::hash::Hash;

pub struct Sheet {
    pub header: Rect,
    pub content: Rect,
}

impl Sheet {
    /// The footer is confined to the detail pane. Dragging can start in
    /// either pane, including the top inset beside a persistent search field.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: Rect,
        hide_title: bool,
        dismiss: A,
    ) -> Self {
        Self::with_response(ui, bounds, detail, hide_title, dismiss, None)
    }

    pub fn with_response<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: Rect,
        hide_title: bool,
        dismiss: A,
        response: Option<&str>,
    ) -> Self {
        let style = ui.theme.sheet_style();
        if style.detail_opacity > 0. {
            ui.painter.rect_filled(
                detail,
                0.,
                ui.colors().panel.alpha_multiply(style.detail_opacity),
            );
        }
        let h = style.header_height.min(bounds.height());
        ui.window_handle(Rect::from_min_size(bounds.min, vec2(bounds.width(), h)));
        let mut header = Rect::from_min_size(detail.min, vec2(detail.width(), h));
        let mut content = detail;
        match style.dismiss {
            DismissPlacement::Header {
                size,
                radius,
                style,
            } => {
                let clearance = if let Some(label) = response {
                    let button = Button::new(label, dismiss).style(crate::ButtonStyle::PRIMARY);
                    let width = button.preferred_width().min(detail.width());
                    let inset = (h - 34.).max(0.) / 2.;
                    ui.draw(
                        button,
                        Rect::from_xywh(
                            header.right() - width - inset,
                            header.top() + inset,
                            width,
                            34.,
                        ),
                    );
                    width + 2. * inset
                } else {
                    let close = Rect::from_center_size(
                        vec2(header.right() - h / 2., header.center().y),
                        Vec2::splat(size),
                    );
                    ui.draw(
                        Button::new("Close", dismiss)
                            .style(style)
                            .radius(radius)
                            .child(Icon::new("window-close-symbolic")),
                        close,
                    );
                    h
                };
                header = header.outset(vec2(-clearance.min(header.width() / 2.), 0.));
            }
            DismissPlacement::Footer {
                height,
                inset,
                size,
                radius,
                style,
            } => {
                if hide_title {
                    header.max.y = header.top();
                }
                let footer =
                    Rect::from_min_max(vec2(detail.left(), detail.bottom() - height), detail.max);
                content.max.y = footer.top();
                ui.painter.rect_filled(
                    Rect::from_min_size(footer.min, vec2(footer.width(), 1.)),
                    0.,
                    ui.colors().foreground.alpha_multiply(0.07),
                );
                let button = Rect::from_center_size(
                    vec2(footer.right() - inset - size.x / 2., footer.center().y),
                    size,
                );
                ui.draw(
                    Button::new(response.unwrap_or("Done"), dismiss)
                        .style(style)
                        .radius(radius),
                    button,
                );
            }
        }
        content.min.y = header.bottom();
        Self { header, content }
    }

    pub fn title<A: Copy + Eq + Hash, T: Theme>(
        ui: &Frame<'_, A, T>,
        bounds: Rect,
        title: &str,
        background: Color,
    ) {
        if bounds.height() <= 0. || bounds.width() <= 0. {
            return;
        }
        let painter = if ui.theme.glass_style().is_some() {
            ui.painter.clone()
        } else {
            ui.painter.on_text_background(background)
        };
        let font = FontId::heading(HeadingLevel::H6);
        let color = ui.colors().foreground;
        if font.width(title) > bounds.width() {
            painter.system_text_ellipsized(bounds, title, font, color);
        } else {
            painter.text(bounds.center(), Align2::CENTER_CENTER, title, font, color);
        }
    }
}

/// Keep the previous page stationary and slide the detail page over it.
/// Only the destination participates in focus, input and accessibility.
#[derive(Default)]
pub struct NavigationSlide(nori::animation::Transition);

impl NavigationSlide {
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: bool,
        mut draw: impl FnMut(&mut Frame<'_, A, T>, bool),
    ) -> bool {
        let active = self.0.advance(
            nori::animation::Instant::now(),
            f64::from(detail as u8),
            ui.theme.sheet_style().navigation,
        );
        ui.controls.animating |= active;
        let offset = ((1. - self.0.value() as f32).clamp(0., 1.) * bounds.width()).round();
        if !active {
            draw(ui, detail);
            return false;
        }
        let edge = bounds.left() + offset;
        ui.with_clip(
            Rect::from_min_max(bounds.min, vec2(edge, bounds.bottom())),
            |ui| {
                if detail {
                    ui.without_input(|ui| draw(ui, false))
                } else {
                    draw(ui, false)
                }
            },
        );
        let shift = vec2(offset, 0.);
        ui.with_modal_transform(panko::Affine2::from_translation(shift), |ui| {
            ui.with_clip(bounds.translated(-shift), |ui| {
                if detail {
                    draw(ui, true)
                } else {
                    ui.without_input(|ui| draw(ui, true))
                }
            });
        });
        true
    }
}
