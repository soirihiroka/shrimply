use gtk::prelude::*;
use shrimply_components_gtk::ui::ActivityIndicator;
use shrimply_preview_render_core::playback::toolbar::SideRail;

pub(super) const LAYOUT: SideRail = SideRail::GTK;

pub(super) fn css() -> String {
    format!(
        "\n.preview-control-chip {{ min-width: {content}px; min-height: {content}px; padding: {padding}px; border-width: 0; border-radius: {radius}px; font-weight: 700; }}\n.preview-rail-speed {{ padding-left: 0; padding-right: 0; }}\n.preview-frame-rate-label {{ font-size: {fps}px; }}\n",
        content = LAYOUT.content_size(),
        padding = LAYOUT.content_padding,
        radius = LAYOUT.radius,
        fps = LAYOUT.fps_font_size,
    )
}

pub(super) fn slot(widget: &impl IsA<gtk::Widget>) {
    widget.set_size_request(LAYOUT.slot_size, LAYOUT.slot_size);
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

pub(super) fn readout(text: &str, width: i32) -> (gtk::Overlay, gtk::Label) {
    let label = gtk::Label::builder()
        .label(text)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.5)
        .build();
    let bounds = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bounds.set_size_request(width, LAYOUT.content_size());
    let readout = gtk::Overlay::new();
    readout.set_child(Some(&bounds));
    readout.add_overlay(&label);
    readout.set_measure_overlay(&label, false);
    readout.set_clip_overlay(&label, true);
    (readout, label)
}

pub(super) fn icon(name: &str) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(name);
    icon.set_pixel_size(LAYOUT.icon_size);
    icon.set_halign(gtk::Align::Center);
    icon.set_valign(gtk::Align::Center);
    icon
}

pub(super) fn activity(name: &str) -> ActivityIndicator {
    ActivityIndicator::with_sizes(name, LAYOUT.icon_size, LAYOUT.spinner_size)
}

pub(super) fn divider() -> gtk::Separator {
    let divider = gtk::Separator::new(gtk::Orientation::Horizontal);
    divider.set_width_request(LAYOUT.slot_size);
    divider.set_halign(gtk::Align::Center);
    divider
}
