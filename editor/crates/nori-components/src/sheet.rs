//! Header, drag region and dismissal for a single pane or split sheet.
use crate::{
    Button, Frame, Icon, Theme,
    canvas::{Align2, Color, FontId, Rect, Vec2, vec2},
};
use ika_fonts::typography::HeadingLevel;
use nori_theme::DismissPlacement;
use std::hash::Hash;

/// Describe what each action does. The active theme owns position, order and style.
pub enum SheetResponse<'a, A> {
    Close(A),
    Done(A),
    About(A),
    Secondary {
        dismiss: A,
        action: Button<'a, A>,
    },
    Actions {
        primary: Button<'a, A>,
        secondary: Button<'a, A>,
    },
}

impl<'a, A> SheetResponse<'a, A> {
    pub fn confirm(primary: Button<'a, A>, cancel: A) -> Self {
        Self::Actions {
            primary,
            secondary: Button::new("Cancel", cancel),
        }
    }
}

pub struct Sheet {
    pub header: Rect,
    pub leading: Rect,
    pub content: Rect,
    back: nori_theme::SheetButton,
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
        Self::with_response(
            ui,
            bounds,
            detail,
            hide_title,
            SheetResponse::Close(dismiss),
        )
    }

    pub fn with_response<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: Rect,
        hide_title: bool,
        response: SheetResponse<'_, A>,
    ) -> Self {
        let style = match response {
            SheetResponse::About(_) => ui.theme.about_style(),
            _ => ui.theme.sheet_style(),
        };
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
        let mut leading = Rect::from_min_size(header.min, Vec2::splat(h));
        let done = matches!(response, SheetResponse::Done(_));
        let (dismiss, primary, secondary) = match response {
            SheetResponse::Actions { primary, secondary } => (
                secondary.action,
                Some(primary.style(crate::ButtonStyle::PRIMARY)),
                Some(secondary.style(crate::ButtonStyle::SURFACE)),
            ),
            SheetResponse::Secondary { dismiss, action } => (
                dismiss,
                None,
                Some(action.style(crate::ButtonStyle::SURFACE)),
            ),
            SheetResponse::Close(dismiss)
            | SheetResponse::About(dismiss)
            | SheetResponse::Done(dismiss) => (dismiss, None, None),
        };
        let placement = if primary.is_some() && !style.actions_in_header {
            DismissPlacement::Footer
        } else {
            style.dismiss
        };
        match placement {
            DismissPlacement::LeadingClose => {
                let chrome = ui.theme.header_style();
                let close = Rect::from_center_size(
                    vec2(
                        header.left() + chrome.inset + chrome.button_size.x / 2.,
                        header.center().y,
                    ),
                    chrome.button_size,
                );
                let hovered = ui.pointer.position.is_some_and(|p| close.contains(p));
                crate::window_header::traffic_button(
                    ui,
                    "Close",
                    dismiss,
                    crate::Caption::Close,
                    close,
                    hovered,
                    false,
                );
                leading = leading.translated(vec2(close.right() - detail.left(), 0.));
                header.min.x = close.right();
                header.max.x -= close.right() - detail.left();
            }
            DismissPlacement::Header(close) => {
                let inset = ((h - style.control_height) * 0.5).max(0.);
                let place =
                    |ui: &mut Frame<'_, A, T>, button: Button<'_, A>, left: bool, offset: f32| {
                        let width = button
                            .preferred_width()
                            .min((header.width() * 0.5 - offset - inset).max(0.));
                        let x = if left {
                            header.left() + offset
                        } else {
                            header.right() - offset - width
                        };
                        ui.draw(
                            button,
                            Rect::from_xywh(x, header.top() + inset, width, h - 2. * inset),
                        );
                        width + offset + inset
                    };
                let clearance = if let Some(primary) = primary {
                    let secondary = secondary.expect("paired sheet actions");
                    let start = place(ui, secondary, true, inset);
                    let end = place(ui, primary, false, inset);
                    start.max(end)
                } else if done {
                    place(
                        ui,
                        Button::new("Done", dismiss).style(crate::ButtonStyle::PRIMARY),
                        false,
                        inset,
                    )
                } else {
                    let bounds = Rect::from_center_size(
                        vec2(header.right() - h / 2., header.center().y),
                        Vec2::splat(close.size),
                    );
                    ui.draw(
                        Button::new("Close", dismiss)
                            .style(close.style)
                            .radius(close.radius)
                            .child(Icon::new("window-close-symbolic")),
                        bounds,
                    );
                    secondary.map_or(h, |button| place(ui, button, false, h))
                };
                if style.grouped_sidebar {
                    header.min.x += 12.;
                    header.max.x = (header.right() - clearance).max(header.left());
                } else {
                    header = header.outset(vec2(-clearance.min(header.width() / 2.), 0.));
                }
            }
            DismissPlacement::Footer => {
                let nori_theme::SheetFooter {
                    height,
                    inset,
                    size,
                    radius,
                } = style.footer;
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
                let available = (footer.width() - 2. * inset).max(0.);
                let gap = 8_f32.min(available);
                let max_width = if secondary.is_some() {
                    (available - gap) / 2.
                } else {
                    available
                };
                let mut right = footer.right() - inset;
                let mut place = |button: Button<'_, A>| {
                    let width = button.preferred_width().max(size.x).min(max_width);
                    right -= width;
                    ui.draw(
                        button.radius(radius),
                        Rect::from_xywh(right, footer.center().y - size.y / 2., width, size.y),
                    );
                    right -= gap;
                };
                place(primary.unwrap_or_else(|| {
                    Button::new("Done", dismiss).style(crate::ButtonStyle::PRIMARY)
                }));
                if let Some(button) = secondary {
                    place(button);
                }
            }
        }
        content.min.y = header.bottom();
        Self {
            header,
            content,
            leading,
            back: style.back,
        }
    }

    pub fn back_button<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        action: A,
    ) {
        ui.draw(
            Button::new("Back", action)
                .style(self.back.style)
                .radius(self.back.radius)
                .child(Icon::new("go-previous-symbolic")),
            Rect::from_center_size(self.leading.center(), Vec2::splat(self.back.size)),
        );
        let clearance = self.leading.right() - self.content.left();
        self.header.min.x = self.header.left().max(self.leading.right());
        self.header.max.x = self.header.right().min(self.content.right() - clearance);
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
        let leading = ui.theme.sheet_style().grouped_sidebar;
        let font = FontId::heading(if leading {
            HeadingLevel::H5
        } else {
            HeadingLevel::H6
        });
        let color = ui.colors().foreground;
        if leading || font.width(title) > bounds.width() {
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
    pub(crate) fn settle(&mut self, detail: bool) {
        self.0 = nori::animation::Transition::new(f64::from(detail as u8));
    }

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
        // Never mount a fully occluded page, even on the first animation frame.
        if offset >= bounds.width() || offset <= 0. {
            let front = offset <= 0.;
            if front == detail {
                draw(ui, front);
            } else {
                ui.without_input(|ui| draw(ui, front));
            }
            return true;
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
