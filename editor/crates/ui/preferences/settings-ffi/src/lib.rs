//! Shared settings commands and presentation for Nori.

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub mod copilot;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod desktop;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod nonfree;
#[cfg(not(target_arch = "wasm32"))]
mod project_servers;
mod search;
pub mod shortcuts;
#[cfg(not(target_arch = "wasm32"))]
mod trust;

use shrimply_i18n::text;
use shrimply_preferences_core::{
    self as preferences, SharedPreferences,
    remote::{
        ServerConfigPanel, ServerKind, SettingsAction, SettingsCommand, SettingsDocument,
        SettingsGroup, SettingsPage, SettingsRow,
    },
};
use std::path::{Path, PathBuf};

pub fn project_navigation(query: &str, location: &str, history: bool) -> SettingsDocument {
    let page = |id, label, icon, color, fields: &[(&str, &[&str])]| {
        let rows = fields
            .iter()
            .map(|(label, keywords)| {
                SettingsRow::text(text(label), "")
                    .keywords(keywords.iter().map(|&k| k.to_owned()).collect())
            })
            .collect();
        SettingsPage::new(id, label, icon, color, vec![SettingsGroup::new("", rows)])
    };
    let mut pages = vec![
        page(
            "project",
            "Settings",
            "sliders-symbolic",
            "#455DA5",
            &[("Frame Rate", &["FPS"]), ("Resolution", &["width", "height", "canvas"]), ("Tags", &[])],
        ),
        page(
            "info",
            "Info",
            "dialog-information-symbolic",
            "#336AC6",
            &[("Tracks", &[]), ("Duration", &[]), (location, &["Location"])],
        ),
    ];
    if history {
        pages.push(SettingsPage::new(
            "history",
            "History",
            "document-open-recent-symbolic",
            "#7651A6",
            Vec::new(),
        ));
    }
    category_search(SettingsDocument::new(pages), query)
}

pub fn category_search(mut document: SettingsDocument, query: &str) -> SettingsDocument {
    search::register(&mut document, &query.trim().to_lowercase());
    document
}

pub type ComputeProbe = async_channel::Receiver<Result<String, String>>;

pub fn probe_compute_server(input: &str) -> Result<ComputeProbe, String> {
    let url = preferences::normalize_server_url(input).map_err(str::to_owned)?;
    let (sender, receiver) = async_channel::bounded(1);
    let done = move |result: Result<preferences::ServerStatus, String>| {
        let _ = sender
            .try_send(result.map(|status| preferences::present_compute_server(&status).summary));
    };
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || done(preferences::compute_server_status(&url)));
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        done(preferences::compute_server_status(&url).await)
    });
    Ok(receiver)
}

enum ServerConfig {
    Inference(String),
    #[cfg(not(target_arch = "wasm32"))]
    Project(project_servers::Config),
}

#[derive(Default)]
pub struct Preferences {
    #[cfg(target_arch = "wasm32")]
    pub video_cache_bytes: usize,
    search_query: String,
    preferences: preferences::remote::PreferencesUi,
    #[cfg(not(target_arch = "wasm32"))]
    trust: trust::Sources,
    #[cfg(not(target_arch = "wasm32"))]
    servers: project_servers::Settings,
    server_config: Option<ServerConfig>,
    reveal: Option<PathBuf>,
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    desktop: desktop::Settings,
}

impl Preferences {
    #[cfg(target_os = "linux")]
    pub fn load_acceleration_devices(
        &mut self,
        cached_devices: fn() -> Option<desktop::AccelerationDevices>,
    ) {
        self.desktop.acceleration = Some(desktop::Acceleration::Loading(cached_devices));
    }

    pub fn poll_servers(&mut self) -> bool {
        let changed = self.preferences.poll_servers();
        #[cfg(target_arch = "wasm32")]
        return changed;
        #[cfg(not(target_arch = "wasm32"))]
        {
            changed
                || self.servers.versions_ready()
                || matches!(&self.server_config, Some(ServerConfig::Project(c)) if c.storage_ready())
        }
    }

    pub fn has_pending_changes(&self) -> bool {
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        if self.desktop.pending() {
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        return self.preferences.pending();
        #[cfg(not(target_arch = "wasm32"))]
        self.servers.pending()
    }

    /// Build the form snapshot only when a discovery or sign-in result is ready.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_server_form(
        &mut self,
        store: &SharedPreferences,
        signing_in: bool,
        discovering: bool,
    ) -> Option<SettingsDocument> {
        self.servers
            .form_result_ready(signing_in, discovering)
            .then(|| self.snapshot(store))
    }

    pub fn snapshot(&mut self, store: &SharedPreferences) -> SettingsDocument {
        let document = self.preferences.snapshot(store);
        self.document(store, document)
    }

