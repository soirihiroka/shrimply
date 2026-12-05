//! Shared settings commands and presentation for native UI bridges.
#[cfg(not(target_os = "android"))]
pub mod copilot;
#[cfg(not(target_os = "android"))]
mod desktop;
mod project_servers;
mod trust;
use serde_json::{Value, json};
use shrimply_preferences_core::{self as preferences, SharedPreferences};

pub fn probe_compute_server(
    input: &str,
) -> Result<async_channel::Receiver<Result<String, String>>, String> {
    let url = preferences::normalize_server_url(input).map_err(str::to_owned)?;
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let result = preferences::compute_server_status(&url)
            .map(|status| preferences::present_compute_server(&status).summary);
        let _ = sender.send_blocking(result);
    });
    Ok(receiver)
}

#[derive(Default)]
pub struct Preferences {
    preferences: preferences::remote::PreferencesUi,
    fonts: shrimply_font_picker_ffi::Picker,
    trust: trust::Sources,
    servers: project_servers::Settings,
    #[cfg(not(target_os = "android"))]
    desktop: desktop::Settings,
}

impl Preferences {
    #[cfg(target_os = "linux")]
    pub fn set_acceleration_devices(&mut self, devices: Result<Vec<(String, String)>, String>) {
        self.desktop.acceleration = Some(devices);
    }

    pub fn has_pending_changes(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        if self.desktop.pending() {
            return true;
        }
        self.servers.pending()
    }

    fn poll_fonts(&mut self, store: &SharedPreferences) {
        for family in self.fonts.poll().1 {
            preferences::set_default_text_font_family(store, family);
        }
    }

    pub fn snapshot(&mut self, store: &SharedPreferences) -> Value {
        self.poll_fonts(store);
        let document = self.preferences.snapshot(store);
        self.document(store, document)
    }

    fn document(&mut self, store: &SharedPreferences, mut document: Value) -> Value {
        self.servers.decorate(store, &mut document);
        let trust = document["controls"]
            .as_array_mut()
            .expect("preference pages")
            .iter_mut()
            .find(|page| page["id"] == "preferences:trust")
            .expect("Trust settings page");
        *trust = self.trust.page();
        if let Some(picker) = self.fonts.snapshot(
            &[preferences::snapshot(store).default_text_font_family],
            "preferences",
        ) {
            document["font_picker"] = picker;
        }
        self.trust.decorate(&mut document);
        #[cfg(not(target_os = "android"))]
        self.desktop.decorate(store, &mut document);
        document["pending"] = json!(self.has_pending_changes());
        document["close_command"] = json!({"action":"preferences_close"});
        document
    }

    pub fn apply(&mut self, store: &SharedPreferences, request: &Value) -> Result<Value, String> {
        self.poll_fonts(store);
        let action = request["action"]
            .as_str()
            .ok_or("Preference action is required")?;
        match action {
            "preferences_close" => {
                self.fonts.close();
                self.trust = Default::default();
            }
            action if action.starts_with("project_server_") => {
                self.servers.apply(store, request)?;
            }
            #[cfg(not(target_os = "android"))]
            action if action.starts_with("desktop_") => {
                self.desktop.apply(store, request)?;
            }
            "font_select_native" => {
                let family =
                    serde_json::from_value::<preferences::FontFamily>(request["family"].clone())
                        .map_err(|error| error.to_string())?;
                if family.name().trim().is_empty() {
                    return Err("Font family is required".into());
                }
                preferences::set_default_text_font_family(store, family);
            }
            action if action.starts_with("font_") => {
                self.fonts.apply(request)?;
            }
            action if action.starts_with("trust_") || action == "dialog_close" => {
                let reveal = self.trust.apply(request)?;
                let mut document = self.snapshot(store);
                if let Some(path) = reveal {
                    document["show_in_files"] = json!(path);
                }
                return Ok(document);
            }
            _ => {
                let document = self.preferences.apply(store, request)?;
                return Ok(self.document(store, document));
            }
        }
        Ok(self.snapshot(store))
    }
}
