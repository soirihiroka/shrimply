use crate::page::{Bridge, items, text};
use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};
use shrimply_components_gtk::ui::{ColorPicker, adaptive_choice, adaptive_menu, menu_action};
use std::{cell::Cell, rc::Rc};

pub(crate) struct Section {
    pub(crate) widget: adw::PreferencesGroup,
    model: Value,
    children: Vec<gtk::Widget>,
}

impl Section {
    pub(crate) fn new() -> Self {
        Self {
            widget: adw::PreferencesGroup::new(),
            model: Value::Null,
            children: Vec::new(),
        }
    }

    pub(crate) fn update(&mut self, model: &Value, bridge: &Rc<Bridge>) {
        if self.model == *model {
            return;
        }
        self.widget.set_title(text(&model["label"]));
        if self.model["header_action"] != model["header_action"] {
            let action = &model["header_action"];
            let button = action.is_object().then(|| action_button(action, bridge));
            self.widget.set_header_suffix(button.as_ref());
        }
        let controls = items(&model["controls"]);
        let inline_actions = model["inline_actions"] == true;
        for (index, control) in controls
            .iter()
            .filter(|control| !inline_actions || control["widget"] != "button")
            .enumerate()
        {
            let previous = items(&self.model["controls"])
                .iter()
                .filter(|control| !inline_actions || control["widget"] != "button")
                .nth(index);
            if (!inline_actions && previous == Some(control))
                || (!inline_actions
                    && self.children.get(index).is_some_and(|widget| {
                        match text(&control["widget"]) {
                            "editor" if control["number"].is_object() => {
                                widget.downcast_ref::<adw::SpinRow>().is_some_and(|row| {
                                    row.value() == number(&control["number"], "value")
                                })
                            }
                            "choice" if control["name"] == "acceleration-device" => {
                                widget.downcast_ref::<adw::ComboRow>().is_some_and(|row| {
                                    u64::from(row.selected())
                                        == control["selected_index"].as_u64().unwrap_or(u64::MAX)
                                })
                            }
                            "toggle" => {
                                widget.downcast_ref::<adw::SwitchRow>().is_some_and(|row| {
                                    row.is_active() == (control["selected"] == true)
                                        && previous.is_some_and(|previous| {
                                            previous["label"] == control["label"]
                                                && previous["enabled"] == control["enabled"]
                                        })
                                })
                            }
                            _ => false,
                        }
                    }))
            {
                continue;
            }

            let row = if inline_actions && index == 0 {
                let row = action_row(text(&control["label"]), text(&control["display"]));
                for button in controls
                    .iter()
                    .filter(|control| control["widget"] == "button")
                {
                    row.add_suffix(&action_button(button, bridge));
                }
                row.upcast()
            } else {
                widget(control, bridge)
            };
            // PreferencesGroup appends rows. Reattach later rows to retain order.
            let tail = if index < self.children.len() {
                self.children.split_off(index)
            } else {
                Vec::new()
            };
            for child in &tail {
                self.widget.remove(child);
            }
            self.widget.add(&row);
            self.children.push(row);
            for child in tail.into_iter().skip(1) {
                self.widget.add(&child);
                self.children.push(child);
            }
        }
        let count = controls
            .iter()
            .filter(|control| !inline_actions || control["widget"] != "button")
            .count();
        for child in self.children.drain(count..) {
            self.widget.remove(&child);
        }
        self.model = model.clone();
    }
}

fn action_row(title: &str, subtitle: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .use_markup(false)
        .build()
}

fn action_button(control: &Value, bridge: &Rc<Bridge>) -> gtk::Button {
    let label = text(&control["label"]);
    let button = if let Some(icon) = control["icon"].as_str() {
        let button = gtk::Button::from_icon_name(icon);
        button.set_tooltip_text(Some(label));
        button
    } else {
        gtk::Button::with_label(label)
    };
    button.set_valign(gtk::Align::Center);
    button.set_sensitive(control["enabled"] != false);
    let bridge = Rc::downgrade(bridge);
    let action = control.clone();
    button.connect_clicked(move |_| {
        if let Some(bridge) = bridge.upgrade() {
            bridge.activate(&action);
        }
    });
    button
}

fn number(data: &Value, key: &str) -> f64 {
    data[key].as_i64().expect("numeric preference") as f64
        / data["scale"].as_i64().expect("numeric preference scale") as f64
}

fn commit<T: Copy + PartialEq>(
    accepted: &Cell<T>,
    value: T,
    apply: impl FnOnce() -> bool,
    revert: impl FnOnce(T),
) {
    if value != accepted.get() {
        if apply() {
            accepted.set(value);
        } else {
            revert(accepted.get());
        }
    }
}

