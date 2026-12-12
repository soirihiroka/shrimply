use serde_json::{Value, json};
use shrimply_i18n::text;
use shrimply_preferences_core::{self as preferences, SharedPreferences};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub(super) fn action_row(label: &str, subtitle: &str, actions: &[Value]) -> Value {
    json!({"widget":"action_row","label":label,"subtitle":subtitle,"actions":actions})
}

#[cfg(target_os = "linux")]
pub type AccelerationDevices = Result<Vec<(String, String)>, String>;

#[cfg(target_os = "linux")]
pub(super) enum Acceleration {
    Loading(fn() -> Option<AccelerationDevices>),
    Ready(AccelerationDevices),
}

#[derive(Default)]
pub(super) struct Settings {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    nonfree: super::nonfree::Settings,
    #[cfg(target_os = "linux")]
    pub(super) acceleration: Option<Acceleration>,
    blender_picker: bool,
    copilot_login: Option<u64>,
    copilot: super::copilot::Settings,
    blender: Option<Receiver<Result<PathBuf, String>>>,
    cli: Option<Receiver<Result<Option<String>, String>>>,
    cli_status: Option<Result<Option<String>, String>>,
    error: Option<String>,
}

impl Settings {
    pub(super) fn close(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.close();
        if let Some(login) = self.copilot_login.take() {
            super::copilot::cancel_login(login);
        }
        self.blender_picker = false;
    }

    pub(super) fn pending(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.pending() {
            return true;
        }
        self.blender.is_some()
            || self.cli.is_some()
            || self.copilot_login.is_some()
            || self.copilot.pending()
    }

