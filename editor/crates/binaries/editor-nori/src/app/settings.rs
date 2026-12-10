mod model;

use super::*;
use preferences::PreferencePage;
use serde_json::{Value, json};
use std::borrow::Cow;

pub(crate) use model::{Panel, Row as SettingRow, RowControl};

impl Choice {
    pub(crate) fn combo(&self) -> bool {
        match self.action {
            ChoiceAction::Run(Command::Settings(page)) => page.is_dropdown(),
            ChoiceAction::Run(Command::SettingsChoices(..)) => true,
            _ => false,
        }
    }
    pub(crate) fn setting_value(
        &self,
        appearance: Appearance,
    ) -> (Cow<'_, str>, Option<Color<u8>>) {
        match self.action {
            ChoiceAction::Run(Command::Settings(Page::Theme)) => {
                (appearance.style.label().into(), None)
            }
            ChoiceAction::Run(Command::Settings(Page::ColorScheme)) => (
                match appearance.dark_override {
                    None => "System",
                    Some(false) => "Light",
                    Some(true) => "Dark",
                }
                .into(),
                None,
            ),
            ChoiceAction::Run(Command::ThemeColor(Accent::MaterialSeed))
                if appearance.colors.material_seed.is_none()
                    && appearance.system_accent.is_some() =>
            {
                ("System".into(), appearance.system_accent)
            }
            ChoiceAction::Run(Command::ThemeColor(accent)) => (
                format_color(appearance.colors, accent).into(),
                match accent {
                    Accent::Primary => appearance.colors.primary,
                    Accent::MaterialSeed => appearance.colors.material_seed,
                },
            ),
            _ => (self.label.as_str().into(), None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Category(PreferencePage),
    Theme,
    ColorScheme,
    Search,
}

impl Page {
    pub fn is_dropdown(self) -> bool {
        matches!(self, Self::Theme | Self::ColorScheme)
    }
    pub const fn id(self) -> &'static str {
        match self {
            Self::Category(PreferencePage::Appearance) => "appearance",
            Self::Category(PreferencePage::Performance) => "performance",
            Self::Category(PreferencePage::Cache) => "cache",
            Self::Category(PreferencePage::Trust) => "trust",
            Self::Category(PreferencePage::Integrations) => "integrations",
            Self::Category(PreferencePage::Servers) => "servers",
            Self::Theme => "window-style",
            Self::ColorScheme => "color-scheme",
            Self::Search => "search-settings",
        }
    }
}

pub(crate) struct SettingsDropdown {
    pub(crate) anchor: Action,
    pub(crate) choices: Vec<Choice>,
    pub(crate) state: nori_ui::DropdownState,
    pub(crate) opened: Instant,
    pub(crate) closed: Option<Instant>,
}

pub(crate) struct SettingsSearchResult {
    pub label: String,
    pub context: String,
    pub icon: String,
    page: PreferencePage,
    section: usize,
}

#[derive(Clone, Copy)]
pub enum Accent {
    Primary,
    MaterialSeed,
}

impl Accent {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Primary => "primary-color",
            Self::MaterialSeed => "material-seed",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Primary => "Primary Color",
            Self::MaterialSeed => "Material Palette Seed",
        }
    }
}

#[derive(Clone)]
pub enum Input {
    Color,
    Value,
    FontFamily,
    Path,
}

#[derive(Default)]
pub(super) struct Settings {
    bridge: shrimply_settings_ffi::Preferences,
    page: Option<PreferencePage>,
    pub(super) offset: f32,
    cancel_path: Option<Value>,
    active_font_request: Option<u64>,
    next_font_request: u64,
}

impl App {
    fn settings_store(&self) -> preferences::SharedPreferences {
        match &self.screen {
            Screen::Editor(editor) => editor.session.preferences.clone(),
            _ => self.preferences.clone(),
        }
    }

