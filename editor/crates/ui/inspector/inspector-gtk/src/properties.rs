use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};
use shrimply_components_gtk::{tr, ui::CategoryDialog};
use shrimply_editor_state::preferences::remote::{category_document, category_page};
use shrimply_inspector_core::{InspectorController, InspectorSection, InspectorTarget};
use shrimply_inspector_ffi::{InspectorCategory, InspectorListItem};
use shrimply_settings_ffi::category_search;

use crate::{
    InspectorContext, InspectorState, format_date, player_state, section::SectionView,
    selection_state,
};
use shrimply_inspector_ffi::InspectorHost;

pub(super) fn show(anchor: &gtk::Widget, source: &InspectorContext) {
    let context = InspectorContext {
        inspector_core: InspectorState::configure_inspector(
            InspectorController::new(
                source.project.clone(),
                source.player_state.clone(),
                selection_state::new(),
            ),
            source.preferences.clone(),
        ),
        ..source.with_listener_scope()
    };
    if !available(&context) {
        return;
    }
    let mut model = document(&context);
    let stack = gtk::Stack::builder().vhomogeneous(false).build();
    let views = Rc::new(RefCell::new(Vec::new()));
    for category in &model {
        let page = SectionView::new();
        let content = page.widget();
        content.set_margin_top(16);
        content.set_margin_bottom(16);
        content.set_margin_start(16);
        content.set_margin_end(16);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(content)
            .build();
        stack.add_named(&scroll, Some(category.key));
        views.borrow_mut().push(page);
    }
    reconcile(&mut views.borrow_mut(), &model, &context);
    let initial_navigation = navigation(&model, &context.list_target);
    let search = Rc::new(RefCell::new((initial_navigation.clone(), String::new())));
    let shell = CategoryDialog::new(
        &category_search(initial_navigation, ""),
        &stack,
        {
            let search = search.clone();
            move |query| {
                let mut search = search.borrow_mut();
                search.1 = query.to_owned();
                category_search(search.0.clone(), query)
            }
        },
        {
            let views = views.clone();
            move |page, result| {
                let view = &views.borrow()[page];
                if let Some(label) = result["label"].as_str()
                    && let Some(row) = find_row(view.widget().upcast_ref(), label)
                {
                    glib::idle_add_local_once(move || {
                        if let Some(viewport) = row
                            .ancestor(gtk::Viewport::static_type())
                            .and_downcast::<gtk::Viewport>()
                        {
                            viewport.scroll_to(&row, None);
                        }
                    });
                }
            }
        },
    );
    let update_search = shell.search_update();
    let dialog = shell.dialog;
    let weak = dialog.downgrade();
    let mut revision = player_state::snapshot(&context.player_state).revision;
    glib::timeout_add_local(shrimply_inspector_ffi::POLL_INTERVAL, move || {
        let Some(dialog) = weak.upgrade().filter(gtk::prelude::WidgetExt::is_mapped) else {
            return glib::ControlFlow::Break;
        };
        let next_revision = player_state::snapshot(&context.player_state).revision;
        if context.inspector_core.poll_metadata() || revision != next_revision {
            revision = next_revision;
            if !available(&context) {
                dialog.close();
                return glib::ControlFlow::Break;
            }
            model = document(&context);
            reconcile(&mut views.borrow_mut(), &model, &context);
            let mut search = search.borrow_mut();
            search.0 = navigation(&model, &context.list_target);
            update_search(&category_search(search.0.clone(), &search.1));
        }
        glib::ControlFlow::Continue
    });
    dialog.present(Some(anchor));
}

fn available(context: &InspectorContext) -> bool {
    let project = context.project.borrow();
    match &context.list_target {
        InspectorTarget::Item(item) => project.item(item).is_some(),
        InspectorTarget::Track(track) => project.track(track).is_some(),
        _ => false,
    }
}

fn document(context: &InspectorContext) -> Vec<InspectorCategory> {
    shrimply_inspector_ffi::properties(
        &context.inspector_core,
        context.list_target.clone(),
        format_date,
    )
}

fn section(category: &InspectorCategory) -> &InspectorSection {
    let [InspectorListItem::Flat(section)] = category.items.as_slice() else {
        unreachable!("properties categories contain flat sections");
    };
    section
}

fn reconcile(views: &mut [SectionView], model: &[InspectorCategory], context: &InspectorContext) {
    for (view, category) in views.iter_mut().zip(model) {
        view.reconcile(section(category), context);
    }
}

fn navigation(model: &[InspectorCategory], target: &InspectorTarget) -> Value {
    category_document(
        "Properties",
        model.iter().map(|category| {
            let icon = match (category.key, target) {
                ("track", InspectorTarget::Track(track)) => match track.kind() {
                    shrimply_project_document::project::ItemKind::Video => "video-x-generic-symbolic",
                    shrimply_project_document::project::ItemKind::Audio => "audio-x-generic-symbolic",
                    _ => "rich-text-symbolic",
                },
                _ => category.icon.symbolic_name(),
            };
            let controls = section(category)
                .controls
                .iter()
                .filter(|control| control.visible)
                .map(|control| {
                    json!({"label":tr!(&control.label),"display":control.value,"subtitle":control.subtitle})
                })
                .collect::<Vec<_>>();
            category_page(
                category.key,
                category.label,
                icon,
                "#336AC6",
                vec![json!({"controls":controls})],
            )
        }),
    )
}

fn find_row(widget: &gtk::Widget, label: &str) -> Option<gtk::Widget> {
    if widget
        .downcast_ref::<adw::PreferencesRow>()
        .is_some_and(|row| row.title() == label)
    {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(row) = find_row(&widget, label) {
            return Some(row);
        }
        child = widget.next_sibling();
    }
    None
}
