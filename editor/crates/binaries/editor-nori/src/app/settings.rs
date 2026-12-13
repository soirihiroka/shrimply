pub(crate) mod form;
pub(crate) mod model;
#[cfg(not(target_arch = "wasm32"))]
mod project_servers;
mod properties;
pub(crate) use properties::ProjectSetting;

use super::*;
use preferences::{
    PreferenceId, PreferencePage,
    remote::{FormTarget, SettingsCommand, SettingsDocument},
    shortcuts::{Platform, ShortcutSettings},
};
use serde_json::{Value, json};
use std::borrow::Cow;

pub(crate) use model::{Panel, Row as SettingRow, RowControl};

pub(super) const PLATFORM: Platform = if cfg!(target_os = "macos") {
    Platform::AppKit
} else {
    Platform::Nori
};
const SHORTCUTS: ShortcutSettings = ShortcutSettings::new(PLATFORM);

pub(super) fn shortcuts_dialog(
    store: &preferences::SharedPreferences,
    key: &'static str,
) -> Dialog {
    model::panel_dialog(Page::Shortcuts(key), &SHORTCUTS.snapshot(store))
}

pub(super) fn shortcut_prompt(page: Page, model: &FormTarget) -> Dialog {
    let mut dialog = match model {
        FormTarget::Shortcut(prompt) => {
            let mut apply = Choice::new(
                &prompt.confirm_label,
                Command::SettingsApply(
                    SettingsCommand::ShortcutSet {
                        key: prompt.command_key.clone(),
                        chord: None,
                    }
                    .to_value(),
                ),
            )
            .enabled(false);
            apply.primary = true;
            Dialog::new(
                &prompt.title,
                vec![
                    apply,
                    model::action_choice(&prompt.clear),
                    model::action_choice(&prompt.reset),
                ],
            )
            .message(&prompt.instruction)
        }
        FormTarget::Confirm(prompt) => Dialog::new(
            &prompt.title,
            prompt.choices.iter().map(model::action_choice).collect(),
        )
        .message(&prompt.body),
        FormTarget::Editor(_) => unreachable!("shortcut prompt requires shortcut or confirm model"),
    };
    dialog.settings_return = Some(page);
    dialog.cancel = true;
    dialog
}

impl Choice {
    pub(crate) fn tag(&self) -> &str {
        let ChoiceAction::Run(Command::ProjectSetting(ProjectSetting::RemoveTag(tag))) =
            &self.action
        else {
            unreachable!("tag pill command")
        };
        tag
    }

    pub(crate) fn number_text(&self) -> Option<&str> {
        if matches!(
            self.action,
            ChoiceAction::Run(Command::ProjectSetting(ProjectSetting::Dimension(..)))
        ) {
            return Some(&self.label);
        }
        if let ChoiceAction::Run(Command::Spin(value, ..)) = &self.action {
            Some(value)
        } else {
            None
        }
    }

