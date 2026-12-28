use super::{Action, FontId, Rect, Ui, vec2};
use crate::app::settings::form::Form;
use nori_ui::{Button, ButtonStyle, Icon, Paragraph, RowGroup, Spinner, TextField, Theme};
use panko::Vec2;

pub(super) struct Layout {
    feedback: Option<Paragraph>,
    count: usize,
    fields_height: f32,
    group: RowGroup,
    entry: f32,
    pub height: f32,
}

impl Layout {
    pub fn new(form: &Form, ui: &Ui<'_>, width: f32) -> Self {
        let count = form.fields.len();
        let group = RowGroup::form(&ui.theme);
        let minimum: f32 = if ui.theme.entry_style(false).filled_row.is_some() {
            56.
        } else {
            52.
        };
        let entry =
            minimum.max(FontId::body().line_height() + FontId::supporting().line_height() + 12.);
        let fields_height = group.extent(count, entry);
        let status_text = if !form.feedback.is_empty() {
            form.feedback.as_str()
        } else {
            form.discovery
                .as_ref()
                .map_or("", |nearby| nearby.message.as_str())
        };
        let feedback = (!status_text.is_empty()).then(|| {
            Paragraph::new(
                status_text,
                FontId::body(),
                width,
                nori_ui::canvas::sp(20.),
                false,
            )
        });
        Self {
            count,
            fields_height,
            group,
            entry,
            height: fields_height + feedback.as_ref().map_or(0., |p| p.extent() + 8.),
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
                let label = form.spec.fields[index].label.as_str();
                let label = if label.is_empty() { title } else { label };
                let action = Action::Field(index);
                if !form.pending {
                    focus(action, slot);
                }
                let mut field = TextField::new(&mut form.fields[index]);
                let accessory = form
                    .discovery
                    .as_ref()
                    .filter(|nearby| index == 0 && (nearby.pending || !nearby.servers.is_empty()));
                let side = 48_f32.min(slot.height());
                if index == 0 {
                    field = field.autofocus();
                }
                if accessory.is_some() {
                    field = field.trailing(side - ui.theme.entry_style(false).horizontal_padding);
                }
                field.show_row(ui, slot, action, label, form.pending);
                if let Some(nearby) = accessory {
                    let center = vec2(slot.right() - side * 0.5, slot.center().y);
                    if nearby.pending {
                        let indicator = Rect::from_center_size(center, Vec2::splat(16.));
                        ui.draw(Spinner::default(), indicator);
                    } else if !nearby.servers.is_empty() {
                        let trigger = Rect::from_center_size(center, Vec2::splat(side));
                        if !form.pending {
                            focus(Action::Nearby, trigger);
                        }
                        let label = shrimply_i18n::text("Suggested Servers");
                        ui.draw(
                            Button::new(&label, Action::Nearby)
                                .tooltip(&label)
                                .style(ButtonStyle::TEXT)
                                .disabled(form.pending)
                                .child(Icon::new("pan-down-symbolic")),
                            trigger,
                        );
                    }
                }
            },
        );
        let status = Rect::from_xywh(
            content.left(),
            card.bottom() + 8.,
            content.width(),
            (content.height() - self.fields_height - 8.).max(0.),
        );
        form.feedback_bounds = ui.surface_bounds(ui.hit_bounds(status));
        if let Some(feedback) = &self.feedback {
            feedback.draw(
                &ui.painter,
                status.min,
                ui.colors().foreground.alpha_multiply(0.65),
            );
        }
    }
}
