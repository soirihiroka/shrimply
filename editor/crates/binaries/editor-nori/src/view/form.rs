use super::{Action, Button, ButtonStyle, Rect, Ui, vec2};
use crate::app::{Dialog, settings::model};
use nori_ui::{
    ComboRow, Label, Modal, Pointer, Role, TextField,
    layout::{Item, row},
};

pub(super) fn draw(dialog: &mut Dialog, ui: &mut Ui<'_>, body: Rect, pointer: Pointer) {
    let form = dialog.form.as_mut().expect("form");
    let discovery = form.discovery.is_object();
    let count = form.fields.len() + usize::from(discovery);
    Modal::new(vec2(460., 144. + 52. * count as f32))
        .margin(12.)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .show(ui, body, pointer, |ui, bounds| {
            dialog.modal_bounds = Some(ui.surface_bounds(bounds));
            let content = bounds.outset(vec2(-18., 0.));
            let header = Rect::from_min_size(content.min, vec2(content.width(), 48.));
            ui.window_handle(header);
            ui.label(header, &dialog.title, 18.);
            let available = (content.height() - 134.).max(0.);
            let height = (available / count as f32).clamp(32., 52.);
            let mut y = header.bottom();
            let slot = |y| Rect::from_xywh(content.left(), y, content.width(), height);
            if discovery {
                let nearby = &form.discovery;
                let devices = model::items(&nearby["servers"]);
                let selected = form
                    .selected_server()
                    .map_or("", |i| model::text(&devices[i], "label"));
                ui.draw(
                    ComboRow::new("Nearby Servers", selected, Action::Nearby)
                        .subtitle(model::text(nearby, "message"))
                        .disabled(devices.is_empty() || form.pending),
                    slot(y),
                );
                y += height;
            }
            for index in 0..form.fields.len() {
                let label = model::text(&form.model["fields"][index], "label");
                let label = if label.is_empty() {
                    &dialog.title
                } else {
                    label
                };
                let [name, bounds] = row(
                    slot(y),
                    6.,
                    [
                        Item::fixed(vec2((content.width() * 0.34).min(136.), height)),
                        Item::stretch(vec2(0., height.min(36.))),
                    ],
                );
                ui.draw(Label::new(label), name);
                let entry = &mut form.fields[index];
                let role = if entry.is_password() {
                    Role::PasswordInput
                } else {
                    Role::TextInput
                };
                let mut field = TextField::new(entry);
                if index == 0 {
                    field = field.autofocus();
                }
                if form.pending {
                    ui.draw(field, bounds)
                } else {
                    field.show(ui, bounds, Action::Field(index), label, role);
                }
                y += height;
            }
            let footer =
                Rect::from_xywh(content.left(), content.bottom() - 48., content.width(), 34.);
            let status = Rect::from_xywh(
                content.left(),
                y,
                content.width(),
                (footer.top() - y).max(0.),
            );
            form.feedback_bounds = ui.surface_bounds(status);
            if !form.feedback.is_empty() {
                ui.draw(Label::new(&form.feedback), status);
            }
            let [cancel, submit] = row(
                footer,
                10.,
                [Item::stretch(footer.size()), Item::stretch(footer.size())],
            );
            ui.draw(
                Button::new(model::text(&form.model, "cancel_label"), Action::Dismiss)
                    .style(ButtonStyle::SURFACE)
                    .disabled(form.pending),
                cancel,
            );
            ui.draw(
                Button::new(
                    model::text(&form.model, "confirm_label"),
                    Action::SubmitForm,
                )
                .style(ButtonStyle::PRIMARY)
                .disabled(!form.can_submit()),
                submit,
            );
        });
}