    pub(super) fn show_settings(&mut self, page: Page) {
        let store = self.settings_store();
        let mut dialog = match page {
            Page::Category(category) => {
                if self
                    .dialog
                    .as_ref()
                    .and_then(|dialog| dialog.panel.as_ref())
                    .is_some_and(|panel| panel.server_config)
                    && let Err(error) = self
                        .settings
                        .bridge
                        .apply(&store, &json!({"action":"server_config_close"}))
                {
                    self.report(error);
                    return;
                }
                if self.settings.page != Some(category) {
                    self.settings.offset = 0.0;
                }
                self.settings.page = Some(category);
                let document = self.settings.bridge.snapshot(&store);
                model::dialog(category, &document)
            }
            Page::Theme => {
                let choices = Style::ALL
                    .into_iter()
                    .map(|style| {
                        self.appearance_choice(style.label(), AppearanceSelection::Style(style))
                    })
                    .collect();
                self.open_settings_dropdown(page, choices);
                return;
            }
            Page::ColorScheme => {
                let choices = [
                    ("System", None),
                    ("Light", Some(false)),
                    ("Dark", Some(true)),
                ]
                .into_iter()
                .map(|(label, mode)| {
                    self.appearance_choice(label, AppearanceSelection::ColorScheme(mode))
                })
                .collect();
                self.open_settings_dropdown(page, choices);
                return;
            }
            Page::Search => {
                self.toggle_settings_search();
                return;
            }
        };
        if dialog.panel.is_some() {
            self.restore_settings_panel(&mut dialog);
        }
        self.dialog = Some(dialog);
    }

    pub(super) fn toggle_settings_search(&mut self) {
        if let Some(dialog) = self.dialog.as_mut().filter(|dialog| dialog.panel.is_some()) {
            if dialog.input.take().is_none() {
                dialog.input = Some(TextField::new(String::new()));
            }
            dialog.search_query.clear();
            dialog.search_results.clear();
            self.controls.focus(None);
        }
    }

    pub(super) fn update_settings_search(&mut self) {
        let Some(dialog) = self.dialog.as_ref().filter(|dialog| dialog.panel.is_some()) else {
            return;
        };
        let Some(query) = dialog.input.as_ref().map(TextField::text) else {
            return;
        };
        if query == dialog.search_query {
            return;
        }
        let query = query.to_owned();
        let store = self.settings_store();
        let Ok(document) = self
            .settings
            .bridge
            .apply(&store, &json!({"action":"category_search","query":query}))
        else {
            return;
        };
        let dialog = self.dialog.as_mut().expect("open settings panel");
        dialog.search_query = query;
        dialog.search_results = model::items(&document["search_results"])
            .iter()
            .filter_map(|result| {
                let id = result["category"].as_str()?.strip_prefix("preferences:")?;
                let page = PreferencePage::ALL
                    .into_iter()
                    .find(|page| page.id() == id)?;
                Some(SettingsSearchResult {
                    label: model::text(result, "label").into(),
                    context: model::text(result, "context").into(),
                    icon: model::text(result, "icon").into(),
                    page,
                    section: result["section"].as_u64().unwrap_or(0) as usize,
                })
            })
            .collect();
    }

