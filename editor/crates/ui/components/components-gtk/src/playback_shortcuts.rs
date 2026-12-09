use gtk::glib;
use gtk::prelude::*;
use shrimply_preferences_core::{
    SharedPreferences,
    shortcuts::{self, Command, Keymap, Platform, Scope},
};

pub fn attach(
    widget: &impl IsA<gtk::Widget>,
    preferences: Option<SharedPreferences>,
    activate: impl Fn(Command) + 'static,
) {
    let widget = widget.as_ref();
    widget.set_focusable(true);

    let click = gtk::GestureClick::new();
    let focus_widget = widget.downgrade();
    click.connect_pressed(move |_, _, _, _| {
        if let Some(widget) = focus_widget.upgrade() {
            widget.grab_focus();
        }
    });
    widget.add_controller(click);

    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    let defaults = Keymap::default();
    key.connect_key_pressed(move |_, key, _, state| {
        let command = crate::shortcuts::chord(key, state).and_then(|chord| {
            preferences.as_ref().map_or_else(
                || defaults.find(Scope::Playback, Platform::Gtk, chord),
                |preferences| {
                    shortcuts::resolve(preferences, Scope::Playback, Platform::Gtk, chord)
                },
            )
        });
        if let Some(command) = command {
            activate(command);
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    widget.add_controller(key);
}
