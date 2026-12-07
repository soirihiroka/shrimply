use std::cell::Cell;

use gtk::prelude::*;

thread_local! {
    static CSS_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy)]
pub enum ActivityStyle {
    Spinner,
    RotateIcon,
}

/// A fixed-size activity slot for a symbolic indicator.
#[derive(Clone)]
pub struct ActivityIndicator {
    widget: gtk::Stack,
    icon: gtk::Image,
    style: ActivityStyle,
}

impl ActivityIndicator {
    pub fn new(icon_name: &str, size: i32, style: ActivityStyle) -> Self {
        let widget = gtk::Stack::new();
        widget.set_size_request(size, size);
        widget.set_halign(gtk::Align::Center);
        widget.set_valign(gtk::Align::Center);
        widget.set_can_target(false);
        let icon = gtk::Image::from_icon_name(icon_name);
        icon.set_pixel_size(size);
        icon.set_overflow(gtk::Overflow::Hidden);
        widget.add_named(&icon, Some("icon"));
        match style {
            ActivityStyle::Spinner => {
                let spinner = adw::Spinner::new();
                spinner.set_size_request(size, size);
                widget.add_named(&spinner, Some("busy"));
            }
            ActivityStyle::RotateIcon => {
                CSS_INSTALLED.with(|installed| {
                    if installed.replace(true) {
                        return;
                    }
                    let provider = gtk::CssProvider::new();
                    provider.load_from_string(
                        "@keyframes activity-indicator-spin { to { -gtk-icon-transform: rotate(1turn); } }
                         .activity-indicator-spinning { animation: activity-indicator-spin 1s linear infinite; }",
                    );
                    gtk::style_context_add_provider_for_display(
                        &widget.display(),
                        &provider,
                        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                    );
                });
            }
        }
        widget.set_visible_child_name("icon");
        Self {
            widget,
            icon,
            style,
        }
    }

    pub fn widget(&self) -> &gtk::Stack {
        &self.widget
    }

    pub fn set_busy(&self, busy: bool) {
        if matches!(self.style, ActivityStyle::Spinner) {
            let child = if busy { "busy" } else { "icon" };
            if self.widget.visible_child_name().as_deref() != Some(child) {
                self.widget.set_visible_child_name(child);
            }
        } else if busy != self.icon.has_css_class("activity-indicator-spinning") {
            if busy {
                self.icon.add_css_class("activity-indicator-spinning");
            } else {
                self.icon.remove_css_class("activity-indicator-spinning");
            }
        }
    }
}
