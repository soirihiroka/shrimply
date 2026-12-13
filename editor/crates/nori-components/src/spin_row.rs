//! An editable numeric value and two independent step actions.
use crate::{
    Button, ButtonStyle, Component, EditableLabel, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{FontId, Rect, vec2},
    layout::{Item, row},
    text_entry::TextEntry,
};

pub struct SpinRow<'a, A> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub value: &'a str,
    pub draft: Option<&'a mut TextEntry>,
    pub edit: A,
    pub steps: [(A, &'a str, bool); 2],
    pub disabled: bool,
}

impl<A> SpinRow<'_, A> {
    pub fn preferred_height(title: &str, subtitle: &str, width: f32) -> f32 {
        let label = Self::slots(Rect::from_xywh(0., 0., width, 34.))[0];
        Label::new(title)
            .subtitle(subtitle)
            .row_height(label.width())
    }

    fn slots(bounds: Rect) -> [Rect; 4] {
        let content = crate::layout::row_content(bounds);
        row(
            content,
            10.,
            [
                Item::stretch(vec2(0., content.height())),
                Item::fixed(vec2(
                    crate::canvas::sp(76.).min(content.width() * 0.32),
                    34_f32.max(FontId::body().line_height()),
                )),
                Item::square(30.),
                Item::square(30.),
            ],
        )
    }
}

impl<A: Copy + Eq + std::hash::Hash, T: Theme> Component<A, T> for SpinRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, bounds: Rect) {
        let [label, value, minus, plus] = Self::slots(bounds);
        let amount = ui.edit_transition(self.edit, self.draft.as_ref().map(|_| self.edit));
        if amount < 1. {
            ui.row_surface(self.edit, self.title, bounds, self.disabled, 1. - amount);
        }
        if amount > 0. {
            ui.row_focus(bounds, ui.theme.entry_style(false), amount);
        }
        Label::new(self.title).subtitle(self.subtitle).paint_row(
            &ui.painter,
            label,
            ui.foreground(),
        );
        ui.with_activation_area(self.edit, bounds, |ui| {
            ui.draw(
                EditableLabel::new(self.value, self.edit)
                    .input_label(self.title)
                    .disabled(self.disabled)
                    .draft(self.draft, self.edit, self.title)
                    .inline_end(),
                value,
            )
        });
        for ((action, label, enabled), (slot, icon)) in self
            .steps
            .into_iter()
            .zip([(minus, "list-remove-symbolic"), (plus, "list-add-symbolic")])
        {
            ui.draw(
                Button::new(label, action)
                    .style(ButtonStyle::SURFACE)
                    .radius(Radius::Full)
                    .disabled(!enabled)
                    .child(Icon::new(icon)),
                slot,
            );
        }
    }
}
