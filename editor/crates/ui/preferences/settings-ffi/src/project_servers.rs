use async_channel::{Receiver, TryRecvError};
use serde_json::{Value, json};
use shrimply_components_core::presentation::format_bytes;
use shrimply_i18n::{text, text_args};
use shrimply_preferences_core::{
    self as preferences, SharedPreferences,
    remote::{server_connection, server_info_row, server_url_row},
};
use shrimply_project_service::discovery::DiscoveredServer;
use shrimply_project_service::{self as service, ProjectClient, ServerVersion, StorageInfoReply};
use std::time::{Duration, Instant};

type SignIn = Result<(Option<String>, String), String>;
type VersionResult = Result<ServerVersion, String>;
type StorageResult = Result<Option<StorageInfoReply>, String>;
type DiscoveryResult = Result<Vec<DiscoveredServer>, String>;
const VERSION_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

fn check_project_server_version(url: String) -> Receiver<VersionResult> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let result = ProjectClient::new(&url)
            .and_then(|client| client.version().map_err(|error| error.to_string()));
        let _ = sender.send_blocking(result);
    });
    receiver
}

fn discover_project_servers() -> Receiver<DiscoveryResult> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = sender.send_blocking(service::discovery::discover());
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
            self.receiver = Some(Box::new(check_project_server_version(self.url.clone())));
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
        let (sender, receiver) = async_channel::bounded(1);
        let endpoint = url.clone();
        std::thread::spawn(move || {
            let result = ProjectClient::new(&endpoint)
                .and_then(|client| client.storage_info().map_err(|error| error.to_string()));
            let _ = sender.send_blocking(result);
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
    discoveries: Value,
}

impl Settings {
    pub(super) fn pending(&self) -> bool {
        self.sign_in.is_some()
    }

    pub(super) fn form_result_ready(&self, signing_in: bool, discovering: bool) -> bool {
        // Another settings window may have already consumed the receiver.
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

    pub fn decorate(
        &mut self,
        store: &SharedPreferences,
        document: &mut Value,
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
                self.discoveries = match result {
                    Ok(servers) if servers.is_empty() => {
                        json!({"message":text("No project servers found on this network")})
                    }
                    Ok(servers) => json!({"label":text("Nearby Servers"),"servers":servers}),
                    Err(_) => json!({"message":text("Could not discover project servers")}),
                };
            }
        }
        document["project_server_discovery"] = self.discoveries.clone();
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
                            config.filter(|config| Some(config.url.as_str()) == previous.as_deref())
                        {
                            *config = Config::new(url);
                        }
                        Ok(())
                    })
                    .err();
            }
        }
        document["project_server_sign_in"] = json!({
            "pending": self.pending(), "error": self.error,
        });
        let Some(servers) = document["controls"].as_array_mut().and_then(|pages| {
            pages
                .iter_mut()
                .find(|page| page["id"] == "preferences:servers")
        }) else {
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
                    Some(Ok(version)) => text_args("Version %{version}", &[("version", version.to_string())]),
                    Some(Err(_)) => text("Could not reach a Shrimply server at this URL").into_owned(),
                    None => text("Checking…").into_owned(),
                };
                json!({
                    "label":url, "subtitle":subtitle, "icon":"network-server-symbolic",
                    "details":{"label":text("Config"),"command":{"action":"server_config","kind":"project","url":url}},
                    "remove":{"label":text("Delete Server"),"enabled":self.sign_in.is_none(),
                        "command":{"action":"project_server_remove","url":url}},
                })
            })
            .collect::<Vec<_>>();
        let mut group = json!({"widget":"group","label":text("Project Servers"),"controls":[
            {"widget":"settings_list","label":"","kind":"project","rows":rows,"actions_label":text("Server actions"),
                "enabled":self.sign_in.is_none(),"add":editor("Add Server", None, self.sign_in.is_none())},
        ]});
        shrimply_components_core::presentation::normalize_control(
            &mut group,
            "settings:project-servers",
        );
        servers["controls"]
            .as_array_mut()
            .expect("Server settings groups")
            .insert(0, group);
    }

    pub(super) fn refresh(&mut self, url: &str) {
        if let Some(check) = self.versions.iter_mut().find(|check| check.url == url)
            && check.receiver.is_none()
        {
            check.refresh_at = Instant::now();
        }
    }

    pub(super) fn config(&self, config: &mut Config) -> Vec<Value> {
        let url = &config.url;
        let mut connection = vec![server_url_row(
            url,
            editor("Sign In", Some(url), !self.pending()),
        )];
        let status = self
            .versions
            .iter()
            .find(|check| check.url == *url)
            .and_then(|check| check.result.as_ref());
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
            None => connection.push(json!({"widget":"loading","label":text("Connecting…")})),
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
            None => vec![json!({"widget":"loading","label":text("Checking storage…")})],
        };
        vec![
            server_connection(
                connection,
                !config.storage_pending() && !self.pending(),
                json!({"action":"project_server_check","url":url}),
            ),
            json!({"widget":"group","label":text("Storage"),"controls":storage}),
        ]
    }

    pub fn apply(&mut self, store: &SharedPreferences, request: &Value) -> Result<(), String> {
        if self.sign_in.is_some() {
            return Err("Project server sign-in is already running".into());
        }
        self.error = None;
        let previous = request["url"].as_str().map(str::to_owned);
        match request["action"].as_str() {
            Some("project_server_discover") => {
                self.discovery = Some(Box::new(discover_project_servers()));
                self.discoveries =
                    json!({"pending":true,"message":text("Looking for nearby project servers…")});
                Ok(())
            }
            Some("project_server_remove") => service::update_server(
                store,
                Some(
                    previous
                        .as_deref()
                        .ok_or("Project server URL is required")?,
                ),
                None,
            ),
            Some("project_server_sign_in") => {
                let values = request["values"]
                    .as_array()
                    .filter(|values| values.len() == 3)
                    .ok_or("Enter the server URL, username, and password")?;
                let field = |index: usize| values[index].as_str().unwrap_or_default();
                let address = field(0).to_owned();
                let username = field(1).to_owned();
                let password = field(2).to_owned();
                let (sender, receiver) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let result = ProjectClient::sign_in(&address, &username, &password)
                        .map(|url| (previous, url));
                    let _ = sender.send_blocking(result);
                });
                self.sign_in = Some(receiver);
                Ok(())
            }
            _ => Err("Unknown project server action".into()),
        }
    }
}

fn editor(label: &str, url: Option<&str>, enabled: bool) -> Value {
    json!({
        "widget":"editor","label":text(label),"display":url.unwrap_or_default(),"enabled":enabled,
        "editable":true,"editor":{"title":text("Sign In to Project Server"),"fields":[
            {"label":text("Server URL"),"value":url.unwrap_or_default(),"keyboard":"text","multiline":false},
            {"label":text("Username"),"value":"","keyboard":"text","multiline":false},
            {"label":text("Password"),"value":"","keyboard":"password","multiline":false}
        ],"command":{"action":"project_server_sign_in","url":url},"confirm_label":text("Sign In"),"cancel_label":text("Cancel"),
        "pending_label":text("Signing In…"),"status":"project_server_sign_in",
        "discovery":url.is_none().then(|| json!({"action":"project_server_discover"}))}
    })
}
