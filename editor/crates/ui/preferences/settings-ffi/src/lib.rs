//! Shared settings commands and presentation for native UI bridges.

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
use serde_json::{Value, json};
use shrimply_components_core::presentation::normalize_control;
use shrimply_i18n::text;
use shrimply_preferences_core::{self as preferences, SharedPreferences};
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
pub fn project_location_label(path: &Path) -> &'static str {
    if matches!(
        shrimply_project_service::SharedWorkspace::open(path),
        Ok(Some(_))
    ) {
        "Host"
    } else {
        "Project File"
    }
}

pub fn project_navigation(query: &str, location: &str, history: bool) -> Value {
    use preferences::remote::{category_document, category_page};
    let page = |id, label, icon, color, fields: &[(&str, &[&str])]| {
        let controls: Vec<_> = fields
            .iter()
            .map(|(label, keywords)| json!({"label":text(label),"search_keywords":keywords}))
            .collect();
        category_page(id, label, icon, color, vec![json!({"controls":controls})])
    };
    let mut pages = vec![
        page(
            "project",
            "Settings",
            "sliders-symbolic",
            "#455DA5",
            &[
                ("Frame Rate", &["FPS"]),
                ("Resolution", &["width", "height", "canvas"]),
                ("Tags", &[]),
            ],
        ),
        page(
            "info",
            "Info",
            "dialog-information-symbolic",
            "#336AC6",
            &[
                ("Tracks", &[]),
                ("Duration", &[]),
                (location, &["Location"]),
            ],
        ),
    ];
    if history {
        pages.push(category_page(
            "history",
            "History",
            "document-open-recent-symbolic",
            "#7651A6",
            vec![],
        ));
    }
    category_search(category_document("Project", pages), query)
}

