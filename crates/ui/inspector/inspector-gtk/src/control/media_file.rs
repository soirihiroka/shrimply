use super::InspectorContext;
use adw::prelude::*;
use shrimply_components_gtk::{tr, ui::SingleLineTextInput};
use std::rc::Rc;

pub(super) fn attach(row: &gtk::Widget, path: String, context: &InspectorContext) {
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    let controller = context.inspector_core.clone();
    let refresh = context.refresh.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        let Some(row) = gesture.widget() else { return };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let properties = match controller.media_file_properties(&path) {
            Ok(properties) => properties,
            Err(error) => {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(&row, &error);
                return;
            }
        };
        let panel = gtk::Popover::new();
        panel.set_position(gtk::PositionType::Bottom);
        panel.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        panel.set_parent(&row);
        shrimply_components_gtk::ui::unparent_on_close(&panel);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let entry = SingleLineTextInput::builder(&properties.path).build();
        entry.set_placeholder_text(Some(tr!("File path").as_ref()));
        entry.set_width_chars(28);
        let save = gtk::Button::with_label(tr!("Rename").as_ref());
        controls.append(&entry);
        controls.append(&save);
        content.append(&controls);

        let error = gtk::Label::builder()
            .visible(false)
            .wrap(true)
            .xalign(0.0)
            .css_classes(["error"])
            .build();
        content.append(&error);
        if !properties.fields.is_empty() {
            let group = adw::PreferencesGroup::new();
            for (label, value) in properties.fields {
                group.add(&super::super::info::property_row(label, &value));
            }
            content.append(&group);
        }

        let rename = Rc::new({
            let panel = panel.downgrade();
            let controller = controller.clone();
            let refresh = refresh.clone();
            move |entry: &gtk::Entry| match controller
                .rename_media_file(&properties.rename_token, &entry.text())
            {
                Ok(()) => {
                    if let Some(panel) = panel.upgrade() {
                        panel.popdown();
                    }
                    refresh();
                }
                Err(message) => {
                    error.set_text(&message);
                    error.set_visible(true);
                }
            }
        });
        entry.connect_activate({
            let rename = rename.clone();
            move |entry| rename(entry)
        });
        let input = entry.downgrade();
        save.connect_clicked(move |_| {
            if let Some(entry) = input.upgrade() {
                rename(&entry);
            }
        });

        panel.set_child(Some(&content));
        panel.popup();
        entry.grab_focus();
        entry.select_region(
            properties.path[..properties.selection.start]
                .chars()
                .count() as i32,
            properties.path[..properties.selection.end].chars().count() as i32,
        );
    });
    row.add_controller(click);
}
