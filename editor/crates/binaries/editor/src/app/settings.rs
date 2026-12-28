pub(crate) mod form;
pub(crate) mod model;
#[cfg(not(target_arch = "wasm32"))]
mod project_servers;
mod properties;
pub(crate) use properties::ProjectSetting;

use super::*;
use app_settings::{
    SettingId, SettingPage,
    remote::{FormTarget, ServerCommand, SettingsCommand, SettingsDocument, ShortcutCommand},
};
use std::borrow::Cow;

pub(crate) use model::{Panel, Row as SettingRow, RowControl};

pub(super) fn shortcuts_dialog(store: &app_settings::SharedSettings, key: &'static str) -> Dialog {
    model::panel_dialog(Page::Shortcuts(key), &shortcuts::snapshot(store))
}

pub(super) fn shortcut_prompt(page: Page, model: &FormTarget) -> Dialog {
    let FormTarget::Shortcut(prompt) = model else {
        unreachable!("shortcut prompt requires a shortcut model");
    };
    let apply = Choice::new(
        &prompt.confirm_label,
        Command::SettingsApply(SettingsCommand::Shortcut(ShortcutCommand::Set {
            key: prompt.command_key.clone(),
            chord: None,
        })),
    )
    .enabled(false)
    .primary();
    let mut choices = vec![apply];
    choices.extend(
        [&prompt.clear, &prompt.reset]
            .into_iter()
            .filter(|a| a.enabled)
            .map(model::action_choice),
    );
    let mut dialog = Dialog::new(&prompt.title, choices).message(&prompt.instruction);
    dialog.settings_return = Some(page);
    dialog
}

const COLOR_SCHEMES: [(Option<bool>, &str, &str); 3] = [
    (None, "System", "system"),
    (Some(false), "Light", "light"),
    (Some(true), "Dark", "dark"),
];

impl Choice {
    pub(crate) fn tag(&self) -> &str {
        let Command::ProjectSetting(ProjectSetting::RemoveTag(tag)) = &self.action else {
            unreachable!("tag pill command")
        };
        tag
    }

