use super::*;
use nori::input::shortcut::{Chord, ShortcutStyle};
use nori_ui::{Sheet, SheetResponse, canvas::Paragraph, theme::DismissPlacement};

thread_local! {
    static KEYS: ika::svg::Svg = ika::svg::Svg::parse(
        ika::icons::svg("shortcut-keys").expect("bundled shortcut illustration").as_bytes(),
    ).expect("valid shortcut illustration");
}

pub(super) fn draw(
    dialog: &mut Dialog,
    chord: Option<Chord>,
    ui: &mut Ui<'_>,
    body: Rect,
    pointer: Pointer,
    nodes: Option<&mut Nodes>,
) {
    const WIDTH: f32 = 400.;
    let chrome = ui.theme.sheet_style();
    let mut style = ui.theme.alert_style(body.height() <= 360.);
    if ui.theme.style == Style::Adwaita {
        style.surface = ui.colors().background;
        style.radius = ui.colors().dialog_radius;
    }
    let width = (body.width() - 2. * MARGIN).clamp(1., WIDTH);
    let inner = (width - 2. * style.inset).max(1.);
    let apply = &dialog.choices[0];
    let message = Paragraph::new(
        &dialog.message,
        FontId::body(),
        inner,
        FontId::body().line_height(),
        true,
    );
    let hint = message.extent().max(chrome.control_height);
    let art = KEYS.with(|svg| Vec2::from_array(svg.natural_size()));
    let mut height = chrome.header_height + hint + art.y + style.response_height + 2. * style.inset;
    if matches!(chrome.dismiss, DismissPlacement::Footer) {
        height += chrome.footer.height;
    }
    let modal = modal(dialog, vec2(width, height))
        .alert(style)
        .margin(MARGIN);
    modal.show(ui, body, pointer, |ui, panel| {
        dialog.modal_bounds = Some(ui.surface_bounds(panel));
        dialog.focus_order.clear();
        let response = if apply.enabled {
            SheetResponse::confirm(
                Button::new(&apply.label, Action::Choice(0)),
                Action::Dismiss,
            )
        } else {
            SheetResponse::Close(Action::Dismiss)
        };
        let sheet = Sheet::with_response(ui, panel, panel, false, response);
        Sheet::title(ui, sheet.header, &dialog.title, style.surface);
        let mut area = sheet.content;
        area.min.x += style.inset;
        area.max.x -= style.inset;
        if !apply.enabled {
            let center = vec2(panel.center().x, area.top() + hint / 2.);
            let bounds = Rect::from_center_size(center, vec2(inner, message.extent()));
            let color = if chord.is_some() {
                ui.colors().error
            } else {
                style.body_color
            };
            message.draw(&ui.painter, bounds.min, color);
            if let Some(nodes) = nodes {
                nodes.push(("dialog.message", "document", ui.surface_bounds(bounds)));
            }
            area.min.y += hint;
        }
        if let Some(chord) = chord {
            keycaps(ui, area, chord, style.surface);
        } else {
            area.max.y -= style.inset + style.response_height;
            KEYS.with(|svg| {
                let scale = (area.size() / art).min_element().min(0.9);
                if scale > 0. {
                    let bounds = Rect::from_center_size(area.center(), art * scale);
                    svg.draw(ui.painter.canvas(), ika_rect(bounds), 1.)
                        .expect("draw shortcut illustration");
                }
            });
            let footer = area.bottom() + style.response_height / 2.;
            let actions = &dialog.choices[1..];
            for (i, action) in actions.iter().enumerate() {
                let slot = inner / actions.len() as f32;
                let center = vec2(area.left() + slot * (i as f32 + 0.5), footer);
                let button =
                    Button::new(&action.label, Action::Choice(i + 1)).style(ButtonStyle::TEXT);
                let size = vec2(button.preferred_width().min(slot), chrome.control_height);
                ui.draw(button, Rect::from_center_size(center, size));
            }
        }
    });
}

fn keycaps(ui: &Ui<'_>, area: Rect, chord: Chord, surface: Color) {
    // GtkShortcutLabel uses a 20px minimum face and 6px horizontal padding.
    const PAD: f32 = 6.;
    let font = FontId::label();
    let key = chord.key_label();
    let modifiers = chord.modifier_labels(ShortcutStyle::CURRENT);
    let gap = font.width("+") + PAD * 2.;
    let height = (font.line_height() + 4.).max(29.);
    let width = |label| font.width(label).max(20.) + PAD * 2.;
    let modifier_width = modifiers.clone().map(width).fold(50., f32::max);
    let key_width = width(&key);
    let total = key_width + (modifier_width + gap) * modifiers.clone().count() as f32;
    let scale = (area.width() / total).clamp(0., 1.);
    let mut x = area.center().x - total * scale * 0.5;
    let fg = ui.colors().on_dialog;
    let top = area.center().y - height * 0.5;
    let label_box = |x: f32, label: &str, w: f32| {
        let rect = Rect::from_xywh(x, top, w * scale, height);
        ui.painter
            .rect_filled(rect, PAD, ui.theme.colors.card_shade);
        let mut face = rect;
        face.max.y -= 2.;
        ui.painter.rect_filled(face, PAD, surface.lerp(fg, 0.1));
        ui.painter.centered_text_ellipsized(rect, label, font, fg);
        rect
    };
    for label in modifiers {
        let rect = label_box(x, label, modifier_width);
        let plus = Rect::from_xywh(rect.right(), top, gap * scale, height);
        ui.painter.centered_text_ellipsized(
            plus,
            "+",
            font,
            fg.alpha_multiply(ui.colors().dim_opacity),
        );
        x = plus.right();
    }
    label_box(x, &key, key_width);
}
