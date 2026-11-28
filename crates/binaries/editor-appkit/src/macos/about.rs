use objc2_foundation::MainThreadMarker;
use serde_json::{Value, json};
use shrimply_components_core::about;
use shrimply_i18n::text;
use std::ffi::{CString, c_char};

unsafe extern "C" {
    fn shrimply_show_about(document: *const c_char);
}

pub fn show(_mtm: MainThreadMarker) {
    let link = |label: &str, url: &str| json!({ "label": text(label), "url": url });
    let document = json!({
        "title": text("About Shrimply"),
        "name": about::NAME,
        "description": text(about::DESCRIPTION),
        "version": env!("CARGO_PKG_VERSION"),
        "versionLabel": text("Version"),
        "buildLabel": text("Build"),
        "creditsButton": text("Credits…"),
        "creditsTitle": text("Credits"),
        "done": text("Done"),
        "links": [
            link("GitHub", about::WEBSITE.1),
            link(about::DOCUMENTATION.0, about::DOCUMENTATION.1),
        ],
        "credits": about::CREDIT_SECTIONS.iter().map(|(heading, entries)| {
            json!({ "heading": text(heading), "entries": entries.join(" · ") })
        }).collect::<Vec<Value>>(),
        "creditLinks": about::LINKS.iter().copied()
            .filter(|link| *link != about::WEBSITE && *link != about::DOCUMENTATION)
            .chain(std::iter::once(("License", "https://www.gnu.org/licenses/gpl-3.0.html")))
            .map(|(label, url)| link(label, url)).collect::<Vec<_>>(),
    });
    let document = CString::new(document.to_string()).expect("JSON contains no NUL bytes");
    // The main-thread Swift entry point copies this document before returning.
    unsafe { shrimply_show_about(document.as_ptr()) };
}