fn widget(control: &Value, bridge: &Rc<Bridge>) -> gtk::Widget {
    let title = text(&control["label"]);
    let subtitle = text(&control["subtitle"]);
    let enabled = control["enabled"] != false;
    let weak = Rc::downgrade(bridge);
    let command = control["command"].clone();
    match text(&control["widget"]) {
        "toggle" => {
            let row = adw::SwitchRow::builder()
                .title(title)
                .subtitle(subtitle)
                .active(control["selected"] == true)
                .use_markup(false)
                .sensitive(enabled)
                .build();
            let accepted = Cell::new(row.is_active());
            row.connect_active_notify(move |row| {
                let value = row.is_active();
                commit(
                    &accepted,
                    value,
                    || {
                        let mut command = command.clone();
                        command["value"] = json!(value);
                        weak.upgrade().is_some_and(|bridge| bridge.send(&command))
                    },
                    |previous| row.set_active(previous),
                );
            });
            row.upcast()
        }
        "choice" => {
            let choices = items(&control["choices"]).to_vec();
            let labels = choices
                .iter()
                .map(|choice| text(&choice["label"]))
                .collect::<Vec<_>>();
            let row = adw::ComboRow::builder()
                .title(title)
                .subtitle(subtitle)
                .use_markup(false)
                .sensitive(enabled)
                .model(&gtk::StringList::new(&labels))
                .selected(
                    control["selected_index"]
                        .as_u64()
                        .map_or(gtk::INVALID_LIST_POSITION, |index| index as u32),
                )
                .build();
            if let Some(name) = control["name"].as_str() {
                row.set_widget_name(name);
            }
            row.set_tooltip_text(control["tooltip"].as_str());
            adaptive_choice(&row);
            let selected = Cell::new(row.selected());
            row.connect_selected_notify(move |row| {
                let value = row.selected();
                commit(
                    &selected,
                    value,
                    || {
                        let Some(choice) = choices.get(value as usize) else {
                            return false;
                        };
                        weak.upgrade()
                            .is_some_and(|bridge| bridge.send(&choice["command"]))
                    },
                    |previous| row.set_selected(previous),
                );
            });
            row.upcast()
        }
        "editor" if control["number"].is_object() => {
            let data = &control["number"];
            let row = adw::SpinRow::with_range(
                number(data, "minimum"),
                number(data, "maximum"),
                number(data, "step"),
            );
            row.set_title(title);
            row.set_subtitle(subtitle);
            row.set_digits(data["digits"].as_u64().expect("numeric precision") as u32);
            row.set_value(number(data, "value"));
            let command = control["editor"]["command"].clone();
            let accepted = Cell::new(row.value());
            row.connect_value_notify(move |row| {
                let value = row.value();
                commit(
                    &accepted,
                    value,
                    || {
                        let mut command = command.clone();
                        command["values"] = json!([value.to_string()]);
                        weak.upgrade().is_some_and(|bridge| bridge.send(&command))
                    },
                    |previous| row.set_value(previous),
                );
            });
            row.upcast()
        }
        "editor" if control["color"].is_object() => {
            let row = action_row(title, subtitle);
            let command = control["editor"]["command"].clone();
            let color = serde_json::from_value(control["color"].clone()).expect("settings color");
            let picker = ColorPicker::builder(color)
                .title(title)
                .on_change(move |color| {
                    if let Some(bridge) = weak.upgrade() {
                        let mut command = command.clone();
                        command["values"] = json!([
                            color.r.to_string(),
                            color.g.to_string(),
                            color.b.to_string(),
                            color.a.to_string()
                        ]);
                        bridge.send(&command);
                    }
                })
                .build();
            picker.set_valign(gtk::Align::Center);
            row.add_suffix(&picker);
            row.upcast()
        }
        "font" => {
            let row = action_row(title, subtitle);
            let family = serde_json::from_value(control["family"].clone()).expect("settings font");
            let picker = shrimply_inspector_gtk::font_family_selector(&family, move |family| {
                if let Some(bridge) = weak.upgrade() {
                    bridge.send(&json!({"action":"font_select_native","family":family}));
                }
            });
            picker.set_valign(gtk::Align::Center);
            row.add_suffix(&picker);
            row.upcast()
        }
        "button" | "editor" => {
            let row = action_row(subtitle, "");
            row.add_suffix(&action_button(control, bridge));
            row.upcast()
        }
        "loading" => {
            let row = action_row(title, "");
            let spinner = gtk::Spinner::new();
            spinner.start();
            row.add_suffix(&spinner);
            row.upcast()
        }
        "settings_list" => list(control, bridge).upcast(),
        _ => action_row(title, text(&control["display"])).upcast(),
    }
}

