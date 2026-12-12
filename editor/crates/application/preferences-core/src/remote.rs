//! Shared preference widgets and commands for native document-based hosts.
//!
//! A settings list may use `selection: "radio"` or `selection: "checkbox"`.
//! Selectable rows have a `selected` boolean and a `select` command. Checkbox
//! controls send the requested checked state in the command's `value` field.
//! A group can show a `header_action` beside its title.

use std::{collections::HashMap, sync::mpsc};

use panko_core::{Fraction, fraction_is_finite, fraction_new, fraction_scaled_integer};
use serde_json::{Value, json};
use shrimply_components_core::color::picker;
use shrimply_components_core::presentation::normalize_control;
use shrimply_i18n::text;

use super::{PreferenceId as Id, PreferenceValue as StoredValue, *};

type ServerResult = Result<ComputeServerPresentation, String>;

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

fn editor(label: &str, fields: Vec<Value>, command: Value) -> Value {
    json!({"widget":"editor","label":text(label),"enabled":true,"editable":true,"editor":{"title":text(label),"fields":fields,"command":command,"confirm_label":text("Apply"),"cancel_label":text("Cancel")}})
}

fn compute_server_editor(label: &str, endpoint: Option<&str>) -> Value {
    let mut editor = if let Some(endpoint) = endpoint {
        editor(
            label,
            vec![text_field("Server URL", endpoint)],
            json!({"action":"server_edit","url":endpoint}),
        )
    } else {
        editor(
            label,
            vec![text_field("Server URL", "")],
            json!({"action":"server_add"}),
        )
    };
    editor["editor"]["probe_server"] = json!(true);
    editor["editor"]["confirm_label"] = json!(text(if endpoint.is_some() {
        "Save"
    } else {
        "Add Server"
    }));
    editor
}

fn text_field(label: &str, value: &str) -> Value {
    json!({"label":text(label),"value":value,"keyboard":"text","multiline":false})
}

fn group(label: &'static str, controls: Vec<Value>) -> (&'static str, Value) {
    (
        label,
        json!({"widget":"group","label":text(label),"controls":controls}),
    )
}

pub fn server_info_row(label: &str, display: &str) -> Value {
    json!({"widget":"text","label":text(label),"display":display,"editable":false})
}

pub fn server_url_row(url: &str, action: Value) -> Value {
    json!({"widget":"action_row","label":text("Server URL"),"subtitle":url,"actions":[action]})
}

pub fn server_connection(controls: Vec<Value>, enabled: bool, command: Value) -> Value {
    let mut connection = group("Connection", controls).1;
    connection["header_action"] = json!({"widget":"button","label":text("Check Connection"),"enabled":enabled,"command":command});
    connection
}

pub fn page(page: PreferencePage, controls: Vec<Value>) -> Value {
    category_page(
        &format!("preferences:{}", page.id()),
        page.title(),
        page.icon(),
        page.color(),
        controls,
    )
}

