use crate::page::{Bridge, items, text};
use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};
use shrimply_components_gtk::tr;
use std::{cell::Cell, rc::Rc, time::Duration};

pub(crate) fn show(bridge: &Rc<Bridge>, model: &Value) {
    let Some(parent) = bridge.dialog() else {
        return;
    };
    if model["shortcut"] == true {
        show_shortcut(bridge, &parent, model);
        return;
    }
    let group = adw::PreferencesGroup::new();
    let nearby = model["discovery"].is_object().then(|| {
        let row = adw::ComboRow::new();
        row.set_sensitive(false);
        group.add(&row);
        row
    });
    let fields = items(&model["fields"])
        .iter()
        .map(|field| {
            let row: adw::EntryRow = if field["keyboard"] == "password" {
                adw::PasswordEntryRow::new().upcast()
            } else {
                adw::EntryRow::new()
            };
            row.set_title(text(&field["label"]));
            row.set_text(text(&field["value"]));
            row.set_activates_default(true);
            group.add(&row);
            row
        })
        .collect::<Vec<_>>();
    let feedback = gtk::Label::builder().wrap(true).xalign(0.0).build();
    feedback.add_css_class("dim-label");
    group.add(&feedback);
    let submit = gtk::Button::with_label(text(&model["confirm_label"]));
    submit.add_css_class("suggested-action");
    submit.set_halign(gtk::Align::End);
    submit.set_margin_top(8);
    group.add(&submit);
    let dialog = adw::AlertDialog::builder()
        .heading(text(&model["title"]))
        .extra_child(&group)
        .build();
    dialog.set_default_widget(Some(&submit));
    dialog.add_response("cancel", text(&model["cancel_label"]));
    dialog.set_close_response("cancel");

    if model["probe_server"] == true {
        install_probe(&fields[0], &submit, &feedback);
    }
    if let Some(nearby) = nearby {
        bridge.send(&model["discovery"]);
        install_discovery(bridge, &nearby, &fields[0]);
    }
    let command = model["command"].clone();
    let status = model["status"].as_str().map(str::to_owned);
    let pending_label = text(&model["pending_label"]).to_owned();
    let weak = Rc::downgrade(bridge);
    let dialog_ref = dialog.downgrade();
    submit.connect_clicked(move |submit| {
        let (Some(bridge), Some(dialog)) = (weak.upgrade(), dialog_ref.upgrade()) else {
            return;
        };
        let mut request = command.clone();
        request["values"] = json!(
            fields
                .iter()
                .map(|field| field.text().to_string())
                .collect::<Vec<_>>()
        );
        let result = match bridge.apply(&request) {
            Ok(result) => result,
            Err(error) => {
                feedback.set_text(&error);
                return;
            }
        };
        let Some(status) = status.as_ref() else {
            dialog.force_close();
            return;
        };
        if result[status.as_str()]["pending"] != true {
            if let Some(error) = result[status.as_str()]["error"].as_str() {
                feedback.set_text(error);
            } else {
                dialog.force_close();
            }
            return;
        }
        feedback.set_text(&pending_label);
        submit.set_sensitive(false);
        for field in &fields {
            field.set_sensitive(false);
        }
        dialog.set_can_close(false);
        dialog.set_response_enabled("cancel", false);
        let status = status.clone();
        let weak = weak.clone();
        let dialog = dialog.downgrade();
        let feedback = feedback.clone();
        let submit = submit.clone();
        let fields = fields.clone();
        glib::timeout_add_local(Duration::from_millis(150), move || {
            let (Some(bridge), Some(dialog)) = (weak.upgrade(), dialog.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            let document = bridge.snapshot();
            let result = &document[status.as_str()];
            if result["pending"] == true {
                return glib::ControlFlow::Continue;
            }
            if let Some(error) = result["error"].as_str() {
                feedback.set_text(error);
                submit.set_sensitive(true);
                for field in &fields {
                    field.set_sensitive(true);
                }
                dialog.set_can_close(true);
                dialog.set_response_enabled("cancel", true);
            } else {
                dialog.force_close();
            }
            glib::ControlFlow::Break
        });
    });
    dialog.present(Some(&parent));
}

fn install_discovery(bridge: &Rc<Bridge>, row: &adw::ComboRow, url: &adw::EntryRow) {
    let bridge = Rc::downgrade(bridge);
    let row = row.downgrade();
    let url = url.downgrade();
    glib::timeout_add_local(Duration::from_millis(150), move || {
        let (Some(bridge), Some(row), Some(entry)) =
            (bridge.upgrade(), row.upgrade(), url.upgrade())
        else {
            return glib::ControlFlow::Break;
        };
        let snapshot = bridge.snapshot();
        let discovery = &snapshot["project_server_discovery"];
        row.set_title(
            discovery["label"]
                .as_str()
                .unwrap_or(tr!("Nearby Servers").as_ref()),
        );
        row.set_subtitle(text(&discovery["message"]));
        if discovery["pending"] == true {
            return glib::ControlFlow::Continue;
        }
        let servers = items(&discovery["servers"]).to_vec();
        if !servers.is_empty() {
            let labels = servers
                .iter()
                .map(|server| text(&server["label"]))
                .collect::<Vec<_>>();
            row.set_model(Some(&gtk::StringList::new(&labels)));
            row.set_selected(gtk::INVALID_LIST_POSITION);
            row.set_sensitive(true);
            row.connect_selected_notify(move |row| {
                if entry.is_sensitive()
                    && let Some(server) = servers.get(row.selected() as usize)
                {
                    entry.set_text(text(&server["url"]));
                }
            });
        }
        glib::ControlFlow::Break
    });
}

fn install_probe(url: &adw::EntryRow, submit: &gtk::Button, feedback: &gtk::Label) {
    let revision = Rc::new(Cell::new(0_u64));
    let submit = submit.downgrade();
    let feedback = feedback.downgrade();
    let probe = move |url: &adw::EntryRow| {
        let current = revision.get().wrapping_add(1);
        revision.set(current);
        let (Some(submit), Some(feedback)) = (submit.upgrade(), feedback.upgrade()) else {
            return;
        };
        let input = url.text();
        submit.set_sensitive(false);
        feedback.set_text("");
        if input.trim().is_empty() {
            return;
        }
        let receiver = match shrimply_settings_ffi::probe_compute_server(&input) {
            Ok(receiver) => receiver,
            Err(error) => {
                feedback.set_text(&error);
                return;
            }
        };
        submit.set_sensitive(true);
        feedback.set_text(tr!("Checking…").as_ref());
        let feedback = feedback.downgrade();
        let revision = revision.clone();
        glib::spawn_future_local(async move {
            let result = receiver.recv().await;
            if revision.get() != current {
                return;
            }
            if let Some(feedback) = feedback.upgrade() {
                match result {
                    Ok(Ok(summary)) => feedback.set_text(&summary),
                    _ => feedback
                        .set_text(tr!("Could not reach a Shrimply server at this URL").as_ref()),
                }
            }
        });
    };
    probe(url);
    url.connect_changed(probe);
}

fn show_shortcut(bridge: &Rc<Bridge>, parent: &adw::Dialog, model: &Value) {
    use gtk::gdk;
    let dialog = adw::AlertDialog::new(
        Some(text(&model["title"])),
        Some(text(&model["instruction"])),
    );
    let feedback = gtk::Label::builder().wrap(true).build();
    dialog.set_extra_child(Some(&feedback));
    dialog.add_response("cancel", text(&model["cancel_label"]));
    dialog.add_response("apply", text(&model["confirm_label"]));
    dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("apply", false);
    dialog.set_close_response("cancel");
    for action in ["clear", "reset"] {
        dialog.add_response(action, text(&model[action]["label"]));
        dialog.set_response_enabled(action, model[action]["enabled"] == true);
    }
    let recorded = Rc::new(Cell::new(None::<crate::store::shortcuts::Chord>));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        feedback,
        #[strong]
        recorded,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            if matches!(
                key,
                gdk::Key::Escape
                    | gdk::Key::Tab
                    | gdk::Key::ISO_Left_Tab
                    | gdk::Key::Return
                    | gdk::Key::KP_Enter
            ) {
                return glib::Propagation::Proceed;
            }
            if let Some(chord) = shrimply_components_gtk::shortcuts::chord(key, modifiers) {
                recorded.set(Some(chord));
                feedback.set_text(&chord.label(crate::store::shortcuts::Platform::Gtk));
                dialog.set_response_enabled("apply", true);
            }
            glib::Propagation::Stop
        }
    ));
    dialog.add_controller(keys);
    let model = model.clone();
    let bridge = Rc::downgrade(bridge);
    dialog.connect_response(None, move |_, response| {
        let Some(bridge) = bridge.upgrade() else {
            return;
        };
        let command = match response {
            "apply" => {
                let Some(chord) = recorded.get() else { return };
                let mut command = model["command"].clone();
                command["chord"] = json!(chord.to_string());
                command
            }
            "clear" | "reset" => model[response]["command"].clone(),
            _ => return,
        };
        if let Err(error) = bridge.apply(&command) {
            // AlertDialog closes after a response, so return to a fresh recorder.
            if let Some(parent) = bridge.dialog() {
                let model = model.clone();
                let bridge = Rc::downgrade(&bridge);
                let alert = adw::AlertDialog::new(Some(text(&model["title"])), Some(&error));
                alert.add_response("retry", tr!("Try Again").as_ref());
                alert.add_response("cancel", tr!("Cancel").as_ref());
                alert.set_close_response("cancel");
                alert.choose(
                    Some(&parent),
                    None::<&gtk::gio::Cancellable>,
                    move |response| {
                        if response == "retry"
                            && let Some(bridge) = bridge.upgrade()
                        {
                            show(&bridge, &model);
                        }
                    },
                );
            }
        }
    });
    dialog.present(Some(parent));
}
