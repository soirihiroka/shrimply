use gtk::prelude::*;
use shrimply_components_skia::code_editor::Editor;
use std::{cell::RefCell, rc::Rc};

pub struct ExpressionEditor {
    root: gtk::Box,
    output: gtk::Label,
}

impl ExpressionEditor {
    pub fn new(value: &str, output: &str, edited: impl Fn(String) -> String + 'static) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let output = super::read_only_field(output);
        let model = Rc::new(RefCell::new(Editor::new(value.into(), Vec::new())));
        root.append(&super::code_editor_surface(
            model,
            Rc::new({
                let output = output.clone();
                move |value| output.set_label(&edited(value))
            }),
            Rc::new(|| {}),
            180,
        ));
        root.append(&output);
        Self { root, output }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    pub fn set_output(&self, value: &str) {
        self.output.set_label(value);
    }
}
