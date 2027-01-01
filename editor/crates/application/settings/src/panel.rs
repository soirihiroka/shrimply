//! Shared settings commands, search, and page builders for Nori.

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub mod copilot;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod desktop;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod nonfree;
#[cfg(not(target_arch = "wasm32"))]
mod trust;

use std::{collections::HashMap, path::Path, sync::mpsc};

use panko_core::{Fraction, Time, fraction_is_finite, fraction_scaled_integer};
use shrimply_compute_client::{ServerStatus, set_compute_device as select_compute_device};
use shrimply_i18n::{text, text_args};

use crate::{
    self as app_settings, AUDIO_TRANSITION_DURATION_SCALE, GPU_MEMORY_SCALE, PlayheadFollowMode,
    PreviewDownsampleMethod, PreviewUpsampleMethod, SettingId as Id, SettingPage, SharedSettings,
    VISUAL_DURATION_SCALE,
    remote::{
        ControlKind, FormField, FormSpec, FormSubmit, FormTarget, SearchResult, ServerCommand,
        ServerConfigPanel, ServerKind, SettingsAction, SettingsCommand, SettingsDocument,
        SettingsGroup, SettingsListRow, SettingsPage, SettingsRow, server_connection,
        server_info_row, server_url_row, setting_pages,
    },
};

const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;

pub fn project_navigation(query: &str, location: &str, history: bool) -> SettingsDocument {
    let page = |id, label, icon, color, fields: &[(&str, &[&str])]| {
        let rows = fields
            .iter()
            .map(|(l, kw)| {
                SettingsRow::text(text(l), "").keywords(kw.iter().map(|&k| k.to_owned()).collect())
            })
            .collect();
        SettingsPage::new(id, label, icon, color, vec![SettingsGroup::new("", rows)])
    };
    let mut pages = vec![
        page(
            "project",
            "Settings",
            "sliders-symbolic",
            panko::Color::ACCENT_BLUE,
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
            panko::Color::ACCENT_BLUE,
            &[
                ("Tracks", &[]),
                ("Duration", &[]),
                (location, &["Location"]),
            ],
        ),
    ];
    if history {
        pages.push(SettingsPage::new(
            "history",
            "History",
            "document-open-recent-symbolic",
            panko::Color::ACCENT_PURPLE,
            Vec::new(),
        ));
    }
    category_search(SettingsDocument::new(pages), query)
}

pub fn category_search(mut document: SettingsDocument, query: &str) -> SettingsDocument {
    register_search(&mut document, &query.trim().to_lowercase());
    document
}

pub type ComputeProbe = async_channel::Receiver<Result<String, String>>;

fn spawn_compute(
    url: String,
    device: Option<String>,
    done: impl FnOnce(String, Result<ServerStatus, String>) + Send + 'static,
) {
    let task = async move {
        let res = match device {
            Some(d) => select_compute_device(&url, &d).await,
            None => app_settings::compute_server_status(&url).await,
        };
        done(url, res);
    };
    #[cfg(not(target_arch = "wasm32"))]
    let _ = shrimply_rpc::spawn(task);
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(task);
}

fn server_version(status: &ServerStatus) -> String {
    if status.server.git_short_hash.is_empty() {
        status.server.version.clone()
    } else {
        format!(
            "{} ({})",
            status.server.version, status.server.git_short_hash
        )
    }
}

fn server_summary(status: &ServerStatus) -> String {
    let localized = text_args("Version %{version}", &[("version", server_version(status))]);
    if status.status.eq_ignore_ascii_case("ok") {
        localized
    } else {
        format!("{localized} · {}", status.status.to_uppercase())
    }
}

pub fn probe_compute_server(input: &str) -> Result<ComputeProbe, String> {
    let url = app_settings::normalize_server_url(input).map_err(str::to_owned)?;
    let (sender, receiver) = async_channel::bounded(1);
    spawn_compute(url, None, move |_, result| {
        let _ = sender.try_send(result.map(|s| server_summary(&s)));
    });
    Ok(receiver)
}

