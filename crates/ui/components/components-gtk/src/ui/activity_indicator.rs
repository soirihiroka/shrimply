use gtk::prelude::*;

/// Shares the same symbolic icon and native loading slot across controls.
#[derive(Clone)]
pub struct ActivityIndicator {
    widget: gtk::Stack,
}

impl ActivityIndicator {
    pub fn new(icon_name: &str, size: i32) -> Self {
        Self::with_sizes(icon_name, size, size)
    }

    pub fn with_sizes(icon_name: &str, icon_size: i32, spinner_size: i32) -> Self {
        let size = icon_size.max(spinner_size);
        let widget = gtk::Stack::new();
        widget.set_size_request(size, size);
        widget.set_halign(gtk::Align::Center);
        widget.set_valign(gtk::Align::Center);
        widget.set_can_target(false);

        let icon = gtk::Image::from_icon_name(icon_name);
        icon.set_pixel_size(icon_size);
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        widget.add_named(&icon, Some("icon"));

        let spinner = adw::Spinner::new();
        spinner.set_size_request(spinner_size, spinner_size);
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        widget.add_named(&spinner, Some("busy"));
        widget.set_visible_child_name("icon");
        Self { widget }
    }

    pub fn widget(&self) -> &gtk::Stack {
        &self.widget
    }

    pub fn set_busy(&self, busy: bool) -> bool {
        let child = if busy { "busy" } else { "icon" };
        if self.widget.visible_child_name().as_deref() != Some(child) {
            self.widget.set_visible_child_name(child);
            return true;
        }
        false
    }
}
