use async_channel::{Receiver, TryRecvError};
use shrimply_components_core::presentation::format_bytes;
use shrimply_editor_state::preferences::{
    self, SharedPreferences,
    remote::{
        ControlKind, DiscoveredServerInfo, DiscoveryState, FormField, FormSpec, FormSubmit,
        FormTarget, ServerKind, SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup,
        SettingsListRow, SettingsRow, SignInState, server_connection, server_info_row,
        server_url_row,
    },
};
use shrimply_i18n::{text, text_args};
use shrimply_project_service::discovery::DiscoveredServer;
use shrimply_project_service::{self as service, ProjectClient, ServerVersion, StorageInfoReply};
use std::time::{Duration, Instant};

type SignIn = Result<(Option<String>, String), String>;
type VersionResult = Result<ServerVersion, String>;
type StorageResult = Result<Option<StorageInfoReply>, String>;
type DiscoveryResult = Result<Vec<DiscoveredServer>, String>;
const VERSION_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

fn spawn_query<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = sender.send_blocking(work());
    });
    receiver
}

fn ready<T>(rx: &Receiver<T>) -> bool {
    !rx.is_empty() || rx.is_closed()
}

struct VersionCheck {
    url: String,
    result: Option<VersionResult>,
    receiver: Option<Box<Receiver<VersionResult>>>,
    refresh_at: Instant,
}

impl VersionCheck {
    fn new(url: String) -> Self {
        Self {
            url,
            result: None,
            receiver: None,
            refresh_at: Instant::now(),
        }
    }

    fn poll(&mut self) {
        if let Some(receiver) = &self.receiver {
            self.result = Some(match receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Closed) => Err(String::new()),
                Err(TryRecvError::Empty) => return,
            });
            self.receiver = None;
        }
        let now = Instant::now();
        if now >= self.refresh_at {
            let url = self.url.clone();
            self.receiver = Some(Box::new(spawn_query(move || {
                ProjectClient::new(&url)
                    .and_then(|client| client.version().map_err(|error| error.to_string()))
            })));
            self.refresh_at = now + VERSION_REFRESH_INTERVAL;
        }
    }
}

pub(super) struct Config {
    pub url: String,
    receiver: Receiver<StorageResult>,
    storage: Option<StorageResult>,
}

impl Config {
    pub(super) fn new(url: String) -> Self {
        let endpoint = url.clone();
        let receiver = spawn_query(move || {
            ProjectClient::new(&endpoint)
                .and_then(|client| client.storage_info().map_err(|error| error.to_string()))
        });
        Self {
            url,
            receiver,
            storage: None,
        }
    }

    pub(super) fn storage_ready(&self) -> bool {
        self.storage_pending() && ready(&self.receiver)
    }

    pub(super) fn storage_pending(&self) -> bool {
        self.storage.is_none()
    }
}

#[derive(Default)]
pub(super) struct Settings {
    sign_in: Option<Receiver<SignIn>>,
    error: Option<String>,
    versions: Vec<VersionCheck>,
    discovery: Option<Box<Receiver<DiscoveryResult>>>,
    discoveries: Option<DiscoveryState>,
}

impl Settings {
    pub(super) fn pending(&self) -> bool {
        self.sign_in.is_some()
    }

    pub(super) fn form_result_ready(&self, signing_in: bool, discovering: bool) -> bool {
        (signing_in && self.sign_in.as_ref().is_none_or(ready))
            || (discovering && self.discovery.as_deref().is_none_or(ready))
    }

    pub(super) fn versions_ready(&self) -> bool {
        let now = Instant::now();
        self.versions.iter().any(|check| {
            check
                .receiver
                .as_deref()
                .map_or(now >= check.refresh_at, ready)
        })
    }

