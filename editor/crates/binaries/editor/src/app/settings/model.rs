use super::{Choice, Command, Dialog, NumberTarget, Page};
use panko::Color;
use shrimply_editor_state::app_settings::{
    SettingId, SettingPage,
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
    pub color: Color,
}

#[derive(Default)]
pub(crate) struct HistoryGraph {
    pub scroll: nori_ui::VirtualList,
    pub lanes: Vec<HistoryLane>,
    pub rows: Vec<HistoryRow>,
    pub columns: usize,
    pub references: Vec<HistoryRef>,
    pub reveal: bool,
    pub subject: String,
    pub metadata: String,
    pub description: String,
    pub buttons: Vec<(usize, &'static str)>,
    pub status: String,
    pub changes: Vec<HistoryChange>,
}

pub(crate) type HistoryChange = (String, Option<String>, Option<String>);

pub(crate) enum HistoryRef {
    Heading(String),
    Link { choice: usize, icon: &'static str },
}

pub(crate) struct HistoryLane {
    pub column: usize,
    pub head: u64,
    pub fork: Option<u64>,
}

pub(crate) struct HistoryRow {
    pub revision: u64,
    pub lane: usize,
    pub choice: usize,
    pub toggle: Option<usize>,
    pub subject: String,
    pub subtitle: String,
    pub branch: Option<String>,
    pub checkpoint: Option<String>,
    pub more: bool,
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
            .map(|p| {
                Choice::new(&p.label, Command::Settings(p.page)).selected(self.category == p.page)
            })
            .collect::<Vec<_>>();
        choices.push(Choice::new(
            shrimply_i18n::text(self.search_label()),
            Command::Settings(Page::Search),
        ));
        choices
    }

    pub(in crate::app) fn same_page(&self, other: &Self) -> bool {
        self.category == other.category && self.server_config == other.server_config
    }

    fn labels(&self) -> (&'static str, &'static str) {
        if matches!(self.category, Page::Shortcuts(_)) {
            ("Shortcuts", "Search shortcuts")
        } else if self.properties.as_ref().is_some_and(|p| p.is_project()) {
            ("Project", "Search Project Settings")
        } else if self.properties.is_some() {
            ("Properties", "Search Properties")
        } else {
            ("Settings", "Search Settings")
        }
    }

    pub fn title(&self) -> &'static str {
        self.labels().0
    }

    pub fn search_label(&self) -> &'static str {
        self.labels().1
    }
}

impl Group {
    pub fn new(title: impl Into<String>, rows: Vec<Row>) -> Self {
        Self {
            layer: None,
            header: None,
            title: title.into(),
            rows,
        }
    }

