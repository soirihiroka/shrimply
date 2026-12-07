use gtk::glib;

/// The private project file payload carried by a native in-process GTK drag.
#[derive(Clone, glib::Boxed)]
#[boxed_type(name = "ShrimplyProjectFileDrag")]
pub struct ProjectFileDrag(pub String);
