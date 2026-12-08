use super::*;
use preferences_store::shortcuts::{self, Platform, Scope};
use shrimply_timeline_nori::scene::KeyAction;

pub(super) fn add_controller(
    area: &gtk::GLArea,
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    selection_state: SharedSelectionState,
    runtime: Rc<RefCell<TimelineRuntime>>,
    preferences: preferences_store::SharedPreferences,
) {
    let controller = gtk::EventControllerKey::new();
    let area_for_key = area.clone();
    controller.connect_key_pressed(move |_, key, _, state| {
        let action = if key == gdk::Key::Escape {
            KeyAction::Cancel
        } else {
            let Some(command) =
                shrimply_components_gtk::shortcuts::chord(key, state).and_then(|chord| {
                    shortcuts::resolve(&preferences, Scope::Timeline, Platform::Gtk, chord)
                })
            else {
                return glib::Propagation::Proceed;
            };
            KeyAction::from_shortcut(command)
        };
        let result = runtime.borrow_mut().scene.key_action(action);
        context_actions::handle_action_result(
            &area_for_key,
            &project,
            &player_state,
            &selection_state,
            &runtime,
            &preferences,
            result,
        );
        glib::Propagation::Stop
    });
    area.add_controller(controller);
}