    pub(super) fn select_settings_search_result(&mut self, index: usize) {
        if let Some(result) = self
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.search_results.get(index))
        {
            let (page, section) = (result.page, result.section);
            self.show_settings_result(page, section);
        }
    }

    fn open_settings_dropdown(&mut self, page: Page, choices: Vec<Choice>) {
        let Some(anchor) = self.dialog.as_ref().and_then(|dialog| dialog.choices.iter().position(|choice| matches!(choice.action, ChoiceAction::Run(Command::Settings(candidate)) if candidate == page))) else { return; };
        self.present_settings_dropdown(Action::Choice(anchor), choices);
    }

    pub(super) fn present_settings_dropdown(&mut self, anchor: Action, choices: Vec<Choice>) {
        let mut state = nori_ui::DropdownState::default();
        if let Some(index) = choices
            .iter()
            .position(|choice| choice.is_selected(self.appearance()))
        {
            state.highlight(index);
        }
        self.dropdown = Some(SettingsDropdown {
            anchor,
            choices,
            state,
            opened: Instant::now(),
            closed: None,
        });
    }

    pub(super) fn close_settings_dropdown(&mut self) -> bool {
        let Some(popup) = self
            .dropdown
            .as_mut()
            .filter(|popup| popup.closed.is_none())
        else {
            return false;
        };
        popup.closed = Some(Instant::now());
        self.restore_dropdown_focus = Some(popup.anchor);
        self.controls.dispatch(nori_ui::ControlEvent::Cancel);
        true
    }

    pub(super) fn choose_settings_dropdown(&mut self, index: usize) -> Option<ChoiceAction> {
        let action = self
            .dropdown
            .as_ref()?
            .choices
            .get(index)
            .filter(|choice| choice.enabled)?
            .action
            .clone();
        self.close_settings_dropdown().then_some(action)
    }

    fn appearance_choice(&self, label: &str, selection: AppearanceSelection) -> Choice {
        let store = self.preferences.clone();
        let appearance = self.set_appearance.clone();
        let proxy = self.proxy.clone();
        let (key, value) = match selection {
            AppearanceSelection::Style(style) => (NoriAppearance::Style, style.id()),
            AppearanceSelection::ColorScheme(mode) => (
                NoriAppearance::ColorScheme,
                match mode {
                    None => "system",
                    Some(false) => "light",
                    Some(true) => "dark",
                },
            ),
        };
        Choice::appearance(label, value, selection, move || {
            if let Err(error) = preferences::set_nori_appearance(&store, key, value) {
                let _ = proxy.send_event(Event::SettingsError(error));
                return;
            }
            appearance.update(|current| match selection {
                AppearanceSelection::Style(style) => Appearance { style, ..*current },
                AppearanceSelection::ColorScheme(mode) => Appearance {
                    dark_override: mode,
                    ..*current
                },
            });
        })
    }

    pub(super) fn settings_apply(&mut self, request: Value) -> Result<(), String> {
        let store = self.settings_store();
        let document = self.settings.bridge.apply(&store, &request)?;
        let category = self.settings.page.unwrap_or(PreferencePage::Appearance);
        let picker = &document["source_picker"];
        if picker.is_object() {
            self.settings.cancel_path = Some(picker["cancel"].clone());
            self.open_settings_editor(
                model::text(picker, "title").into(),
                String::new(),
                picker["complete"].clone(),
                Input::Path,
            );
            return Ok(());
        }
        self.settings.cancel_path = None;
        let mut dialog = model::dialog(category, &document);
        self.restore_settings_panel(&mut dialog);
        self.dialog = Some(dialog);
        Ok(())
    }

    fn restore_settings_panel(&mut self, dialog: &mut Dialog) {
        dialog.settings_scroll = self.settings.offset;
        if let Some(root) = self.modal_parents.first() {
            dialog.opened_at = root.opened_at;
            self.modal_parents.clear();
        }
    }

    pub(super) fn poll_settings(&mut self) -> bool {
        if self.pointer.pressed
            || !self.settings.bridge.has_pending_changes()
            || !self
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.panel.is_some())
        {
            return false;
        }
        let store = self.settings_store();
        let previous = self.dialog.as_ref().expect("open settings panel");
        let page = self.settings.page.unwrap_or(PreferencePage::Appearance);
        let document = self.settings.bridge.snapshot(&store);
        let mut dialog = model::dialog(page, &document);
        dialog.settings_scroll = previous.settings_scroll;
        dialog.opened_at = previous.opened_at;
        self.controls.dispatch(nori_ui::ControlEvent::Cancel);
        self.dialog = Some(dialog);
        true
    }

    pub(super) fn settings_input(
        &mut self,
        mut request: Value,
        kind: Input,
        input: Option<&str>,
    ) -> Result<(), String> {
        let input = input.unwrap_or_default().trim();
        match kind {
            Input::Color => {
                let color = panko::parse_css_color(input).ok_or("Enter a CSS color")?;
                request["values"] = json!([
                    color.r.to_string(),
                    color.g.to_string(),
                    color.b.to_string(),
                    color.a.to_string()
                ]);
            }
            Input::Value => request["values"] = json!([input]),
            Input::Path => {
                if input.is_empty() {
                    return Err("Enter a local path".into());
                }
                request["path"] = json!(input);
            }
            Input::FontFamily => {
                if input.is_empty() {
                    return Err("Enter a font family".into());
                }
                self.load_settings_font(input.into());
                return Ok(());
            }
        }
        self.settings_apply(request)
    }

    fn load_settings_font(&mut self, input: String) {
        let request = self.settings.next_font_request;
        self.settings.next_font_request = request.wrapping_add(1);
        self.settings.active_font_request = Some(request);
        let category = self.settings.page.unwrap_or(PreferencePage::Appearance);
        self.dialog = Some(
            Dialog::new("Default Text Font", Vec::new())
                .message("Resolving the font…")
                .return_to(category),
        );
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = ika::fonts::catalog::resolve_family(
                &input,
                shrimply_inspector_core::font_cache::activate_named_google_family,
            );
            let _ = proxy.send_event(Event::SettingsFontResolved(request, result));
        });
    }

    pub(super) fn finish_settings_font(
        &mut self,
        request: u64,
        result: Result<preferences::FontFamily, String>,
    ) {
        if self.settings.active_font_request != Some(request) {
            return;
        }
        self.settings.active_font_request = None;
        if let Err(error) = result.and_then(|family| {
            self.settings_apply(json!({"action":"font_select_native","family":family}))
        }) {
            self.report(error);
        }
    }

    pub(super) fn open_settings_editor(
        &mut self,
        title: String,
        value: String,
        request: Value,
        kind: Input,
    ) {
        let category = self.settings.page.unwrap_or(PreferencePage::Appearance);
        self.dialog = Some(
            Dialog::new(
                title,
                vec![Choice::new("Apply", Command::SettingsInput(request, kind))],
            )
            .input(value)
            .return_to(category),
        );
    }

    pub(super) fn open_settings_choices(&mut self, title: String, values: Value) {
        let page = self.settings.page.unwrap_or(PreferencePage::Appearance);
        self.dialog =
            Some(Dialog::new(title, Self::settings_choice_items(&values)).return_to(page));
    }

    pub(super) fn settings_choice_items(values: &Value) -> Vec<Choice> {
        model::items(values)
            .iter()
            .map(|item| {
                let command = if item["editor"].is_object() {
                    let editor = &item["editor"];
                    Command::SettingsEditor(
                        model::text(editor, "title").into(),
                        model::text(&editor["fields"][0], "value").into(),
                        editor["command"].clone(),
                        Input::Value,
                    )
                } else {
                    Command::SettingsApply(item["command"].clone())
                };
                Choice {
                    selected: item["selected"] == true,
                    ..Choice::new(model::text(item, "label"), command)
                        .enabled(item["enabled"] != false)
                }
            })
            .collect()
    }

    pub(super) fn show_settings_result(&mut self, page: PreferencePage, section: usize) {
        self.show_settings(Page::Category(page));
        if let Some(dialog) = &mut self.dialog {
            dialog.settings_section = Some(section);
        }
    }

    pub(super) fn dismiss_settings(&mut self) -> Result<bool, String> {
        let Some(dialog) = &self.dialog else {
            return Ok(false);
        };
        self.settings.active_font_request = None;
        if let Some(cancel) = self.settings.cancel_path.take() {
            self.settings_apply(cancel)?;
            return Ok(true);
        }
        if let Some(category) = dialog.settings_return {
            let closing = self.dialog.take();
            if self
                .modal_parents
                .last()
                .is_some_and(|parent| parent.panel.is_none())
            {
                self.dialog = self.modal_parents.pop();
            } else {
                self.show_settings(Page::Category(category));
            }
            self.animate_closed_dialog(closing);
            return Ok(true);
        }
        if dialog.panel.is_some() {
            let store = self.settings_store();
            if dialog
                .panel
                .as_ref()
                .is_some_and(|panel| panel.server_config)
            {
                self.settings_apply(json!({"action":"server_config_close"}))?;
                return Ok(true);
            }
            self.settings
                .bridge
                .apply(&store, &json!({"action":"preferences_close"}))?;
            self.settings.page = None;
            self.settings.offset = 0.0;
            self.modal_parents.clear();
        }
        Ok(false)
    }

    pub(super) fn change_theme_color(
        &mut self,
        accent: Accent,
        input: Option<&str>,
    ) -> Result<(), String> {
        let Some(input) = input.map(str::trim) else {
            let value = format_color(self.appearance().colors, accent);
            self.dialog = Some(
                Dialog::new(
                    accent.label(),
                    vec![Choice {
                        primary: true,
                        ..Choice::new("Apply", Command::ThemeColor(accent))
                    }],
                )
                .message("Enter a CSS color, or leave this blank to use the theme default.")
                .input(if value == "Default" {
                    String::new()
                } else {
                    value
                })
                .return_to(PreferencePage::Appearance),
            );
            return Ok(());
        };
        let color = if input.is_empty() {
            None
        } else {
            Some(
                panko::parse_css_color(input)
                    .filter(|color| color.a == 255)
                    .ok_or("Enter an opaque CSS color")?,
            )
        };
        let key = match accent {
            Accent::Primary => NoriAppearance::Primary,
            Accent::MaterialSeed => NoriAppearance::MaterialSeed,
        };
        preferences::set_nori_appearance(&self.preferences, key, input)?;
        self.set_appearance.update(|current| {
            let mut updated = *current;
            match accent {
                Accent::Primary => updated.colors.primary = color,
                Accent::MaterialSeed => updated.colors.material_seed = color,
            }
            updated
        });
        self.show_settings(Page::Category(PreferencePage::Appearance));
        Ok(())
    }
}

fn format_color(colors: ThemeColors, accent: Accent) -> String {
    let color = match accent {
        Accent::Primary => colors.primary,
        Accent::MaterialSeed => colors.material_seed,
    };
    color.map_or_else(
        || "Default".into(),
        |color| format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b),
    )
}
