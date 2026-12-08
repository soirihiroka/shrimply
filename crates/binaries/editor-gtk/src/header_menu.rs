use crate::{export, player_state, project};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use shrimply_components_gtk::tr;
use shrimply_components_gtk::ui::{
    EXPRESSION_FORMAT_ACTION, I18nMenuExt, activate_code_editor_history,
};
use shrimply_cross_ui_core::editor::{
    EditorSession,
    project_menu::{self, Action, Entry},
};
use shrimply_inspector_gtk::EBI_SOURCE_SAVE_ACTION;
use std::rc::Rc;

pub(crate) fn add(
    header_bar: &adw::HeaderBar,
    window: &adw::ApplicationWindow,
    toasts: &adw::ToastOverlay,
    session: Rc<EditorSession>,
) {
    let menu = gio::Menu::new();
    let sections = project_menu::sections(|action| host_action(action).is_some());
    let mut history = Vec::new();
    for section in sections {
        let group = gio::Menu::new();
        append_entries(&group, &section, &mut |action| {
            let command = add_action(window, action.id(), {
                let window = window.clone();
                let toasts = toasts.clone();
                let session = session.clone();
                move || match session.activate_project_menu(action) {
                    Ok(Some(action)) => host_action(action).expect("advertised window callback")(
                        &window, &toasts, &session,
                    ),
                    Ok(None) => {}
                    Err(error) => show_error_dialog(&window, action.label(), &error),
                }
            });
            if action.history().is_some() {
                command.set_enabled(action.enabled(project::can_undo(), project::can_redo()));
                history.push((action, command.downgrade()));
            }
        });
        menu.append_section(None, &group);
    }
    player_state::connect_named(
        &session.player_state,
        "project menu history",
        move |event| {
            if matches!(event, player_state::PlayerEvent::Project(_)) {
                let (can_undo, can_redo) = (project::can_undo(), project::can_redo());
                for (action, command) in &history {
                    if let Some(command) = command.upgrade() {
                        command.set_enabled(action.enabled(can_undo, can_redo));
                    }
                }
            }
        },
    );

    if let Some(app) = window.application() {
        for (action, accelerators) in [
            (Action::NewProject, &["<Primary>n"][..]),
            (Action::OpenProject, &["<Primary>o"][..]),
            (Action::Save, &["<Primary>s"][..]),
            (Action::SaveAs, &["<Primary><Shift>s"][..]),
            (Action::Undo, &["<Primary>z"][..]),
            (Action::Redo, &["<Primary><Shift>z", "<Primary>y"][..]),
            (Action::Preferences, &["<Primary>comma"][..]),
            (Action::Shortcuts, &["<Primary>question"][..]),
        ] {
            app.set_accels_for_action(&format!("win.{}", action.id()), accelerators);
        }
    }
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        window,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            let modifiers = modifiers.intersection(gtk::accelerator_get_default_mod_mask());
            gtk::prelude::RootExt::focus(&window)
                .is_some_and(|focus| {
                    activate_code_editor_history(&focus, key, modifiers)
                        || (key == gdk::Key::s
                            && modifiers == gdk::ModifierType::CONTROL_MASK
                            && [EBI_SOURCE_SAVE_ACTION, EXPRESSION_FORMAT_ACTION]
                                .into_iter()
                                .any(|action| focus.activate_action(action, None).is_ok()))
                })
                .into()
        }
    ));
    window.add_controller(keys);

    let popover = gtk::PopoverMenu::from_model(Some(&menu));
    let menu_button = gtk::MenuButton::builder()
        .icon_name(project_menu::ICON)
        .tooltip_text(tr!(project_menu::LABEL).as_ref())
        .has_frame(false)
        .popover(&popover)
        .build();
    shrimply_components_gtk::ui::adaptive_menu(&menu_button, "win", window);
    let export_button =
        export::build_export_button(window, session.project.clone(), session.preferences.clone());
    let header_right = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header_right.append(&export_button);
    header_right.append(&menu_button);
    header_bar.pack_end(&header_right);
}

type HostAction = fn(&adw::ApplicationWindow, &adw::ToastOverlay, &Rc<EditorSession>);

fn host_action(action: Action) -> Option<HostAction> {
    Some(match action {
        Action::NewProject => |window, _, _| launch_project_dialog(window, Action::NewProject),
        Action::OpenProject => |window, _, _| launch_project_dialog(window, Action::OpenProject),
        Action::SaveAs => show_save_as_dialog,
        Action::Shortcuts => |window, _, _| show_shortcuts_dialog(window),
        Action::Preferences => |window, _, session| {
            shrimply_preferences_gtk::page::show_settings(window, session.preferences.clone());
        },
        Action::RestartService => |window, _, _| {
            let window = window.downgrade();
            let path = project::active_project_path();
            gtk::glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || {
                    shrimply_cross_ui_core::launcher::restart_local_service(&path)
                })
                .await
                .expect("restart worker");
                if let Err(error) = result
                    && let Some(window) = window.upgrade()
                {
                    show_error_dialog(&window, "Could not restart the project service", &error);
                }
            });
        },
        Action::About => |window, _, _| {
            shrimply_components_gtk::about::show(
                window,
                shrimply_cross_ui_core::launcher::about_version(),
            )
        },
        _ => return None,
    })
}

