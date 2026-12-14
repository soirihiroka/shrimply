use async_channel::{Receiver, TryRecvError};
use shrimply_components_nori::presentation::format_bytes;
use shrimply_editor_state::preferences::{
    self, SharedPreferences,
    remote::{
        ControlKind, DiscoveredServerInfo, DiscoveryState, FormField, FormSpec, FormSubmit,
        FormTarget, ServerCommand, ServerKind, SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup,
        SettingsListRow, SettingsRow, SignInState, server_connection, server_info_row,
        server_url_row,
    },
};
use shrimply_i18n::{text, text_args};
use shrimply_project_service::discovery::DiscoveredServer;
use shrimply_project_service::{self as service, ProjectClient, ServerVersion, StorageInfoReply};
use std::time::{Duration, Instant};

type VersionResult = Result<ServerVersion, String>;
type StorageResult = Result<Option<StorageInfoReply>, String>;
const VERSION_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const UNREACHABLE: &str = "Could not reach a Shrimply server at this URL";

struct Query<T>(Option<Receiver<Result<T, String>>>);

impl<T> Default for Query<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Send + 'static> Query<T> {
    fn spawn(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
        let (sender, receiver) = async_channel::bounded(1);
        shrimply_rpc::spawn_blocking(move || {
            let _ = sender.send_blocking(work());
        });
        Self(Some(receiver))
    }

    fn is_pending(&self) -> bool {
        self.0.is_some()
    }

    fn is_ready(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|rx| !rx.is_empty() || rx.is_closed())
    }

    fn is_done_or_ready(&self) -> bool {
        !self.is_pending() || self.is_ready()
    }

    fn poll(&mut self, closed: impl FnOnce() -> String) -> Option<Result<T, String>> {
        let result = match self.0.as_ref()?.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Closed) => Some(Err(closed())),
        }?;
        self.0 = None;
        Some(result)
    }
}

struct VersionCheck {
    url: String,
    result: Option<VersionResult>,
    query: Query<ServerVersion>,
    refresh_at: Instant,
}

impl VersionCheck {
    fn new(url: String) -> Self {
        Self {
            url,
            result: None,
            query: Query::default(),
            refresh_at: Instant::now(),
        }
    }

    fn poll(&mut self) {
        if let Some(result) = self.query.poll(String::new) {
            self.result = Some(result);
        }
        if self.query.is_pending() {
            return;
        }
        let now = Instant::now();
        if now >= self.refresh_at {
            let url = self.url.clone();
            self.query = Query::spawn(move || {
                ProjectClient::new(&url)
                    .and_then(|client| client.version().map_err(|error| error.to_string()))
            });
            self.refresh_at = now + VERSION_REFRESH_INTERVAL;
        }
    }
}

pub(super) struct Config {
    pub url: String,
    query: Query<Option<StorageInfoReply>>,
    storage: Option<StorageResult>,
}

impl Config {
    pub(super) fn new(url: String) -> Self {
        let endpoint = url.clone();
        Self {
            url,
            query: Query::spawn(move || {
                ProjectClient::new(&endpoint)
                    .and_then(|client| client.storage_info().map_err(|error| error.to_string()))
            }),
            storage: None,
        }
    }

    pub(super) fn storage_ready(&self) -> bool {
        self.storage_pending() && self.query.is_ready()
    }

    pub(super) fn storage_pending(&self) -> bool {
        self.storage.is_none()
    }
}

#[derive(Default)]
pub(super) struct Settings {
    sign_in: Query<(Option<String>, String)>,
    error: Option<String>,
    versions: Vec<VersionCheck>,
    discovery_kind: Option<ServerKind>,
    discovery: Query<Vec<DiscoveredServer>>,
    discoveries: Option<DiscoveryState>,
}

impl Settings {
    pub(super) fn pending(&self) -> bool {
        self.sign_in.is_pending()
    }

    pub(super) fn sign_in_ready(&self) -> bool {
        self.sign_in.is_ready()
    }

