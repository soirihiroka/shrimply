use crate::{export, player_state, project};
use adw::prelude::*;
use gtk::{gio, glib};
use shrimply_components_gtk::tr;
use shrimply_components_gtk::ui::{
    EXPRESSION_FORMAT_ACTION, I18nMenuExt, activate_code_editor_history_command,
};
use shrimply_cross_ui_core::editor::{
    EditorSession,
    project_menu::{self, Action, Entry},
};
use shrimply_inspector_gtk::{CLIP_GAIN_EDITOR_CLASS, EBI_SOURCE_SAVE_ACTION};
use shrimply_preferences_core::shortcuts::{self, Command, Platform, Scope};
use std::rc::Rc;

pub(crate) fn add(
    header_bar: &adw::HeaderBar,
    window: &adw::ApplicationWindow,
    toasts: &adw::ToastOverlay,
    timeline_area: &gtk::GLArea,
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

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let preferences = session.preferences.clone();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        window,
        #[weak]
        timeline_area,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |controller, key, _, modifiers| {
            if window.visible_dialog().is_some() {
                return glib::Propagation::Proceed;
            }
            let Some(chord) = shrimply_components_gtk::shortcuts::chord(key, modifiers) else {
                return glib::Propagation::Proceed;
            };
            let focus = gtk::prelude::RootExt::focus(&window);
            if chord.modifiers.primary
                && shortcuts::resolve(&preferences, Scope::Timeline, Platform::Gtk, chord)
                    == Some(Command::Copy)
                && focus.as_ref().is_some_and(|focus| {
                    std::iter::successors(Some(focus.clone()), |widget| widget.parent())
                        .any(|widget| widget.has_css_class(CLIP_GAIN_EDITOR_CLASS))
                })
                // Leaving the Gain entry commits its value before the timeline reads it.
                && timeline_area.grab_focus()
                && controller.forward(&timeline_area)
            {
                return glib::Propagation::Stop;
            }
            let Some(command) =
                shortcuts::resolve(&preferences, Scope::Editor, Platform::Gtk, chord)
            else {
                return glib::Propagation::Proceed;
            };
            if let Some(focus) = focus {
                if matches!(command, Command::Undo | Command::Redo) {
                    if activate_code_editor_history_command(&focus, command == Command::Redo) {
                        return glib::Propagation::Stop;
                    }
                    if focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>() {
                        return glib::Propagation::Proceed;
                    }
                }
                if command == Command::Save
                    && [EBI_SOURCE_SAVE_ACTION, EXPRESSION_FORMAT_ACTION]
                        .into_iter()
                        .any(|action| focus.activate_action(action, None).is_ok())
                {
                    return glib::Propagation::Stop;
                }
            }
            if let Some(action) = window
                .lookup_action(command.id())
                .filter(|action| action.is_enabled())
            {
                action.activate(None);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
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
    add_action(window, Command::Export.id(), {
        let button = export_button.downgrade();
        move || {
            if let Some(button) = button.upgrade() {
                button.emit_clicked();
            }
        }
    });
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
        Action::Shortcuts => |window, _, session| {
            shrimply_preferences_gtk::page::show_shortcuts(window, session.preferences.clone());
        },
        Action::Close => |window, _, _| window.close(),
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

pub(crate) fn add_action<F>(
    window: &adw::ApplicationWindow,
    name: &str,
    activate: F,
) -> gio::SimpleAction
where
    F: Fn() + 'static,
{
    let action = gio::SimpleAction::new(name, None);
    action.connect_activate(move |_, _| activate());
    window.add_action(&action);
    action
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