    pub(super) fn decorate(&mut self, store: &SharedPreferences, document: &mut Value) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.decorate(document);
        if let Some(result) = self.blender.as_ref().and_then(poll) {
            self.blender = None;
            match result {
                Ok(path) => preferences::apply_blender_binary(store, Some(path)),
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(result) = self.cli.as_ref().and_then(poll) {
            self.cli = None;
            self.cli_status = Some(result);
        }
        if self.cli_status.is_none() && self.cli.is_none() {
            self.check_cli(false);
        }
        if self.blender_picker {
            document["source_picker"] = json!({
                "folder":false,"title":text("Choose Blender Binary"),
                "complete":{"action":"desktop_blender_set"},"cancel":{"action":"desktop_blender_cancel"}
            });
        }
        #[cfg(target_os = "linux")]
        if let Some(acceleration) = &mut self.acceleration
            && let Some(groups) = document["controls"]
                .as_array_mut()
                .and_then(|pages| {
                    pages
                        .iter_mut()
                        .find(|page| page["id"] == "preferences:performance")
                })
                .and_then(|page| page["controls"].as_array_mut())
        {
            if let Acceleration::Loading(cached_devices) = acceleration
                && let Some(result) = cached_devices()
            {
                *acceleration = Acceleration::Ready(result);
            }
            let control = match acceleration {
                Acceleration::Loading(_) => {
                    json!({"widget":"loading","label":text("Detecting acceleration devices…")})
                }
                Acceleration::Ready(devices) => {
                    let saved = preferences::snapshot(store).acceleration_device;
                    let mut choices = vec![(String::new(), text("Automatic").into_owned())];
                    if let Ok(devices) = devices {
                        choices.extend(devices.iter().cloned());
                    }
                    if !choices.iter().any(|(id, _)| id == &saved) {
                        choices.push((saved.clone(), format!("{} ({saved})", text("Unavailable"))));
                    }
                    let selected = choices
                        .iter()
                        .position(|(id, _)| id == &saved)
                        .expect("saved acceleration device");
                    json!({
                        "widget":"choice","label":text("Preferred device"),"name":"acceleration-device",
                        "subtitle":text("Restart required after changing the device"),"tooltip":devices.as_ref().err(),
                        "selected_index":selected,"display":choices[selected].1,"choices":choices.iter().map(|(id, label)| json!({
                            "label":label,"command":{"action":"desktop_acceleration_device","device":id}
                        })).collect::<Vec<_>>()
                    })
                }
            };
            let mut group =
                json!({"widget":"group","label":text("Acceleration Device"),"controls":[control]});
            shrimply_components_core::presentation::normalize_control(
                &mut group,
                "settings:acceleration-device",
            );
            groups.insert(0, group);
        }
        if let Some(login) = self.copilot_login {
            if let Some(state) = super::copilot::state(login) {
                document["copilot_login"] = state;
            } else {
                self.copilot_login = None;
            }
        }
        let Some(groups) = document["controls"]
            .as_array_mut()
            .and_then(|pages| {
                pages
                    .iter_mut()
                    .find(|page| page["id"] == "preferences:integrations")
            })
            .and_then(|page| page["controls"].as_array_mut())
        else {
            return;
        };
        let binary = preferences::snapshot(store).blender_binary;
        if let Some(group) = groups
            .iter_mut()
            .find(|group| group["label"] == text("Blender").as_ref())
        {
            let subtitle = binary.as_ref().map_or_else(
                || text("Not configured").into_owned(),
                |path| path.display().to_string(),
            );
            let ready = self.blender.is_none();
            let (label, action) = if binary.is_some() {
                ("Clear", "desktop_blender_clear")
            } else {
                ("Choose…", "desktop_blender_pick")
            };
            let mut controls = vec![action_row(
                &text("Blender Binary"),
                &subtitle,
                &[json!({"label":text(label),"enabled":ready,"command":{"action":action}})],
            )];
            if !ready {
                controls.push(json!({"widget":"loading","label":text("Checking Blender…")}));
            }
            if let Some(error) = &self.error {
                controls.push(json!({"widget":"text","label":text("Could not configure Blender"),"display":error}));
            }
            group["controls"] = json!(controls);
        }
        let installed = self
            .cli_status
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .and_then(Option::as_deref);
        let label = if installed.is_some() {
            "Overwrite"
        } else {
            "Install"
        };
        let status = match &self.cli_status {
            Some(Err(error)) => error,
            _ => installed.unwrap_or("shrimply"),
        };
        let mut group = json!({"widget":"group","label":text("Command Line"),"controls":[
            action_row(&text("CLI"), status, &[
                json!({"label":text(label),"enabled":self.cli.is_none(),"command":{"action":"desktop_cli_install"}}),
            ])
        ]});
        shrimply_components_core::presentation::normalize_control(
            &mut group,
            "settings:command-line",
        );
        groups.insert(0, group);
        groups.push(self.copilot.settings_group());
    }

    pub(super) fn apply(
        &mut self,
        store: &SharedPreferences,
        request: &Value,
        path: Option<&Path>,
    ) -> Result<(), String> {
        match request["action"].as_str() {
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            Some(action) if action.starts_with("desktop_codec_") => {
                self.nonfree.apply(action, request)?;
            }
            #[cfg(target_os = "linux")]
            Some("desktop_acceleration_device") => preferences::set_acceleration_device(
                store,
                request["device"]
                    .as_str()
                    .ok_or("Acceleration device is required")?,
            )?,
            Some("desktop_copilot_install") => self.copilot.install()?,
            Some("desktop_copilot_login") => {
                self.copilot_login = super::copilot::log_in()?.or(self.copilot_login);
            }
            Some("desktop_copilot_browser_opened") => {
                let login = request["login"]
                    .as_u64()
                    .ok_or("Copilot login is required")?;
                if self.copilot_login == Some(login) {
                    super::copilot::browser_opened(login, request["success"] == true);
                }
            }
            Some("desktop_copilot_message") => {
                let login = request["login"]
                    .as_u64()
                    .ok_or("Copilot login is required")?;
                if self.copilot_login == Some(login) {
                    let choice = request["choice"]
                        .as_u64()
                        .and_then(|value| usize::try_from(value).ok());
                    super::copilot::answer_message(login, &request["id"], choice)?;
                }
            }
            Some("desktop_copilot_cancel") => {
                let login = request["login"]
                    .as_u64()
                    .ok_or("Copilot login is required")?;
                super::copilot::cancel_login(login);
            }
            Some("desktop_copilot_logout") => super::copilot::log_out()?,
            Some("desktop_copilot_set_inline") => super::copilot::set_inline_enabled(
                request["value"]
                    .as_bool()
                    .ok_or("An inline suggestions setting is required")?,
            )?,
            Some("desktop_cli_install") if self.cli.is_none() => self.check_cli(true),
            Some("desktop_blender_pick") if self.blender.is_none() => self.blender_picker = true,
            Some("desktop_blender_cancel") => self.blender_picker = false,
            Some("desktop_blender_clear") if self.blender.is_none() => {
                self.error = None;
                preferences::apply_blender_binary(store, None);
            }
            Some("desktop_blender_set") if self.blender_picker && self.blender.is_none() => {
                self.blender_picker = false;
                self.error = None;
                let path = path.ok_or("Blender binary is required")?.to_owned();
                self.blender = Some(start(move || preferences::validate_blender_binary(&path)));
            }
            _ => return Err("Settings action is unavailable".into()),
        }
        Ok(())
    }

    fn check_cli(&mut self, install: bool) {
        self.cli = Some(start(move || {
            if install {
                preferences::cli::install().map(Some)
            } else {
                preferences::cli::status()
            }
        }));
    }
}

pub(super) fn start<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Receiver<Result<T, String>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

pub(super) fn poll<T>(result: &Receiver<Result<T, String>>) -> Option<Result<T, String>> {
    match result.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err("Settings task stopped".into())),
    }
}