fn compute_server_editor(label: &str, endpoint: Option<&str>) -> SettingsAction {
    let title = text(label).into_owned();
    SettingsAction::form(
        title.clone(),
        FormTarget::Editor(FormSpec {
            title,
            fields: vec![FormField {
                label: text("Server URL").into_owned(),
                value: endpoint.unwrap_or_default().to_owned(),
                password: false,
            }],
            confirm_label: text(if endpoint.is_some() {
                "Save"
            } else {
                "Add Server"
            })
            .into_owned(),
            cancel_label: text("Cancel").into_owned(),
            pending_label: None,
            probe_server: true,
            discover_servers: (cfg!(not(target_arch = "wasm32")) && endpoint.is_none())
                .then_some(ServerKind::Inference),
            submit: match endpoint {
                Some(url) => FormSubmit::ComputeServerEdit(url.to_owned()),
                None => FormSubmit::ComputeServerAdd,
            },
        }),
    )
}

type ServerResult = Result<ServerStatus, String>;

pub struct SettingsBridge {
    pub extra_cache_bytes: u64,
    search_query: String,
    sender: mpsc::Sender<(String, u64, ServerResult)>,
    receiver: mpsc::Receiver<(String, u64, ServerResult)>,
    servers: HashMap<String, ServerResult>,
    requests: HashMap<String, (u64, bool)>,
    device_errors: HashMap<String, String>,
    next_request: u64,
    #[cfg(not(target_arch = "wasm32"))]
    trust: trust::Sources,
    inference_config: Option<String>,
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    desktop: desktop::Settings,
}

impl Default for SettingsBridge {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            extra_cache_bytes: 0,
            search_query: String::new(),
            sender,
            receiver,
            servers: HashMap::new(),
            requests: HashMap::new(),
            device_errors: HashMap::new(),
            next_request: 0,
            #[cfg(not(target_arch = "wasm32"))]
            trust: Default::default(),
            inference_config: None,
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            desktop: Default::default(),
        }
    }
}

impl SettingsBridge {
    pub fn poll_servers(&mut self) -> bool {
        let mut changed = false;
        while let Ok((url, request, status)) = self.receiver.try_recv() {
            if let Some(&(active, device)) = self.requests.get(&url)
                && active == request
            {
                changed = true;
                self.requests.remove(&url);
                match status {
                    Err(error) if device => {
                        self.device_errors.insert(url, error);
                    }
                    result => {
                        self.servers.insert(url, result);
                    }
                }
            }
        }
        changed
    }

    pub fn has_pending_changes(&self) -> bool {
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        if self.desktop.pending() {
            return true;
        }
        !self.requests.is_empty()
    }

    pub fn poll_changes(&mut self, active_page: Option<SettingPage>) -> bool {
        let servers = self.poll_servers()
            && (active_page == Some(SettingPage::Servers) || self.inference_config.is_some());
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        if self
            .desktop
            .poll_changes(active_page == Some(SettingPage::Integrations))
        {
            return true;
        }
        servers
    }

    fn request_server(&mut self, url: String, device: Option<String>) {
        self.next_request = self
            .next_request
            .checked_add(1)
            .expect("Settings server request overflow");
        let request = self.next_request;
        self.requests
            .insert(url.clone(), (request, device.is_some()));
        self.device_errors.remove(&url);
        let sender = self.sender.clone();
        spawn_compute(url, device, move |url, status| {
            let _ = sender.send((url, request, status));
        });
    }

