//! Typed settings documents and commands shared across preferences-core and Nori.

use std::{collections::HashMap, sync::mpsc};

use panko_core::{Fraction, fraction_is_finite, fraction_scaled_integer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shrimply_i18n::text;

use super::{PreferenceId as Id, PreferenceValue as StoredValue, *};

type ServerResult = Result<ComputeServerPresentation, String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerKind {
    Inference,
    Project,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustKind {
    File,
    Folder,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum SettingsCommand {
    SetBool {
        id: Id,
        value: bool,
    },
    SetChoice {
        id: Id,
        value: i64,
    },
    SetNumber {
        id: Id,
        value: String,
    },
    SetText {
        id: Id,
        value: String,
    },
    SetColor {
        id: Id,
        color: Color<u8>,
    },
    ServerAdd {
        url: String,
    },
    ServerEdit {
        previous: String,
        url: String,
    },
    ServerRemove {
        url: String,
    },
    ServerSelect {
        url: String,
    },
    ServerCheck {
        url: String,
    },
    ServerDevice {
        url: String,
        device: String,
    },
    CategorySearch {
        query: String,
    },
    PreferencesClose,
    HttpCacheClear,
    ServerConfig {
        kind: ServerKind,
        url: String,
    },
    ServerConfigClose,
    ProjectServerCheck {
        url: String,
    },
    ProjectServerDiscover,
    ProjectServerRemove {
        url: String,
    },
    ProjectServerSignIn {
        previous: Option<String>,
        address: String,
        username: String,
        password: String,
    },
    FontSelectNative {
        family: FontFamily,
    },
    DesktopBlenderPick,
    DesktopBlenderCancel,
    DesktopBlenderClear,
    DesktopBlenderSet,
    DesktopCliInstall,
    DesktopCopilotInstall,
    DesktopCopilotLogin,
    DesktopCopilotLogout,
    DesktopCopilotCancel {
        login: u64,
    },
    DesktopCopilotBrowserOpened {
        login: u64,
        success: bool,
    },
    DesktopCopilotMessage {
        login: u64,
        id: Value,
        choice: Option<usize>,
    },
    DesktopCopilotSetInline {
        value: bool,
    },
    DesktopCodecInstall {
        codec: String,
    },
    DesktopCodecCancel,
    DesktopCodecAccept,
    DesktopCodecEnable {
        codec: String,
        value: bool,
    },
    TrustPick {
        kind: Option<TrustKind>,
    },
    TrustCancel {
        picker: String,
    },
    TrustAdd {
        picker: String,
        #[serde(default)]
        retry_on_error: bool,
    },
    TrustRemove {
        kind: TrustKind,
        path_bytes: Vec<u8>,
    },
    TrustInfo {
        kind: TrustKind,
        path_bytes: Vec<u8>,
    },
    TrustShow {
        kind: TrustKind,
        path_bytes: Vec<u8>,
    },
    DialogClose,
    ShortcutSet {
        key: String,
        #[serde(default)]
        chord: Option<String>,
    },
    ShortcutClear {
        key: String,
    },
    ShortcutReset {
        key: String,
    },
    ShortcutResetAll,
    CopyCode {
        code: String,
    },
    OpenBrowserLink {
        url: String,
    },
}

impl SettingsCommand {
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("serialize settings command")
    }
}

#[derive(Clone, Debug, Default)]
pub struct SettingsDocument {
    pub pages: Vec<SettingsPage>,
    pub header_action: Option<HeaderAction>,
    pub server_config: Option<ServerConfigPanel>,
    pub copilot_login: Option<CopilotLogin>,
    pub source_picker: Option<SourcePicker>,
    pub dialog: Option<SettingsNotice>,
    pub async_dialog: Option<SettingsNotice>,
    pub project_server_discovery: Option<DiscoveryState>,
    pub project_server_sign_in: SignInState,
    pub search_results: Option<Vec<SearchResult>>,
}

impl SettingsDocument {
    pub fn new(pages: impl IntoIterator<Item = SettingsPage>) -> Self {
        Self {
            pages: pages.into_iter().collect(),
            ..Default::default()
        }
    }

    pub fn page_mut(&mut self, id: &str) -> Option<&mut SettingsPage> {
        self.pages.iter_mut().find(|page| page.id == id)
    }
}

#[derive(Clone, Debug)]
pub struct HeaderAction {
    pub category: Option<String>,
    pub action: SettingsAction,
}

#[derive(Clone, Debug)]
pub struct ServerConfigPanel {
    pub title: String,
    pub groups: Vec<SettingsGroup>,
}

#[derive(Clone, Debug)]
pub struct SettingsPage {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub color: String,
    pub searchable: bool,
    pub groups: Vec<SettingsGroup>,
}

impl SettingsPage {
    pub fn new(
        id: impl Into<String>,
        label: &str,
        icon: impl Into<String>,
        color: impl Into<String>,
        groups: Vec<SettingsGroup>,
    ) -> Self {
        Self {
            id: id.into(),
            label: text(label).into_owned(),
            icon: icon.into(),
            color: color.into(),
            searchable: true,
            groups,
        }
    }

    pub fn for_preference(page: PreferencePage, groups: Vec<SettingsGroup>) -> Self {
        Self::new(
            format!("preferences:{}", page.id()),
            page.title(),
            page.icon(),
            page.color(),
            groups,
        )
    }
}

#[derive(Clone, Debug)]
pub struct SettingsGroup {
    pub id: &'static str,
    pub label: String,
    pub header_action: Option<SettingsAction>,
    pub rows: Vec<SettingsRow>,
}

impl SettingsGroup {
    pub fn new(label: &str, rows: Vec<SettingsRow>) -> Self {
        Self {
            id: "",
            label: if label.is_empty() {
                String::new()
            } else {
                text(label).into_owned()
            },
            header_action: None,
            rows,
        }
    }

    pub fn with_header_action(mut self, action: SettingsAction) -> Self {
        self.header_action = Some(action);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct SettingsListRow {
    pub label: String,
    pub subtitle: String,
    pub icon: String,
    pub suffix_icon: String,
    pub enabled: bool,
    pub selected: bool,
    pub select: Option<SettingsCommand>,
    pub actions: Vec<SettingsAction>,
}

#[derive(Clone, Debug)]
pub struct FormField {
    pub label: String,
    pub value: String,
    pub password: bool,
}

#[derive(Clone, Debug)]
pub enum FormSubmit {
    ComputeServerAdd,
    ComputeServerEdit(String),
    ProjectServerSignIn(Option<String>),
    PreferenceText(Id),
}

#[derive(Clone, Debug)]
pub struct FormSpec {
    pub title: String,
    pub fields: Vec<FormField>,
    pub confirm_label: String,
    pub cancel_label: String,
    pub pending_label: Option<String>,
    pub probe_server: bool,
    pub discover_project_servers: bool,
    pub submit: FormSubmit,
}

impl FormSpec {
    pub fn to_view_value(&self) -> Value {
        json!({
            "confirm_label": self.confirm_label,
            "cancel_label": self.cancel_label,
            "fields": self.fields.iter().map(|f| json!({"label": f.label})).collect::<Vec<_>>(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct ShortcutPrompt {
    pub title: String,
    pub instruction: String,
    pub confirm_label: String,
    pub command_key: String,
    pub clear: SettingsAction,
    pub reset: SettingsAction,
}

#[derive(Clone, Debug)]
pub struct ConfirmPrompt {
    pub title: String,
    pub body: String,
    pub choices: Vec<SettingsAction>,
}

#[derive(Clone, Debug)]
pub enum FormTarget {
    Editor(FormSpec),
    Shortcut(Box<ShortcutPrompt>),
    Confirm(ConfirmPrompt),
}

#[derive(Clone, Debug)]
pub enum ActionTarget {
    Command(SettingsCommand),
    Form(FormTarget),
}

#[derive(Clone, Debug)]
pub struct SettingsAction {
    pub label: String,
    pub icon: String,
    pub enabled: bool,
    pub target: ActionTarget,
}

impl SettingsAction {
    pub fn new(label: impl Into<String>, target: ActionTarget) -> Self {
        Self {
            label: label.into(),
            icon: String::new(),
            enabled: true,
            target,
        }
    }

    pub fn command(label: impl Into<String>, command: SettingsCommand) -> Self {
        Self::new(label, ActionTarget::Command(command))
    }

    pub fn form(label: impl Into<String>, form: FormTarget) -> Self {
        Self::new(label, ActionTarget::Form(form))
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

#[derive(Clone, Debug)]
pub enum ControlKind {
    Text(String),
    Loading,
    Toggle {
        selected: bool,
        command: SettingsCommand,
    },
    Choice {
        display: String,
        selected: Option<usize>,
        choices: Vec<SettingsAction>,
    },
    Number {
        id: Id,
        value: i64,
        range: IntegerRange,
    },
    Color {
        id: Id,
        color: Color<u8>,
    },
    Font {
        display: String,
        google: bool,
    },
    Actions(Vec<SettingsAction>),
    Shortcut {
        display: String,
        prompt: Box<ShortcutPrompt>,
    },
    List {
        kind: &'static str,
        radio: bool,
        actions_label: String,
        rows: Vec<SettingsListRow>,
        add: Option<SettingsAction>,
    },
}

#[derive(Clone, Debug)]
pub struct SettingsRow {
    pub label: String,
    pub subtitle: String,
    pub selector: Option<String>,
    pub enabled: bool,
    pub search_keywords: Vec<String>,
    pub kind: ControlKind,
}

impl SettingsRow {
    pub fn new(label: impl Into<String>, kind: ControlKind) -> Self {
        Self {
            label: label.into(),
            subtitle: String::new(),
            selector: None,
            enabled: true,
            search_keywords: Vec::new(),
            kind,
        }
    }

    pub fn text(label: impl Into<String>, display: impl Into<String>) -> Self {
        Self::new(label, ControlKind::Text(display.into()))
    }

    pub fn loading(label: &str) -> Self {
        Self::new(text(label), ControlKind::Loading)
    }

    pub fn actions(
        label: impl Into<String>,
        subtitle: impl Into<String>,
        actions: Vec<SettingsAction>,
    ) -> Self {
        Self::new(label, ControlKind::Actions(actions)).subtitle(subtitle)
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn keywords(mut self, keywords: Vec<String>) -> Self {
        self.search_keywords = keywords;
        self
    }
}

#[derive(Clone, Debug)]
pub struct CopilotNotice {
    pub body: String,
    pub close_label: String,
    pub choices: Vec<SettingsAction>,
    pub close_command: SettingsCommand,
}

#[derive(Clone, Debug)]
pub struct CopilotLogin {
    pub login: u64,
    pub browser: Option<String>,
    pub instruction: String,
    pub copy_label: String,
    pub browser_label: String,
    pub code: Option<String>,
    pub browser_link: Option<String>,
    pub notice: Option<CopilotNotice>,
}

#[derive(Clone, Debug)]
pub struct SourcePicker {
    pub title: String,
    pub accept_label: String,
    pub folder: bool,
    pub mixed: bool,
    pub complete: SettingsCommand,
    pub cancel: SettingsCommand,
}

impl SourcePicker {
    pub fn to_value(&self) -> Value {
        json!({
            "title": self.title,
            "accept_label": self.accept_label,
            "folder": self.folder,
            "mixed": self.mixed,
            "complete": self.complete.to_value(),
            "cancel": self.cancel.to_value(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct SettingsNotice {
    pub title: String,
    pub body: String,
    pub close_label: String,
    pub document_layout: bool,
    pub command: Option<SettingsCommand>,
    pub choices: Vec<SettingsAction>,
}

#[derive(Clone, Debug)]
pub struct DiscoveredServerInfo {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Default)]
pub struct DiscoveryState {
    pub pending: bool,
    pub message: String,
    pub servers: Vec<DiscoveredServerInfo>,
}

impl DiscoveryState {
    pub fn to_view_value(&self) -> Value {
        json!({
            "pending": self.pending,
            "message": self.message,
            "servers": self.servers.iter().map(|s| json!({"label": s.label, "url": s.url})).collect::<Vec<_>>(),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct SignInState {
    pub pending: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub category: String,
    pub label: String,
    pub context: String,
    pub icon: String,
    pub section: usize,
    pub row: Option<usize>,
}

pub struct PreferencesUi {
    sender: mpsc::Sender<(String, u64, ServerResult)>,
    receiver: mpsc::Receiver<(String, u64, ServerResult)>,
    servers: HashMap<String, ServerResult>,
    requests: HashMap<String, (u64, bool)>,
    device_errors: HashMap<String, String>,
    next_request: u64,
}

impl Default for PreferencesUi {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            sender,
            receiver,
            servers: HashMap::new(),
            requests: HashMap::new(),
            device_errors: HashMap::new(),
            next_request: 0,
        }
    }
}

pub fn server_info_row(label: &str, display: &str) -> SettingsRow {
    SettingsRow::text(text(label), display)
}

pub fn server_url_row(url: &str, action: SettingsAction) -> SettingsRow {
    SettingsRow::actions(text("Server URL"), url, vec![action])
}

pub fn server_connection(
    rows: Vec<SettingsRow>,
    enabled: bool,
    command: SettingsCommand,
) -> SettingsGroup {
    SettingsGroup::new("Connection", rows).with_header_action(
        SettingsAction::command(text("Check Connection"), command).enabled(enabled),
    )
}

fn compute_server_editor(label: &str, endpoint: Option<&str>) -> SettingsAction {
    let title = text(label).into_owned();
    let form = FormSpec {
        title: title.clone(),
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
        discover_project_servers: false,
        submit: match endpoint {
            Some(url) => FormSubmit::ComputeServerEdit(url.to_owned()),
            None => FormSubmit::ComputeServerAdd,
        },
    };
    SettingsAction::form(title, FormTarget::Editor(form))
}

fn preference_search_keywords(id: Id) -> Vec<String> {
    let aliases: &[&str] = match id {
        Id::CaptionFontSize | Id::CaptionBackgroundColor => &["Subtitles", "Closed Captions"],
        Id::DefaultTextFontFamily => &["Typeface", "Typography"],
        Id::GpuHostMemory => &["RAM", "Memory"],
        Id::TimelineSnapRadius => &["Magnet", "Snapping"],
        _ => &[],
    };
    aliases
        .iter()
        .chain(id.presentation().choices)
        .map(|word| text(word).into_owned())
        .chain(std::iter::once(id.key().replace('-', " ")))
        .collect()
}

fn unavailable(label: &str, keywords: Vec<String>) -> SettingsRow {
    SettingsRow::text(text(label), text("Unavailable on this platform")).keywords(keywords)
}

fn preference(store: &SharedPreferences, id: Id) -> SettingsRow {
    let presentation = id.presentation();
    let keywords = preference_search_keywords(id);
    if !presentation.available {
        return unavailable(presentation.label, keywords);
    }
    let label = text(presentation.label).into_owned();
    let kind = match value(store, id) {
        StoredValue::Boolean(selected) => ControlKind::Toggle {
            selected,
            command: SettingsCommand::SetBool {
                id,
                value: !selected,
            },
        },
        StoredValue::Integer(current) if !presentation.choices.is_empty() => {
            let selected = usize::try_from(current).ok();
            let display = selected
                .and_then(|i| presentation.choices.get(i))
                .map_or_else(String::new, |c| text(c).into_owned());
            let choices = presentation
                .choices
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    SettingsAction::command(
                        text(c),
                        SettingsCommand::SetChoice {
                            id,
                            value: i as i64,
                        },
                    )
                })
                .collect();
            ControlKind::Choice {
                display,
                selected,
                choices,
            }
        }
        StoredValue::Integer(value) => ControlKind::Number {
            id,
            value,
            range: integer_range(id).expect("numeric preferences have ranges"),
        },
        StoredValue::Text(current) => ControlKind::Actions(vec![SettingsAction::form(
            label.clone(),
            FormTarget::Editor(FormSpec {
                title: label.clone(),
                fields: vec![FormField {
                    label: String::new(),
                    value: current,
                    password: false,
                }],
                confirm_label: text("Apply").into_owned(),
                cancel_label: text("Cancel").into_owned(),
                pending_label: None,
                probe_server: false,
                discover_project_servers: false,
                submit: FormSubmit::PreferenceText(id),
            }),
        )]),
        StoredValue::Color(color) => ControlKind::Color { id, color },
        StoredValue::FontFamily(family) => ControlKind::Font {
            display: family.name().to_owned(),
            google: matches!(family, crate::FontFamily::GoogleFonts { .. }),
        },
    };
    SettingsRow::new(label, kind)
        .subtitle(text(presentation.subtitle))
        .selector(id.key())
        .keywords(keywords)
}

impl PreferencesUi {
    pub fn pending(&self) -> bool {
        !self.requests.is_empty()
    }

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

    pub fn snapshot(&mut self, store: &SharedPreferences) -> SettingsDocument {
        self.poll_servers();
        for endpoint in snapshot(store).compute_server_urls {
            if !self.servers.contains_key(&endpoint) && !self.requests.contains_key(&endpoint) {
                self.request_server(endpoint, None);
            }
        }
        SettingsDocument::new(preference_pages(
            store,
            PreferencePage::ALL,
            Some(self.compute_servers(store)),
        ))
    }

    fn compute_servers(&self, store: &SharedPreferences) -> SettingsGroup {
        let settings = snapshot(store);
        let rows = settings
            .compute_server_urls
            .iter()
            .map(|endpoint| {
                let subtitle = if self.requests.contains_key(endpoint) {
                    text("Connecting…").into_owned()
                } else {
                    match self.servers.get(endpoint) {
                        Some(Ok(status)) => status.summary.clone(),
                        Some(Err(_)) => {
                            text("Could not reach a Shrimply server at this URL").into_owned()
                        }
                        None => String::new(),
                    }
                };
                SettingsListRow {
                    label: endpoint.clone(),
                    subtitle,
                    enabled: true,
                    selected: endpoint == &settings.compute_server_url,
                    select: Some(SettingsCommand::ServerSelect {
                        url: endpoint.clone(),
                    }),
                    actions: vec![
                        SettingsAction::command(
                            text("Config"),
                            SettingsCommand::ServerConfig {
                                kind: ServerKind::Inference,
                                url: endpoint.clone(),
                            },
                        ),
                        SettingsAction::command(
                            text("Delete Server"),
                            SettingsCommand::ServerRemove {
                                url: endpoint.clone(),
                            },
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
                    radio: true,
                    actions_label: text("Server actions").into_owned(),
                    rows,
                    add: Some(compute_server_editor("Add Server", None)),
                },
            )],
        )
    }

    pub fn check_server(&mut self, url: &str) {
        if !self.requests.contains_key(url) {
            self.request_server(url.to_owned(), None);
        }
    }

    pub fn server_config(&self, url: &str) -> Vec<SettingsGroup> {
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
        if let Some(Ok(server)) = status {
            connection.extend([
                server_info_row("Version", &server.version),
                server_info_row("Protocol", &server.protocol),
            ]);
            let mut compute = vec![
                server_info_row("PyTorch", &server.torch),
                server_info_row("CUDA", &server.cuda),
            ];
            if !server.devices.is_empty() {
                let choices = server
                    .devices
                    .iter()
                    .map(|d| {
                        SettingsAction::command(
                            &d.label,
                            SettingsCommand::ServerDevice {
                                url: url.to_owned(),
                                device: d.id.clone(),
                            },
                        )
                    })
                    .collect();
                let display = server
                    .selected_device
                    .and_then(|i| server.devices.get(i))
                    .map_or("—", |d| d.label.as_str())
                    .to_owned();
                compute.push(
                    SettingsRow::new(
                        text("Device"),
                        ControlKind::Choice {
                            display,
                            selected: server.selected_device,
                            choices,
                        },
                    )
                    .enabled(!checking),
                );
            }
            if let Some(error) = self.device_errors.get(url) {
                compute.push(server_info_row("Status", error));
            }
            compute.extend([
                server_info_row("Jobs", &server.jobs),
                server_info_row("Reserved memory", &server.reservations),
                server_info_row("Workers", &server.workers),
            ]);
            sections.push(SettingsGroup::new("Compute", compute));
            sections.push(SettingsGroup::new(
                "Features",
                vec![server_info_row("Available", &server.features)],
            ));
        }
        sections.insert(
            0,
            server_connection(
                connection,
                !checking,
                SettingsCommand::ServerCheck {
                    url: url.to_owned(),
                },
            ),
        );
        sections
    }

    fn request_server(&mut self, url: String, device: Option<String>) {
        self.next_request = self
            .next_request
            .checked_add(1)
            .expect("Preference server request overflow");
        let request = self.next_request;
        self.requests
            .insert(url.clone(), (request, device.is_some()));
        self.device_errors.remove(&url);
        let sender = self.sender.clone();
        let done = move |url, status: Result<ServerStatus, String>| {
            let _ = sender.send((url, request, status.map(|s| present_compute_server(&s))));
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let status = match device {
                Some(device) => select_compute_device(&url, &device),
                None => compute_server_status(&url),
            };
            done(url, status);
        });
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            let status = match device {
                Some(device) => select_compute_device(&url, &device).await,
                None => compute_server_status(&url).await,
            };
            done(url, status);
        });
    }

    pub fn apply(
        &mut self,
        store: &SharedPreferences,
        command: &SettingsCommand,
    ) -> Result<Option<(String, String)>, String> {
        match command {
            SettingsCommand::SetBool { id, value } => {
                require_available(*id)?;
                set_value(store, *id, StoredValue::Boolean(*value)).map_err(str::to_owned)?;
            }
            SettingsCommand::SetChoice { id, value } => {
                require_available(*id)?;
                let range = integer_range(*id).ok_or("Preference value has the wrong type")?;
                if *value < range.minimum || *value > range.maximum {
                    return Err("Preference number is outside its range".into());
                }
                set_value(store, *id, StoredValue::Integer(*value)).map_err(str::to_owned)?;
            }
            SettingsCommand::SetNumber { id, value } => {
                require_available(*id)?;
                let range = integer_range(*id).ok_or("Preference value has the wrong type")?;
                let parsed: Fraction = value.parse().map_err(|_| "Invalid preference number")?;
                if !fraction_is_finite(parsed) {
                    return Err("Preference number must be finite".into());
                }
                let scaled = fraction_scaled_integer(parsed, range.scale);
                if scaled < range.minimum || scaled > range.maximum {
                    return Err("Preference number is outside its range".into());
                }
                set_value(store, *id, StoredValue::Integer(scaled)).map_err(str::to_owned)?;
            }
            SettingsCommand::SetText { id, value } => {
                require_available(*id)?;
                set_value(store, *id, StoredValue::Text(value.clone())).map_err(str::to_owned)?;
            }
            SettingsCommand::SetColor { id, color } => {
                require_available(*id)?;
                set_value(store, *id, StoredValue::Color(*color)).map_err(str::to_owned)?;
            }
            SettingsCommand::ServerAdd { url } => {
                add_compute_server(store, url).map_err(str::to_owned)?
            }
            SettingsCommand::ServerEdit { previous, url } => {
                let updated = edit_compute_server(store, previous, url).map_err(str::to_owned)?;
                self.servers.remove(previous);
                self.requests.remove(previous);
                self.device_errors.remove(previous);
                return Ok(Some((previous.clone(), updated)));
            }
            SettingsCommand::ServerRemove { url } => {
                require_server(store, url)?;
                remove_compute_server(store, url);
                self.servers.remove(url);
                self.requests.remove(url);
                self.device_errors.remove(url);
            }
            SettingsCommand::ServerSelect { url } => {
                if !select_compute_server(store, url) {
                    return Err("Server selection is no longer available".into());
                }
                self.check_server(url);
            }
            SettingsCommand::ServerCheck { url } => {
                require_server(store, url)?;
                if self.requests.contains_key(url) {
                    return Err("Server request is already running".into());
                }
                self.request_server(url.clone(), None);
            }
            SettingsCommand::ServerDevice { url, device } => {
                require_server(store, url)?;
                if self.requests.contains_key(url) {
                    return Err("Server request is already running".into());
                }
                let available = self
                    .servers
                    .get(url)
                    .and_then(|r| r.as_ref().ok())
                    .is_some_and(|s| s.devices.iter().any(|item| item.id == *device));
                if !available {
                    return Err("Compute device is no longer available".into());
                }
                self.request_server(url.clone(), Some(device.clone()));
            }
            _ => return Err("Unknown preference action".into()),
        }
        Ok(None)
    }
}

fn require_available(id: Id) -> Result<(), String> {
    if id.presentation().available {
        Ok(())
    } else {
        Err("Preference is unavailable".into())
    }
}

fn require_server(store: &SharedPreferences, url: &str) -> Result<(), String> {
    if snapshot(store)
        .compute_server_urls
        .iter()
        .any(|item| item == url)
    {
        Ok(())
    } else {
        Err("Server selection is no longer available".into())
    }
}

/// Building the initial page must not start server probes, enumerate devices
/// or inspect the media cache.
pub fn appearance_document(store: &SharedPreferences) -> SettingsDocument {
    SettingsDocument::new(preference_pages(store, [PreferencePage::Appearance], None))
}

fn preference_pages<const N: usize>(
    store: &SharedPreferences,
    pages: [PreferencePage; N],
    servers: Option<SettingsGroup>,
) -> [SettingsPage; N] {
    let mut groups = HashMap::<_, Vec<_>>::new();
    for id in Id::ALL {
        let p = id.presentation();
        if p.in_settings && pages.iter().any(|page| page.id() == p.category.id()) {
            groups
                .entry((p.category.id(), p.group))
                .or_default()
                .push(preference(store, id));
        }
    }
    #[cfg(target_os = "android")]
    groups.extend([
        (
            (PreferencePage::Integrations.id(), "Command Line"),
            vec![unavailable("CLI", Vec::new())],
        ),
        (
            (PreferencePage::Performance.id(), "Acceleration Device"),
            vec![server_info_row("Acceleration Device", "Vulkan")],
        ),
    ]);
    let mut groups: HashMap<_, _> = groups
        .into_iter()
        .map(|((cat, label), rows)| ((cat, label), SettingsGroup::new(label, rows)))
        .collect();
    if let Some(server_group) = servers {
        groups.insert(
            (PreferencePage::Servers.id(), "Inference Servers"),
            server_group,
        );
    }
    pages.map(|page| {
        let page_groups = page
            .groups()
            .iter()
            .filter_map(|label| groups.remove(&(page.id(), *label)))
            .collect();
        SettingsPage::for_preference(page, page_groups)
    })
}
