mod about;
use super::*;
use crate::app::{Appearance, Dialog};
use nori_ui::Pointer;
use nori_ui::{Modal, TextField};

pub(super) fn draw(
    dialog: &mut Dialog,
    screen: &mut Screen,
    ui: &mut Ui<'_>,
    body: Rect,
    pointer: Pointer,
    nodes: &mut Nodes,
    appearance: Appearance,
) {
    if let Some(view) = &mut dialog.expression {
        let index = view.index;
        if let Screen::Editor(editor) = screen {
            Modal::new(vec2(720., 460.))
                .opening_elapsed(dialog.opened_at.elapsed())
                .exit_elapsed(dialog.closed_at.map(|c| c.elapsed()))
                .show(ui, body, pointer, |ui, panel| {
                    dialog.modal_bounds = Some(ui.surface_bounds(panel));
                    let header = Rect::from_xywh(panel.left(), panel.top(), panel.width(), 46.);
                    ui.window_handle(header);
                    ui.painter.text(
                        header.center(),
                        Align2::CENTER_CENTER,
                        "Expression",
                        FontId::body().semibold(),
                        ui.theme.colors.window_fg,
                    );
                    ui.draw(
                        Button::new("Close", Action::Dismiss)
                            .child(Icon::new("window-close-symbolic")),
                        Rect::from_xywh(header.right() - 40., header.top() + 6., 34., 34.),
                    );
                    let rect = Rect::from_min_max(vec2(panel.left(), header.bottom()), panel.max);
                    let id = Action::Code(crate::editor::code::CodeId::Expression(index));
                    if dialog.closed_at.is_some() {
                        view.layer.paint_last(ui, rect.min);
                    } else if let Some(expr) = editor
                        .inspector_state
                        .graphs
                        .expressions
                        .active
                        .get_mut(&index)
                    {
                        view.layer.draw(ui, rect, (), |ui, rect| {
                            expr.field.show(ui, rect, id, "Expression")
                        });
                    }
                });
        }
        return;
    }
    if let Some(page) = dialog.about {
        about::draw(dialog, page, ui, body, pointer);
        return;
    }
    if dialog.panel.is_some() {
        super::settings::draw(dialog, ui, body, pointer, appearance);
        return;
    }
    if dialog.form.is_some() {
        super::form::draw(dialog, ui, body, pointer);
        return;
    }
    if dialog.fonts.is_some() {
        super::fonts::draw(dialog, ui, body, pointer);
        return;
    }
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
    ui.window_handle(Rect::from_min_size(panel.min, vec2(panel.width(), 48.)));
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
        TextField::new(input).autofocus().show(
            ui,
            bounds,
            Action::Entry,
            &dialog.title,
            nori_ui::Role::TextInput,
        );
        y += 44.0;
    }
    let footer = panel.bottom() - 48.0;
    let capacity = ((footer - y).max(0.0) / 36.0) as usize;
    dialog.choice_limit = dialog.choices.len().saturating_sub(capacity);
    dialog.offset = dialog.offset.min(dialog.choice_limit);
    let offset = dialog.offset;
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
            .disabled(!choice.enabled);
        if let Some(callback) = choice.callback() {
            control = control.on_click(move || callback());
        }
        let bounds = Rect::from_xywh(x, y, inner, CONTROL_HEIGHT);
        if selected {
            ui.draw(
                control
                    .selected(true)
                    .leading(Icon::new("object-select-symbolic")),
                bounds,
            );
        } else {
            ui.draw(control, bounds);
        }
        y += 36.0;
    }
    ui.draw(
        Button::new(dialog.dismiss_label(), Action::Dismiss).style(ButtonStyle::TEXT),
        Rect::from_xywh(panel.right() - 114., footer, 94., CONTROL_HEIGHT),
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

pub(super) fn draw_picker(dialog: &mut Dialog, ui: &mut Ui<'_>, panel: Rect) {
    use ika::fonts::typography::HeadingLevel;
    use nori_ui::{Label, button::Radius};
    let header = Rect::from_min_size(panel.min, vec2(panel.width(), 48.));
    ui.window_handle(header);
    let session = dialog.picker.as_mut().unwrap();
    let field = dialog.input.as_mut().unwrap();
    let side = if panel.width() <= 430. { 12. } else { 24. };
    let left = panel.left() + side;
    let right = panel.right() - side;
    let start = Rect::from_center_size(
        vec2(panel.left() + 26., header.center().y),
        Vec2::splat(34.),
    );
    if session.sample.is_some() {
        ui.draw(nori_ui::Spinner(dialog.opened_at.elapsed()), start);
    } else {
        ui.draw(
            Button::new("Pick a color from the screen", Action::SampleScreen)
                .radius(Radius::Full)
                .child(Icon::new("color-select-symbolic")),
            start,
        );
    }
    let font = FontId::heading(HeadingLevel::H6);
    ui.draw(
        Label::new(&dialog.title).font(font),
        Rect::from_center_size(
            header.center(),
            vec2(
                font.width(&dialog.title).ceil().min(header.width() - 96.),
                34.,
            ),
        ),
    );
    ui.draw(
        Button::new("Cancel", Action::Dismiss)
            .radius(Radius::Full)
            .style(ButtonStyle::SURFACE)
            .child(Icon::new("window-close-symbolic")),
        Rect::from_center_size(
            vec2(panel.right() - 24., header.center().y),
            Vec2::splat(24.),
        ),
    );
    let layout = session.picker.layout(right - left);
    let height = layout.height;
    // In the side-by-side layout, actions fit below the palette. In a
    // short window they need a separate, fixed footer outside the scroller.
    let inline =
        layout.palette_offset.x > 0. && header.bottom() + 6. + height + 18. <= panel.bottom();
    let viewport = Rect::from_min_max(
        vec2(left, header.bottom() + 6.),
        vec2(right, panel.bottom() - if inline { 18. } else { 56. }),
    );
    let action_left = if inline {
        left + layout.palette_offset.x
    } else {
        left
    };
    dialog.settings_scroll_limit = (height - viewport.height()).max(0.);
    dialog.settings_scroll = dialog
        .settings_scroll
        .clamp(0., dialog.settings_scroll_limit);
    let area = Rect::from_min_size(
        viewport.min - vec2(0., dialog.settings_scroll),
        vec2(viewport.width(), height),
    );
    ui.with_clip(viewport, |ui| {
        session.picker.show(ui, area, Action::Picker, |ui, rect| {
            TextField::new(field).autofocus().show(
                ui,
                rect,
                Action::Entry,
                "Hexadecimal color",
                nori_ui::Role::TextInput,
            );
        });
    });
    dialog.settings_bar_transform = ui.surface_transform();
    dialog.settings_bar = settings::scroll_bar(
        ui,
        Rect::from_min_max(
            vec2(panel.left(), viewport.top()),
            vec2(panel.right(), viewport.bottom()),
        ),
        height,
        dialog.settings_scroll,
        &mut dialog.settings_slider,
    );
    let bottom = panel.bottom() - if inline { 35. } else { 28. };
    if session.reset {
        ui.draw(
            Button::new("Reset", Action::ResetColor).style(ButtonStyle::SURFACE),
            Rect::from_xywh(action_left, bottom - 17., 74., 34.),
        );
    }
    if !dialog.message.is_empty() {
        ui.draw(
            Label::new(&dialog.message).color(ui.colors().error),
            Rect::from_min_max(
                vec2(
                    action_left + if session.reset { 82. } else { 0. },
                    bottom - 17.,
                ),
                vec2(right - 42., bottom + 17.),
            ),
        );
    }
    ui.draw(
        Button::new("Confirm color", Action::Choice(0))
            .style(ButtonStyle::PRIMARY)
            .radius(Radius::Full)
            .disabled(!session.valid || session.sample.is_some())
            .child(Icon::new("object-select-symbolic")),
        Rect::from_center_size(vec2(right - 17., bottom), Vec2::splat(34.)),
    );
}