    fn compute_servers_group(&self, store: &SharedSettings) -> SettingsGroup {
        let settings = app_settings::snapshot(store);
        let rows = settings
            .compute_server_urls
            .iter()
            .map(|endpoint| {
                let subtitle = if self.requests.contains_key(endpoint) {
                    text("Connecting…").into_owned()
                } else {
                    match self.servers.get(endpoint) {
                        Some(Ok(status)) => server_summary(status),
                        Some(Err(_)) => {
                            text("Could not reach a Shrimply server at this URL").into_owned()
                        }
                        None => String::new(),
                    }
                };
                SettingsListRow {
                    label: endpoint.clone(),
                    subtitle,
                    icon: "network-server-symbolic".into(),
                    enabled: true,
                    selected: false,
                    select: None,
                    actions: vec![
                        SettingsAction::command(
                            text("Config"),
                            SettingsCommand::Server(ServerCommand::Config {
                                kind: ServerKind::Inference,
                                url: endpoint.clone(),
                            }),
                        ),
                        SettingsAction::command(
                            text("Delete Server"),
                            SettingsCommand::Server(ServerCommand::Remove(endpoint.clone())),
                        ),
                    ],
                    ..Default::default()
                }
            })
            .collect();
        SettingsGroup::new(
            "Inference Servers",
            vec![SettingsRow::new(
                "",
                ControlKind::List {
                    kind: "inference",
                    radio: false,
                    actions_label: text("Server actions").into_owned(),
                    rows,
                    add: Some(compute_server_editor("Add Server", None)),
                },
            )],
        )
    }

