use gtk::{gio, glib, prelude::*};

use crate::ui::I18nFileFilterExt;

pub fn choose_destination(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    suggested_name: &str,
    selected: impl FnOnce(Result<gio::File, glib::Error>) + 'static,
) {
    let filter = gtk::FileFilter::new();
    filter.set_name_i18n("Shrimply projects");
    filter.add_pattern("*.shrimp");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title(crate::i18n::text(title).as_ref())
        .initial_name(suggested_name)
        .filters(&filters)
        .default_filter(&filter)
        .build();
    crate::file_picker::save(title, &dialog, Some(parent), selected);
}
