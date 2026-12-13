use super::{Accent, Choice, Command, Dialog, NumberTarget, Page};
use panko::Color;
use serde_json::{Value, json};
use shrimply_editor_state::preferences::PreferencePage;

pub struct Category {
    pub page: Page,
    pub id: String,
    pub label: String,
    pub icon: String,
    pub color: String,
}

pub struct PageLayout {
    pub width: f32,
    pub text: nori_ui::canvas::TextEnvironment,
    pub appearance: crate::app::Appearance,
    pub groups: Vec<Vec<std::ops::Range<f32>>>,
}

pub struct Panel {
    pub layout: Option<PageLayout>,
    pub category: Page,
    pub pages: Vec<Category>,
    pub(in crate::app) properties: Option<Box<super::properties::Properties>>,
    pub fields: Vec<crate::app::TextField>,
    pub groups: Vec<Group>,
    pub server_config: bool,
    pub header_action: Option<usize>,
}

pub struct Group {
    // The panel and choices are replaced together when the document changes.
    pub layer: Option<nori_ui::Layer<crate::app::Action, (crate::app::Appearance, Option<u64>)>>,
    pub header: Option<(usize, String)>,
    pub title: String,
    pub rows: Vec<Row>,
}

impl Panel {
    pub(in crate::app) fn standalone(category: Page) -> Self {
        Self {
            category,
            pages: Vec::new(),
            properties: None,
            fields: Vec::new(),
            groups: Vec::new(),
            layout: None,
            server_config: false,
            header_action: None,
        }
    }

    pub fn choices(&self) -> Vec<Choice> {
        if self.pages.is_empty() {
            return Vec::new();
        }
        let mut choices = self
            .pages
            .iter()
            .map(|p| Choice {
                selected: self.category == p.page,
                ..Choice::new(&p.label, Command::Settings(p.page))
            })
            .collect::<Vec<_>>();
        choices.push(Choice::new(
            self.search_label(),
            Command::Settings(Page::Search),
        ));
        choices
    }

    pub fn title(&self) -> &'static str {
        if matches!(self.category, Page::Shortcuts(_)) {
            return "Shortcuts";
        }
        if self.properties.as_ref().is_some_and(|p| p.is_project()) {
            "Project"
        } else if self.properties.is_some() {
            "Properties"
        } else {
            "Settings"
        }
    }

    pub fn search_label(&self) -> &'static str {
        if matches!(self.category, Page::Shortcuts(_)) {
            return "Search shortcuts";
        }
        if self.properties.as_ref().is_some_and(|p| p.is_project()) {
            "Search Project Settings"
        } else if self.properties.is_some() {
            "Search Properties"
        } else {
            "Search Settings"
        }
    }
}

impl Group {
    pub fn radios(&self) -> impl DoubleEndedIterator<Item = usize> + Clone {
        self.rows.iter().filter_map(|row| match row {
            Row::Item {
                selection: Some((index, true)),
                ..
            } => Some(*index),
            _ => None,
        })
    }
}

pub enum Row {
    Fields {
        cells: Vec<(usize, String)>,
        remove: usize,
    },
    Combo {
        title: String,
        choice: usize,
    },
    Dimensions {
        title: String,
        lock: usize,
        edits: [usize; 2],
        property: std::rc::Rc<crate::app::Property>,
        split: nori_ui::layout::FormRow,
    },
    Entry {
        title: String,
        field: usize,
        add: String,
        pills: Vec<(usize, nori_ui::canvas::Rect)>,
        height: f32,
    },
    Detail {
        label: String,
        field: usize,
        folder: Option<usize>,
        layout: nori_ui::PropertyLayout,
    },
    Artwork(ika::gpu::canvas::Bitmap),
    Action {
        choice: usize,
        subtitle: String,
        icon: &'static str,
        tooltip: &'static str,
    },
    Footer(usize),
    Add(usize),
    Item {
        title: String,
        subtitle: String,
        prefix: String,
        suffix: String,
        selection: Option<(usize, bool)>,
        menu: Option<usize>,
    },
    Loading(String),
    Spin {
        title: String,
        subtitle: String,
        edit: usize,
        steps: [usize; 2],
    },
    Setting {
        title: String,
        subtitle: String,
        controls: Vec<RowControl>,
    },
}