    pub(super) fn decorate(
        &mut self,
        store: &SharedPreferences,
        document: &mut SettingsDocument,
        config: Option<&mut Config>,
    ) {
        if let Some(receiver) = &self.discovery {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Closed) => Some(Err(String::new())),
            };
            if let Some(result) = result {
                self.discovery = None;
                self.discoveries = Some(match result {
                    Ok(servers) if servers.is_empty() => DiscoveryState {
                        message: text("No project servers found on this network").into_owned(),
                        ..Default::default()
                    },
                    Ok(servers) => DiscoveryState {
                        servers: servers
                            .into_iter()
                            .map(|s| DiscoveredServerInfo {
                                label: s.label,
                                url: s.url,
                            })
                            .collect(),
                        ..Default::default()
                    },
                    Err(_) => DiscoveryState {
                        message: text("Could not discover project servers").into_owned(),
                        ..Default::default()
                    },
                });
            }
        }
        document.project_server_discovery = self.discoveries.clone();
        if let Some(receiver) = &self.sign_in {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Closed) => Some(Err("Project server sign-in stopped".into())),
            };
            if let Some(result) = result {
                self.sign_in = None;
                self.error = result
                    .and_then(|(previous, url)| {
                        service::update_server(store, previous.as_deref(), Some(&url))?;
                        self.versions.clear();
                        if let Some(config) =
                            config.filter(|c| Some(c.url.as_str()) == previous.as_deref())
                        {
                            *config = Config::new(url);
                        }
                        Ok(())
                    })
                    .err();
            }
        }
        document.project_server_sign_in = SignInState {
            pending: self.pending(),
            error: self.error.clone(),
        };
        let Some(servers) = document.page_mut("preferences:servers") else {
            return;
        };
        let urls = preferences::snapshot(store).project_server_urls;
        if !self.versions.iter().map(|check| &check.url).eq(&urls) {
            self.versions = urls.into_iter().map(VersionCheck::new).collect();
        }
        let rows = self
            .versions
            .iter_mut()
            .map(|check| {
                check.poll();
                let url = &check.url;
                let subtitle = match &check.result {
                    Some(Ok(v)) => text_args("Version %{version}", &[("version", v.to_string())]),
                    Some(Err(_)) => {
                        text("Could not reach a Shrimply server at this URL").into_owned()
                    }
                    None => text("Checking…").into_owned(),
                };
                SettingsListRow {
                    label: url.clone(),
                    subtitle,
                    icon: "network-server-symbolic".into(),
                    enabled: true,
                    actions: vec![
                        SettingsAction::command(
                            text("Config"),
                            SettingsCommand::ServerConfig {
                                kind: ServerKind::Project,
                                url: url.clone(),
                            },
                        ),
                        SettingsAction::command(
                            text("Delete Server"),
                            SettingsCommand::ProjectServerRemove { url: url.clone() },
                        )
                        .enabled(self.sign_in.is_none()),
                    ],
                    ..Default::default()
                }
            })
            .collect();
        servers.groups.insert(
            0,
            SettingsGroup::new(
                "Project Servers",
                vec![SettingsRow::new(
                    "",
                    ControlKind::List {
                        kind: "project",
                        radio: false,
                        actions_label: text("Server actions").into_owned(),
                        rows,
                        add: Some(editor("Add Server", None, self.sign_in.is_none())),
                    },
                )],
            ),
        );
    }

    pub(super) fn refresh(&mut self, url: &str) {
        if let Some(check) = self.versions.iter_mut().find(|c| c.url == url)
            && check.receiver.is_none()
        {
            check.refresh_at = Instant::now();
        }
    }

    pub(super) fn config(&self, config: &mut Config) -> Vec<SettingsGroup> {
        let url = &config.url;
        let mut connection = vec![server_url_row(
            url,
            editor("Sign In", Some(url), !self.pending()),
        )];
        let status = self
            .versions
            .iter()
            .find(|c| c.url == *url)
            .and_then(|c| c.result.as_ref());
        match status {
            Some(Ok(status)) => {
                if let Some(name) = &status.name {
                    connection.push(server_info_row("Name", name));
                }
                connection.push(server_info_row("Version", &status.to_string()));
                connection.push(server_info_row("Protocol", &status.protocol.to_string()));
            }
            Some(Err(_)) => connection.push(server_info_row(
                "Status",
                &text("Could not reach a Shrimply server at this URL"),
            )),
            None => connection.push(SettingsRow::loading("Connecting…")),
        }
        if config.storage.is_none() {
            config.storage = match config.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Closed) => Some(Err(text(
                    "Could not read server storage information",
                )
                .into_owned())),
            };
        }
        let storage = match &config.storage {
            Some(Ok(Some(info))) => vec![
                server_info_row("Database size", &format_bytes(info.database_bytes)),
                server_info_row("Blob storage size", &format_bytes(info.blob_bytes)),
                server_info_row(
                    "Disk space available",
                    &format_bytes(info.disk_available_bytes),
                ),
                server_info_row("Disk capacity", &format_bytes(info.disk_total_bytes)),
            ],
            Some(Ok(None)) => vec![server_info_row(
                "Status",
                &text("This server does not report storage information"),
            )],
            Some(Err(error)) => vec![server_info_row("Status", error)],
            None => vec![SettingsRow::loading("Checking storage…")],
        };
        vec![
            server_connection(
                connection,
                !config.storage_pending() && !self.pending(),
                SettingsCommand::ProjectServerCheck { url: url.clone() },
            ),
            SettingsGroup::new("Storage", storage),
        ]
    }

    pub(super) fn apply(
        &mut self,
        store: &SharedPreferences,
        command: &SettingsCommand,
    ) -> Result<(), String> {
        if self.sign_in.is_some() {
            return Err("Project server sign-in is already running".into());
        }
        self.error = None;
        match command {
            SettingsCommand::ProjectServerDiscover => {
                self.discovery = Some(Box::new(spawn_query(service::discovery::discover)));
                self.discoveries = Some(DiscoveryState {
                    pending: true,
                    message: text("Looking for nearby project servers…").into_owned(),
                    servers: Vec::new(),
                });
                Ok(())
            }
            SettingsCommand::ProjectServerRemove { url } => {
                service::update_server(store, Some(url), None)
            }
            SettingsCommand::ProjectServerSignIn {
                previous,
                address,
                username,
                password,
            } => {
                let (previous, address, username, password) = (
                    previous.clone(),
                    address.clone(),
                    username.clone(),
                    password.clone(),
                );
                self.sign_in = Some(spawn_query(move || {
                    ProjectClient::sign_in(&address, &username, &password)
                        .map(|url| (previous, url))
                }));
                Ok(())
            }
            _ => Err("Unknown project server action".into()),
        }
    }
}

fn editor(label: &str, url: Option<&str>, enabled: bool) -> SettingsAction {
    let field = |name: &str, value: &str, password| FormField {
        label: text(name).into_owned(),
        value: value.to_owned(),
        password,
    };
    SettingsAction::form(
        text(label),
        FormTarget::Editor(FormSpec {
            title: text("Sign In to Project Server").into_owned(),
            fields: vec![
                field("Server URL", url.unwrap_or_default(), false),
                field("Username", "", false),
                field("Password", "", true),
            ],
            confirm_label: text("Sign In").into_owned(),
            cancel_label: text("Cancel").into_owned(),
            pending_label: Some(text("Signing In…").into_owned()),
            probe_server: false,
            discover_project_servers: url.is_none(),
            submit: FormSubmit::ProjectServerSignIn(url.map(str::to_owned)),
        }),
    )
    .enabled(enabled)
}
