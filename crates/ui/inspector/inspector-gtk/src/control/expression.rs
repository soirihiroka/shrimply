use crate::{InspectorContext, player_state};
use adw::prelude::*;
use gtk::{glib, pango};
use shrimply_code_editor_ffi::Editor;
use shrimply_components_gtk::{
    tr,
    ui::{code_editor_surface, copilot},
};
use shrimply_inspector_core::{
    InspectorControl, InspectorTarget,
    expression_editor::{EDITOR_HEIGHT, completion_words, property_expression, syntax_diagnostic},
};
use std::{cell::RefCell, rc::Rc};

pub(super) fn section(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: &InspectorControl,
) -> gtk::Widget {
    let target = target.clone();
    let control = control.clone();
    let kind = control.kind;
    let controller = context.inspector_core.clone();
    let source = control.layered.expression_source.clone();
    let output = gtk::Label::builder()
        .hexpand(true)
        .xalign(1.0)
        .selectable(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let output_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let output_title = gtk::Label::new(Some(tr!("Output").as_ref()));
    output_title.add_css_class("dim-label");
    output_row.append(&output_title);
    output_row.append(&output);

    let diagnostic = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["error", "caption"])
        .build();
    set_diagnostic(&diagnostic, &source);

    let refresh: Rc<dyn Fn()> = Rc::new({
        let output = output.downgrade();
        let diagnostic = diagnostic.downgrade();
        let controller = controller.clone();
        let target = target.clone();
        let control = control.clone();
        move || {
            let Some(output) = output.upgrade().filter(|output| output.is_mapped()) else {
                return;
            };
            let (value, error) = match controller.control_expression_output(&target, &control) {
                Ok(result) => (result.value, result.error),
                Err(error) => (String::new(), Some(error)),
            };
            output.set_label(&value);
            output.set_tooltip_text(error.as_deref());
            if let Some(diagnostic) = diagnostic.upgrade() {
                show_diagnostic(&diagnostic, error.as_deref());
            }
            if error.is_some() {
                output.add_css_class("error");
            } else {
                output.remove_css_class("error");
            }
        }
    });

    let model = Rc::new(RefCell::new(Editor::new(
        source.clone(),
        completion_words(kind),
    )));
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let changed: Rc<dyn Fn(String)> = Rc::new({
        let diagnostic = diagnostic.downgrade();
        let refresh = refresh.clone();
        move |source| {
            if let Some(diagnostic) = diagnostic.upgrade() {
                set_diagnostic(&diagnostic, &source);
            }
            if let Err(error) = controller.set_control_expression_source(&target, &control, &source)
            {
                tracing::warn!(%error, "Could not edit inspector expression");
            }
            refresh();
        }
    });
    let commit: Rc<dyn Fn()> = Rc::new(shrimply_project_document::project::finish_coalesced_edit);
    let copilot = property_expression(kind).map(|expression| {
        let expression = Rc::new(expression);
        copilot::Context::new(
            {
                let expression = expression.clone();
                move |source| expression.reference(source)
            },
            move |source| expression.accepts(source),
        )
    });
    let has_copilot = copilot.is_some();
    let editor_view = move || {
        code_editor_surface(
            model.clone(),
            changed.clone(),
            commit.clone(),
            EDITOR_HEIGHT,
            copilot.clone(),
        )
    };
    let view = editor_view();
    let expand = gtk::Button::builder()
        .icon_name("view-fullscreen-symbolic")
        .tooltip_text(tr!("Open larger editor").as_ref())
        .valign(gtk::Align::Start)
        .css_classes(["flat"])
        .build();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&view);
    row.append(&expand);
    root.append(&row);
    root.append(&diagnostic);
    if has_copilot {
        output_row.append(&copilot::button());
    }
    root.append(&output_row);

    expand.connect_clicked(glib::clone!(
        #[weak]
        view,
        move |button| {
            let dialog = adw::Dialog::builder()
                .title(tr!("Expression").as_ref())
                .content_width(720)
                .content_height(460)
                .build();
            let toolbar = adw::ToolbarView::new();
            let header = adw::HeaderBar::new();
            if has_copilot {
                header.pack_start(&copilot::button());
            }
            toolbar.add_top_bar(&header);
            let expanded = editor_view();
            toolbar.set_content(Some(&expanded));
            dialog.set_child(Some(&toolbar));
            dialog.connect_closed(glib::clone!(
                #[weak]
                view,
                move |_| view.queue_render()
            ));
            dialog.present(Some(button));
            expanded.grab_focus();
        }
    ));
    output.connect_map({
        let refresh = refresh.clone();
        move |_| refresh()
    });
    let alive = Rc::downgrade(&context.listener_scope);
    player_state::connect_while_alive_named(
        &context.player_state,
        "native expression output",
        move || alive.upgrade().is_some(),
        move |_| refresh(),
    );
    root.upcast()
}

fn set_diagnostic(label: &gtk::Label, source: &str) {
    let message = syntax_diagnostic(source).map(|diagnostic| diagnostic.message);
    show_diagnostic(label, message.as_deref());
}

fn show_diagnostic(label: &gtk::Label, message: Option<&str>) {
    label.set_visible(message.is_some());
    label.set_label(message.unwrap_or_default());
}
