use adw::prelude::*;
use gtk::{glib, pango};
use shrimply_components_gtk::tr;
use shrimply_components_gtk::ui::code_editor_surface;
use shrimply_components_skia::code_editor::Editor;
use std::{cell::RefCell, rc::Rc};

pub(crate) use shrimply_inspector_core::expression_editor::ExpressionValue;
use shrimply_inspector_core::expression_editor::{
    EDITOR_HEIGHT, completion_words, syntax_diagnostic,
};

pub(crate) fn editor(
    source: Option<String>,
    value: ExpressionValue,
    update: impl Fn(String) + 'static,
) -> gtk::Widget {
    let source = source.unwrap_or_default();
    let model = Rc::new(RefCell::new(Editor::new(
        source.clone(),
        completion_words(value)
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )));
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let diagnostic = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["error", "caption"])
        .build();
    set_diagnostic(&diagnostic, &source);
    let changed: Rc<dyn Fn(String)> = Rc::new({
        let diagnostic = diagnostic.downgrade();
        move |source| {
            if let Some(diagnostic) = diagnostic.upgrade() {
                set_diagnostic(&diagnostic, &source);
            }
            update(source);
        }
    });
    let commit: Rc<dyn Fn()> = Rc::new(shrimply_project_document::project::finish_coalesced_edit);
    let view = code_editor_surface(
        model.clone(),
        changed.clone(),
        commit.clone(),
        EDITOR_HEIGHT,
    );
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
            toolbar.add_top_bar(&adw::HeaderBar::new());
            let expanded = code_editor_surface(
                model.clone(),
                changed.clone(),
                commit.clone(),
                EDITOR_HEIGHT,
            );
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
    root.upcast()
}

fn set_diagnostic(label: &gtk::Label, source: &str) {
    let message = syntax_diagnostic(source).map(|diagnostic| diagnostic.message);
    label.set_visible(message.is_some());
    label.set_label(message.as_deref().unwrap_or_default());
}