    fn server_config(&self, url: &str) -> Vec<SettingsGroup> {
        let status = self.servers.get(url);
        let checking = self.requests.contains_key(url);
        let mut connection = vec![server_url_row(
            url,
            compute_server_editor("Edit URL", Some(url)),
        )];
        if checking {
            connection.push(SettingsRow::loading("Connecting…"));
        } else if let Some(Err(error)) = status {
            connection.push(server_info_row("Status", error));
        }
        let mut sections = Vec::new();
        if let Some(Ok(s)) = status {
            connection.extend([
                server_info_row("Version", &server_version(s)),
                server_info_row(
                    "Protocol",
                    &format!("{}.{}", s.protocol.major, s.protocol.minor),
                ),
            ]);
            let cuda = match (&s.torch.cuda_runtime, s.torch.cuda_available) {
                (Some(rt), true) => text_args("%{runtime} · Available", &[("runtime", rt.clone())]),
                (None, true) => text("Available").into_owned(),
                (_, false) => text("Unavailable").into_owned(),
            };
            let mut compute = vec![
                server_info_row("PyTorch", &s.torch.version),
                server_info_row("CUDA", &cuda),
            ];
            if !s.torch.devices.is_empty() {
                let device_label = |d: &shrimply_compute_client::Device| {
                    d.total_memory_bytes.map_or_else(
                        || d.name.clone(),
                        |b| {
                            format!(
                                "{} · {} ({:.1} GiB)",
                                d.id.to_uppercase().replace(':', " "),
                                d.name,
                                b as f64 / BYTES_PER_GIB
                            )
                        },
                    )
                };
                let selected = s
                    .torch
                    .devices
                    .iter()
                    .position(|d| d.id == s.torch.selected_device);
                let display = selected
                    .and_then(|i| s.torch.devices.get(i))
                    .map_or_else(|| "—".to_owned(), device_label);
                let choices = s
                    .torch
                    .devices
                    .iter()
                    .map(|d| {
                        SettingsAction::command(
                            device_label(d),
                            SettingsCommand::Server(ServerCommand::Device {
                                url: url.to_owned(),
                                device: d.id.clone(),
                            }),
                        )
                    })
                    .collect();
                compute.push(
                    SettingsRow::new(
                        text("Device"),
                        ControlKind::Choice {
                            display,
                            selected,
                            choices,
                        },
                    )
                    .enabled(!checking),
                );
            }
            if let Some(error) = self.device_errors.get(url) {
                compute.push(server_info_row("Status", error));
            }
            let jobs = text_args(
                "%{queued} queued · %{active} active",
                &[
                    ("queued", s.compute.queued_jobs.to_string()),
                    ("active", s.compute.active_jobs.to_string()),
                ],
            );
            let reservations = format!(
                "RAM {:.1} GiB · VRAM {:.1} GiB",
                s.compute.reserved_ram_bytes as f64 / BYTES_PER_GIB,
                s.compute.reserved_vram_bytes as f64 / BYTES_PER_GIB
            );
            let workers: String = s
                .compute
                .workers
                .iter()
                .map(|w| {
                    let cfg = w
                        .configuration
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(
                        "{} · {}{} · {} ×{}",
                        w.service,
                        w.model,
                        if cfg.is_empty() {
                            String::new()
                        } else {
                            format!(" ({cfg})")
                        },
                        w.state,
                        w.copies
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            compute.extend([
                server_info_row("Jobs", &jobs),
                server_info_row("Reserved memory", &reservations),
                if workers.is_empty() {
                    server_info_row("Workers", &text("None"))
                } else {
                    server_info_row("Workers", &workers)
                },
            ]);
            let features = if s.capabilities.is_empty() {
                text("None").into_owned()
            } else {
                s.capabilities.join(", ")
            };
            sections.push(SettingsGroup::new("Compute", compute));
            sections.push(SettingsGroup::new(
                "Features",
                vec![server_info_row("Available", &features)],
            ));
        }
        sections.insert(
            0,
            server_connection(
                connection,
                !checking,
                SettingsCommand::Server(ServerCommand::Check(url.to_owned())),
            ),
        );
        sections
    }

    pub fn is_searching(&self) -> bool {
        !self.search_query.is_empty()
    }

    pub fn snapshot_for(
        &mut self,
        store: &SharedSettings,
        active_page: Option<SettingPage>,
        decorate: impl FnOnce(&mut SettingsDocument, bool),
    ) -> SettingsDocument {
        let full = !self.search_query.is_empty() || active_page.is_none();
        let need_page = |page: SettingPage| full || active_page == Some(page);
        let need_servers = need_page(SettingPage::Servers) || self.inference_config.is_some();
        let snap = app_settings::snapshot(store);
        let compute_group = if need_servers {
            self.poll_servers();
            self.servers
                .retain(|url, _| snap.compute_server_urls.contains(url));
            self.requests
                .retain(|url, _| snap.compute_server_urls.contains(url));
            self.device_errors
                .retain(|url, _| snap.compute_server_urls.contains(url));
            for endpoint in &snap.compute_server_urls {
                if !self.servers.contains_key(endpoint) && !self.requests.contains_key(endpoint) {
                    self.request_server(endpoint.clone(), None);
                }
            }
            Some(self.compute_servers_group(store))
        } else {
            None
        };
        let mut document = SettingsDocument::new(setting_pages(
            store,
            SettingPage::ALL,
            (!full).then_some(active_page).flatten(),
            compute_group,
        ));
        if need_page(SettingPage::Integrations)
            && let Some(page) = document.page_mut("preferences:integrations")
        {
            page.groups.push(google_ai_group(&snap));
        }
        decorate(&mut document, full);
        if let Some(url) = &self.inference_config {
            if snap.compute_server_urls.contains(url) {
                document.server_config = Some(ServerConfigPanel {
                    title: text("Inference Server Config").into_owned(),
                    groups: self.server_config(url),
                });
            } else {
                self.inference_config = None;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if need_page(SettingPage::Trust) {
            *document
                .page_mut("preferences:trust")
                .expect("Trust settings page") = self.trust.page();
        }
        if need_page(SettingPage::Cache) {
            #[cfg(target_arch = "wasm32")]
            let (label, bytes) = ("Video", self.extra_cache_bytes);
            #[cfg(not(target_arch = "wasm32"))]
            let (label, bytes) = (
                "Downloaded assets",
                shrimply_asset::remote::cached_bytes() as u64 + self.extra_cache_bytes,
            );
            let display = if bytes > 0 && bytes < 1024 * 1024 {
                format!("{} KiB", bytes.div_ceil(1024))
            } else {
                format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
            };
            *document
                .page_mut("preferences:cache")
                .expect("Cache settings page") = SettingsPage::for_setting(
                SettingPage::Cache,
                vec![
                    SettingsGroup::new(label, vec![SettingsRow::text(text("Cached"), display)])
                        .with_header_action(
                            SettingsAction::command(
                                text("Clear cache"),
                                SettingsCommand::HttpCacheClear,
                            )
                            .icon("user-trash-symbolic")
                            .enabled(bytes != 0),
                        ),
                ],
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        if need_page(SettingPage::Trust) || self.trust.has_overlay() {
            self.trust.decorate(&mut document);
        }
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        if need_page(SettingPage::Integrations)
            || self.desktop.has_overlay()
            || self.desktop.has_ready_tasks()
        {
            self.desktop.decorate(store, &mut document);
        }
        register_search(&mut document, &self.search_query);
        document
    }

    pub fn apply_with_path(
        &mut self,
        store: &SharedSettings,
        command: SettingsCommand,
        path: Option<&Path>,
    ) -> Result<(), String> {
        let _ = path;
        use SettingsCommand as C;
        let require_server = |url: &str| {
            app_settings::snapshot(store)
                .compute_server_urls
                .iter()
                .any(|i| i == url)
                .then_some(())
                .ok_or_else(|| "Server selection is no longer available".to_owned())
        };
        match command {
            C::CategorySearch(query) => self.search_query = query.trim().to_lowercase(),
            #[cfg(not(target_arch = "wasm32"))]
            C::HttpCacheClear => shrimply_asset::remote::clear_cache(),
            #[cfg(target_arch = "wasm32")]
            C::HttpCacheClear => {}
            C::Close => {
                #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                self.desktop.close();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.trust = Default::default();
                }
                self.inference_config = None;
            }
            C::CloseDialog => {
                #[cfg(not(target_arch = "wasm32"))]
                self.trust.close_dialog();
            }
            C::FontSelectNative { family } => {
                if family.name().trim().is_empty() {
                    return Err("Font family is required".into());
                }
                app_settings::set_default_text_font_family(store, family.clone());
                if app_settings::snapshot(store).default_text_font_family != family {
                    return Err(text("Could not save the default text font").into_owned());
                }
            }
            C::SetBool { id, value } => {
                require_available(id)?;
                match id {
                    Id::PreviewControlsVisible => {
                        app_settings::set_preview_controls_visible(store, value)
                    }
                    Id::PreviewZoomPan => app_settings::set_preview_zoom_pan_enabled(store, value),
                    Id::PreviewVideoRecording => {
                        app_settings::set_preview_video_recording(store, value)
                    }
                    Id::TimelineSelectionFollowsPlayhead => {
                        app_settings::set_timeline_selection_follows_playhead(store, value)
                    }
                    Id::TimelineScrubStopsPlayback => {
                        app_settings::set_timeline_scrub_stops_playback(store, value)
                    }
                    _ => return Err("Setting value has the wrong type".into()),
                }
            }
            C::SetChoice { id, value } => apply_integer_pref(store, id, value)?,
            C::SetNumber { id, value } => {
                let range = id
                    .integer_range()
                    .ok_or("Setting value has the wrong type")?;
                let parsed: Fraction = value.parse().map_err(|_| "Invalid numeric setting")?;
                if !fraction_is_finite(parsed) {
                    return Err("Setting value must be finite".into());
                }
                apply_integer_pref(store, id, fraction_scaled_integer(parsed, range.scale))?;
            }
            C::SetText { id, value } => {
                require_available(id)?;
                let path = (!value.is_empty()).then(|| Path::new(&value));
                match id {
                    Id::YtDlpBinary => {
                        if path.is_some_and(|path| !path.is_absolute()) {
                            return Err("Enter an absolute path to yt-dlp or leave it blank".into());
                        }
                        app_settings::set_yt_dlp_binary(store, &value);
                    }
                    Id::BlenderBinary => {
                        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                        app_settings::apply_blender_binary(store, path.map(Path::to_path_buf));
                        #[cfg(any(target_os = "android", target_arch = "wasm32"))]
                        app_settings::set_blender_binary(store, path);
                    }
                    Id::ChromeBinary => {
                        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                        app_settings::apply_chrome_binary(store, path.map(Path::to_path_buf));
                        #[cfg(any(target_os = "android", target_arch = "wasm32"))]
                        app_settings::set_chrome_binary(store, path);
                    }
                    _ => return Err("Setting value has the wrong type".into()),
                }
            }
            C::SetColor { id, color } => {
                require_available(id)?;
                match id {
                    Id::CaptionBackgroundColor => {
                        app_settings::set_caption_background_color(store, color)
                    }
                    Id::TextSelectionColor => app_settings::set_text_selection_color(store, color),
                    _ => return Err("Setting value has the wrong type".into()),
                }
            }
            C::GoogleAiApiKey(key) => {
                app_settings::set_google_ai_api_key(store, key.as_deref().unwrap_or("").trim());
            }
            C::Server(server) => match server {
                ServerCommand::Config {
                    kind: ServerKind::Inference,
                    url,
                } => {
                    require_server(&url)?;
                    if !self.requests.contains_key(&url) {
                        self.request_server(url.clone(), None);
                    }
                    self.inference_config = Some(url);
                }
                ServerCommand::CloseConfig => self.inference_config = None,
                ServerCommand::Add(url) => {
                    let updated =
                        app_settings::normalize_server_url(&url).map_err(str::to_owned)?;
                    app_settings::update_server_urls(
                        store,
                        app_settings::KEY_COMPUTE_SERVER_URLS,
                        |s| &mut s.compute_server_urls,
                        None,
                        Some(updated),
                    )?;
                }
                ServerCommand::Edit { previous, url } => {
                    let updated =
                        app_settings::normalize_server_url(&url).map_err(str::to_owned)?;
                    app_settings::update_server_urls(
                        store,
                        app_settings::KEY_COMPUTE_SERVER_URLS,
                        |s| &mut s.compute_server_urls,
                        Some(&previous),
                        Some(updated.clone()),
                    )?;
                    self.forget_server(&previous);
                    if self.inference_config.as_deref() == Some(previous.as_str()) {
                        self.inference_config = Some(updated);
                    }
                }
                ServerCommand::Remove(url) => {
                    app_settings::update_server_urls(
                        store,
                        app_settings::KEY_COMPUTE_SERVER_URLS,
                        |s| &mut s.compute_server_urls,
                        Some(&url),
                        None,
                    )?;
                    self.forget_server(&url);
                }
                ServerCommand::Check(url) => {
                    require_server(&url)?;
                    if self.requests.contains_key(&url) {
                        return Err("Server request is already running".into());
                    }
                    self.request_server(url, None);
                }
                ServerCommand::Device { url, device } => {
                    require_server(&url)?;
                    if self.requests.contains_key(&url) {
                        return Err("Server request is already running".into());
                    }
                    let available = self
                        .servers
                        .get(&url)
                        .and_then(|r| r.as_ref().ok())
                        .is_some_and(|s| s.torch.devices.iter().any(|d| d.id == device));
                    if !available {
                        return Err("Compute device is no longer available".into());
                    }
                    self.request_server(url, Some(device));
                }
                ServerCommand::Config {
                    kind: ServerKind::Project,
                    ..
                }
                | ServerCommand::Discover(_)
                | ServerCommand::ProjectCheck(_)
                | ServerCommand::ProjectRemove(_)
                | ServerCommand::ProjectSignIn { .. } => {
                    return Err("Unknown settings action".into());
                }
            },
            #[cfg(not(target_arch = "wasm32"))]
            C::Trust(cmd) => self.trust.apply(&cmd, path)?,
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            C::Desktop(cmd) => self.desktop.apply(store, &cmd, path)?,
            C::Shortcut(_) | C::CopyCode(_) | C::OpenBrowserLink(_) => {
                return Err("Unknown settings action".into());
            }
        }
        Ok(())
    }

    fn forget_server(&mut self, url: &str) {
        self.servers.remove(url);
        self.requests.remove(url);
        self.device_errors.remove(url);
    }
}

fn require_available(id: Id) -> Result<(), String> {
    id.presentation()
        .available
        .then_some(())
        .ok_or_else(|| "Setting is unavailable".into())
}

fn apply_integer_pref(store: &SharedSettings, id: Id, v: i64) -> Result<(), String> {
    require_available(id)?;
    let range = id
        .integer_range()
        .ok_or("Setting value has the wrong type")?;
    if v < range.minimum || v > range.maximum {
        return Err("Setting value is outside its range".into());
    }
    match id {
        Id::Language => app_settings::set_language(store, v as usize),
        Id::CaptionFontSize => app_settings::set_caption_font_size(store, v as f32),
        Id::DefaultVisualDuration => app_settings::set_default_visual_duration(
            store,
            Time {
                seconds: Fraction::new_raw(v.max(1) as u64, VISUAL_DURATION_SCALE as u64),
            },
        ),
        Id::TimelineSnapRadius => app_settings::set_timeline_snap_radius_px(store, v.max(0) as u32),
        Id::TimelineScrollSpeed => {
            app_settings::set_timeline_scroll_speed_pct(store, v.max(0) as u32)
        }
        Id::TimelineWheelDirection | Id::TimelineTrackpadDirection => {
            let direction =
                app_settings::ScrollDirection::from_index(v).ok_or("Unknown scroll direction")?;
            if id == Id::TimelineWheelDirection {
                app_settings::set_timeline_wheel_direction(store, direction);
            } else {
                app_settings::set_timeline_trackpad_direction(store, direction);
            }
        }
        Id::TimelineTrackpadAxes => app_settings::set_timeline_trackpad_axes(
            store,
            app_settings::TrackpadAxes::from_index(v).ok_or("Unknown trackpad axes")?,
        ),
        Id::TimelineWheelAxis => app_settings::set_timeline_wheel_axis(
            store,
            app_settings::WheelAxis::from_index(v).ok_or("Unknown wheel axis")?,
        ),
        Id::TimelinePlayheadFollow => app_settings::set_timeline_playhead_follow(
            store,
            PlayheadFollowMode::from_index(v).ok_or("Unknown playhead follow mode")?,
        ),
        Id::DefaultAudioTransitionDuration => app_settings::set_default_audio_transition_duration(
            store,
            Time {
                seconds: Fraction::new_raw(v.max(1) as u64, AUDIO_TRANSITION_DURATION_SCALE as u64),
            },
        ),
        Id::PreviewPadding => app_settings::set_preview_padding_px(store, v.max(0) as u32),
        Id::PreviewShadowSize => app_settings::set_preview_shadow_size_px(store, v.max(0) as u32),
        Id::PreviewUpsampleMethod => app_settings::set_preview_upsample_method(
            store,
            PreviewUpsampleMethod::from_index(v).ok_or("Unknown preview upsample method")?,
        ),
        Id::PreviewDownsampleMethod => app_settings::set_preview_downsample_method(
            store,
            PreviewDownsampleMethod::from_index(v).ok_or("Unknown preview downsample method")?,
        ),
        Id::WebGpuPower => app_settings::set_webgpu_power(store, v as u32),
        Id::TemporalDecoderPoolSize => {
            app_settings::set_temporal_decoder_pool_size(store, v.max(0) as u32)
        }
        Id::GpuHostMemory => app_settings::set_gpu_host_memory_gib(
            store,
            Fraction::new_raw(v.max(0) as u64, GPU_MEMORY_SCALE as u64),
        ),
        _ => return Err("Setting value has the wrong type".into()),
    }
    Ok(())
}

fn row_terms<'a>(row: &'a SettingsRow, words: &mut Vec<&'a str>) {
    words.extend([row.label.as_str(), row.subtitle.as_str()]);
    words.extend(row.search_keywords.iter().map(String::as_str));
    match &row.kind {
        ControlKind::Text(d)
        | ControlKind::Font { display: d, .. }
        | ControlKind::Shortcut { display: d, .. } => words.push(d),
        ControlKind::Choice {
            display, choices, ..
        } => {
            words.push(display);
            words.extend(choices.iter().map(|c| c.label.as_str()));
        }
        ControlKind::Actions(actions) => words.extend(actions.iter().map(|a| a.label.as_str())),
        _ => {}
    }
}

fn matches_words(query: &str, words: &[&str]) -> bool {
    let haystack = words.join(" ").to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}

fn register_search(document: &mut SettingsDocument, query: &str) {
    if query.is_empty() {
        document.search_results = None;
        return;
    }
    let mut results = Vec::new();
    let mut push = |category: &str, label: &str, context: &str, icon: &str, section, row| {
        results.push(SearchResult {
            category: category.to_owned(),
            label: label.to_owned(),
            context: context.to_owned(),
            icon: icon.to_owned(),
            section,
            row,
        });
    };
    if let Some(header) = &document.header_action
        && matches_words(query, &[&header.action.label])
        && let Some(page) = document
            .pages
            .iter()
            .find(|p| header.category.as_deref().is_none_or(|id| id == p.id))
    {
        push(&page.id, &header.action.label, "", &page.icon, 0, None);
    }
    for page in &document.pages {
        if matches_words(query, &[&page.label]) {
            push(&page.id, &page.label, "", &page.icon, 0, None);
        }
        if !page.searchable {
            continue;
        }
        for (section, group) in page.groups.iter().enumerate() {
            if !group.label.is_empty()
                && group.label != page.label
                && matches_words(query, &[&page.label, &group.label])
            {
                push(
                    &page.id,
                    &group.label,
                    &page.label,
                    &page.icon,
                    section,
                    None,
                );
            }
            let context = if group.label.is_empty() || group.label == page.label {
                page.label.clone()
            } else {
                format!("{} › {}", page.label, group.label)
            };
            if let Some(action) = &group.header_action
                && !action.label.is_empty()
                && matches_words(query, &[&page.label, &group.label, &action.label])
            {
                push(&page.id, &action.label, &context, &page.icon, section, None);
            }
            for (index, row) in group.rows.iter().enumerate() {
                if row.label.is_empty() {
                    continue;
                }
                let mut words = vec![page.label.as_str(), group.label.as_str()];
                row_terms(row, &mut words);
                if matches_words(query, &words) {
                    push(
                        &page.id,
                        &row.label,
                        &context,
                        &page.icon,
                        section,
                        Some(index),
                    );
                }
            }
        }
    }
    document.search_results = Some(results);
}

fn masked_api_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return text("Configured").into_owned();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

fn google_ai_group(snap: &app_settings::SettingsSnapshot) -> SettingsGroup {
    let saved = snap.google_ai_api_key.trim();
    let subtitle = if !saved.is_empty() {
        masked_api_key(saved)
    } else if snap.google_ai_from_env() {
        text("Using GEMINI_API_KEY environment variable").into_owned()
    } else {
        text("Not configured").into_owned()
    };
    let title = text("Google AI API Key").into_owned();
    let mut actions = vec![SettingsAction::form(
        text(if saved.is_empty() {
            "Set API Key…"
        } else {
            "Edit…"
        }),
        FormTarget::Editor(FormSpec {
            title,
            fields: vec![FormField {
                label: text("API Key").into_owned(),
                value: saved.to_owned(),
                password: true,
            }],
            confirm_label: text("Save").into_owned(),
            cancel_label: text("Cancel").into_owned(),
            pending_label: None,
            probe_server: false,
            discover_servers: None,
            submit: FormSubmit::GoogleAiApiKey,
        }),
    )];
    if !saved.is_empty() {
        actions.push(SettingsAction::command(
            text("Clear"),
            SettingsCommand::GoogleAiApiKey(None),
        ));
    }
    SettingsGroup::new(
        "Google AI",
        vec![
            SettingsRow::actions(text("API Key"), subtitle, actions).keywords(
                ["Google AI", "Gemini", "Omni", "Lyria", "API Key"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            ),
        ],
    )
}
