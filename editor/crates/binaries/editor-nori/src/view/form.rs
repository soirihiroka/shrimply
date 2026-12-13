use super::{Action, FontId, Rect, Ui, vec2};
use crate::app::settings::{form::Form, model};
use nori_ui::{ComboRow, Paragraph, RowGroup, TextField, Theme};

pub(super) struct Layout {
    feedback: Paragraph,
    count: usize,
    fields_height: f32,
    group: RowGroup,
    entry: f32,
    pub height: f32,
}

impl Layout {
    pub fn new(form: &Form, ui: &Ui<'_>, width: f32) -> Self {
        let count = form.fields.len() + usize::from(form.discovery.is_object());
        let group = RowGroup::form(&ui.theme);
        let minimum: f32 = if ui.theme.entry_style(false).filled_row.is_some() {
            56.
        } else {
            52.
        };
        let entry =
            minimum.max(FontId::body().line_height() + FontId::supporting().line_height() + 12.);
        let fields_height = group.extent(count, entry);
        let feedback = Paragraph::new(
            &form.feedback,
            FontId::body(),
            width,
            nori_ui::canvas::sp(20.),
            false,
        );
        Self {
            count,
            fields_height,
            group,
            entry,
            height: fields_height
                + if form.feedback.is_empty() {
                    0.
                } else {
                    feedback.extent() + 8.
                },
            feedback,
        }
    }

    pub fn draw(
        &self,
        form: &mut Form,
        ui: &mut Ui<'_>,
        content: Rect,
        title: &str,
        focus: &mut impl FnMut(Action, Rect),
    ) {
        let mut rows = ui.scratch.vec();
        rows.extend(0..self.count);
        let card = Rect::from_min_size(content.min, vec2(content.width(), self.fields_height));
        self.group.show(
            ui,
            card,
            &rows,
            |_| self.entry,
            |ui, &index, slot| {
                let discovery = form.discovery.is_object();
                if discovery && index == 0 {
                    let nearby = &form.discovery;
                    let devices = model::items(&nearby["servers"]);
                    let selected = form
                        .selected_server()
                        .map_or("", |i| model::text(&devices[i], "label"));
                    let disabled = devices.is_empty() || form.pending;
                    if !disabled {
                        focus(Action::Nearby, slot);
                    }
                    ui.draw(
                        ComboRow::new("Nearby Servers", selected, Action::Nearby)
                            .subtitle(model::text(nearby, "message"))
                            .disabled(disabled),
                        slot,
                    );
                    return;
                }
                let index = index - usize::from(discovery);
                let label = model::text(&form.model["fields"][index], "label");
                let label = if label.is_empty() { title } else { label };
                let action = Action::Field(index);
                if !form.pending {
                    focus(action, slot);
                }
                let mut field = TextField::new(&mut form.fields[index]);
                if index == 0 {
                    field = field.autofocus();
                }
                field.show_row(ui, slot, action, label, form.pending);
            },
        );
        let status = Rect::from_xywh(
            content.left(),
            card.bottom() + 8.,
            content.width(),
            (content.height() - self.fields_height - 8.).max(0.),
        );
        form.feedback_bounds = ui.surface_bounds(ui.hit_bounds(status));
        self.feedback.draw(
            &ui.painter,
            status.min,
            ui.colors().foreground.alpha_multiply(0.65),
        );
    }
}
