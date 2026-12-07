use super::InspectorContext;
use adw::prelude::*;
use shrimply_components_gtk::{tr, ui::SingleLineTextInput};
use std::rc::Rc;

type Completion = Rc<dyn Fn(Result<(), String>)>;

pub(super) fn attach(row: &gtk::Widget, path: String, context: &InspectorContext) {
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    let controller = context.inspector_core.clone();
    let refresh = context.refresh.clone();
    let visible = context.media_properties.clone();
    let error_anchor = context.category_bar.downgrade();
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
        if let Some(previous) = visible.upgrade() {
            previous.popdown();
        }
        visible.set(Some(&panel));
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
        let complete: Completion = Rc::new({
            let panel = panel.downgrade();
            let refresh = refresh.clone();
            let error = error.downgrade();
            let error_anchor = error_anchor.clone();
            move |result| match result {
                Ok(()) => {
                    if let Some(panel) = panel.upgrade() {
                        panel.popdown();
                    }
                    refresh();
                }
                Err(message) => {
                    if panel.upgrade().is_some_and(|panel| panel.is_visible())
                        && let Some(error) = error.upgrade()
                    {
                        error.set_text(&message);
                        error.set_visible(true);
                    } else if let Some(anchor) = error_anchor.upgrade() {
                        shrimply_components_gtk::toast::show_confirmation_text_for_widget(
                            &anchor, &message,
                        );
                    }
                }
            }
        });
        let token = Rc::new(properties.rename_token);
        content.append(&replacement(
            properties.replacement_files,
            &panel,
            controller.clone(),
            token.clone(),
            complete.clone(),
        ));
        content.append(&error);
        if !properties.fields.is_empty() {
            let group = adw::PreferencesGroup::new();
            for (label, value) in properties.fields {
                group.add(&super::super::info::property_row(label, &value));
            }
            content.append(&group);
        }

        let rename = Rc::new({
            let controller = controller.clone();
            move |entry: &gtk::Entry| {
                complete(controller.rename_media_file(&token, &entry.text()));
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

fn replacement(
    choices: Option<Vec<String>>,
    panel: &gtk::Popover,
    controller: shrimply_inspector_core::InspectorController,
    token: Rc<String>,
    complete: Completion,
) -> gtk::Widget {
    const LABEL: &str = "Replace source";
    let Some(choices) = choices else {
        let button = gtk::Button::with_label(tr!(LABEL).as_ref());
        let panel = panel.downgrade();
        button.connect_clicked(move |button| {
            let Some(panel) = panel.upgrade() else { return };
            let dialog = gtk::FileDialog::builder()
                .title(tr!(LABEL).as_ref())
                .build();
            let Some(anchor) = panel.parent() else { return };
            let anchor = anchor.downgrade();
            let parent = button.root().and_downcast::<gtk::Window>();
            panel.popdown();
            let controller = controller.clone();
            let token = token.clone();
            let complete = complete.clone();
            shrimply_components_gtk::file_picker::open(
                LABEL,
                &dialog,
                parent.as_ref(),
                move |result| {
                    let outcome = match result {
                        Ok(file) => Some(
                            file.path()
                                .ok_or_else(|| tr!("Choose a local file").into_owned())
                                .and_then(|path| {
                                    controller.replace_media_file_from(&token, move || Ok(path))
                                }),
                        ),
                        Err(error)
                            if error.matches(gtk::DialogError::Dismissed)
                                || error.matches(gtk::DialogError::Cancelled) =>
                        {
                            None
                        }
                        Err(error) => Some(Err(error.to_string())),
                    };
                    if !matches!(&outcome, Some(Ok(())))
                        && let Some(anchor) =
                            anchor.upgrade().filter(|anchor| anchor.root().is_some())
                    {
                        if panel.parent().is_none() {
                            panel.set_parent(&anchor);
                        }
                        panel.popup();
                    }
                    if let Some(outcome) = outcome {
                        complete(outcome);
                    }
                },
            );
        });
        return button.upcast();
    };
    if choices.is_empty() {
        return super::super::info::property_row(
            LABEL,
            tr!("No compatible project files").as_ref(),
        )
        .upcast();
    }
    let menu = gtk::gio::Menu::new();
    for choice in choices {
        let item = gtk::gio::MenuItem::new(Some(&choice), None);
        item.set_action_and_target_value(Some("media-source.replace"), Some(&choice.to_variant()));
        menu.append_item(&item);
    }
    let action = gtk::gio::SimpleAction::new("replace", Some(gtk::glib::VariantTy::STRING));
    action.connect_activate(move |_, value| {
        if let Some(path) = value.and_then(gtk::glib::Variant::str) {
            complete(controller.replace_media_file_with_blob(&token, path));
        }
    });
    let actions = gtk::gio::SimpleActionGroup::new();
    actions.add_action(&action);
    let button = gtk::MenuButton::builder()
        .label(tr!(LABEL).as_ref())
        .menu_model(&menu)
        .build();
    button.insert_action_group("media-source", Some(&actions));
    button.upcast()
}