pub fn category_page(
    id: &str,
    label: &str,
    icon: &str,
    color: &str,
    controls: Vec<Value>,
) -> Value {
    let summary_controls = if controls.len() == 1 && controls[0]["label"] == text(label).as_ref() {
        controls[0]["controls"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    } else {
        &controls
    };
    let summary = summary_controls
        .iter()
        .take(3)
        .filter_map(|group| group["label"].as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut document = json!({"widget":"group","label":text(label),"icon":icon,"color":color,"summary":summary,"controls":controls});
    normalize_control(&mut document, id);
    document
}

pub fn category_document(title: &str, controls: impl IntoIterator<Item = Value>) -> Value {
    json!({
        "title":text(title),
        "wide_width":SETTINGS_WIDE_WIDTH,
        "sidebar_width":SETTINGS_SIDEBAR_WIDTH,
        "back_label":text("Back"),
        "close_label":text("Close"),
        "controls":controls.into_iter().collect::<Vec<_>>(),
    })
}

/// Registers a settings row under a category. The displayed name is always searchable.
pub trait SettingsEntry {
    fn category(&self) -> String;

    fn name(&self) -> &str;

    fn search_keywords(&self) -> Vec<String> {
        Vec::new()
    }

    fn register(&self, mut row: Value) -> Value {
        row["category"] = json!(self.category());
        row["label"] = json!(text(self.name()));
        row["search_keywords"] = json!(self.search_keywords());
        row
    }
}

impl SettingsEntry for Id {
    fn category(&self) -> String {
        let page = self.presentation().category;
        format!("preferences:{}", page.id())
    }

    fn name(&self) -> &str {
        self.presentation().label
    }

    fn search_keywords(&self) -> Vec<String> {
        let aliases: &[&str] = match self {
            Self::CaptionFontSize | Self::CaptionBackgroundColor => {
                &["Subtitles", "Closed Captions"]
            }
            Self::DefaultTextFontFamily => &["Typeface", "Typography"],
            Self::GpuHostMemory => &["RAM", "Memory"],
            Self::TimelineSnapRadius => &["Magnet", "Snapping"],
            _ => &[],
        };
        aliases
            .iter()
            .chain(self.presentation().choices)
            .map(|word| text(word).into_owned())
            .chain(std::iter::once(self.key().replace('-', " ")))
            .collect()
    }
}

fn preference(store: &SharedPreferences, id: Id) -> Value {
    let presentation = id.presentation();
    if !presentation.available {
        return id.register(unavailable(presentation.label));
    }
    let command = json!({"action":"set","key":id.key()});
    let mut control = match value(store, id) {
        StoredValue::Boolean(value) => {
            let mut command = command;
            command["value"] = json!(!value);
            json!({"widget":"toggle","selected":value,"command":command})
        }
        StoredValue::Integer(value) if !presentation.choices.is_empty() => {
            let selected = usize::try_from(value)
                .ok()
                .and_then(|index| presentation.choices.get(index))
                .map_or_else(String::new, |label| text(label).into_owned());
            json!({"widget":"choice","choice_style":"row","display":selected,"selected_index":value,"choices":presentation.choices.iter().enumerate().map(|(index,label)| {
                let mut command = command.clone();
                command["value"] = json!(index);
                json!({"label":text(label),"command":command})
            }).collect::<Vec<_>>()})
        }
        StoredValue::Integer(value) => {
            let range = integer_range(id).expect("numeric preferences have ranges");
            let formatted = fraction_new(value, range.scale).to_string();
            let mut widget = editor(
                presentation.label,
                vec![
                    json!({"value":formatted,"minimum":fraction_new(range.minimum,range.scale).to_string(),"maximum":fraction_new(range.maximum,range.scale).to_string(),"step":fraction_new(range.step,range.scale).to_string(),"keyboard":"decimal","multiline":false}),
                ],
                command,
            );
            widget["display"] = json!(formatted);
            widget["number"] = json!({"value":value,"minimum":range.minimum,
                "maximum":range.maximum,"step":range.step,"scale":range.scale,
                "digits":match range.scale { 1 => 0, 10 => 1, _ => 2 }});
            widget
        }
        StoredValue::Text(value) => {
            let mut widget = editor(presentation.label, vec![text_field("", &value)], command);
            widget["display"] = json!(value);
            widget
        }
        StoredValue::Color(color) => {
            let fields = [("R",color.r),("G",color.g),("B",color.b),("A",color.a)].into_iter().map(|(label,value)|json!({"label":label,"value":value.to_string(),"minimum":"0","maximum":u8::MAX.to_string(),"step":"1","keyboard":"decimal","multiline":false})).collect();
            let mut widget = editor(presentation.label, fields, command);
            picker::describe_control(&mut widget, color, true, &text(presentation.label));
            widget["color"] = json!(color);
            widget
        }
        StoredValue::FontFamily(family) => {
            json!({"widget":"font","display":family.name(),
                "family":family,
                "google":matches!(family, crate::FontFamily::GoogleFonts { .. }),"command":{"action":"font_open"}})
        }
    };
    control["subtitle"] = json!(text(presentation.subtitle));
    id.register(control)
}

fn unavailable(label: &str) -> Value {
    json!({"widget":"text","label":text(label),"display":text("Unavailable on this platform"),"editable":false})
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

    /// Network calls run away from the editor/render thread. Hosts refresh this
    /// schema while the dialog is visible; no host interprets server responses.
    pub fn snapshot(&mut self, store: &SharedPreferences) -> Value {
        self.poll_servers();
        for endpoint in snapshot(store).compute_server_urls {
            if !self.servers.contains_key(&endpoint) && !self.requests.contains_key(&endpoint) {
                self.request_server(endpoint, None);
            }
        }
        let controls = preference_pages(
            store,
            PreferencePage::ALL,
            Some(self.compute_servers(store)),
        );
        let mut document = category_document(SETTINGS_TITLE, controls);
        document["about"] =
            json!({"label":text("About Shrimply"),"icon":"help-about-symbolic","color":"#007184"});
        document
    }

    fn compute_servers(&self, store: &SharedPreferences) -> Value {
        let settings = snapshot(store);
        let rows = settings.compute_server_urls.iter().map(|endpoint| {
            let subtitle = if self.requests.contains_key(endpoint) {
                text("Connecting…").into_owned()
            } else {
                match self.servers.get(endpoint) {
                    Some(Ok(status)) => status.summary.clone(),
                    Some(Err(_)) => text("Could not reach a Shrimply server at this URL").into_owned(),
                    None => String::new(),
                }
            };
            json!({
                "label":endpoint, "subtitle":subtitle, "selected":endpoint == &settings.compute_server_url,
                "select":{"action":"server_select","url":endpoint},
                "details":{"label":text("Config"),"command":{"action":"server_config","kind":"inference","url":endpoint}},
                "remove":{"label":text("Delete Server"),"enabled":settings.compute_server_urls.len()>1,
                    "command":{"action":"server_remove","url":endpoint}},
            })
        }).collect::<Vec<_>>();
        let endpoints = json!({"widget":"settings_list","label":"","kind":"inference","selection":"radio","rows":rows,
            "actions_label":text("Server actions"),"add":compute_server_editor("Add Server", None)});
        group("Inference Servers", vec![endpoints]).1
    }

    pub fn check_server(&mut self, url: &str) {
        if !self.requests.contains_key(url) {
            self.request_server(url.to_owned(), None);
        }
    }

    pub fn server_config(&self, url: &str) -> Vec<Value> {
        let status = self.servers.get(url);
        let checking = self.requests.contains_key(url);
        let mut connection = vec![server_url_row(
            url,
            compute_server_editor("Edit URL", Some(url)),
        )];
        if checking {
            connection.push(json!({"widget":"loading","label":text("Connecting…")}));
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
                let choices = server.devices.iter().map(|device| json!({
                    "label":device.label,"command":{"action":"server_device","url":url,"device":device.id},
                })).collect::<Vec<_>>();
                let display = server
                    .selected_device
                    .and_then(|index| server.devices.get(index))
                    .map_or("—", |device| &device.label);
                compute.push(json!({
                    "widget":"choice","choice_style":"row","label":text("Device"),"display":display,
                    "selected_index":server.selected_device,"enabled":!checking,"choices":choices,
                }));
            }
            if let Some(error) = self.device_errors.get(url) {
                compute.push(server_info_row("Status", error));
            }
            compute.extend([
                server_info_row("Jobs", &server.jobs),
                server_info_row("Reserved memory", &server.reservations),
                server_info_row("Workers", &server.workers),
            ]);
            sections.push(group("Compute", compute).1);
            sections.push(
                group(
                    "Features",
                    vec![server_info_row("Available", &server.features)],
                )
                .1,
            );
        }
        sections.insert(
            0,
            server_connection(
                connection,
                !checking,
                json!({"action":"server_check","url":url}),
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
            let _ = sender.send((
                url,
                request,
                status.map(|status| present_compute_server(&status)),
            ));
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

    /// Applies a preference command and returns the new address when editing a server.
    pub fn apply(
        &mut self,
        store: &SharedPreferences,
        request: &Value,
    ) -> Result<Option<String>, String> {
        let action = request["action"]
            .as_str()
            .ok_or("Preference action is required")?;
        match action {
            "set" => set_preference(store, request)?,
            "server_add" => {
                add_compute_server(store, editor_values(request, 1)?[0]).map_err(str::to_owned)?
            }
            "server_edit" => {
                let url = request["url"].as_str().ok_or("Server URL is required")?;
                let updated_url = edit_compute_server(store, url, editor_values(request, 1)?[0])
                    .map_err(str::to_owned)?;
                self.servers.remove(url);
                self.requests.remove(url);
                self.device_errors.remove(url);
                return Ok(Some(updated_url));
            }
            "server_remove" | "server_select" | "server_check" | "server_device" => {
                let url = request["url"]
                    .as_str()
                    .filter(|url| {
                        snapshot(store)
                            .compute_server_urls
                            .iter()
                            .any(|item| item == url)
                    })
                    .ok_or("Server selection is no longer available")?;
                match action {
                    "server_remove" => {
                        remove_compute_server(store, url);
                        self.servers.remove(url);
                        self.requests.remove(url);
                        self.device_errors.remove(url);
                    }
                    "server_select" => {
                        if !select_compute_server(store, url) {
                            return Err("Server selection is no longer available".into());
                        }
                        self.check_server(url);
                    }
                    "server_check" | "server_device" => {
                        if self.requests.contains_key(url) {
                            return Err("Server request is already running".into());
                        }
                        let device = if action == "server_device" {
                            let device = request["device"]
                                .as_str()
                                .ok_or("Compute device is required")?;
                            let available = self
                                .servers
                                .get(url)
                                .and_then(|result| result.as_ref().ok())
                                .is_some_and(|status| {
                                    status.devices.iter().any(|item| item.id == device)
                                });
                            if !available {
                                return Err("Compute device is no longer available".into());
                            }
                            Some(device.to_owned())
                        } else {
                            None
                        };
                        self.request_server(url.to_owned(), device);
                    }
                    _ => unreachable!("server preference action dispatcher"),
                }
            }
            _ => return Err("Unknown preference action".into()),
        }
        Ok(None)
    }
}

fn editor_values(request: &Value, count: usize) -> Result<Vec<&str>, String> {
    request["values"]
        .as_array()
        .filter(|values| values.len() == count)
        .ok_or("Preference editor values changed")?
        .iter()
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| "Preference editor values must be text".into())
        })
        .collect()
}

fn set_preference(store: &SharedPreferences, request: &Value) -> Result<(), String> {
    let id = request["key"]
        .as_str()
        .and_then(Id::from_key)
        .filter(|id| id.presentation().available)
        .ok_or("Preference is unavailable")?;
    let value = match value(store, id) {
        StoredValue::Boolean(_) => StoredValue::Boolean(
            request["value"]
                .as_bool()
                .ok_or("Preference toggle requires a boolean")?,
        ),
        StoredValue::Integer(_) => {
            let range = integer_range(id).expect("numeric preference range");
            let value = if id.presentation().choices.is_empty() {
                let value: Fraction = editor_values(request, 1)?[0]
                    .parse()
                    .map_err(|_| "Invalid preference number")?;
                if !fraction_is_finite(value) {
                    return Err("Preference number must be finite".into());
                }
                fraction_scaled_integer(value, range.scale)
            } else {
                request["value"]
                    .as_i64()
                    .ok_or("Preference choice is required")?
            };
            if value < range.minimum || value > range.maximum {
                return Err("Preference number is outside its range".into());
            }
            StoredValue::Integer(value)
        }
        StoredValue::Text(_) => StoredValue::Text(editor_values(request, 1)?[0].to_owned()),
        StoredValue::Color(_) => {
            let values = editor_values(request, 4)?
                .into_iter()
                .map(|value| {
                    value
                        .parse::<u8>()
                        .map_err(|_| "Color channels must be integers from 0 to 255")
                })
                .collect::<Result<Vec<_>, _>>()?;
            StoredValue::Color(Color::new(values[0], values[1], values[2], values[3]))
        }
        StoredValue::FontFamily(_) => {
            let values = editor_values(request, 2)?;
            let family = decode_font_family(&format!("{}\t{}", values[0], values[1]))
                .ok_or("Font source or family is invalid")?;
            StoredValue::FontFamily(family)
        }
    };
    set_value(store, id, value).map_err(str::to_owned)
}

/// Building the initial page must not start server probes, enumerate devices
/// or inspect the media cache.
pub fn appearance_document(store: &SharedPreferences) -> Value {
    category_document(
        SETTINGS_TITLE,
        preference_pages(store, [PreferencePage::Appearance], None),
    )
}

fn preference_pages<const N: usize>(
    store: &SharedPreferences,
    pages: [PreferencePage; N],
    servers: Option<Value>,
) -> [Value; N] {
    let mut groups = HashMap::<_, Vec<_>>::new();
    for id in Id::ALL {
        let presentation = id.presentation();
        if presentation.in_settings
            && pages
                .iter()
                .any(|page| page.id() == presentation.category.id())
        {
            groups
                .entry((presentation.category.id(), presentation.group))
                .or_default()
                .push(preference(store, id));
        }
    }
    #[cfg(target_os = "android")]
        groups.extend([
            ((PreferencePage::Integrations.id(), "Command Line"), vec![unavailable("CLI")]),
            ((PreferencePage::Performance.id(), "Acceleration Device"), vec![json!({"widget":"text","label":text("Acceleration Device"),"display":"Vulkan","editable":false})]),
        ]);
    let mut groups = groups
        .into_iter()
        .map(|((category, label), controls)| ((category, label), group(label, controls).1))
        .collect::<HashMap<_, _>>();

    if let Some(server_group) = servers {
        groups.insert(
            (PreferencePage::Servers.id(), "Inference Servers"),
            server_group,
        );
    }
    pages.map(|id_page| {
        let controls = id_page
            .groups()
            .iter()
            .filter_map(|label| groups.remove(&(id_page.id(), *label)))
            .collect();
        page(id_page, controls)
    })
}