impl Row {
    pub(in crate::app) fn spin(
        choices: &mut Vec<Choice>,
        title: &str,
        subtitle: &str,
        key: Option<&str>,
        enabled: bool,
        config: shrimply_components_core::number::NumberConfig,
        target: NumberTarget,
    ) -> Self {
        use shrimply_components_core::number::{accepted_value, format_value};
        let value = config.fallback;
        let edit = choices.len();
        let steps = [(-1, "Decrease", "decrease"), (1, "Increase", "increase")].map(
            |(sign, label, suffix)| {
                let next = accepted_value(
                    &config,
                    value + config.drag_step * panko_core::fraction_from_integer(sign),
                );
                let mut choice =
                    Choice::new(format!("{label} {title}"), target.command(next.to_string()))
                        .enabled(enabled && value != next);
                if let Some(key) = key {
                    choice = choice.selector(format!("{key}.{suffix}"));
                }
                choice
            },
        );
        let mut choice = Choice::new(
            title,
            Command::Spin(format_value(&config, value), config, target),
        )
        .enabled(enabled);
        if let Some(key) = key {
            choice = choice.selector(key);
        }
        choices.push(choice);
        choices.extend(steps);
        Self::Spin {
            title: title.into(),
            subtitle: subtitle.into(),
            edit,
            steps: [edit + 1, edit + 2],
        }
    }
}

pub enum RowControl {
    Value(String),
    Font {
        choice: usize,
        google: bool,
    },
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
    panel_dialog(Page::Category(category), document)
}

pub(super) fn panel_dialog(category: Page, document: &Value) -> Dialog {
    let config = &document["server_config"];
    let server_config = config.is_object();
    let pages: Vec<_> = match category {
        Page::Category(_) => PreferencePage::ALL
            .into_iter()
            .map(|page| Category {
                page: Page::Category(page),
                id: format!("preferences:{}", page.id()),
                label: page.title().into(),
                icon: page.icon().into(),
                color: page.color().into(),
            })
            .collect(),
        Page::Shortcuts(_) => {
            use shrimply_editor_state::preferences::shortcuts::Scope;
            items(&document["controls"])
                .iter()
                .map(|page| {
                    let key = text(page, "id")
                        .strip_prefix("shortcuts:")
                        .expect("shortcut page id");
                    let key = std::iter::once("all")
                        .chain(Scope::ALL.map(Scope::id))
                        .find(|&id| id == key)
                        .expect("shortcut scope");
                    Category {
                        page: Page::Shortcuts(key),
                        id: text(page, "id").into(),
                        label: text(page, "label").into(),
                        icon: match text(page, "icon") {
                            "keys-symbolic" => "input-keyboard-symbolic",
                            name => name,
                        }
                        .into(),
                        color: text(page, "color").into(),
                    }
                })
                .collect()
        }
        _ => unreachable!("category document"),
    };
    let current = pages
        .iter()
        .find(|p| p.page == category)
        .expect("selected category");
    let page = items(&document["controls"])
        .iter()
        .find(|p| text(p, "id") == current.id);
    let groups = if server_config {
        items(&config["controls"])
    } else {
        page.map_or(&[][..], |p| items(&p["controls"]))
    };
    let title = if server_config {
        text(config, "title").to_owned()
    } else {
        current.label.clone()
    };
    let current_id = current.id.as_str();
    let action = &document["header_action"];
    let show_action =
        action.is_object() && (!action["category"].is_string() || action["category"] == current_id);
    let mut panel = Panel {
        category,
        pages: if server_config { Vec::new() } else { pages },
        fields: Vec::new(),
        properties: None,
        layout: None,
        groups: Vec::new(),
        server_config,
        header_action: None,
    };
    let mut choices = panel.choices();
    let mut groups = groups
        .iter()
        .filter_map(|group| {
            let mut rows = Vec::new();
            for control in items(&group["controls"]) {
                rows.extend(rows_for(control, &mut choices));
            }
            if group["id"] == "settings:copilot"
                && let Some(row) = copilot_prompt(&document["copilot_login"])
            {
                rows.extend(rows_for(&row, &mut choices));
            }
            let action = &group["header_action"];
            let header = action.is_object().then(|| {
                let index = choices.len();
                choices.push(action_choice(action));
                (index, text(action, "icon").to_owned())
            });
            (!rows.is_empty() || header.is_some()).then(|| Group {
                layer: None,
                header,
                title: text(group, "label").into(),
                rows,
            })
        })
        .collect::<Vec<_>>();
    if show_action {
        panel.header_action = Some(choices.len());
        choices.push(
            Choice::new(text(action, "label"), Command::SettingsForm(action.clone()))
                .enabled(action["enabled"] != false),
        );
    }
    if category == Page::Category(PreferencePage::Appearance) && !server_config {
        groups.push(Group {
            layer: None,
            header: None,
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
            .map(|(title, command)| Row::Setting {
                title: title.into(),
                subtitle: String::new(),
                controls: vec![push_button(
                    &mut choices,
                    Choice::new(title, command),
                    "",
                    None,
                )],
            })
            .collect(),
        });
    }
    let mut dialog = Dialog::new(title, choices);
    panel.groups = groups;
    dialog.panel = Some(panel);
    dialog
}

