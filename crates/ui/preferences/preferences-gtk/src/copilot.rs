use adw::prelude::*;
use gtk::{gio, glib};
use shrimply_components_gtk::{toast, tr};
use shrimply_settings_ffi::copilot;
use std::cell::Cell;

#[derive(Default)]
pub(crate) struct Login {
    active: Cell<bool>,
    prompt: glib::WeakRef<adw::AlertDialog>,
}

impl Login {
    pub(crate) fn start(&self) {
        self.active.set(true);
    }

    pub(crate) fn cancel(&self) {
        if self.active.replace(false) {
            copilot::cancel_login();
        }
    }

    pub(crate) fn refresh(&self, parent: &adw::Dialog) {
        if !self.active.get() {
            return;
        }
        let mut state = copilot::state();
        if let Some(url) = state["browser"].as_str() {
            let opened =
                gio::AppInfo::launch_default_for_uri(url, None::<&gio::AppLaunchContext>).is_ok();
            copilot::browser_opened(opened);
            state = copilot::state();
        }
        if state["loggingIn"] != true {
            self.active.set(false);
            if let Some(prompt) = self.prompt.upgrade() {
                self.prompt.set(None);
                prompt.force_close();
            }
        } else if self.prompt.upgrade().is_none()
            && let Some(code) = state["code"].as_str()
        {
            let prompt = prompt(code.to_owned(), state["browserLink"].as_str());
            self.prompt.set(Some(&prompt));
            prompt.present(Some(parent));
        }
    }
}

fn prompt(code: String, browser_link: Option<&str>) -> adw::AlertDialog {
    let prompt = adw::AlertDialog::new(
        Some(tr!("Sign in to GitHub Copilot").as_ref()),
        Some(tr!("Enter this one-time code in the browser.").as_ref()),
    );
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let label = gtk::Label::builder().label(&code).selectable(true).build();
    label.add_css_class("monospace");
    let copy = gtk::Button::with_label(tr!("Copy Code").as_ref());
    copy.set_halign(gtk::Align::Center);
    copy.connect_clicked(move |button| {
        button.clipboard().set_text(&code);
        toast::show_confirmation_for_widget(button, "Code copied");
    });
    content.append(&label);
    content.append(&copy);
    if let Some(uri) = browser_link {
        content.append(&gtk::LinkButton::with_label(
            uri,
            tr!("Open GitHub").as_ref(),
        ));
    }
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&content));
    prompt.set_extra_child(Some(&toasts));
    prompt.add_response("cancel", tr!("Cancel").as_ref());
    prompt.set_close_response("cancel");
    prompt.connect_closed(|_| copilot::cancel_login());
    prompt
}