fn list(control: &Value, bridge: &Rc<Bridge>) -> gtk::ListBox {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let rows = items(&control["rows"]);
    let selection = text(&control["selection"]);
    if selection == "radio" {
        // A stateful choice action gives even a one-row list a native radio indicator.
        let selected = rows
            .iter()
            .position(|row| row["selected"] == true)
            .map_or_else(String::new, |index| index.to_string());
        let action = gio::SimpleAction::new_stateful(
            "choose",
            Some(glib::VariantTy::STRING),
            &selected.to_variant(),
        );
        let commands = rows
            .iter()
            .map(|row| row["select"].clone())
            .collect::<Vec<_>>();
        let weak = Rc::downgrade(bridge);
        action.connect_activate(move |action, target| {
            if let Some(target) = target
                && action.state().as_ref() != Some(target)
                && let Some(index) = target.str().and_then(|index| index.parse::<usize>().ok())
                && let Some(command) = commands.get(index).filter(|command| command.is_object())
                && weak.upgrade().is_some_and(|bridge| bridge.send(command))
            {
                action.set_state(target);
            }
        });
        let group = gio::SimpleActionGroup::new();
        group.add_action(&action);
        list.insert_action_group("selection", Some(&group));
    }
    for (index, item) in rows.iter().enumerate() {
        let row = action_row(text(&item["label"]), text(&item["subtitle"]));
        if let Some(icon) = item["icon"].as_str() {
            row.add_prefix(&gtk::Image::from_icon_name(icon));
        }
        if let Some(icon) = item["suffix"]["icon"].as_str() {
            let image = gtk::Image::from_icon_name(icon);
            image.set_tooltip_text(item["suffix"]["label"].as_str());
            row.add_suffix(&image);
        }
        if matches!(selection, "radio" | "checkbox") && item["select"].is_object() {
            let button = gtk::CheckButton::new();
            button.set_valign(gtk::Align::Center);
            button.set_sensitive(item["enabled"] != false);
            button.update_property(&[gtk::accessible::Property::Label(text(&item["label"]))]);
            if selection == "radio" {
                button.set_action_target_value(Some(&index.to_string().to_variant()));
                button.set_action_name(Some("selection.choose"));
            } else {
                button.set_active(item["selected"] == true);
                let accepted = Cell::new(button.is_active());
                let weak = Rc::downgrade(bridge);
                let command = item["select"].clone();
                button.connect_toggled(move |button| {
                    let value = button.is_active();
                    commit(
                        &accepted,
                        value,
                        || {
                            let mut command = command.clone();
                            command["value"] = json!(value);
                            weak.upgrade().is_some_and(|bridge| bridge.send(&command))
                        },
                        |previous| button.set_active(previous),
                    );
                });
            }
            row.add_prefix(&button);
            row.set_activatable_widget(Some(&button));
        }
        let details = &item["details"];
        let actions = if details["choices"].is_array() {
            items(&details["choices"])
        } else {
            std::slice::from_ref(details)
        };
        let menu = gio::Menu::new();
        let group = gio::SimpleActionGroup::new();
        for (index, action) in actions
            .iter()
            .chain(std::iter::once(&item["remove"]))
            .enumerate()
        {
            let name = format!("entry{index}");
            menu.append(
                Some(text(&action["label"])),
                Some(&format!("settings.{name}")),
            );
            let weak = Rc::downgrade(bridge);
            let item = action.clone();
            let command = menu_action(&name, None, move || {
                weak.upgrade()?.activate(&item);
                None
            });
            command.set_enabled(action["enabled"] != false);
            group.add_action(&command);
        }
        let button = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .has_frame(false)
            .tooltip_text(text(&control["actions_label"]))
            .valign(gtk::Align::Center)
            .menu_model(&menu)
            .build();
        button.insert_action_group("settings", Some(&group));
        adaptive_menu(&button, "settings", &group);
        row.add_suffix(&button);
        list.append(&row);
    }
    let action = control["add"].clone();
    let add = adw::ButtonRow::builder()
        .title(text(&action["label"]))
        .start_icon_name("list-add-symbolic")
        .sensitive(action["enabled"] != false)
        .build();
    let weak = Rc::downgrade(bridge);
    add.connect_activated(move |_| {
        if let Some(bridge) = weak.upgrade() {
            bridge.activate(&action);
        }
    });
    list.append(&add);
    list
}