    fn document(
        &mut self,
        store: &SharedPreferences,
        mut document: SettingsDocument,
    ) -> SettingsDocument {
        #[cfg(not(target_arch = "wasm32"))]
        self.servers.decorate(
            store,
            &mut document,
            match &mut self.server_config {
                Some(ServerConfig::Project(config)) => Some(config),
                _ => None,
            },
        );
        if let Some(config) = &mut self.server_config {
            let current = preferences::snapshot(store);
            let panel = match config {
                ServerConfig::Inference(url) if current.compute_server_urls.contains(url) => {
                    Some(ServerConfigPanel {
                        title: text("Inference Server Config").into_owned(),
                        groups: self.preferences.server_config(url),
                    })
                }
                #[cfg(not(target_arch = "wasm32"))]
                ServerConfig::Project(config) if current.project_server_urls.contains(&config.url) => {
                    Some(ServerConfigPanel {
                        title: text("Project Server Config").into_owned(),
                        groups: self.servers.config(config),
                    })
                }
                _ => None,
            };
            if panel.is_some() {
                document.server_config = panel;
            } else {
                self.server_config = None;
            }
        }
        #[cfg(target_arch = "wasm32")]
        let (label, bytes) = ("Video", self.video_cache_bytes as u64);
        #[cfg(not(target_arch = "wasm32"))]
        let (label, bytes) = {
            *document.page_mut("preferences:trust").expect("Trust settings page") = self.trust.page();
            let project_media_bytes = shrimply_project_service::MediaCache::shared()
                .and_then(|cache| cache.cached_bytes().map_err(|e| e.to_string()))
                .unwrap_or_default();
            ("Downloaded assets", shrimply_asset::remote::cached_bytes() as u64 + project_media_bytes)
        };
        let display = if bytes > 0 && bytes < 1024 * 1024 {
            format!("{} KiB", bytes.div_ceil(1024))
        } else {
            format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
        };
        *document.page_mut("preferences:cache").expect("Cache settings page") =
            SettingsPage::for_preference(
                preferences::PreferencePage::Cache,
                vec![
                    SettingsGroup::new(label, vec![SettingsRow::text(text("Cached"), display)])
                        .with_header_action(
                            SettingsAction::command(text("Clear cache"), SettingsCommand::HttpCacheClear)
                                .icon("user-trash-symbolic")
                                .enabled(bytes != 0),
                        ),
                ],
            );
        #[cfg(not(target_arch = "wasm32"))]
        self.trust.decorate(&mut document);
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        self.desktop.decorate(store, &mut document);
        search::register(&mut document, &self.search_query);
        document
    }

    pub fn apply(
        &mut self,
        store: &SharedPreferences,
        command: SettingsCommand,
    ) -> Result<SettingsDocument, String> {
        self.apply_with_path(store, command, None)
    }

    pub fn take_reveal(&mut self) -> Option<PathBuf> {
        self.reveal.take()
    }

    pub fn apply_with_path(
        &mut self,
        store: &SharedPreferences,
        command: SettingsCommand,
        path: Option<&Path>,
    ) -> Result<SettingsDocument, String> {
        let _ = path;
        if let SettingsCommand::CategorySearch { query } = command {
            self.search_query = query.trim().to_lowercase();
            return Ok(self.snapshot(store));
        }
        self.reveal = None;
        match command {
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::HttpCacheClear => {
                shrimply_asset::remote::clear_cache();
                shrimply_project_service::MediaCache::shared()?
                    .clear()
                    .map_err(|error| error.to_string())?;
            }
            SettingsCommand::PreferencesClose => {
                #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                self.desktop.close();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.trust = Default::default();
                }
                self.server_config = None;
            }
            SettingsCommand::ServerConfig { kind, url } => {
                let current = preferences::snapshot(store);
                self.server_config = Some(match kind {
                    ServerKind::Inference if current.compute_server_urls.iter().any(|i| i == &url) => {
                        self.preferences.check_server(&url);
                        ServerConfig::Inference(url)
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    ServerKind::Project if current.project_server_urls.iter().any(|i| i == &url) => {
                        self.servers.refresh(&url);
                        ServerConfig::Project(project_servers::Config::new(url))
                    }
                    _ => return Err("Server selection is no longer available".into()),
                });
            }
            SettingsCommand::ServerConfigClose => self.server_config = None,
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::ProjectServerCheck { url } => {
                let Some(ServerConfig::Project(config)) = &mut self.server_config else {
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
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            command @ (SettingsCommand::DesktopAccelerationDevice { .. }
            | SettingsCommand::DesktopBlenderPick
            | SettingsCommand::DesktopBlenderCancel
            | SettingsCommand::DesktopBlenderClear
            | SettingsCommand::DesktopBlenderSet
            | SettingsCommand::DesktopCliInstall
            | SettingsCommand::DesktopCopilotInstall
            | SettingsCommand::DesktopCopilotLogin
            | SettingsCommand::DesktopCopilotLogout
            | SettingsCommand::DesktopCopilotCancel { .. }
            | SettingsCommand::DesktopCopilotBrowserOpened { .. }
            | SettingsCommand::DesktopCopilotMessage { .. }
            | SettingsCommand::DesktopCopilotSetInline { .. }
            | SettingsCommand::DesktopCodecInstall { .. }
            | SettingsCommand::DesktopCodecCancel
            | SettingsCommand::DesktopCodecAccept
            | SettingsCommand::DesktopCodecEnable { .. }) => {
                self.desktop.apply(store, &command, path)?;
            }
            SettingsCommand::FontSelectNative { family } => {
                if family.name().trim().is_empty() {
                    return Err("Font family is required".into());
                }
                preferences::set_default_text_font_family(store, family.clone());
                if preferences::snapshot(store).default_text_font_family != family {
                    return Err(shrimply_i18n::text("Could not save the default text font").into_owned());
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            command @ (SettingsCommand::TrustPick { .. }
            | SettingsCommand::TrustCancel { .. }
            | SettingsCommand::TrustAdd { .. }
            | SettingsCommand::TrustRemove { .. }
            | SettingsCommand::TrustInfo { .. }
            | SettingsCommand::TrustShow { .. }
            | SettingsCommand::DialogClose) => {
                self.reveal = self.trust.apply(&command, path)?;
                return Ok(self.snapshot(store));
            }
            command => {
                if let Some((previous, updated_url)) = self.preferences.apply(store, &command)?
                    && let Some(ServerConfig::Inference(url)) = &mut self.server_config
                    && previous == *url
                {
                    *url = updated_url;
                }
            }
        }
        Ok(self.snapshot(store))
    }
}
