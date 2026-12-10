use super::InspectorContext;
use adw::prelude::*;
use shrimply_components_gtk::{tr, ui::SingleLineTextInput};
use shrimply_inspector_core::{
    InspectorController, MediaFileProperties, MediaFileSync, MediaSyncAction,
};
use shrimply_inspector_ffi::MediaFileAction;
use std::rc::Rc;

#[derive(Clone)]
struct FileMenu {
    controller: InspectorController,
    refresh: Rc<dyn Fn()>,
    visible: Rc<gtk::glib::WeakRef<gtk::Popover>>,
    error_anchor: gtk::glib::WeakRef<gtk::Box>,
}

pub(super) fn attach(row: &gtk::Widget, path: String, context: &InspectorContext) {
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    let context = FileMenu {
        controller: context.inspector_core.clone(),
        refresh: context.refresh.clone(),
        visible: context.media_properties.clone(),
        error_anchor: context.category_bar.downgrade(),
    };
    click.connect_pressed(move |gesture, _, x, y| {
        let Some(row) = gesture.widget() else { return };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let point = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        let path = path.clone();
        let properties = match context.controller.media_file_properties(&path) {
            Ok(properties) => properties,
            Err(error) => {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(&row, &error);
                return;
            }
        };
        let actions = MediaFileAction::for_file(&properties)
            .into_iter()
            .map(|action| (tr!(action.label()).into_owned(), action));
        menu(&row, point, &context, actions, {
            let context = context.clone();
            move |row, action| activate(row, point, &context, &path, *action)
        });
    });
    row.add_controller(click);
}

fn activate(
    row: &gtk::Widget,
    point: gtk::gdk::Rectangle,
    context: &FileMenu,
    path: &str,
    action: MediaFileAction,
) {
    let properties = match context.controller.media_file_properties(path) {
        Ok(properties) => properties,
        Err(error) => {
            shrimply_components_gtk::toast::show_confirmation_text_for_widget(row, &error);
            return;
        }
    };
    match action {
        MediaFileAction::Rename => rename(row, point, context, properties),
        MediaFileAction::Properties => {
            let panel = gtk::Popover::new();
            let group = adw::PreferencesGroup::new();
            group.add(&super::super::info::property_row(
                "File path",
                &properties.path,
            ));
            for (label, value) in properties.fields {
                group.add(&super::super::info::property_row(label, &value));
            }
            panel.set_child(Some(&group));
            popup(&panel, row, point, context);
        }
        MediaFileAction::ReplaceSource => replace_source(row, point, context, properties),
        MediaFileAction::Sync(action) => {
            if let Some(sync) = properties.sync {
                sync_source(row, context, sync, action);
            }
        }
    }
}

fn sync_source(
    row: &gtk::Widget,
    context: &FileMenu,
    sync: MediaFileSync,
    action: MediaSyncAction,
) {
    use MediaSyncAction::*;
    let refresh = context.refresh.clone();
    let anchor = context.error_anchor.clone();
    let finish = move |result: Result<(), String>| match result {
        Ok(()) => refresh(),
        Err(error) => {
            if let Some(anchor) = anchor.upgrade() {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(&anchor, &error);
            }
        }
    };
    match action {
        Show => {
            if let Some(binding) = sync.binding {
                finish(shrimply_components_gtk::desktop_open::show_path_in_folder(
                    row,
                    binding.path,
                ));
            }
        }
        Stop | KeepLocal | UseServer => finish(sync.update(action)),
        Enable | ChangeLocation | Locate => {
            let title = action.label();
            let dialog = gtk::FileDialog::builder()
                .title(tr!(title).as_ref())
                .build();
            dialog.set_initial_name(Some(&sync.name.to_string_lossy()));
            let window = row.root().and_downcast::<gtk::Window>();
            let selected = move |result: Result<gtk::gio::File, gtk::glib::Error>| match result {
                Ok(file) => finish(
                    file.path()
                        .ok_or_else(|| tr!("Choose a local file").into_owned())
                        .and_then(|path| sync.select_location(&path)),
                ),
                Err(error)
                    if error.matches(gtk::DialogError::Dismissed)
                        || error.matches(gtk::DialogError::Cancelled) => {}
                Err(error) => finish(Err(error.to_string())),
            };
            if matches!(action, Locate) {
                shrimply_components_gtk::file_picker::open(
                    title,
                    &dialog,
                    window.as_ref(),
                    selected,
                );
            } else {
                shrimply_components_gtk::file_picker::save(
                    title,
                    &dialog,
                    window.as_ref(),
                    selected,
                );
            }
        }
    }
}