    pub(super) fn form_result_ready(&self, signing_in: bool, discovering: bool) -> bool {
        (signing_in && self.sign_in.is_done_or_ready())
            || (discovering && self.discovery.is_done_or_ready())
    }

    pub(super) fn versions_ready(&self) -> bool {
        let now = Instant::now();
        self.versions.iter().any(|check| {
            if check.query.is_pending() {
                check.query.is_ready()
            } else {
                now >= check.refresh_at
            }
        })
    }

    pub(super) fn decorate(
        &mut self,
        store: &SharedPreferences,
        document: &mut SettingsDocument,
        config: Option<&mut Config>,
    ) {
        if let Some(result) = self.discovery.poll(String::new) {
            let kind = self.discovery_kind.unwrap_or(ServerKind::Project);
            self.discoveries = Some(match result {
                Ok(servers) if servers.is_empty() => DiscoveryState {
                    message: match kind {
                        ServerKind::Project => text("No project servers found on this network"),
                        ServerKind::Inference => text("No inference servers found on this network"),
                    }
                    .into_owned(),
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
                    message: match kind {
                        ServerKind::Project => text("Could not discover project servers"),
                        ServerKind::Inference => text("Could not discover inference servers"),
                    }
                    .into_owned(),
                    ..Default::default()
                },
            });
        }
        document.server_discovery = self.discoveries.clone();
        if let Some(result) = self
            .sign_in
            .poll(|| "Project server sign-in stopped".into())
        {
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
        let pending = self.pending();
        document.project_server_sign_in = SignInState {
            pending,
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
                    Some(Err(_)) => text(UNREACHABLE).into_owned(),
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
                            SettingsCommand::Server(ServerCommand::Config {
                                kind: ServerKind::Project,
                                url: url.clone(),
                            }),
                        ),
                        SettingsAction::command(
                            text("Delete Server"),
                            SettingsCommand::Server(ServerCommand::ProjectRemove(url.clone())),
                        )
                        .enabled(!pending),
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
                        add: Some(editor("Add Server", None, !self.pending())),
                    },
                )],
            ),
        );
    }

    pub(super) fn refresh(&mut self, url: &str) {
        if let Some(check) = self.versions.iter_mut().find(|c| c.url == url)
            && !check.query.is_pending()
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
            Some(Err(_)) => connection.push(server_info_row("Status", &text(UNREACHABLE))),
            None => connection.push(SettingsRow::loading("Connecting…")),
        }
        if config.storage.is_none() {
            config.storage = config
                .query
                .poll(|| text("Could not read server storage information").into_owned());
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
                SettingsCommand::Server(ServerCommand::ProjectCheck(url.clone())),
            ),
            SettingsGroup::new("Storage", storage),
        ]
    }

    pub(super) fn apply(
        &mut self,
        store: &SharedPreferences,
        command: ServerCommand,
    ) -> Result<(), String> {
        if self.pending() {
            return Err("Project server sign-in is already running".into());
        }
        self.error = None;
        match command {
            ServerCommand::Discover(kind) => {
                self.discovery_kind = Some(kind);
                self.discovery = Query::spawn(move || match kind {
                    ServerKind::Project => service::discovery::discover(),
                    ServerKind::Inference => service::discovery::discover_compute(),
                });
                let message = match kind {
                    ServerKind::Project => text("Looking for nearby project servers…"),
                    ServerKind::Inference => text("Looking for nearby inference servers…"),
                };
                self.discoveries = Some(DiscoveryState {
                    pending: true,
                    message: message.into_owned(),
                    servers: Vec::new(),
                });
                Ok(())
            }
            ServerCommand::ProjectRemove(url) => {
                service::update_server(store, Some(&url), None)
            }
            ServerCommand::ProjectSignIn {
                previous,
                address,
                username,
                password,
            } => {
                self.sign_in = Query::spawn(move || {
                    ProjectClient::sign_in(&address, &username, &password)
                        .map(|url| (previous, url))
                });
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
            discover_servers: url.is_none().then_some(ServerKind::Project),
            submit: FormSubmit::ProjectServerSignIn(url.map(str::to_owned)),
        }),
    )
    .enabled(enabled)
}