fn append_entries(menu: &gio::Menu, entries: &[Entry], register: &mut impl FnMut(Action)) {
    for entry in entries {
        match entry {
            Entry::Action(action) => {
                register(*action);
                menu.append_i18n(action.label(), &format!("win.{}", action.id()));
            }
            Entry::Submenu(label, entries) => {
                let submenu = gio::Menu::new();
                append_entries(&submenu, entries, register);
                menu.append_submenu_i18n(label, &submenu);
            }
        }
    }
}

fn add_action<F>(window: &adw::ApplicationWindow, name: &str, activate: F) -> gio::SimpleAction
where
    F: Fn() + 'static,
{
    let action = gio::SimpleAction::new(name, None);
    action.connect_activate(move |_, _| activate());
    window.add_action(&action);
    action
}

fn show_shortcuts_dialog(window: &adw::ApplicationWindow) {
    let shortcuts = adw::ShortcutsDialog::builder()
        .title(tr!("Keyboard Shortcuts").as_ref())
        .build();
    let section = adw::ShortcutsSection::new(Some(tr!("General").as_ref()));
    section.add(adw::ShortcutsItem::new(
        tr!("New Project").as_ref(),
        "Ctrl+N",
    ));
    section.add(adw::ShortcutsItem::new(
        tr!("Open Project").as_ref(),
        "Ctrl+O",
    ));
    section.add(adw::ShortcutsItem::new(tr!("Save").as_ref(), "Ctrl+S"));
    section.add(adw::ShortcutsItem::new(
        tr!("Save As").as_ref(),
        "Ctrl+Shift+S",
    ));
    section.add(adw::ShortcutsItem::new(tr!("Undo").as_ref(), "Ctrl+Z"));
    section.add(adw::ShortcutsItem::new(
        tr!("Redo").as_ref(),
        "Ctrl+Shift+Z",
    ));
    section.add(adw::ShortcutsItem::new(tr!("Settings").as_ref(), "Ctrl+,"));
    section.add(adw::ShortcutsItem::new(
        tr!("Show Keyboard Shortcuts").as_ref(),
        "Ctrl+?",
    ));
    section.add(adw::ShortcutsItem::new(
        tr!("Play / Pause").as_ref(),
        "Space",
    ));
    section.add(adw::ShortcutsItem::new(tr!("Step playback").as_ref(), "L"));
    shortcuts.add(section);
    let timeline = adw::ShortcutsSection::new(Some(tr!("Timeline").as_ref()));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Split all clips at playhead").as_ref(),
        "S",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Split all clips and select left").as_ref(),
        "Shift+S",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Ripple trim selected clip to playhead").as_ref(),
        "Q",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Delete selection").as_ref(),
        "D",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Ripple cut").as_ref(),
        "Shift+D",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Cut selection").as_ref(),
        "Ctrl+X",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Replace selected item properties").as_ref(),
        "Ctrl+Shift+V",
    ));
    timeline.add(adw::ShortcutsItem::new(
        tr!("Toggle timeline zoom").as_ref(),
        "Z",
    ));
    shortcuts.add(timeline);
    shortcuts.present(Some(window));
}

fn launch_project_dialog(window: &adw::ApplicationWindow, action: Action) {
    if let Err(error) = shrimply_cross_ui_core::launcher::launch_project_dialog(action) {
        show_error_dialog(window, action.label(), &error);
    }
}

fn show_save_as_dialog(
    window: &adw::ApplicationWindow,
    toasts: &adw::ToastOverlay,
    session: &Rc<shrimply_cross_ui_core::editor::EditorSession>,
) {
    let suggested = shrimply_cross_ui_core::editor::suggested_save_as_path();
    let name = suggested
        .file_name()
        .expect("save suggestion has a filename")
        .to_string_lossy();
    let parent = window.clone();
    let toasts = toasts.clone();
    let session = session.clone();
    shrimply_components_gtk::project_save::choose_destination(
        window,
        "Save Project As",
        &name,
        move |result| {
            let path = match result {
                Ok(file) => file
                    .path()
                    .ok_or_else(|| "The selected location does not have a local path.".into()),
                Err(error)
                    if error.matches(gtk::DialogError::Dismissed)
                        || error.matches(gtk::DialogError::Cancelled) =>
                {
                    return;
                }
                Err(error) => Err(error.to_string()),
            };
            let path = match path {
                Ok(path) => path,
                Err(error) => {
                    show_error_dialog(&parent, "Could not save project", &error);
                    return;
                }
            };
            glib::spawn_future_local(async move {
                let destination = project::with_project_extension(path.clone());
                if destination != path && destination.exists() {
                    let confirm = adw::AlertDialog::new(
                        Some(tr!("Replace existing project?").as_ref()),
                        Some(&destination.to_string_lossy()),
                    );
                    confirm.add_response("cancel", tr!("Cancel").as_ref());
                    confirm.add_response("replace", tr!("Replace").as_ref());
                    confirm.set_close_response("cancel");
                    confirm.set_default_response(Some("cancel"));
                    confirm
                        .set_response_appearance("replace", adw::ResponseAppearance::Destructive);
                    if confirm.choose_future(Some(&parent)).await != "replace" {
                        return;
                    }
                }
                if let Err(error) = session.save_as(destination) {
                    show_error_dialog(&parent, "Could not save project", &error);
                    return;
                }
                shrimply_components_gtk::toast::show_confirmation(
                    &toasts,
                    "Project saved to the new location",
                );
            });
        },
    );
}

fn show_error_dialog(window: &adw::ApplicationWindow, heading: &str, body: &str) {
    adw::AlertDialog::new(Some(heading), Some(body)).present(Some(window));
}