    pub(crate) fn number_text(&self) -> Option<&str> {
        match &self.action {
            Command::ProjectSetting(ProjectSetting::Dimension(..)) => Some(&self.label),
            Command::Spin(value, ..) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn combo(&self) -> bool {
        match self.action {
            Command::Settings(page) => page.is_dropdown(),
            Command::Options(_) | Command::PropertyOptions(_) => true,
            _ => false,
        }
    }

    pub(crate) fn setting_value(
        &self,
        appearance: Appearance,
    ) -> (Cow<'_, str>, Option<Color<u8>>) {
        match self.action {
            Command::Settings(Page::Theme) => (appearance.style.label().into(), None),
            Command::Settings(Page::CodeTheme) => (appearance.code_theme.label().into(), None),
            Command::Settings(Page::ColorScheme) => (
                COLOR_SCHEMES
                    .iter()
                    .find(|(mode, ..)| *mode == appearance.dark_override)
                    .map_or("System", |(_, label, _)| *label)
                    .into(),
                None,
            ),
            Command::ThemeColor => {
                let fallback = if appearance.has_system_theme_color() {
                    "System"
                } else {
                    "Default"
                };
                let label = appearance.accent_override.map_or_else(
                    || fallback.into(),
                    |color| shrimply_nori_components::color::color_label(color, false),
                );
                (label, Some(appearance.theme_color()))
            }
            _ => (self.label.as_str().into(), None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Category(SettingPage),
    CreateProject,
    MissingMedia,
    CaptionSpeech,
    Export,
    Shortcuts(&'static str),
    Properties(&'static str),
    Theme,
    ColorScheme,
    CodeTheme,
    Search,
}

impl Page {
    pub fn is_dropdown(self) -> bool {
        matches!(self, Self::Theme | Self::ColorScheme | Self::CodeTheme)
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Category(SettingPage::Appearance) => "appearance",
            Self::Category(SettingPage::Performance) => "performance",
            Self::Category(SettingPage::Cache) => "cache",
            Self::Category(SettingPage::Trust) => "trust",
            Self::Category(SettingPage::Integrations) => "integrations",
            Self::Category(SettingPage::Servers) => "servers",
            Self::Properties(key) | Self::Shortcuts(key) => key,
            Self::Theme => "window-style",
            Self::CodeTheme => "code-theme",
            Self::ColorScheme => "color-scheme",
            Self::Search => "search-settings",
            Self::CreateProject => "create-project",
            Self::MissingMedia => "missing-media",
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

#[derive(Clone)]
pub(super) enum NumberTarget {
    Setting(SettingId),
    Export(String),
    Caption(usize),
}

impl NumberTarget {
    fn command(&self, value: String) -> Command {
        match self {
            Self::Setting(id) => {
                Command::SettingsApply(SettingsCommand::SetNumber { id: *id, value })
            }
            Self::Export(key) => Command::ExportSet(key.clone(), serde_json::Value::String(value)),
            Self::Caption(i) => Command::Caption(caption::Edit::Value(*i, value)),
        }
    }
}

const STORE_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Settings {
    bridge: app_settings::panel::SettingsBridge,
    #[cfg(not(target_arch = "wasm32"))]
    servers: project_servers::Settings,
    #[cfg(not(target_arch = "wasm32"))]
    project_config: Option<project_servers::Config>,
    last_store_refresh: Option<Instant>,
    page: Option<SettingPage>,
    pub(super) offset: f32,
}

impl Settings {
    fn current_page(&self) -> SettingPage {
        self.page.unwrap_or(SettingPage::Appearance)
    }

    fn poll_store(&mut self, store: &app_settings::SharedSettings) -> bool {
        if self
            .last_store_refresh
            .is_some_and(|at| at.elapsed() < STORE_REFRESH_INTERVAL)
        {
            return false;
        }
        self.last_store_refresh = Some(Instant::now());
        app_settings::refresh(store)
    }

    pub(super) fn has_pending_changes(&self) -> bool {
        let pending = self.bridge.has_pending_changes();
        #[cfg(target_arch = "wasm32")]
        return pending;
        #[cfg(not(target_arch = "wasm32"))]
        {
            pending || self.servers.pending()
        }
    }

    pub(super) fn poll_changes(&mut self, page: SettingPage) -> bool {
        let changed = self.bridge.poll_changes(Some(page));
        #[cfg(target_arch = "wasm32")]
        return changed;
        #[cfg(not(target_arch = "wasm32"))]
        {
            changed
                || self.servers.sign_in_ready()
                || self
                    .project_config
                    .as_ref()
                    .is_some_and(project_servers::Config::storage_ready)
                || (page == SettingPage::Servers && self.servers.versions_ready())
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_server_form(
        &mut self,
        store: &app_settings::SharedSettings,
        signing_in: bool,
        discovering: bool,
    ) -> Option<SettingsDocument> {
        self.servers
            .form_result_ready(signing_in, discovering)
            .then(|| self.snapshot(store))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn snapshot_page(
        &mut self,
        store: &app_settings::SharedSettings,
        page: SettingPage,
    ) -> SettingsDocument {
        self.bridge.snapshot_for(store, Some(page), |_, _| {})
    }

    pub(super) fn snapshot(&mut self, store: &app_settings::SharedSettings) -> SettingsDocument {
        app_settings::refresh(store);
        self.snapshot_refreshed(store)
    }

    fn snapshot_refreshed(&mut self, store: &app_settings::SharedSettings) -> SettingsDocument {
        let active = self.page;
        let need_cache = active == Some(SettingPage::Cache) || self.bridge.is_searching();
        #[cfg(not(target_arch = "wasm32"))]
        if need_cache {
            self.bridge.extra_cache_bytes = shrimply_project_service::MediaCache::shared()
                .and_then(|cache| cache.cached_bytes().map_err(|e| e.to_string()))
                .unwrap_or_default();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = need_cache;
        self.last_store_refresh = Some(Instant::now());
        #[cfg(not(target_arch = "wasm32"))]
        let servers = &mut self.servers;
        #[cfg(not(target_arch = "wasm32"))]
        let project_config = &mut self.project_config;
        self.bridge.snapshot_for(store, active, |document, full| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                if full
                    || active == Some(SettingPage::Servers)
                    || project_config.is_some()
                    || servers.pending()
                {
                    servers.decorate(store, document, project_config.as_mut());
                }
                if let Some(config) = project_config {
                    if app_settings::snapshot(store)
                        .project_server_urls
                        .contains(&config.url)
                    {
                        document.server_config = Some(app_settings::remote::ServerConfigPanel {
                            title: shrimply_i18n::text("Project Server Config").into_owned(),
                            groups: servers.config(config),
                        });
                    } else {
                        *project_config = None;
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            if (full || active == Some(SettingPage::Performance))
                && let Some(name) = crate::gpu::WEBGPU_ADAPTER.get()
                && let Some(group) = document
                    .page_mut("preferences:performance")
                    .and_then(|page| page.groups.first_mut())
            {
                group.rows.push(app_settings::remote::server_info_row(
                    "Active WebGPU adapter",
                    name,
                ));
            }
        })
    }

    pub(super) fn apply(
        &mut self,
        store: &app_settings::SharedSettings,
        command: SettingsCommand,
    ) -> Result<SettingsDocument, String> {
        self.apply_with_path(store, command, None)
    }

    fn apply_with_path(
        &mut self,
        store: &app_settings::SharedSettings,
        command: SettingsCommand,
        path: Option<&std::path::Path>,
    ) -> Result<SettingsDocument, String> {
        app_settings::refresh(store);
        match command {
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::HttpCacheClear => {
                self.bridge.apply_with_path(store, command, path)?;
                shrimply_project_service::MediaCache::shared()?
                    .clear()
                    .map_err(|error| error.to_string())?;
            }
            SettingsCommand::Close | SettingsCommand::Server(ServerCommand::CloseConfig) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.project_config = None;
                }
                self.bridge.apply_with_path(store, command, path)?;
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::Server(ServerCommand::Config {
                kind: app_settings::remote::ServerKind::Project,
                url,
            }) => {
                if !app_settings::snapshot(store)
                    .project_server_urls
                    .iter()
                    .any(|i| i == &url)
                {
                    return Err("Server selection is no longer available".into());
                }
                self.bridge.apply_with_path(
                    store,
                    SettingsCommand::Server(ServerCommand::CloseConfig),
                    None,
                )?;
                self.servers.refresh(&url);
                self.project_config = Some(project_servers::Config::new(url));
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::Server(ServerCommand::ProjectCheck(url)) => {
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
            SettingsCommand::Server(
                server @ (ServerCommand::Discover(_)
                | ServerCommand::ProjectRemove(_)
                | ServerCommand::ProjectSignIn { .. }),
            ) => {
                self.servers.apply(store, server)?;
            }
            command => {
                #[cfg(not(target_arch = "wasm32"))]
                if matches!(
                    command,
                    SettingsCommand::Server(ServerCommand::Config {
                        kind: app_settings::remote::ServerKind::Inference,
                        ..
                    })
                ) {
                    self.project_config = None;
                }
                self.bridge.apply_with_path(store, command, path)?;
            }
        }
        Ok(self.snapshot_refreshed(store))
    }
}

impl Dialog {
    pub(crate) fn shortcut_recording(&self) -> Option<&Option<String>> {
        match &self.choices.first()?.action {
            Command::SettingsApply(SettingsCommand::Shortcut(ShortcutCommand::Set {
                chord,
                ..
            })) => Some(chord),
            _ => None,
        }
    }

    fn has_pages(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| !p.pages.is_empty())
    }

    pub(super) fn inherit_navigation(&mut self, previous: &mut Self) {
        self.opened_at = previous.opened_at;
        self.navigation = previous.navigation;
        self.slide = std::mem::take(&mut previous.slide);
        self.sheet_swipe = previous.sheet_swipe.take();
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
        let store = self.app_settings.clone();
        let mut dialog = match page {
            Page::Shortcuts(key) => {
                app_settings::refresh(&store);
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
                if self.ui.panel().is_some_and(|panel| panel.server_config)
                    && let Err(error) = self
                        .settings
                        .apply(&store, SettingsCommand::Server(ServerCommand::CloseConfig))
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
                let document = self.settings.snapshot(&store);
                model::panel_dialog(Page::Category(category), &document)
            }
            Page::Theme => {
                let current = self.appearance().style;
                let choices = Style::ALL
                    .into_iter()
                    .map(|style| {
                        Choice::new(
                            style.label(),
                            Command::Appearance(AppearanceSelection::Style(style)),
                        )
                        .selector(style.id())
                        .selected(style == current)
                    })
                    .collect();
                self.open_settings_dropdown(page, choices);
                return;
            }
            Page::CodeTheme => {
                let current = self.appearance().code_theme;
                let choices = CodeTheme::ALL
                    .iter()
                    .map(|&theme| {
                        Choice::new(
                            theme.label(),
                            Command::Appearance(AppearanceSelection::CodeTheme(theme)),
                        )
                        .selector(theme.as_str())
                        .selected(theme == current)
                    })
                    .collect();
                self.open_settings_dropdown(page, choices);
                return;
            }
            Page::ColorScheme => {
                let current = self.appearance().dark_override;
                let choices = COLOR_SCHEMES
                    .into_iter()
                    .map(|(mode, label, id)| {
                        Choice::new(
                            label,
                            Command::Appearance(AppearanceSelection::ColorScheme(mode)),
                        )
                        .selector(id)
                        .selected(mode == current)
                    })
                    .collect();
                self.open_settings_dropdown(page, choices);
                return;
            }
            Page::CreateProject | Page::MissingMedia | Page::CaptionSpeech | Page::Export => {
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
            if dialog.number_edit.is_some() || !matches!(choice.action, Command::Spin(..)) {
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
        use shrimply_nori_components::number::{accepted_value, parse_fraction};
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return;
        };
        let Some((index, field)) = dialog.number_edit.take() else {
            return;
        };
        if let Command::ProjectSetting(ProjectSetting::Dimension(property, axis)) =
            &dialog.choices[index].action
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
        let Command::Spin(_, config, target) = &dialog.choices[index].action else {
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
        let value = value.to_string();
        let result = match target.clone() {
            NumberTarget::Setting(id) => {
                self.apply_settings_command(SettingsCommand::SetNumber { id, value }, None)
            }
            NumberTarget::Export(key) => {
                self.export_set(&key, &serde_json::Value::String(value));
                Ok(())
            }
            NumberTarget::Caption(i) => self.edit_caption(caption::Edit::Value(i, value)),
        };
        self.report_err(result);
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
        if let Some(dialog) = self.ui.dialog.as_mut().filter(|d| d.has_pages()) {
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
        let Some(dialog) = self.ui.dialog.as_ref().filter(|d| d.has_pages()) else {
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
            app_settings::panel::category_search(properties.navigation.clone(), &query)
        } else if dialog
            .panel
            .as_ref()
            .is_some_and(|p| matches!(p.category, Page::Shortcuts(_)))
        {
            app_settings::panel::category_search(shortcuts::snapshot(&self.app_settings), &query)
        } else {
            let store = self.app_settings.clone();
            let Ok(document) = self
                .settings
                .apply(&store, SettingsCommand::CategorySearch(query.clone()))
            else {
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
            dialog
                .choices
                .iter()
                .position(|choice| matches!(choice.action, Command::Settings(c) if c == page))
        }) else {
            return;
        };
        self.present_dropdown(Action::Choice(anchor), choices);
    }

    pub(super) fn set_appearance_selection(
        &mut self,
        selection: AppearanceSelection,
    ) -> Result<(), String> {
        let (key, value) = match selection {
            AppearanceSelection::CodeTheme(theme) => (NoriAppearance::CodeTheme, theme.as_str()),
            AppearanceSelection::Style(style) => (NoriAppearance::Style, style.id()),
            AppearanceSelection::ColorScheme(mode) => (
                NoriAppearance::ColorScheme,
                COLOR_SCHEMES
                    .iter()
                    .find(|(candidate, ..)| *candidate == mode)
                    .map_or("system", |(_, _, id)| *id),
            ),
        };
        app_settings::set_nori_appearance(&self.app_settings, key, value)?;
        self.set_appearance.update(|current| match selection {
            AppearanceSelection::CodeTheme(code_theme) => Appearance {
                code_theme,
                ..*current
            },
            AppearanceSelection::Style(style) => Appearance { style, ..*current },
            AppearanceSelection::ColorScheme(mode) => Appearance {
                dark_override: mode,
                ..*current
            },
        });
        #[cfg(target_os = "macos")]
        if let AppearanceSelection::ColorScheme(mode) = selection {
            self.refresh_system_theme_with_override(self.window().theme(), mode);
        }
        Ok(())
    }

    fn mount_settings_panel(&mut self, page: Page, document: &SettingsDocument) -> Option<Dialog> {
        let mut dialog = model::panel_dialog(page, document);
        self.restore_settings_panel(&mut dialog);
        self.ui.dialog.replace(dialog)
    }

    pub(super) fn apply_settings_command(
        &mut self,
        command: SettingsCommand,
        path: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let store = self.app_settings.clone();
        if let Some(page @ Page::Shortcuts(_)) = self
            .ui
            .modal_parents
            .last()
            .and_then(|d| d.panel.as_ref())
            .map(|p| p.category)
        {
            shortcuts::apply(&store, &command)?;
            self.mount_settings_panel(page, &shortcuts::snapshot(&store));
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
            self.show_settings(Page::Category(SettingPage::Cache));
            return Ok(());
        }
        let language = self.prefs.with(|prefs| prefs.language);
        let document = match command {
            SettingsCommand::CopyCode(code) => {
                self.submit_clipboard(clipboard::Request::Write(clipboard::CopyText::Selection(
                    code,
                )));
                return Ok(());
            }
            SettingsCommand::OpenBrowserLink(url) => {
                commands::open_external(&url)?;
                return Ok(());
            }
            command => self.settings.apply_with_path(&store, command, path)?,
        };
        if language != self.prefs.with(|prefs| prefs.language)
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.reload_document();
        }
        if self.ui.presenter.is_some() {
            if let Some(page) = self.settings.page {
                self.ui.dialog = Some(model::panel_dialog(Page::Category(page), &document));
            }
            return Ok(());
        }
        let category = self.settings.current_page();
        if document.server_config.is_some() && self.ui.panel().is_some_and(|p| !p.server_config) {
            self.ui
                .push_modal(model::panel_dialog(Page::Category(category), &document));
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
                    return self.browse_location(picker.clone(), category);
                }
            } else {
                nori_sys::Selection::Open
            };
            self.choose_file(
                PathAction::Settings(Box::new(picker.clone())),
                nori_sys::FileDialog::new().set_title(&picker.title),
                mode,
                None,
            );
            return Ok(());
        }
        self.mount_settings_panel(Page::Category(category), &document);
        Ok(())
    }

    fn restore_settings_panel(&mut self, dialog: &mut Dialog) {
        dialog.scroll.offset = self.settings.offset;
        let Some(next) = dialog.panel.as_ref() else {
            return;
        };
        let same = |d: &Dialog| d.panel.as_ref().is_some_and(|p| p.same_page(next));
        if let Some(index) = self.ui.modal_parents.iter().rposition(same) {
            let parent = &mut self.ui.modal_parents[index];
            dialog.scroll.offset = parent.scroll.offset;
            dialog.inherit_navigation(parent);
            self.ui.modal_parents.truncate(index);
        } else if let Some(previous) = self.ui.dialog.as_mut().filter(|d| d.panel.is_some()) {
            if same(previous) {
                dialog.settings_section = previous.settings_section.take();
                dialog.scroll = std::mem::take(&mut previous.scroll);
            }
            dialog.inherit_navigation(previous);
        }
    }

    pub(super) fn poll_settings(&mut self) -> bool {
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        app_settings::panel::copilot::poll();
        #[cfg(not(target_arch = "wasm32"))]
        if self.poll_history() {
            return true;
        }
        if self.ui.pointer.pressed
            || !self
                .ui
                .panel()
                .is_some_and(|p| matches!(p.category, Page::Category(_)))
        {
            return false;
        }
        let store = self.app_settings.clone();
        let previous = self.ui.dialog.as_ref().expect("open settings panel");
        let page = self.settings.current_page();
        if previous.number_edit.is_some() || self.settings_search_active() {
            return false;
        }
        let ready = self.settings.poll_changes(page);
        #[cfg(target_arch = "wasm32")]
        let ready = ready
            || page == SettingPage::Cache && {
                let bytes = self.video_cache_bytes() as u64;
                std::mem::replace(&mut self.settings.bridge.extra_cache_bytes, bytes) != bytes
            };
        let store_changed = self.settings.poll_store(&store);
        if !(ready || store_changed) {
            return false;
        }
        let document = self.settings.snapshot(&store);
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        if let Some(login) = &document.copilot_login
            && let Some(url) = &login.browser
        {
            let reply = SettingsCommand::Desktop(app_settings::remote::DesktopCommand::Copilot(
                app_settings::remote::CopilotCommand::BrowserOpened {
                    login: login.login,
                    success: commands::open_external(url).is_ok(),
                },
            ));
            let res = self.apply_settings_command(reply, None);
            self.report_err(res);
            return true;
        }
        self.ui.cancel_controls();
        self.mount_settings_panel(Page::Category(page), &document);
        true
    }

    pub(super) fn apply_color(&mut self, id: SettingId, input: Option<&str>) -> Result<(), String> {
        let color =
            panko::parse_css_color(input.unwrap_or_default().trim()).ok_or("Enter a CSS color")?;
        self.apply_settings_command(SettingsCommand::SetColor { id, color }, None)
    }

    pub(super) fn edit_color(&mut self, title: String, color: Color<u8>, id: SettingId) {
        self.ui.dialog = Some(
            Dialog::single(title, shrimply_i18n::text("Apply"), Command::ApplyColor(id))
                .return_to(self.settings.current_page())
                .color(color, true, false),
        );
    }

    pub(super) fn dismiss_settings(&mut self) -> Result<bool, String> {
        if self
            .ui
            .dialog
            .as_ref()
            .and_then(Dialog::properties)
            .is_some_and(properties::Properties::is_project)
            && let Screen::Editor(editor) = &self.screen
        {
            editor.inspector.discard_project_settings();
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
        if let Some(panel) = dialog
            .panel
            .as_ref()
            .filter(|p| matches!(p.category, Page::Category(_)))
        {
            let store = self.app_settings.clone();
            if panel.server_config {
                self.settings
                    .apply(&store, SettingsCommand::Server(ServerCommand::CloseConfig))?;
                self.pop_modal();
                return Ok(true);
            }
            self.settings.apply(&store, SettingsCommand::Close)?;
            self.settings.page = None;
            self.settings.offset = 0.0;
        }
        Ok(false)
    }

    pub(super) fn change_theme_color(&mut self, input: Option<&str>) -> Result<(), String> {
        let Some(input) = input.map(str::trim) else {
            let initial = self.appearance().theme_color();
            self.ui.dialog = Some(
                Dialog::new(
                    shrimply_i18n::text("Theme Color"),
                    vec![Choice::new(shrimply_i18n::text("Apply"), Command::ThemeColor).primary()],
                )
                .color(initial, false, true)
                .return_to(SettingPage::Appearance),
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
        app_settings::set_nori_appearance(&self.app_settings, NoriAppearance::Primary, input)?;
        self.set_appearance.update(|current| Appearance {
            accent_override: color,
            ..*current
        });
        Ok(())
    }
}
