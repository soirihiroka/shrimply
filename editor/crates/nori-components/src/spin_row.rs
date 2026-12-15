//! An editable numeric value and two independent step actions.
use crate::{
    Button, ButtonStyle, Component, EditableLabel, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{FontId, Rect, sp, vec2},
    layout::{Item, row, row_content},
    math::hbar,
    text_entry::TextEntry,
};
use nori_theme::StepperStyle;
use std::hash::Hash;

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
    pub fn preferred_height(theme: &impl Theme, title: &str, subtitle: &str, width: f32) -> f32 {
        let label = Self::slots(theme.stepper_style(), Rect::from_xywh(0., 0., width, 34.))[0];
        Label::new(title)
            .subtitle(subtitle)
            .row_height(label.width())
    }

    fn slots(style: StepperStyle, bounds: Rect) -> [Rect; 3] {
        let content = row_content(bounds);
        let (size, spacing) = match style {
            StepperStyle::Horizontal { diameter, spacing } => {
                (vec2(2. * diameter + spacing, diameter), spacing)
            }
            StepperStyle::Vertical { size, spacing, .. } => (size, spacing),
        };
        row(
            content,
            spacing,
            [
                Item::stretch(vec2(0., content.height())),
                Item::fixed(vec2(
                    sp(76.).min(content.width() * 0.32),
                    34_f32.max(FontId::body().line_height()),
                )),
                Item::fixed(size),
            ],
        )
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for SpinRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, bounds: Rect) {
        let style = ui.theme.stepper_style();
        let [label, value, stepper] = Self::slots(style, bounds);
        let visible = ui.is_visible_padded(bounds, 4.0);
        if visible {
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
        }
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
        let (slots, icons, surface, size) = match style {
            StepperStyle::Horizontal { diameter, spacing } => (
                row(stepper, spacing, [Item::square(diameter); 2]),
                ["list-remove-symbolic", "list-add-symbolic"],
                ButtonStyle::SURFACE,
                Icon::SIZE,
            ),
            StepperStyle::Vertical { arrow, .. } => {
                let half = stepper.height() * 0.5;
                let top = hbar(stepper, stepper.top(), half);
                if visible {
                    // One continuous housing. Increase is above decrease, while
                    // the two halves retain independent repeat and focus targets.
                    ui.painter.rect_bordered(
                        stepper,
                        6.,
                        ui.foreground().alpha_multiply(0.09),
                        ui.foreground().alpha_multiply(0.10),
                    );
                }
                (
                    [top.translated(vec2(0., half)), top],
                    ["pan-down-symbolic", "pan-up-symbolic"],
                    ButtonStyle::TEXT,
                    arrow,
                )
            }
        };
        for ((action, label, enabled), (slot, icon)) in
            self.steps.into_iter().zip(slots.into_iter().zip(icons))
        {
            ui.draw(
                Button::new(label, action)
                    .style(surface)
                    .radius(Radius::Full)
                    .disabled(self.disabled || !enabled)
                    .child(Icon::new(icon).size(size)),
                slot,
            );
        }
    }
}
