use super::{Accent, Choice, Command, Dialog, NumberTarget, Page};
use panko::Color;
use serde_json::Value;
use shrimply_editor_state::preferences::{
    PreferencePage,
    remote::{
        ActionTarget, ControlKind, CopilotLogin, FormTarget, SettingsAction, SettingsCommand,
        SettingsDocument, SettingsRow,
    },
};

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

pub fn dialog(category: PreferencePage, document: &SettingsDocument) -> Dialog {
    panel_dialog(Page::Category(category), document)
}

pub(super) fn panel_dialog(category: Page, document: &SettingsDocument) -> Dialog {
    let server_config = document.server_config.is_some();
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
            document
                .pages
                .iter()
                .map(|page| {
                    let key = page
                        .id
                        .strip_prefix("shortcuts:")
                        .expect("shortcut page id");
                    let key = std::iter::once("all")
                        .chain(Scope::ALL.map(Scope::id))
                        .find(|&id| id == key)
                        .expect("shortcut scope");
                    Category {
                        page: Page::Shortcuts(key),
                        id: page.id.clone(),
                        label: page.label.clone(),
                        icon: match page.icon.as_str() {
                            "keys-symbolic" => "input-keyboard-symbolic",
                            name => name,
                        }
                        .into(),
                        color: page.color.clone(),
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
    let source_groups = if let Some(config) = &document.server_config {
        config.groups.as_slice()
    } else {
        document
            .pages
            .iter()
            .find(|p| p.id == current.id)
            .map_or(&[][..], |p| p.groups.as_slice())
    };
    let title = document
        .server_config
        .as_ref()
        .map_or_else(|| current.label.clone(), |config| config.title.clone());
    let current_id = current.id.clone();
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
    let mut groups: Vec<_> = source_groups
        .iter()
        .filter_map(|group| {
            let mut rows = Vec::new();
            for row in &group.rows {
                rows.extend(rows_for_typed(row, &mut choices));
            }
            if group.id == "settings:copilot"
                && let Some(login) = &document.copilot_login
                && let Some(row) = copilot_prompt(login)
            {
                rows.extend(rows_for_typed(&row, &mut choices));
            }
            let header = group.header_action.as_ref().map(|action| {
                let index = choices.len();
                choices.push(action_choice(action));
                (index, action.icon.clone())
            });
            (!rows.is_empty() || header.is_some()).then(|| Group {
                layer: None,
                header,
                title: group.label.clone(),
                rows,
            })
        })
        .collect();
    if let Some(header) = &document.header_action
        && header.category.as_deref().is_none_or(|id| id == current_id)
    {
        panel.header_action = Some(choices.len());
        choices.push(action_choice(&header.action));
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

fn copilot_prompt(login: &CopilotLogin) -> Option<SettingsRow> {
    let (label, subtitle, actions) = if let Some(notice) = &login.notice {
        let mut actions = notice.choices.clone();
        actions.push(SettingsAction::command(
            &notice.close_label,
            notice.close_command.clone(),
        ));
        (notice.body.clone(), String::new(), actions)
    } else {
        let code = login.code.as_deref()?;
        let mut actions = vec![SettingsAction::command(
            &login.copy_label,
            SettingsCommand::CopyCode {
                code: code.to_owned(),
            },
        )];
        if let Some(url) = &login.browser_link {
            actions.push(SettingsAction::command(
                &login.browser_label,
                SettingsCommand::OpenBrowserLink { url: url.clone() },
            ));
        }
        (code.to_owned(), login.instruction.clone(), actions)
    };
    Some(SettingsRow::actions(label, subtitle, actions))
}

fn with_selector(choice: Choice, selector: Option<&str>) -> Choice {
    match selector {
        Some(key) => choice.selector(key),
        None => choice,
    }
}

fn rows_for_typed(row: &SettingsRow, choices: &mut Vec<Choice>) -> Vec<Row> {
    let setting = |label: &str, command| {
        with_selector(
            Choice::new(label, command).enabled(row.enabled),
            row.selector.as_deref(),
        )
    };
    let controls = match &row.kind {
        ControlKind::List {
            kind,
            radio,
            actions_label,
            rows,
            add,
        } => {
            let mut built: Vec<_> = rows
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let selection = item.select.as_ref().map(|cmd| {
                        let choice = choices.len();
                        choices.push(Choice {
                            selected: item.selected,
                            ..Choice::new(&item.label, Command::SettingsApply(cmd.to_value()))
                                .selector(format!("{kind}.{index}.select"))
                                .enabled(item.enabled)
                        });
                        (choice, *radio)
                    });
                    let menu = (!item.actions.is_empty()).then(|| {
                        let items = item.actions.iter().map(action_choice).collect();
                        let action = choices.len();
                        choices.push(
                            Choice::new(
                                actions_label,
                                Command::SettingsChoices(actions_label.clone(), items),
                            )
                            .selector(format!("{kind}.{index}.menu")),
                        );
                        action
                    });
                    Row::Item {
                        title: item.label.clone(),
                        subtitle: item.subtitle.clone(),
                        prefix: item.icon.clone(),
                        suffix: item.suffix_icon.clone(),
                        selection,
                        menu,
                    }
                })
                .collect();
            if let Some(add) = add {
                built.push(Row::Add(choices.len()));
                choices.push(action_choice(add));
            }
            return built;
        }
        ControlKind::Loading => return vec![Row::Loading(row.label.clone())],
        ControlKind::Number { id, value, range } => {
            use shrimply_components_core::number::NumberConfig;
            let scaled = |n| panko_core::fraction_new(n, range.scale);
            let config = NumberConfig {
                minimum: scaled(range.minimum),
                maximum: scaled(range.maximum),
                drag_step: scaled(range.step),
                digits: match range.scale {
                    1 => 0,
                    10 => 1,
                    _ => 2,
                },
                ..NumberConfig::new(scaled(*value))
            };
            return vec![Row::spin(
                choices,
                &row.label,
                &row.subtitle,
                Some(id.key()),
                row.enabled,
                config,
                NumberTarget::Preference(*id),
            )];
        }
        ControlKind::Toggle { selected, command } => {
            let choice = choices.len();
            choices.push(Choice {
                selected: *selected,
                ..setting(&row.label, Command::SettingsApply(command.to_value()))
            });
            vec![RowControl::Toggle {
                choice,
                checked: *selected,
            }]
        }
        ControlKind::Choice {
            display,
            selected,
            choices: options,
        } => {
            let items = options
                .iter()
                .enumerate()
                .map(|(i, option)| Choice {
                    selected: *selected == Some(i),
                    ..action_choice(option)
                })
                .collect();
            vec![push_button(
                choices,
                setting(display, Command::SettingsChoices(row.label.clone(), items)),
                "pan-down-symbolic",
                None,
            )]
        }
        ControlKind::Color { id, color } => vec![push_button(
            choices,
            setting(
                &shrimply_components_core::color::color_label(*color, true),
                Command::EditColor(row.label.clone(), *color, *id),
            ),
            "",
            Some(*color),
        )],
        ControlKind::Font { display, google } => {
            let choice = choices.len();
            choices.push(
                Choice::new(display, Command::OpenFonts(display.clone(), *google))
                    .enabled(row.enabled)
                    .selector("default-text-font"),
            );
            vec![RowControl::Font {
                choice,
                google: *google,
            }]
        }
        ControlKind::Shortcut { display, prompt } => vec![push_button(
            choices,
            setting(
                display,
                Command::SettingsForm(FormTarget::Shortcut(prompt.clone())),
            ),
            "",
            None,
        )],
        ControlKind::Actions(actions) => actions
            .iter()
            .map(|a| push_button(choices, action_choice(a), &a.icon, None))
            .collect(),
        ControlKind::Text(display) if !display.is_empty() => {
            vec![RowControl::Value(display.clone())]
        }
        ControlKind::Text(_) => Vec::new(),
    };
    vec![Row::Setting {
        title: row.label.clone(),
        subtitle: row.subtitle.clone(),
        controls,
    }]
}

pub(super) fn action_choice(action: &SettingsAction) -> Choice {
    let command = match &action.target {
        ActionTarget::Command(command) => Command::SettingsApply(command.to_value()),
        ActionTarget::Form(form) => Command::SettingsForm(form.clone()),
    };
    Choice::new(&action.label, command).enabled(action.enabled)
}

/// Adapts JSON export schema rows (`toggle`, `choice`, `number` editor) for `app/export.rs`.
pub(in crate::app) fn rows_for(control: &Value, choices: &mut Vec<Choice>) -> Vec<Row> {
    let title = text(control, "label");
    let subtitle = text(control, "subtitle");
    let enabled = control["enabled"] != false;
    let display = text(control, "display");
    let command = &control["command"];
    let key = command["key"]
        .as_str()
        .or_else(|| control["editor"]["command"]["key"].as_str());
    let setting = |label: &str, cmd| with_selector(Choice::new(label, cmd).enabled(enabled), key);
    let controls = match text(control, "widget") {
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
            let selected_index = control["selected_index"].as_u64().map(|n| n as usize);
            let options = items(&control["choices"])
                .iter()
                .enumerate()
                .map(|(index, item)| Choice {
                    selected: item["selected"] == true || selected_index == Some(index),
                    ..Choice::new(
                        text(item, "label"),
                        Command::SettingsApply(item["command"].clone()),
                    )
                    .enabled(item["enabled"] != false)
                })
                .collect();
            vec![push_button(
                choices,
                setting(display, Command::SettingsChoices(title.into(), options)),
                "pan-down-symbolic",
                None,
            )]
        }
        "editor" if control["number"].is_object() => {
            let number = &control["number"];
            let read = |field| number[field].as_i64().expect("shared numeric setting");
            let scaled = |field| panko_core::fraction_new(read(field), read("scale"));
            let config = shrimply_components_core::number::NumberConfig {
                minimum: scaled("minimum"),
                maximum: scaled("maximum"),
                drag_step: scaled("step"),
                digits: read("digits") as usize,
                ..shrimply_components_core::number::NumberConfig::new(scaled("value"))
            };
            return vec![Row::spin(
                choices,
                title,
                subtitle,
                key,
                enabled,
                config,
                NumberTarget::Export(control["editor"]["command"].clone()),
            )];
        }
        _ if !display.is_empty() => vec![RowControl::Value(display.into())],
        _ => Vec::new(),
    };
    vec![Row::Setting {
        title: title.into(),
        subtitle: subtitle.into(),
        controls,
    }]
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
