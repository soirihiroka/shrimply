use crate::page::{Bridge, text};
use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};
use shrimply_components_gtk::toast;
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
pub(crate) struct Login {
    prompt: glib::WeakRef<adw::AlertDialog>,
    notice: RefCell<Value>,
}

impl Login {
    pub(crate) fn refresh(&self, parent: &adw::Dialog, bridge: &Rc<Bridge>, state: &Value) {
        if let Some(url) = state["browser"].as_str() {
            let opened =
                gio::AppInfo::launch_default_for_uri(url, None::<&gio::AppLaunchContext>).is_ok();
            let mut command = state["browser_reply"].clone();
            command["success"] = json!(opened);
            bridge.send(&command);
            return;
        }
        let notice = &state["notice"];
        let new_notice = self.notice.replace(notice["id"].clone()) != notice["id"];
        if notice.is_object() {
            if new_notice {
                bridge.notice(notice);
            }
            return;
        }
        if let Some(code) = state["code"].as_str() {
            if self.prompt.upgrade().is_none() {
                let prompt = prompt(bridge, code.to_owned(), state);
                self.prompt.set(Some(&prompt));
                prompt.present(Some(parent));
            }
        } else if let Some(prompt) = self.prompt.upgrade() {
            self.prompt.set(None);
            prompt.force_close();
        }
    }
}

fn prompt(bridge: &Rc<Bridge>, code: String, state: &Value) -> adw::AlertDialog {
    let prompt = adw::AlertDialog::new(state["title"].as_str(), state["instruction"].as_str());
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let label = gtk::Label::builder().label(&code).selectable(true).build();
    label.add_css_class("monospace");
    let copy = gtk::Button::with_label(text(&state["copy_label"]));
    copy.set_halign(gtk::Align::Center);
    let copied = text(&state["copied_label"]).to_owned();
    copy.connect_clicked(move |button| {
        button.clipboard().set_text(&code);
        toast::show_confirmation_text_for_widget(button, &copied);
    });
    content.append(&label);
    content.append(&copy);
    if let Some(uri) = state["browserLink"].as_str() {
        content.append(&gtk::LinkButton::with_label(
            uri,
            text(&state["browser_label"]),
        ));
    }
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&content));
    prompt.set_extra_child(Some(&toasts));
    prompt.add_response("cancel", text(&state["cancel_label"]));
    prompt.set_close_response("cancel");
    let weak = Rc::downgrade(bridge);
    let cancel = state["cancel"].clone();
    prompt.connect_response(Some("cancel"), move |_, _| {
        if let Some(bridge) = weak.upgrade() {
            bridge.send(&cancel);
        }
    });
    prompt
}
