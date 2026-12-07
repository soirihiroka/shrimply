use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;
use shrimply_components_core::performance;

pub fn live_performance() -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    header.append(
        &gtk::Label::builder()
            .label(crate::tr!("Live Performance").as_ref())
            .hexpand(true)
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );
    let clear = gtk::Button::builder()
        .icon_name("edit-clear-symbolic")
        .tooltip_text(crate::tr!("Clear").as_ref())
        .css_classes(["flat"])
        .build();
    let copy = gtk::Button::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text(crate::tr!("Copy JSON").as_ref())
        .css_classes(["flat"])
        .build();
    header.append(&clear);
    header.append(&copy);
    root.append(&header);
    let rows = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    root.append(&rows);
    let state = Rc::new(RefCell::new((
        performance::PerformanceRows::default(),
        None::<glib::SourceId>,
    )));
    root.connect_map({
        let rows = rows.downgrade();
        let state = state.clone();
        move |_| {
            let mut current = state.borrow_mut();
            if let Some(rows) = rows.upgrade() {
                refresh(&rows, &mut current.0);
            }
            let rows = rows.clone();
            let state = Rc::downgrade(&state);
            current.1 = Some(glib::timeout_add_local(
                performance::REFRESH_INTERVAL,
                move || {
                    let (Some(rows), Some(state)) = (rows.upgrade(), state.upgrade()) else {
                        return glib::ControlFlow::Break;
                    };
                    refresh(&rows, &mut state.borrow_mut().0);
                    glib::ControlFlow::Continue
                },
            ));
        }
    });
    root.connect_unmap({
        let state = state.clone();
        move |_| {
            if let Some(timer) = state.borrow_mut().1.take() {
                timer.remove();
            }
        }
    });
    clear.connect_clicked(move |_| {
        performance::clear();
        refresh(&rows, &mut state.borrow_mut().0);
    });
    copy.connect_clicked(|button| {
        button
            .display()
            .clipboard()
            .set_text(&performance::report_json())
    });
    root.upcast()
}

fn refresh(rows: &gtk::ListBox, state: &mut performance::PerformanceRows) {
    if !state.refresh() {
        return;
    }
    rows.remove_all();
    for entry in state.rows() {
        rows.append(
            &adw::ActionRow::builder()
                .title(entry.title.as_str())
                .subtitle(entry.subtitle.as_str())
                .build(),
        );
    }
}
