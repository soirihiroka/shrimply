use serde_json::{Value, json};
use shrimply_i18n::{text, text_args};
use shrimply_preferences_core::{self as preferences, SharedPreferences};
use shrimply_project_service::discovery::DiscoveredServer;
use shrimply_project_service::{self as service, ProjectClient};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

type SignIn = Result<(Option<String>, String), String>;
type VersionResult = Result<String, String>;
type DiscoveryResult = Result<Vec<DiscoveredServer>, String>;
const VERSION_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

fn check_project_server_version(url: String) -> async_channel::Receiver<VersionResult> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let result = ProjectClient::new(&url)
            .and_then(|client| client.version().map_err(|error| error.to_string()))
            .map(|version| text_args("Version %{version}", &[("version", version.to_string())]));
        let _ = sender.send_blocking(result);
    });
    receiver
}

fn discover_project_servers() -> async_channel::Receiver<DiscoveryResult> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = sender.send_blocking(service::discovery::discover());
    });
    receiver
}

struct VersionCheck {
    url: String,
    subtitle: String,
    receiver: Option<Box<async_channel::Receiver<VersionResult>>>,
    refresh_at: Instant,
}

impl VersionCheck {
    fn new(url: String) -> Self {
        Self {
            url,
            subtitle: text("Checking…").into_owned(),
            receiver: None,
            refresh_at: Instant::now(),
        }
    }

    fn poll(&mut self) {
        if let Some(receiver) = &self.receiver {
            self.subtitle = match receiver.try_recv() {
                Ok(Ok(version)) => version,
                Ok(Err(_)) | Err(async_channel::TryRecvError::Closed) => {
                    text("Could not reach a Shrimply server at this URL").into_owned()
                }
                Err(async_channel::TryRecvError::Empty) => return,
            };
            self.receiver = None;
        }
        let now = Instant::now();
        if now >= self.refresh_at {
            self.receiver = Some(Box::new(check_project_server_version(self.url.clone())));
            self.refresh_at = now + VERSION_REFRESH_INTERVAL;
        }
    }
}

#[derive(Default)]
pub(super) struct Settings {
    sign_in: Option<Receiver<SignIn>>,
    error: Option<String>,
    versions: Vec<VersionCheck>,
    discovery: Option<Box<async_channel::Receiver<DiscoveryResult>>>,
    discoveries: Value,
}

impl Settings {
    pub(super) fn pending(&self) -> bool {
        self.sign_in.is_some()
    }

    pub fn decorate(&mut self, store: &SharedPreferences, document: &mut Value) {
        if let Some(receiver) = &self.discovery {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(async_channel::TryRecvError::Empty) => None,
                Err(async_channel::TryRecvError::Closed) => Some(Err(String::new())),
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
                Err(TryRecvError::Disconnected) => {
                    Some(Err("Project server sign-in stopped".into()))
                }
            };
            if let Some(result) = result {
                self.sign_in = None;
                self.error = result
                    .and_then(|(previous, url)| {
                        service::update_server(store, previous.as_deref(), Some(&url))?;
                        self.versions.clear();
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
                json!({
                    "label":url, "subtitle":check.subtitle, "icon":"network-server-symbolic",
                    "details":editor("Edit Server", Some(url), self.sign_in.is_none()),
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
                let (sender, receiver) = mpsc::channel();
                std::thread::spawn(move || {
                    let result = ProjectClient::sign_in(&address, &username, &password)
                        .map(|url| (previous, url));
                    let _ = sender.send(result);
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
