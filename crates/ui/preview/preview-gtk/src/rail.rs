use gtk::prelude::*;
use shrimply_components_gtk::ui::ActivityIndicator;
use shrimply_preview_render_core::playback::toolbar::{
    SIDE_CONTROL_ICON_SIZE, SIDE_CONTROL_SIZE, SIDE_CONTROL_SPINNER_SIZE,
};

pub(super) const WIDTH: i32 = 44;
pub(super) const SPACING: i32 = 6;
pub(super) const END_PADDING: i32 = 2;

pub(super) fn slot(widget: &impl IsA<gtk::Widget>) {
    widget.set_size_request(SIDE_CONTROL_SIZE, SIDE_CONTROL_SIZE);
    widget.set_halign(gtk::Align::Center);
    widget.set_valign(gtk::Align::Center);
    widget.set_vexpand(false);
    widget.add_css_class("preview-control-chip");
}

pub(super) fn toggle() -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    slot(&button);
    button.add_css_class("flat");
    button
}

pub(super) fn label(text: &str, max_chars: i32) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .max_width_chars(max_chars)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.5)
        .build();
    label.add_css_class("monospace");
    label.add_css_class("preview-rail-label");
    label
}

pub(super) fn icon(name: &str) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(name);
    icon.set_pixel_size(SIDE_CONTROL_ICON_SIZE);
    icon.set_halign(gtk::Align::Center);
    icon.set_valign(gtk::Align::Center);
    icon
}

pub(super) fn activity(name: &str) -> ActivityIndicator {
    ActivityIndicator::with_sizes(name, SIDE_CONTROL_ICON_SIZE, SIDE_CONTROL_SPINNER_SIZE)
}

pub(super) fn divider() -> gtk::Separator {
    let divider = gtk::Separator::new(gtk::Orientation::Horizontal);
    divider.set_width_request(SIDE_CONTROL_SIZE);
    divider.set_halign(gtk::Align::Center);
    divider
}