    pub(crate) fn combo(&self) -> bool {
        match self.action {
            ChoiceAction::Run(Command::Settings(page)) => page.is_dropdown(),
            ChoiceAction::Run(Command::SettingsChoices(..) | Command::PropertyOptions(_)) => true,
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
            ChoiceAction::Run(Command::ThemeColor(accent)) => {
                let (color, fallback) = match accent {
                    Accent::Primary => (appearance.colors.primary, "Default"),
                    Accent::MaterialSeed => (
                        appearance.colors.material_seed,
                        if appearance.system_accent.is_some() {
                            "System"
                        } else {
                            "Default"
                        },
                    ),
                };
                let label = color.map_or_else(
                    || fallback.into(),
                    |color| shrimply_components_core::color::color_label(color, false),
                );
                (label, Some(accent.effective_color(appearance)))
            }
            _ => (self.label.as_str().into(), None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Category(PreferencePage),
    CreateProject,
    CaptionSpeech,
    Export,
    Shortcuts(&'static str),
    Properties(&'static str),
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
            Self::Properties(key) | Self::Shortcuts(key) => key,
            Self::Theme => "window-style",
            Self::ColorScheme => "color-scheme",
            Self::Search => "search-settings",
            Self::CreateProject => "create-project",
            Self::Export => "export",
            Self::CaptionSpeech => "caption-speech",
        }
    }
}

pub(crate) struct SettingsSearchResult {
    pub label: String,
    pub context: String,
    pub icon: String,
    page: Page,
    section: usize,
    row: Option<usize>,
}

#[derive(Clone, Copy)]
pub enum Accent {
    Primary,
    MaterialSeed,
}

impl Accent {
    fn effective_color(self, appearance: Appearance) -> Color<u8> {
        match self {
            Accent::Primary => appearance.colors.primary.unwrap_or_else(|| {
                Color::from_srgba(appearance.theme().colors.accent_bg.to_array())
            }),
            Accent::MaterialSeed => appearance
                .colors
                .material_seed
                .or(appearance.system_accent)
                .unwrap_or(panko::perceptual::material::Expressive::DEFAULT_SEED),
        }
    }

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
pub(super) enum NumberTarget {
    Preference(PreferenceId),
    Export(Value),
    Caption(usize),
}

impl NumberTarget {
    fn command(&self, value: String) -> Command {
        match self {
            Self::Preference(id) => {
                Command::SettingsApply(SettingsCommand::SetNumber { id: *id, value }.to_value())
            }
            Self::Export(request) => {
                let mut request = request.clone();
                request["values"] = json!([value]);
                Command::SettingsApply(request)
            }
            Self::Caption(i) => Command::Caption(caption::Edit::Value(*i, value)),
        }
    }
}

#[derive(Default)]
pub(super) struct Settings {
    bridge: preferences::settings::Preferences,
    #[cfg(not(target_arch = "wasm32"))]
    servers: project_servers::Settings,
    #[cfg(not(target_arch = "wasm32"))]
    project_config: Option<project_servers::Config>,
    page: Option<PreferencePage>,
    pub(super) offset: f32,
}

impl Settings {
    fn poll_servers(&mut self) -> bool {
        let changed = self.bridge.poll_servers();
        #[cfg(target_arch = "wasm32")]
        return changed;
        #[cfg(not(target_arch = "wasm32"))]
        {
            changed
                || self.servers.versions_ready()
                || self
                    .project_config
                    .as_ref()
                    .is_some_and(project_servers::Config::storage_ready)
        }
    }

    fn has_pending_changes(&self) -> bool {
        let pending = self.bridge.has_pending_changes();
        #[cfg(target_arch = "wasm32")]
        return pending;
        #[cfg(not(target_arch = "wasm32"))]
        {
            pending || self.servers.pending()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_server_form(
        &mut self,
        store: &preferences::SharedPreferences,
        signing_in: bool,
        discovering: bool,
    ) -> Option<SettingsDocument> {
        self.servers
            .form_result_ready(signing_in, discovering)
            .then(|| self.snapshot(store))
    }

    pub(super) fn snapshot(&mut self, store: &preferences::SharedPreferences) -> SettingsDocument {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.bridge.extra_cache_bytes = shrimply_project_service::MediaCache::shared()
                .and_then(|cache| cache.cached_bytes().map_err(|e| e.to_string()))
                .unwrap_or_default();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let servers = &mut self.servers;
        #[cfg(not(target_arch = "wasm32"))]
        let project_config = &mut self.project_config;
        self.bridge.snapshot_with(store, |document| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                servers.decorate(store, document, project_config.as_mut());
                if let Some(config) = project_config {
                    if preferences::snapshot(store)
                        .project_server_urls
                        .contains(&config.url)
                    {
                        document.server_config = Some(preferences::remote::ServerConfigPanel {
                            title: shrimply_i18n::text("Project Server Config").into_owned(),
                            groups: servers.config(config),
                        });
                    } else {
                        *project_config = None;
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            let _ = document;
        })
    }

    pub(super) fn apply(
        &mut self,
        store: &preferences::SharedPreferences,
        command: SettingsCommand,
    ) -> Result<SettingsDocument, String> {
        self.apply_with_path(store, command, None)
    }

    fn apply_with_path(
        &mut self,
        store: &preferences::SharedPreferences,
        command: SettingsCommand,
        path: Option<&std::path::Path>,
    ) -> Result<SettingsDocument, String> {
        match command {
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::HttpCacheClear => {
                self.bridge.apply_with_path(store, command, path)?;
                shrimply_project_service::MediaCache::shared()?
                    .clear()
                    .map_err(|error| error.to_string())?;
            }
            SettingsCommand::PreferencesClose | SettingsCommand::ServerConfigClose => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.project_config = None;
                }
                self.bridge.apply_with_path(store, command, path)?;
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::ServerConfig {
                kind: preferences::remote::ServerKind::Project,
                url,
            } => {
                if !preferences::snapshot(store)
                    .project_server_urls
                    .iter()
                    .any(|i| i == &url)
                {
                    return Err("Server selection is no longer available".into());
                }
                self.bridge
                    .apply_with_path(store, SettingsCommand::ServerConfigClose, None)?;
                self.servers.refresh(&url);
                self.project_config = Some(project_servers::Config::new(url));
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::ProjectServerCheck { url } => {
                let Some(config) = &mut self.project_config else {
                    return Err("Project server configuration is closed".into());
                };
                if url != config.url {
                    return Err("Server selection is no longer available".into());
                }
                if config.storage_pending() || self.servers.pending() {
                    return Err("Server request is already running".into());
                }
                self.servers.refresh(&config.url);
                *config = project_servers::Config::new(config.url.clone());
            }
            #[cfg(not(target_arch = "wasm32"))]
            command @ (SettingsCommand::ProjectServerDiscover
            | SettingsCommand::ProjectServerRemove { .. }
            | SettingsCommand::ProjectServerSignIn { .. }) => {
                self.servers.apply(store, &command)?;
            }
            command => {
                #[cfg(not(target_arch = "wasm32"))]
                if matches!(
                    command,
                    SettingsCommand::ServerConfig {
                        kind: preferences::remote::ServerKind::Inference,
                        ..
                    }
                ) {
                    self.project_config = None;
                }
                self.bridge.apply_with_path(store, command, path)?;
            }
        }
        Ok(self.snapshot(store))
    }
}

impl Dialog {
    pub(super) fn inherit_navigation(&mut self, previous: &mut Self) {
        self.opened_at = previous.opened_at;
        self.navigation = previous.navigation;
        self.slide = std::mem::take(&mut previous.slide);
        self.search_scroll = std::mem::take(&mut previous.search_scroll);
    }

    fn set_results(&mut self, query: String, document: &SettingsDocument) {
        let panel = self.panel.as_ref().expect("open category panel");
        self.search_scroll.reset();
        self.search_query = query;
        self.search_results = document
            .search_results
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter_map(|result| {
                let page = panel.pages.iter().find(|p| p.id == result.category)?.page;
                Some(SettingsSearchResult {
                    label: result.label.clone(),
                    context: result.context.clone(),
                    icon: result.icon.clone(),
                    page,
                    section: result.section,
                    row: result.row,
                })
            })
            .collect();
    }
}

impl App {
    #[cfg(target_arch = "wasm32")]
    fn video_cache_bytes(&self) -> usize {
        let decoders = match &self.screen {
            Screen::Editor(editor) => [
                Some(&editor.media.video),
                editor.inspection.as_ref().and_then(|i| i.video.as_ref()),
            ],
            _ => [None, None],
        };
        ika::video::BrowserDecoder::cached_bytes(
            decoders.into_iter().flatten().flat_map(|v| v.decoders()),
        )
    }

    pub(super) fn show_settings(&mut self, page: Page) {
        let store = self.preferences.clone();
        let mut dialog = match page {
            Page::Shortcuts(key) => {
                self.settings.offset = 0.;
                shortcuts_dialog(&store, key)
            }
            Page::Properties(key) => {
                if let Some(dialog) = &mut self.ui.dialog {
                    dialog.navigation = nori_ui::NavigationPage::Detail;
                    dialog.property_page(key);
                    #[cfg(not(target_arch = "wasm32"))]
                    self.poll_history();
                }
                return;
            }
            Page::Category(category) => {
                if self
                    .ui
                    .dialog
                    .as_ref()
                    .and_then(|dialog| dialog.panel.as_ref())
                    .is_some_and(|panel| panel.server_config)
                    && let Err(error) = self
                        .settings
                        .apply(&store, SettingsCommand::ServerConfigClose)
                {
                    self.report(error);
                    return;
                }
                if self.settings.page != Some(category) {
                    self.settings.offset = 0.0;
                }
                self.settings.page = Some(category);
                #[cfg(target_arch = "wasm32")]
                {
                    self.settings.bridge.extra_cache_bytes = self.video_cache_bytes() as u64;
                }
                let document = if category == PreferencePage::Appearance {
                    preferences::remote::appearance_document(&store)
                } else {
                    self.settings.snapshot(&store)
                };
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
            Page::CreateProject | Page::CaptionSpeech | Page::Export => {
                unreachable!("standalone panel has no sidebar")
            }
            Page::Search => {
                self.toggle_settings_search();
                return;
            }
        };
        if dialog.panel.is_some() {
            let navigating = self.ui.dialog.as_ref().is_some_and(|d| d.panel.is_some());
            self.restore_settings_panel(&mut dialog);
            if navigating {
                dialog.navigation = nori_ui::NavigationPage::Detail;
                self.ui.controls.focus(None);
            }
        }
        self.ui.dialog = Some(dialog);
    }

    pub(super) fn begin_number_edit(&mut self, action: Action, pointer: bool) -> bool {
        let Action::Choice(index) = action else {
            return false;
        };
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return false;
        };
        let Some(choice) = dialog.choices.get(index).filter(|c| c.enabled) else {
            return false;
        };
        let Some(value) = choice.number_text() else {
            return false;
        };
        let bounds = if pointer {
            if dialog.number_edit.is_some()
                || !matches!(choice.action, ChoiceAction::Run(Command::Spin(..)))
            {
                return false;
            }
            let Some(target) = self
                .ui
                .controls
                .targets()
                .iter()
                .find(|t| t.action == action)
            else {
                return false;
            };
            if !self
                .ui
                .pointer
                .position
                .is_some_and(|point| target.hover_bounds.contains(point))
            {
                return false;
            }
            Some(target.hover_bounds)
        } else {
            None
        };
        let mut field = TextField::new(value.to_string());
        if let Some(bounds) = bounds {
            field.mount_inline_end(bounds);
        } else {
            field.select_all();
        }
        self.ui.controls.focus(Some(action));
        dialog.number_edit = Some((index, field));
        true
    }

    pub(crate) fn finish_number_edit(&mut self, step: i64) {
        use shrimply_components_core::number::{accepted_value, parse_fraction};
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return;
        };
        let Some((index, field)) = dialog.number_edit.take() else {
            return;
        };
        if let ChoiceAction::Run(Command::ProjectSetting(ProjectSetting::Dimension(
            property,
            axis,
        ))) = &dialog.choices[index].action
        {
            let Some(value) = parse_fraction(field.text().trim()) else {
                return;
            };
            let value = value + panko_core::fraction_from_integer(step);
            if let Some(draft) = dialog.creation.as_mut() {
                let dimensions = property.edited_vector(*axis, draft.locked, value);
                let width = dimensions[0].round() as u32;
                let height = dimensions[1].round() as u32;
                if (width, height) == (draft.settings.width, draft.settings.height) {
                    return;
                }
                if let Err(error) = draft.settings.stage_dimensions(width, height) {
                    self.report(error);
                } else {
                    dialog.mount_creation();
                }
            } else if let Screen::Editor(editor) = &self.screen {
                let locked = dialog.properties().expect("project properties").locked;
                if let Err(error) = property.set_number(&editor.inspector, *axis, locked, value) {
                    self.report(error);
                } else {
                    self.refresh_project_settings();
                }
            }
            return;
        }
        let ChoiceAction::Run(Command::Spin(_, config, target)) = &dialog.choices[index].action
        else {
            unreachable!()
        };
        let value = parse_fraction(field.text().trim()).unwrap_or(config.fallback);
        let value = accepted_value(
            config,
            value + config.drag_step * panko_core::fraction_from_integer(step),
        );
        if value == config.fallback {
            return;
        }
        let result = match target.command(value.to_string()) {
            Command::SettingsApply(request) => self.settings_apply(request),
            Command::Caption(edit) => self.edit_caption(edit),
            _ => unreachable!("numeric target"),
        };
        if let Err(error) = result {
            self.report(error);
        }
    }

    pub(super) fn settings_search_active(&self) -> bool {
        self.ui.dialog.as_ref().is_some_and(|dialog| {
            dialog.input.is_some()
                && (dialog.search_expanded
                    || !dialog.search_query.is_empty()
                    || self.accepts_text())
        })
    }

    pub(super) fn toggle_settings_search(&mut self) {
        if let Some(dialog) = self.ui.dialog.as_mut().filter(|dialog| {
            dialog
                .panel
                .as_ref()
                .is_some_and(|panel| !panel.pages.is_empty())
        }) {
            if dialog.input.take().is_none() {
                dialog.input = Some(TextField::new(String::new()));
            }
            dialog.search_expanded = dialog.input.is_some();
            dialog.search_query.clear();
            dialog.search_results.clear();
            self.ui.controls.focus(None);
        }
    }

    pub(super) fn update_settings_search(&mut self) {
        let Some(dialog) = self.ui.dialog.as_ref().filter(|dialog| {
            dialog
                .panel
                .as_ref()
                .is_some_and(|panel| !panel.pages.is_empty())
        }) else {
            return;
        };
        let Some(query) = dialog.input.as_ref().map(TextField::text) else {
            return;
        };
        if query == dialog.search_query {
            return;
        }
        let query = query.to_owned();
        let document = if let Some(properties) = dialog.properties() {
            preferences::settings::category_search(properties.navigation.clone(), &query)
        } else if dialog
            .panel
            .as_ref()
            .is_some_and(|p| matches!(p.category, Page::Shortcuts(_)))
        {
            preferences::settings::category_search(SHORTCUTS.snapshot(&self.preferences), &query)
        } else {
            let store = self.preferences.clone();
            let Ok(document) = self.settings.apply(
                &store,
                SettingsCommand::CategorySearch {
                    query: query.clone(),
                },
            ) else {
                return;
            };
            document
        };
        let dialog = self.ui.dialog.as_mut().expect("open category panel");
        dialog.set_results(query, &document);
    }

    pub(super) fn select_settings_search_result(&mut self, index: usize) {
        if let Some(result) = self
            .ui
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.search_results.get(index))
        {
            let (page, section, row) = (result.page, result.section, result.row);
            self.show_settings(page);
            if let Some(dialog) = &mut self.ui.dialog {
                dialog.settings_section = row
                    .and_then(|index| dialog.properties()?.position(index))
                    .or(Some((section, row)));
            }
        }
    }

    fn open_settings_dropdown(&mut self, page: Page, choices: Vec<Choice>) {
        let Some(anchor) = self.ui.dialog.as_ref().and_then(|dialog| {
            dialog.choices.iter().position(|choice| {
                matches!(choice.action, ChoiceAction::Run(Command::Settings(candidate)) if candidate == page)
            })
        }) else {
            return;
        };
        self.present_dropdown(Action::Choice(anchor), choices);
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
                let _ = proxy.send_event(Event::ReportError(error));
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
        self.apply_settings_path(request, None)
    }

    pub(super) fn apply_settings_path(
        &mut self,
        request: Value,
        path: Option<&std::path::Path>,
    ) -> Result<(), String> {
        if let Some(dialog) = self.ui.dialog.as_mut().filter(|d| d.export_page.is_some()) {
            dialog.update_export(&request);
            return Ok(());
        }
        let command: SettingsCommand =
            serde_json::from_value(request).map_err(|error| error.to_string())?;
        self.apply_settings_command(command, path)
    }

    fn apply_settings_command(
        &mut self,
        command: SettingsCommand,
        path: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let store = self.preferences.clone();
        if let Some(page @ Page::Shortcuts(_)) = self
            .ui
            .modal_parents
            .last()
            .and_then(|d| d.panel.as_ref())
            .map(|p| p.category)
        {
            SHORTCUTS.apply(&store, &command)?;
            let mut dialog = model::panel_dialog(page, &SHORTCUTS.snapshot(&store));
            self.restore_settings_panel(&mut dialog);
            self.ui.dialog = Some(dialog);
            return Ok(());
        }
        #[cfg(target_arch = "wasm32")]
        if matches!(command, SettingsCommand::HttpCacheClear) {
            let decoders = match &mut self.screen {
                Screen::Editor(editor) => [
                    Some(&mut editor.media.video),
                    editor.inspection.as_mut().and_then(|i| i.video.as_mut()),
                ],
                _ => [None, None],
            };
            ika::video::BrowserDecoder::clear_cache(
                decoders
                    .into_iter()
                    .flatten()
                    .flat_map(|v| v.decoders_mut()),
            )?;
            self.show_settings(Page::Category(PreferencePage::Cache));
            return Ok(());
        }
        let document = match command {
            SettingsCommand::CopyCode { code } => {
                self.submit_clipboard(clipboard::Request::Write(clipboard::CopyText::Selection(
                    code,
                )));
                self.settings.snapshot(&store)
            }
            SettingsCommand::OpenBrowserLink { url } => {
                commands::open_external(&url)?;
                self.settings.snapshot(&store)
            }
            command => self.settings.apply_with_path(&store, command, path)?,
        };
        if self.ui.presenter.is_some() {
            if let Some(page) = self.settings.page {
                self.ui.dialog = Some(model::dialog(page, &document));
            }
            return Ok(());
        }
        let category = self.settings.page.unwrap_or(PreferencePage::Appearance);
        if document.server_config.is_some()
            && self
                .ui
                .dialog
                .as_ref()
                .and_then(|d| d.panel.as_ref())
                .is_some_and(|p| !p.server_config)
        {
            self.ui.push_modal(model::dialog(category, &document));
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(picker) = &document.source_picker {
            // The XDG portal needs the directory mode before opening.
            let mode = if picker.folder || (picker.mixed && cfg!(target_os = "linux")) {
                nori_sys::Selection::Folder
            } else if picker.mixed {
                #[cfg(target_os = "macos")]
                {
                    nori_sys::Selection::FileOrFolder
                }
                #[cfg(not(target_os = "macos"))]
                {
                    return self.browse_location(picker.to_value(), category);
                }
            } else {
                nori_sys::Selection::Open
            };
            self.choose_file(
                PathAction::Settings(picker.to_value()),
                nori_sys::FileDialog::new().set_title(&picker.title),
                mode,
                None,
            );
            return Ok(());
        }
        let mut dialog = model::dialog(category, &document);
        self.restore_settings_panel(&mut dialog);
        self.ui.dialog = Some(dialog);
        Ok(())
    }

    fn restore_settings_panel(&mut self, dialog: &mut Dialog) {
        dialog.scroll.offset = self.settings.offset;
        let Some(next) = dialog.panel.as_ref() else {
            return;
        };
        let same = |d: &Dialog| {
            d.panel.as_ref().is_some_and(|p| {
                p.category == next.category && p.server_config == next.server_config
            })
        };
        if let Some(index) = self.ui.modal_parents.iter().rposition(same) {
            let parent = &mut self.ui.modal_parents[index];
            dialog.scroll.offset = parent.scroll.offset;
            dialog.inherit_navigation(parent);
            self.ui.modal_parents.truncate(index);
        } else if let Some(previous) = self.ui.dialog.as_mut().filter(|d| d.panel.is_some()) {
            if same(previous) {
                dialog.settings_section = previous.settings_section.take();
                dialog.scroll.offset = previous.scroll.offset;
            }
            dialog.inherit_navigation(previous);
        }
    }

    pub(super) fn poll_settings(&mut self) -> bool {
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        preferences::settings::copilot::poll();
        #[cfg(not(target_arch = "wasm32"))]
        if self.poll_history() {
            return true;
        }
        if self.ui.pointer.pressed
            || !self.ui.dialog.as_ref().is_some_and(|dialog| {
                dialog
                    .panel
                    .as_ref()
                    .is_some_and(|p| matches!(p.category, Page::Category(_)))
            })
        {
            return false;
        }
        let store = self.preferences.clone();
        let previous = self.ui.dialog.as_ref().expect("open settings panel");
        let page = self.settings.page.unwrap_or(PreferencePage::Appearance);
        if previous.number_edit.is_some() || self.settings_search_active() {
            return false;
        }
        let pending = self.settings.has_pending_changes();
        #[cfg(target_arch = "wasm32")]
        let pending = pending
            || page == PreferencePage::Cache && {
                let bytes = self.video_cache_bytes() as u64;
                std::mem::replace(&mut self.settings.bridge.extra_cache_bytes, bytes) != bytes
            };
        if !(pending || page == PreferencePage::Servers && self.settings.poll_servers()) {
            return false;
        }
        let document = self.settings.snapshot(&store);
        if let Some(login) = &document.copilot_login
            && let Some(url) = &login.browser
        {
            let reply = SettingsCommand::DesktopCopilotBrowserOpened {
                login: login.login,
                success: commands::open_external(url).is_ok(),
            };
            if let Err(error) = self.apply_settings_command(reply, None) {
                self.report(error);
            }
            return true;
        }
        let mut dialog = model::dialog(page, &document);
        self.restore_settings_panel(&mut dialog);
        self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
        self.ui.dialog = Some(dialog);
        true
    }

    pub(super) fn apply_color(
        &mut self,
        id: PreferenceId,
        input: Option<&str>,
    ) -> Result<(), String> {
        let color =
            panko::parse_css_color(input.unwrap_or_default().trim()).ok_or("Enter a CSS color")?;
        self.apply_settings_command(SettingsCommand::SetColor { id, color }, None)
    }

    pub(super) fn edit_color(&mut self, title: String, color: Color<u8>, id: PreferenceId) {
        let category = self.settings.page.unwrap_or(PreferencePage::Appearance);
        self.ui.dialog = Some(
            Dialog::new(title, vec![Choice::new("Apply", Command::ApplyColor(id))])
                .return_to(category)
                .color(color, true, false),
        );
    }

    pub(super) fn open_settings_choices(&mut self, title: String, values: Vec<Choice>) {
        let page = self.settings.page.unwrap_or(PreferencePage::Appearance);
        self.ui.dialog = Some(Dialog::new(title, values).return_to(page));
    }

    pub(super) fn settings_choice_items(values: &[Choice]) -> Vec<Choice> {
        values.to_vec()
    }

    pub(super) fn dismiss_settings(&mut self) -> Result<bool, String> {
        if self
            .ui
            .dialog
            .as_ref()
            .and_then(Dialog::properties)
            .is_some_and(properties::Properties::is_project)
        {
            self.active_editor()?.inspector.discard_project_settings();
            return Ok(false);
        }
        let Some(dialog) = &self.ui.dialog else {
            return Ok(false);
        };
        if dialog.form.as_ref().is_some_and(|f| f.pending) {
            return Ok(true);
        }
        if let Some(category) = dialog.settings_return {
            if self.ui.modal_parents.is_empty() {
                let closing = self.ui.dialog.take();
                self.show_settings(category);
                self.animate_closed_dialog(closing);
            } else {
                self.pop_modal();
            }
            return Ok(true);
        }
        if dialog
            .panel
            .as_ref()
            .is_some_and(|p| matches!(p.category, Page::Category(_)))
        {
            let store = self.preferences.clone();
            if dialog
                .panel
                .as_ref()
                .is_some_and(|panel| panel.server_config)
            {
                self.settings
                    .apply(&store, SettingsCommand::ServerConfigClose)?;
                self.pop_modal();
                return Ok(true);
            }
            self.settings
                .apply(&store, SettingsCommand::PreferencesClose)?;
            self.settings.page = None;
            self.settings.offset = 0.0;
        }
        Ok(false)
    }

    pub(super) fn change_theme_color(
        &mut self,
        accent: Accent,
        input: Option<&str>,
    ) -> Result<(), String> {
        let Some(input) = input.map(str::trim) else {
            let appearance = self.appearance();
            let initial = accent.effective_color(appearance);
            self.ui.dialog = Some(
                Dialog::new(
                    accent.label(),
                    vec![Choice {
                        primary: true,
                        ..Choice::new("Apply", Command::ThemeColor(accent))
                    }],
                )
                .color(initial, false, true)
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
        Ok(())
    }
}