pub fn category_search(mut document: Value, query: &str) -> Value {
    search::register(
        &mut document,
        &query.trim().to_lowercase(),
        "Search settings",
    );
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
    shortcuts: Option<shortcuts::ShortcutSettings>,
    search_query: String,
    preferences: preferences::remote::PreferencesUi,
    #[cfg(not(target_arch = "wasm32"))]
    fonts: shrimply_font_picker_ffi::Picker,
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
    pub fn for_shortcuts(platform: preferences::shortcuts::Platform) -> Self {
        Self {
            shortcuts: Some(shortcuts::ShortcutSettings::new(platform)),
            ..Self::default()
        }
    }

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
                || matches!(&self.server_config, Some(ServerConfig::Project(config)) if config.storage_ready())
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

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_fonts(&mut self, store: &SharedPreferences) {
        for family in self.fonts.poll().1 {
            preferences::set_default_text_font_family(store, family);
        }
    }

    /// Build the form snapshot only when a discovery or sign-in result is ready.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_server_form(
        &mut self,
        store: &SharedPreferences,
        signing_in: bool,
        discovering: bool,
    ) -> Option<Value> {
        self.servers
            .form_result_ready(signing_in, discovering)
            .then(|| self.snapshot(store))
    }

    pub fn snapshot(&mut self, store: &SharedPreferences) -> Value {
        if let Some(shortcuts) = &self.shortcuts {
            let mut document = shortcuts.snapshot(store);
            search::register(&mut document, &self.search_query, "Search shortcuts");
            return document;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_fonts(store);
        let document = self.preferences.snapshot(store);
        self.document(store, document)
    }

    fn document(&mut self, store: &SharedPreferences, mut document: Value) -> Value {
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
            let config = match config {
                ServerConfig::Inference(url) if current.compute_server_urls.contains(url) => {
                    Some((
                        "Inference Server Config",
                        self.preferences.server_config(url),
                    ))
                }
                #[cfg(not(target_arch = "wasm32"))]
                ServerConfig::Project(config)
                    if current.project_server_urls.contains(&config.url) =>
                {
                    Some(("Project Server Config", self.servers.config(config)))
                }
                _ => None,
            };
            if let Some((title, controls)) = config {
                let mut config = json!({
                    "widget":"group","title":text(title),"controls":controls,
                    "close_label":text("Done"),"close_command":{"action":"server_config_close"},
                });
                normalize_control(&mut config, "settings:server-config");
                document["server_config"] = config;
            } else {
                self.server_config = None;
            }
        }
        let pages = document["controls"]
            .as_array_mut()
            .expect("preference pages");
        #[cfg(target_arch = "wasm32")]
        let (label, bytes) = ("Video", self.video_cache_bytes as u64);
        #[cfg(not(target_arch = "wasm32"))]
        let (label, bytes) = {
            let trust = pages
                .iter_mut()
                .find(|page| page["id"] == "preferences:trust")
                .expect("Trust settings page");
            *trust = self.trust.page();
            let project_media_bytes = shrimply_project_service::MediaCache::shared()
                .and_then(|cache| cache.cached_bytes().map_err(|error| error.to_string()))
                .unwrap_or_default();
            let bytes = shrimply_asset::remote::cached_bytes() as u64 + project_media_bytes;
            ("Downloaded assets", bytes)
        };
            let cache = pages
                .iter_mut()
                .find(|page| page["id"] == "preferences:cache")
                .expect("Cache settings page");
            *cache = preferences::remote::page(
                preferences::PreferencePage::Cache,
                vec![json!({
                    "widget":"group",
                    "label":shrimply_i18n::text(label),
                        "controls":[{"widget":"text","label":shrimply_i18n::text("Cached"),
                        "display":if bytes > 0 && bytes < 1024 * 1024 {format!("{} KiB", bytes.div_ceil(1024))} else {format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))},
                        "editable":false}],
                    "header_action":{"widget":"button","label":shrimply_i18n::text("Clear cache"),
                        "icon":"user-trash-symbolic","enabled":bytes != 0,
                        "command":{"action":"http_cache_clear"}}
                })],
            );
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(picker) = self.fonts.snapshot(
            &[preferences::snapshot(store).default_text_font_family],
            "preferences",
        ) {
            document["font_picker"] = picker;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.trust.decorate(&mut document);
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        self.desktop.decorate(store, &mut document);
        document["pending"] = json!(self.has_pending_changes());
        document["close_command"] = json!({"action":"preferences_close"});
        search::register(&mut document, &self.search_query, "Search settings");
        document
    }

    pub fn apply(&mut self, store: &SharedPreferences, request: &Value) -> Result<Value, String> {
        self.apply_with_path(store, request, None)
    }

    pub fn take_reveal(&mut self) -> Option<PathBuf> {
        self.reveal.take()
    }

    pub fn apply_with_path(
        &mut self,
        store: &SharedPreferences,
        request: &Value,
        path: Option<&Path>,
    ) -> Result<Value, String> {
        if request["action"] == "category_search" {
            self.search_query = request["query"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            return Ok(self.snapshot(store));
        }
        if let Some(shortcuts) = &self.shortcuts {
            shortcuts.apply(store, request)?;
            return Ok(self.snapshot(store));
        }
        self.reveal = None;
        let path = path.or_else(|| request["path"].as_str().map(Path::new));
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_fonts(store);
        let action = request["action"]
            .as_str()
            .ok_or("Preference action is required")?;
        match action {
            #[cfg(not(target_arch = "wasm32"))]
            "http_cache_clear" => {
                shrimply_asset::remote::clear_cache();
                shrimply_project_service::MediaCache::shared()?
                    .clear()
                    .map_err(|error| error.to_string())?;
            }
            "preferences_close" => {
                #[cfg(not(target_arch = "wasm32"))]
                self.fonts.close();
                #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                self.desktop.close();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.trust = Default::default();
                }
                self.server_config = None;
            }
            "server_config" => {
                let url = request["url"].as_str().ok_or("Server URL is required")?;
                let current = preferences::snapshot(store);
                self.server_config = Some(match request["kind"].as_str() {
                    Some("inference")
                        if current.compute_server_urls.iter().any(|item| item == url) =>
                    {
                        self.preferences.check_server(url);
                        ServerConfig::Inference(url.into())
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Some("project")
                        if current.project_server_urls.iter().any(|item| item == url) =>
                    {
                        self.servers.refresh(url);
                        ServerConfig::Project(project_servers::Config::new(url.into()))
                    }
                    _ => return Err("Server selection is no longer available".into()),
                });
            }
            "server_config_close" => self.server_config = None,
            #[cfg(not(target_arch = "wasm32"))]
            "project_server_check" => {
                let Some(ServerConfig::Project(config)) = &mut self.server_config else {
                    return Err("Project server configuration is closed".into());
                };
                if request["url"] != config.url {
                    return Err("Server selection is no longer available".into());
                }
                if config.storage_pending() || self.servers.pending() {
                    return Err("Server request is already running".into());
                }
                self.servers.refresh(&config.url);
                *config = project_servers::Config::new(config.url.clone());
            }
            #[cfg(not(target_arch = "wasm32"))]
            action if action.starts_with("project_server_") => {
                self.servers.apply(store, request)?;
            }
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            action if action.starts_with("desktop_") => {
                self.desktop.apply(store, request, path)?;
            }
            "font_select_native" => {
                let family =
                    serde_json::from_value::<preferences::FontFamily>(request["family"].clone())
                        .map_err(|error| error.to_string())?;
                if family.name().trim().is_empty() {
                    return Err("Font family is required".into());
                }
                preferences::set_default_text_font_family(store, family.clone());
                if preferences::snapshot(store).default_text_font_family != family {
                    return Err(
                        shrimply_i18n::text("Could not save the default text font").into_owned()
                    );
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            action if action.starts_with("font_") => {
                self.fonts.apply(request)?;
            }
            #[cfg(not(target_arch = "wasm32"))]
            action if action.starts_with("trust_") || action == "dialog_close" => {
                self.reveal = self.trust.apply(request, path)?;
                let mut document = self.snapshot(store);
                if let Some(path) = self.reveal.as_deref().and_then(Path::to_str) {
                    document["show_in_files"] = json!(path);
                }
                return Ok(document);
            }
            _ => {
                if let Some(updated_url) = self.preferences.apply(store, request)?
                    && let Some(ServerConfig::Inference(url)) = &mut self.server_config
                    && request["url"] == *url
                {
                    *url = updated_url;
                }
            }
        }
        Ok(self.snapshot(store))
    }
}
