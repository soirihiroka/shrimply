use super::*;
use crate::app::{Appearance, Dialog};
use nori_ui::Pointer;
use nori_ui::{Modal, TextField};

pub(super) fn draw(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    body: Rect,
    pointer: Pointer,
    nodes: &mut Nodes,
    appearance: Appearance,
) {
    let width = (body.width() - 2.0 * MARGIN).min(620.0);
    let message = ui.scratch.text(&dialog.message);
    let lines = wrap(ui.scratch, message, width - 40.0, 13.0);
    let height = dialog.height(body.height() - 2.0 * MARGIN, lines.len());
    Modal::new(vec2(width, height))
        .margin(MARGIN)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .show(ui, body, pointer, |ui, panel| {
            dialog.modal_bounds = Some(ui.surface_bounds(panel));
            let first_node = nodes.len();
            draw_content(dialog, ui, panel, nodes, appearance, lines);
            for (_, _, bounds) in &mut nodes[first_node..] {
                *bounds = ui.surface_bounds(*bounds);
            }
        });
}

fn draw_content(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    panel: Rect,
    nodes: &mut Nodes,
    appearance: Appearance,
    lines: &[&str],
) {
    let theme = ui.theme;
    let x = panel.left() + 20.0;
    let inner = panel.width() - 40.0;
    let mut y = panel.top() + 12.0;
    let header = Rect::from_xywh(x, y, inner, 32.0);
    dialog.modal_header = Some(ui.surface_bounds(header));
    ui.label(header, &dialog.title, 19.0);
    y += 36.0;
    if !lines.is_empty() {
        let reserved = 58.0
            + if dialog.input.is_some() { 44.0 } else { 0.0 }
            + 36.0 * dialog.choices.len().min(3) as f32;
        let capacity = (((panel.bottom() - y - reserved) / 22.0).floor() as usize)
            .max(1)
            .min(lines.len());
        dialog.hidden_message_lines = lines.len() - capacity;
        dialog.message_offset = dialog.message_offset.min(dialog.hidden_message_lines);
        let message = Rect::from_xywh(x, y, inner, capacity as f32 * 22.0);
        nodes.push(("dialog.message", "document", message));
        for (index, line) in lines
            .iter()
            .skip(dialog.message_offset)
            .take(capacity)
            .enumerate()
        {
            let row = Rect::from_xywh(x, y + index as f32 * 22.0, inner, 22.0);
            ui.label(row, line, 13.0);
        }
        y += message.height() + 4.0;
        if dialog.hidden_message_lines > 0 {
            let rail = Rect::from_xywh(message.right() - 2.0, message.top(), 2.0, message.height());
            let fraction = capacity as f32 / lines.len() as f32;
            let grip = rail.height() * fraction;
            let offset = (rail.height() - grip) * dialog.message_offset as f32
                / dialog.hidden_message_lines as f32;
            ui.painter.rect_filled(
                Rect::from_xywh(rail.left(), rail.top() + offset, rail.width(), grip),
                1.0,
                theme.colors.accent_bg,
            );
        }
    }
    if let Some(input) = &mut dialog.input {
        let bounds = Rect::from_xywh(x, y, inner, 38.0);
        ui.draw(TextField::new(input).focused(true), bounds);
        dialog.input_geometry = Some(InputGeometry {
            bounds,
            content: TextField::content_bounds(bounds),
            transform: ui.surface_transform(),
        });
        nodes.push(("dialog.input", "textbox", bounds));
        y += 44.0;
    }
    let footer = panel.bottom() - 48.0;
    let capacity = ((footer - y).max(0.0) / 36.0) as usize;
    let offset = dialog
        .offset
        .min(dialog.choices.len().saturating_sub(capacity));
    for (row, choice) in dialog
        .choices
        .iter()
        .enumerate()
        .skip(offset)
        .take(capacity)
    {
        let selected = choice.is_selected(appearance);
        let mut control = Button::new(&choice.label, Action::Choice(row))
            .style(if choice.primary {
                ButtonStyle::PRIMARY
            } else {
                ButtonStyle::SURFACE
            })
            .selected(selected)
            .disabled(!choice.enabled);
        if selected {
            control = control.start_icon("object-select-symbolic");
        }
        if let Some(callback) = choice.callback() {
            control = control.on_click(move || callback());
        }
        ui.draw(control, Rect::from_xywh(x, y, inner, CONTROL_HEIGHT));
        y += 36.0;
    }
    button(
        ui,
        Rect::from_xywh(panel.right() - 114.0, footer, 94.0, CONTROL_HEIGHT),
        dialog.dismiss_label(),
        Action::Dismiss,
        ButtonStyle::TEXT,
        false,
    );
}

fn wrap<'a>(scratch: FrameScratch<'a>, text: &'a str, width: f32, font: f32) -> &'a [&'a str] {
    let font = FontId::proportional(font);
    let mut lines = scratch.vec();
    for paragraph in text.lines() {
        let mut start = 0;
        let mut end = 0;
        let mut length = 0.0;
        for word in paragraph.split_inclusive(char::is_whitespace) {
            let word_start = end;
            end += word.len();
            let word_width = font.width(word);
            if start < word_start && length + word_width > width {
                lines.push(&paragraph[start..word_start]);
                start = word_start;
                length = 0.0;
            }
            if word_width > width {
                let mut previous = word_start;
                for boundary in word
                    .char_indices()
                    .skip(1)
                    .map(|(offset, _)| word_start + offset)
                    .chain([end])
                {
                    if previous > start && font.width(&paragraph[start..boundary]) > width {
                        lines.push(&paragraph[start..previous]);
                        start = previous;
                    }
                    previous = boundary;
                }
                length = font.width(&paragraph[start..end]);
            } else {
                length += word_width;
            }
        }
        lines.push(&paragraph[start..]);
    }
    lines.into_bump_slice()
}
