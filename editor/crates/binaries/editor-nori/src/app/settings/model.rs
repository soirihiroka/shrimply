use super::{Accent, Choice, Command, Dialog, Input, Page};
use panko::Color;
use serde_json::{Value, json};
use shrimply_editor_state::preferences::PreferencePage;

pub struct Panel {
    pub category: PreferencePage,
    pub groups: Vec<Group>,
    pub server_config: bool,
}

pub struct Group {
    pub title: String,
    pub rows: Vec<Row>,
}

pub struct Row {
    pub title: String,
    pub subtitle: String,
    pub controls: Vec<RowControl>,
}

pub enum RowControl {
    Value(String),
    Button {
        choice: usize,
        icon: String,
        swatch: Option<Color<u8>>,
    },
    Toggle {
        choice: usize,
        checked: bool,
    },
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

pub fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub fn dialog(category: PreferencePage, document: &Value) -> Dialog {
    let config = &document["server_config"];
    let server_config = config.is_object();
    let page = items(&document["controls"])
        .iter()
        .find(|page| text(page, "id").strip_prefix("preferences:") == Some(category.id()));
    let groups = if server_config {
        items(&config["controls"])
    } else {
        page.map_or(&[][..], |page| items(&page["controls"]))
    };
    let title = if server_config {
        text(config, "title")
    } else {
        category.title()
    };
    let mut choices = PreferencePage::ALL
        .into_iter()
        .map(|page| Choice {
            selected: page == category,
            ..Choice::new(page.title(), Command::Settings(Page::Category(page)))
        })
        .collect::<Vec<_>>();
    choices.push(Choice::new(
        "Search Settings",
        Command::Settings(Page::Search),
    ));

    let mut groups = groups
        .iter()
        .filter_map(|group| {
            let mut rows = Vec::new();
            for control in items(&group["controls"]) {
                rows.extend(rows_for(control, &mut choices));
            }
            if group["header_action"].is_object() {
                let action = &group["header_action"];
                rows.push(Row {
                    title: text(action, "label").into(),
                    subtitle: String::new(),
                    controls: vec![action_button(&mut choices, action, "go-next-symbolic")],
                });
            }
            (!rows.is_empty()).then(|| Group {
                title: text(group, "label").into(),
                rows,
            })
        })
        .collect::<Vec<_>>();
    if category == PreferencePage::Appearance && !server_config {
        groups.push(Group {
            title: "Interface".into(),
            rows: [
                ("Window Style", Command::Settings(Page::Theme)),
                ("Color Scheme", Command::Settings(Page::ColorScheme)),
                ("Primary Color", Command::ThemeColor(Accent::Primary)),
                (
                    "Material Palette Seed",
                    Command::ThemeColor(Accent::MaterialSeed),
                ),
            ]
            .into_iter()
            .map(|(title, command)| Row {
                title: title.into(),
                subtitle: String::new(),
                controls: vec![push_button(
                    &mut choices,
                    Choice::new(title, command),
                    "go-next-symbolic",
                    None,
                )],
            })
            .collect(),
        });
    }
    let mut dialog = Dialog::new(title, choices);
    dialog.panel = Some(Panel {
        category,
        groups,
        server_config,
    });
    dialog
}

fn rows_for(control: &Value, choices: &mut Vec<Choice>) -> Vec<Row> {
    let title = text(control, "label");
    let subtitle = text(control, "subtitle");
    let enabled = control["enabled"] != false;
    let display = text(control, "display");
    let command = &control["command"];
    let key = command["key"]
        .as_str()
        .or_else(|| control["editor"]["command"]["key"].as_str());
    let setting = |label: &str, command| {
        let choice = Choice::new(label, command).enabled(enabled);
        if let Some(key) = key {
            choice.selector(key)
        } else {
            choice
        }
    };
    let controls = match text(control, "widget") {
        "settings_list" => {
            let mut rows =
                items(&control["rows"])
                    .iter()
                    .map(|item| {
                        let label = text(item, "label");
                        let select = &item["select"];
                        let mut actions = Vec::new();
                        if select.is_object() {
                            let choice = choices.len();
                            let checked = item["selected"] == true;
                            let mut command = select.clone();
                            if control["selection"] == "checkbox" {
                                command["value"] = json!(!checked);
                            }
                            choices.push(
                                Choice::new(label, Command::SettingsApply(command))
                                    .enabled(item["enabled"] != false),
                            );
                            actions.push(RowControl::Toggle { choice, checked });
                        }
                        for action in [&item["details"], &item["remove"]] {
                            if action["choices"].is_array() {
                                actions.extend(items(&action["choices"]).iter().map(|action| {
                                    action_button(choices, action, "go-next-symbolic")
                                }));
                            } else if action.is_object() {
                                actions.push(action_button(choices, action, "go-next-symbolic"));
                            }
                        }
                        Row {
                            title: label.into(),
                            subtitle: text(item, "subtitle").into(),
                            controls: actions,
                        }
                    })
                    .collect::<Vec<_>>();
            let add = &control["add"];
            if add.is_object() {
                rows.push(Row {
                    title: text(add, "label").into(),
                    subtitle: String::new(),
                    controls: vec![action_button(choices, add, "list-add-symbolic")],
                });
            }
            return rows;
        }
        "toggle" => {
            let choice = choices.len();
            let checked = control["selected"] == true;
            choices.push(Choice {
                selected: checked,
                ..setting(title, Command::SettingsApply(command.clone()))
            });
            vec![RowControl::Toggle { choice, checked }]
        }
        "choice" => vec![push_button(
            choices,
            setting(
                display,
                Command::SettingsChoices(title.into(), control["choices"].clone()),
            ),
            "pan-down-symbolic",
            None,
        )],
        "editor" if control["number"].is_object() => {
            let number = &control["number"];
            let read = |key| number[key].as_i64().expect("shared numeric setting");
            let value = read("value");
            let step = read("step");
            let scale = read("scale");
            let step_button =
                |choices: &mut Vec<Choice>, delta: i64, label: &str, icon: &str, suffix: &str| {
                    let next = (value + delta).clamp(read("minimum"), read("maximum"));
                    let mut request = control["editor"]["command"].clone();
                    request["values"] = json!([panko_core::fraction_new(next, scale).to_string()]);
                    let mut choice =
                        Choice::new(format!("{label} {title}"), Command::SettingsApply(request))
                            .enabled(enabled && value != next);
                    if let Some(key) = key {
                        choice = choice.selector(format!("{key}.{suffix}"));
                    }
                    push_button(choices, choice, icon, None)
                };
            vec![
                RowControl::Value(display.into()),
                step_button(
                    choices,
                    -step,
                    "Decrease",
                    "list-remove-symbolic",
                    "decrease",
                ),
                step_button(choices, step, "Increase", "list-add-symbolic", "increase"),
            ]
        }
        "editor" if control["color"].is_object() => {
            let color: Color<u8> =
                serde_json::from_value(control["color"].clone()).expect("shared settings color");
            let value = format!(
                "#{:02X}{:02X}{:02X}{:02X}",
                color.r, color.g, color.b, color.a
            );
            let choice = setting(
                &value,
                Command::SettingsEditor(
                    title.into(),
                    value.clone(),
                    control["editor"]["command"].clone(),
                    Input::Color,
                ),
            );
            vec![push_button(choices, choice, "", Some(color))]
        }
        "font" => vec![push_button(
            choices,
            setting(
                display,
                Command::SettingsEditor(
                    title.into(),
                    display.into(),
                    Value::Null,
                    Input::FontFamily,
                ),
            ),
            "document-open-symbolic",
            None,
        )],
        "editor" | "button" => vec![action_button(choices, control, "go-next-symbolic")],
        "action_row" => items(&control["actions"])
            .iter()
            .map(|item| action_button(choices, item, "go-next-symbolic"))
            .collect(),
        _ if !display.is_empty() => vec![RowControl::Value(display.into())],
        _ => Vec::new(),
    };
    vec![Row {
        title: title.into(),
        subtitle: subtitle.into(),
        controls,
    }]
}

fn action_button(choices: &mut Vec<Choice>, action: &Value, fallback: &str) -> RowControl {
    let label = text(action, "label");
    let editor = &action["editor"];
    let command = if editor.is_object() {
        let title = text(editor, "title");
        let field = &editor["fields"][0];
        Command::SettingsEditor(
            title.into(),
            text(field, "value").into(),
            editor["command"].clone(),
            Input::Value,
        )
    } else if action["choices"].is_array() {
        Command::SettingsChoices(label.into(), action["choices"].clone())
    } else {
        Command::SettingsApply(action["command"].clone())
    };
    let choice = Choice::new(label, command).enabled(action["enabled"] != false);
    let icon = action["icon"].as_str().unwrap_or(fallback);
    push_button(choices, choice, icon, None)
}

fn push_button(
    choices: &mut Vec<Choice>,
    choice: Choice,
    icon: &str,
    swatch: Option<Color<u8>>,
) -> RowControl {
    let index = choices.len();
    choices.push(choice);
    RowControl::Button {
        choice: index,
        icon: icon.into(),
        swatch,
    }
}