fn popup(
    panel: &impl IsA<gtk::Popover>,
    row: &gtk::Widget,
    point: gtk::gdk::Rectangle,
    context: &FileMenu,
) {
    let panel = panel.upcast_ref::<gtk::Popover>();
    if let Some(previous) = context.visible.upgrade() {
        previous.popdown();
    }
    context.visible.set(Some(panel));
    panel.set_position(gtk::PositionType::Bottom);
    panel.set_pointing_to(Some(&point));
    panel.set_parent(row);
    shrimply_components_gtk::ui::unparent_on_close(panel);
    panel.popup();
}

fn menu<T: 'static>(
    row: &gtk::Widget,
    point: gtk::gdk::Rectangle,
    context: &FileMenu,
    items: impl IntoIterator<Item = (String, T)>,
    activate: impl Fn(&gtk::Widget, &T) + 'static,
) {
    let model = gtk::gio::Menu::new();
    let actions = gtk::gio::SimpleActionGroup::new();
    let activate = Rc::new(activate);
    for (index, (label, item)) in items.into_iter().enumerate() {
        let name = format!("item-{index}");
        model.append(Some(&label), Some(&format!("media-file.{name}")));
        let action = gtk::gio::SimpleAction::new(&name, None);
        let row = row.downgrade();
        let activate = activate.clone();
        action.connect_activate(move |_, _| {
            if let Some(row) = row.upgrade().filter(|row| row.root().is_some()) {
                activate(&row, &item);
            }
        });
        actions.add_action(&action);
    }
    let panel = gtk::PopoverMenu::from_model(Some(&model));
    panel.insert_action_group("media-file", Some(&actions));
    panel.set_has_arrow(false);
    panel.set_halign(gtk::Align::Start);
    popup(&panel, row, point, context);
}

fn rename(
    row: &gtk::Widget,
    point: gtk::gdk::Rectangle,
    context: &FileMenu,
    properties: MediaFileProperties,
) {
    let panel = gtk::Popover::new();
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
    let commit = Rc::new({
        let panel = panel.downgrade();
        let controller = context.controller.clone();
        let refresh = context.refresh.clone();
        let token = properties.rename_token;
        move |entry: &gtk::Entry| match controller.rename_media_file(&token, &entry.text()) {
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
        let commit = commit.clone();
        move |entry| commit(entry)
    });
    let input = entry.downgrade();
    save.connect_clicked(move |_| {
        if let Some(entry) = input.upgrade() {
            commit(&entry);
        }
    });
    panel.set_child(Some(&content));
    popup(&panel, row, point, context);
    entry.grab_focus();
    entry.select_region(
        properties.path[..properties.selection.start]
            .chars()
            .count() as i32,
        properties.path[..properties.selection.end].chars().count() as i32,
    );
}

fn replace_source(
    row: &gtk::Widget,
    point: gtk::gdk::Rectangle,
    context: &FileMenu,
    properties: MediaFileProperties,
) {
    let controller = context.controller.clone();
    let refresh = context.refresh.clone();
    let anchor = context.error_anchor.clone();
    let finish = move |result: Result<(), String>| match result {
        Ok(()) => refresh(),
        Err(error) => {
            if let Some(anchor) = anchor.upgrade() {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(&anchor, &error);
            }
        }
    };
    let token = properties.rename_token;
    if let Some(choices) = properties.replacement_files {
        if choices.is_empty() {
            finish(Err(tr!("No compatible project files").into_owned()));
        } else {
            menu(
                row,
                point,
                context,
                choices.into_iter().map(|path| (path.clone(), path)),
                move |_, path| finish(controller.replace_media_file_with_blob(&token, path)),
            );
        }
        return;
    }
    let title = "Replace Source";
    let dialog = gtk::FileDialog::builder()
        .title(tr!(title).as_ref())
        .build();
    shrimply_components_gtk::file_picker::open(
        title,
        &dialog,
        row.root().and_downcast::<gtk::Window>().as_ref(),
        move |result| match result {
            Ok(file) => finish(
                file.path()
                    .ok_or_else(|| tr!("Choose a local file").into_owned())
                    .and_then(|path| controller.replace_media_file_from(&token, move || Ok(path))),
            ),
            Err(error)
                if error.matches(gtk::DialogError::Dismissed)
                    || error.matches(gtk::DialogError::Cancelled) => {}
            Err(error) => finish(Err(error.to_string())),
        },
    );
}
