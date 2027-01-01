#[cfg(not(target_arch = "wasm32"))]
use super::code::copilot::Inline;
use super::code::{CodeField, CodeId};
use crate::{
    app::{Action, Property},
    view::Ui,
};
use ebi_editor::surface::Editor;
use nori_ui::{
    Button, Icon, Label, Role, TextField,
    canvas::{FontId, Rect},
    text_entry::TextEntry,
};
use shrimply_inspector::{
    InspectorController,
    expression_editor::{self, EDITOR_HEIGHT},
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ResultText {
    Diagnostic,
    Output,
}

pub(crate) struct Expanded {
    pub index: usize,
    pub property: Rc<Property>,
    pub layer: nori_ui::Layer<Action, ()>,
}

pub(crate) struct Expression {
    pub property: Rc<Property>,
    pub field: CodeField,
    output: TextEntry,
    diagnostic: TextEntry,
}

impl Expression {
    pub fn new(property: Rc<Property>) -> Self {
        let control = &property.control;
        let context = expression_editor::property_expression(control.kind);
        let mut editor = Editor::new(control.layered.expression_source.clone(), Vec::new());
        if let Some(context) = &context {
            editor = editor.with_interface(context.interface().clone());
        }
        #[cfg(not(target_arch = "wasm32"))]
        let inline = context.map(|context| Inline::new(Some(context)));
        Self {
            property,
            field: CodeField::new(
                editor,
                #[cfg(not(target_arch = "wasm32"))]
                inline,
            ),
            output: TextEntry::new(String::new()).read_only(),
            diagnostic: TextEntry::new(String::new()).read_only(),
        }
    }

    pub fn text(&self, part: ResultText) -> &TextEntry {
        match part {
            ResultText::Output => &self.output,
            ResultText::Diagnostic => &self.diagnostic,
        }
    }

    pub fn text_mut(&mut self, part: ResultText) -> &mut TextEntry {
        match part {
            ResultText::Output => &mut self.output,
            ResultText::Diagnostic => &mut self.diagnostic,
        }
    }

    fn results(&mut self, output: String, error: Option<String>) {
        for (entry, value) in [
            (&mut self.output, output),
            (&mut self.diagnostic, error.unwrap_or_default()),
        ] {
            if entry.text() != value {
                *entry = TextEntry::new(value).read_only();
            }
        }
    }

    pub fn refresh(&mut self, controller: &InspectorController) {
        let property = &self.property;
        match controller.control_expression_output(&property.target, &property.control) {
            Ok(result) => self.results(result.value, result.error),
            Err(error) => self.results(String::new(), Some(error)),
        }
    }

    pub fn edited(&mut self, controller: &InspectorController) {
        if self.field.widget.changed() {
            let source = self.field.widget.editor.source();
            let property = &self.property;
            if let Err(error) = controller.set_control_expression_source(
                &property.target,
                &property.control,
                source,
            ) {
                self.results(String::new(), Some(error));
            } else {
                self.refresh(controller);
            }
        }
    }

    pub fn focus(&mut self, focus: bool, controller: &InspectorController) -> bool {
        let changed = self.field.widget.focus(focus);
        if changed
            && !focus
            && let Err(error) = controller.finish_live_inspector_edit(&self.property.target)
        {
            controller.finish_live_edit();
            self.results(String::new(), Some(error));
        }
        changed
    }

    fn error(&self) -> Option<&str> {
        let text = self.diagnostic.text();
        (!text.is_empty()).then_some(text)
    }

    pub fn height(&self, width: f32) -> f32 {
        let error = self.error().map_or(0., |text| {
            FontId::supporting().wrapped_height(text, width).ceil() + 6.
        });
        EDITOR_HEIGHT as f32 + 6. + error + FontId::body().line_height()
    }

    pub fn draw(&mut self, ui: &mut Ui<'_>, index: usize, bounds: Rect) {
        let edit = Rect::from_xywh(
            bounds.left(),
            bounds.top(),
            bounds.width() - 40.,
            EDITOR_HEIGHT as f32,
        );
        ui.draw(self.field.component(CodeId::Expression(index)), edit);
        ui.draw(
            Button::new(
                &shrimply_i18n::text("Open larger editor"),
                Action::ExpandExpression(index),
            )
            .child(Icon::new("view-fullscreen-symbolic")),
            Rect::from_xywh(bounds.right() - 34., bounds.top(), 34., 34.),
        );
        let output = Rect::from_xywh(
            bounds.left(),
            bounds.bottom() - FontId::body().line_height(),
            bounds.width(),
            FontId::body().line_height(),
        );
        let error = self.error().is_some();
        if error {
            let diagnostic = Rect::from_xywh(
                bounds.left(),
                edit.bottom() + 6.,
                bounds.width(),
                output.top() - edit.bottom() - 12.,
            );
            TextField::new(&mut self.diagnostic)
                .font(FontId::supporting())
                .foreground(ui.theme.colors.error)
                .show(
                    ui,
                    diagnostic,
                    Action::ExpressionText(index, ResultText::Diagnostic),
                    "Expression error",
                    Role::TextInput,
                );
        }
        ui.draw(
            Label::new("Output").color(ui.theme.colors.window_fg.alpha_multiply(0.6)),
            output,
        );
        let x = output.left() + FontId::body().width("Output") + 6.;
        let width = FontId::body()
            .width(self.output.text())
            .ceil()
            .min((output.right() - x).max(0.));
        if width > 0. {
            let mut field = TextField::new(&mut self.output);
            if error {
                field = field.foreground(ui.theme.colors.error);
            }
            field.show(
                ui,
                Rect::from_xywh(output.right() - width, output.top(), width, output.height()),
                Action::ExpressionText(index, ResultText::Output),
                "Output",
                Role::TextInput,
            );
        }
    }
}