    pub fn rows(rows: Vec<Row>) -> Self {
        Self::new(String::new(), rows)
    }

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
    Pair(Box<[Row; 2]>),
    Fields {
        cells: Vec<(usize, String)>,
        remove: usize,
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
    pub(in crate::app) fn combo(
        title: impl Into<String>,
        subtitle: impl Into<String>,
        choice: usize,
    ) -> Self {
        Self::Setting {
            title: title.into(),
            subtitle: subtitle.into(),
            controls: vec![RowControl::Button {
                choice,
                icon: String::new(),
                swatch: None,
            }],
        }
    }

    pub(in crate::app) fn toggle(
        title: impl Into<String>,
        subtitle: impl Into<String>,
        choice: usize,
        checked: bool,
    ) -> Self {
        Self::Setting {
            title: title.into(),
            subtitle: subtitle.into(),
            controls: vec![RowControl::Toggle { choice, checked }],
        }
    }

    pub(in crate::app) fn entry(title: impl Into<String>, field: usize) -> Self {
        Self::Entry {
            title: title.into(),
            field,
            add: String::new(),
            pills: Vec::new(),
            height: 0.,
        }
    }

    pub(in crate::app) fn spin(
        choices: &mut Vec<Choice>,
        title: &str,
        subtitle: &str,
        key: Option<&str>,
        enabled: bool,
        config: shrimply_nori_components::number::NumberConfig,
        target: NumberTarget,
    ) -> Self {
        use shrimply_nori_components::number::{accepted_value, format_value};
        let value = config.fallback;
        let edit = choices.len();
        let steps = [
            (-1, "Decrease %{label}", "decrease"),
            (1, "Increase %{label}", "increase"),
        ]
        .map(|(sign, label, suffix)| {
            let next = accepted_value(
                &config,
                value + config.drag_step * panko_core::fraction_from_integer(sign),
            );
            let mut choice = Choice::new(
                shrimply_i18n::text_args(label, &[("label", title.to_owned())]),
                target.command(next.to_string()),
            )
            .enabled(enabled && value != next);
            if let Some(key) = key {
                choice = choice.selector(format!("{key}.{suffix}"));
            }
            choice
        });
        let choice = Choice::new(
            title,
            Command::Spin(format_value(&config, value), config, target),
        )
        .enabled(enabled)
        .maybe_selector(key);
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

pub(in crate::app) fn panel_dialog(category: Page, document: &SettingsDocument) -> Dialog {
    let server_config = document.server_config.is_some();
    let pages: Vec<_> = match category {
        Page::Category(_) => SettingPage::ALL
            .into_iter()
            .map(|page| Category {
                page: Page::Category(page),
                id: format!("preferences:{}", page.id()),
                label: shrimply_i18n::text(page.title()).into_owned(),
                icon: page.icon().into(),
                color: page.color(),
            })
            .collect(),
        Page::Shortcuts(_) => {
            use crate::app::shortcuts::Scope;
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
                        color: page.color,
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
        pages: if server_config { Vec::new() } else { pages },
        server_config,
        ..Panel::standalone(category)
    };
    let mut choices = panel.choices();
    let mut groups: Vec<_> = source_groups
        .iter()
        .filter_map(|group| {
            let mut rows = Vec::new();
            for row in &group.rows {
                let mut built = rows_for(row, &mut choices);
                if [
                    SettingId::TimelineWheelAxis,
                    SettingId::TimelineTrackpadAxes,
                ]
                .iter()
                .any(|id| row.selector.as_deref() == Some(id.key()))
                {
                    let direction = rows.pop().expect("scroll direction precedes axes");
                    let axes = built.pop().expect("scroll axes selector");
                    rows.push(Row::Pair(Box::new([direction, axes])));
                } else {
                    rows.extend(built);
                }
            }
            if group.id == "settings:copilot"
                && let Some(login) = &document.copilot_login
                && let Some(row) = copilot_prompt(login)
            {
                rows.extend(rows_for(&row, &mut choices));
            }
            let header = group.header_action.as_ref().map(|action| {
                (
                    action_choice(action).push_to(&mut choices),
                    action.icon.clone(),
                )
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
        panel.header_action = Some(action_choice(&header.action).push_to(&mut choices));
    }
    if category == Page::Category(SettingPage::Appearance) && !server_config {
        groups.push(Group::new(
            shrimply_i18n::text("Interface"),
            [
                ("Window Style", Command::Settings(Page::Theme)),
                ("Color Scheme", Command::Settings(Page::ColorScheme)),
                ("Theme Color", Command::ThemeColor),
                ("Code Theme", Command::Settings(Page::CodeTheme)),
            ]
            .into_iter()
            .map(|(title, command)| {
                let title = shrimply_i18n::text(title);
                Row::combo(
                    title.as_ref(),
                    "",
                    Choice::new(title.as_ref(), command).push_to(&mut choices),
                )
            })
            .collect(),
        ));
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
            SettingsCommand::CopyCode(code.to_owned()),
        )];
        if let Some(url) = &login.browser_link {
            actions.push(SettingsAction::command(
                &login.browser_label,
                SettingsCommand::OpenBrowserLink(url.clone()),
            ));
        }
        (code.to_owned(), login.instruction.clone(), actions)
    };
    Some(SettingsRow::actions(label, subtitle, actions))
}

fn rows_for(row: &SettingsRow, choices: &mut Vec<Choice>) -> Vec<Row> {
    let setting = |label: &str, command| {
        Choice::new(label, command)
            .enabled(row.enabled)
            .maybe_selector(row.selector.as_deref())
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
                        let choice = Choice::new(&item.label, Command::SettingsApply(cmd.clone()))
                            .selected(item.selected)
                            .selector(format!("{kind}.{index}.select"))
                            .enabled(item.enabled)
                            .push_to(choices);
                        (choice, *radio)
                    });
                    let menu = (!item.actions.is_empty()).then(|| {
                        let items = item.actions.iter().map(action_choice).collect();
                        Choice::new(actions_label, Command::Options(items))
                            .selector(format!("{kind}.{index}.menu"))
                            .push_to(choices)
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
                built.push(Row::Add(action_choice(add).push_to(choices)));
            }
            return built;
        }
        ControlKind::Loading => return vec![Row::Loading(row.label.clone())],
        ControlKind::Number { id, value, range } => {
            use shrimply_nori_components::number::NumberConfig;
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
                NumberTarget::Setting(*id),
            )];
        }
        ControlKind::Toggle { selected, command } => {
            let choice = setting(&row.label, Command::SettingsApply(command.clone()))
                .selected(*selected)
                .push_to(choices);
            return vec![Row::toggle(&row.label, &row.subtitle, choice, *selected)];
        }
        ControlKind::Choice {
            display,
            selected,
            choices: options,
        } => {
            let items = options
                .iter()
                .enumerate()
                .map(|(i, option)| action_choice(option).selected(*selected == Some(i)))
                .collect();
            let choice = setting(display, Command::Options(items)).push_to(choices);
            return vec![Row::combo(&row.label, &row.subtitle, choice)];
        }
        ControlKind::Color { id, color } => vec![push_button(
            choices,
            setting(
                &shrimply_nori_components::color::color_label(*color, true),
                Command::EditColor(row.label.clone(), *color, *id),
            ),
            "",
            Some(*color),
        )],
        ControlKind::Font { display, google } => {
            let choice = Choice::new(display, Command::OpenFonts(display.clone(), *google))
                .enabled(row.enabled)
                .selector("default-text-font")
                .push_to(choices);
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
        ActionTarget::Command(command) => Command::SettingsApply(command.clone()),
        ActionTarget::Form(form) => Command::SettingsForm(form.clone()),
    };
    Choice::new(&action.label, command).enabled(action.enabled)
}

pub(in crate::app) fn push_button(
    choices: &mut Vec<Choice>,
    choice: Choice,
    icon: &str,
    swatch: Option<Color<u8>>,
) -> RowControl {
    RowControl::Button {
        choice: choice.push_to(choices),
        icon: icon.into(),
        swatch,
    }
}