fn copilot_prompt(login: &Value) -> Option<Value> {
    let notice = &login["notice"];
    let (title, subtitle, actions) = if notice.is_object() {
        let mut actions = items(&notice["choices"]).to_vec();
        actions.push(json!({"label":notice["close_label"],"command":notice["command"]}));
        (text(notice, "body"), "", actions)
    } else {
        let code = login["code"].as_str()?;
        let mut actions = vec![json!({"label":login["copy_label"],"command":{"copy_code":code}})];
        if let Some(url) = login["browserLink"].as_str() {
            actions.push(json!({"label":login["browser_label"],"command":{"browser_link":url}}));
        }
        (code, text(login, "instruction"), actions)
    };
    Some(json!({"widget":"action_row","label":title,"subtitle":subtitle,"actions":actions}))
}

pub(in crate::app) fn rows_for(control: &Value, choices: &mut Vec<Choice>) -> Vec<Row> {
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
            let mut rows = items(&control["rows"])
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let label = text(item, "label");
                    let kind = text(control, "kind");
                    let radio = control["selection"] == "radio";
                    let selection = (item["select"].is_object()
                        && (radio || control["selection"] == "checkbox"))
                        .then(|| {
                            let checked = item["selected"] == true;
                            let mut command = item["select"].clone();
                            if !radio {
                                command["value"] = json!(!checked);
                            }
                            let choice = choices.len();
                            choices.push(Choice {
                                selected: checked,
                                ..Choice::new(label, Command::SettingsApply(command))
                                    .selector(format!("{kind}.{index}.select"))
                                    .enabled(item["enabled"] != false)
                            });
                            (choice, radio)
                        });
                    let details = &item["details"];
                    let mut actions = if details["choices"].is_array() {
                        items(&details["choices"]).to_vec()
                    } else if details.is_object() {
                        vec![details.clone()]
                    } else {
                        Vec::new()
                    };
                    if item["remove"].is_object() {
                        actions.push(item["remove"].clone());
                    }
                    let menu = (!actions.is_empty()).then(|| {
                        let title = text(control, "actions_label");
                        let action = choices.len();
                        choices.push(
                            Choice::new(
                                title,
                                Command::SettingsChoices(title.into(), Value::Array(actions)),
                            )
                            .selector(format!("{kind}.{index}.menu")),
                        );
                        action
                    });
                    Row::Item {
                        title: label.into(),
                        subtitle: text(item, "subtitle").into(),
                        prefix: text(item, "icon").into(),
                        suffix: text(&item["suffix"], "icon").into(),
                        selection,
                        menu,
                    }
                })
                .collect::<Vec<_>>();
            let add = &control["add"];
            if add.is_object() {
                rows.push(Row::Add(choices.len()));
                choices.push(action_choice(add));
            }
            return rows;
        }
        "loading" => return vec![Row::Loading(title.into())],
        "toggle" => {
            let choice = choices.len();
            let checked = control["selected"] == true;
            choices.push(Choice {
                selected: checked,
                ..setting(title, Command::SettingsApply(command.clone()))
            });
            vec![RowControl::Toggle { choice, checked }]
        }
        "choice" => {
            let mut items = control["choices"].clone();
            if let Some(index) = control["selected_index"].as_u64()
                && let Some(choice) = items.get_mut(index as usize)
            {
                choice["selected"] = json!(true);
            }
            vec![push_button(
                choices,
                setting(display, Command::SettingsChoices(title.into(), items)),
                "pan-down-symbolic",
                None,
            )]
        }
        "editor" if control["number"].is_object() => {
            let number = &control["number"];
            let read = |key| number[key].as_i64().expect("shared numeric setting");
            use shrimply_components_core::number::NumberConfig;
            let scaled = |key| panko_core::fraction_new(read(key), read("scale"));
            let value = scaled("value");
            let config = NumberConfig {
                minimum: scaled("minimum"),
                maximum: scaled("maximum"),
                drag_step: scaled("step"),
                digits: read("digits") as usize,
                ..NumberConfig::new(value)
            };
            return vec![Row::spin(
                choices,
                title,
                subtitle,
                key,
                enabled,
                config,
                NumberTarget::Setting(control["editor"]["command"].clone()),
            )];
        }
        "editor" if control["color"].is_object() => {
            let color: Color<u8> =
                serde_json::from_value(control["color"].clone()).expect("shared settings color");
            use shrimply_components_core::color::{color_hex, color_label};
            let choice = setting(
                &color_label(color, true),
                Command::EditColor(
                    title.into(),
                    color_hex(color, true),
                    control["editor"]["command"].clone(),
                ),
            );
            vec![push_button(choices, choice, "", Some(color))]
        }
        "font" => {
            let google = control["google"] == true;
            let choice = choices.len();
            choices.push(
                setting(display, Command::OpenFonts(display.into(), google))
                    .selector("default-text-font"),
            );
            vec![RowControl::Font { choice, google }]
        }
        "editor" if control["editor"]["shortcut"] == true => vec![push_button(
            choices,
            setting(display, Command::SettingsForm(control["editor"].clone())),
            "",
            None,
        )],
        "editor" | "button" => vec![action_button(choices, control)],
        "action_row" => items(&control["actions"])
            .iter()
            .map(|item| action_button(choices, item))
            .collect(),
        _ if !display.is_empty() => vec![RowControl::Value(display.into())],
        _ => Vec::new(),
    };
    vec![Row::Setting {
        title: title.into(),
        subtitle: subtitle.into(),
        controls,
    }]
}

pub(super) fn action_choice(action: &Value) -> Choice {
    let label = text(action, "label");
    let editor = &action["editor"];
    let command = if action["mixed_picker"].is_object() {
        Command::SettingsApply(action["mixed_picker"].clone())
    } else if editor.is_object() {
        Command::SettingsForm(editor.clone())
    } else if action["choices"].is_array() {
        Command::SettingsChoices(label.into(), action["choices"].clone())
    } else {
        Command::SettingsApply(action["command"].clone())
    };
    Choice {
        selected: action["selected"] == true,
        ..Choice::new(label, command).enabled(action["enabled"] != false)
    }
}
fn action_button(choices: &mut Vec<Choice>, action: &Value) -> RowControl {
    let choice = action_choice(action);
    let icon = text(action, "icon");
    push_button(choices, choice, icon, None)
}

pub(in crate::app) fn push_button(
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
