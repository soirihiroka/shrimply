#[cfg(not(target_arch = "wasm32"))]
pub use desktop::*;
#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use gio::prelude::DBusProxyExt;
    use glib::variant::ToVariant;
    use std::sync::atomic::{AtomicU32, Ordering};

    const PORTAL_DESTINATION: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    const SCREENSHOT_INTERFACE: &str = "org.freedesktop.portal.Screenshot";
    const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";

    static PORTAL_TOKEN: AtomicU32 = AtomicU32::new(1);

    pub async fn pick() -> Result<[f64; 3], String> {
        let proxy = gio::DBusProxy::for_bus_future(
            gio::BusType::Session,
            gio::DBusProxyFlags::NONE,
            None,
            PORTAL_DESTINATION,
            PORTAL_PATH,
            SCREENSHOT_INTERFACE,
        )
        .await
        .map_err(|error| error.to_string())?;
        let connection = proxy.connection();
        let sender = connection
            .unique_name()
            .ok_or_else(|| "The D-Bus connection has no unique name".to_string())?
            .trim_start_matches(':')
            .replace('.', "_");
        let token = format!(
            "shrimply_color_{}",
            PORTAL_TOKEN.fetch_add(1, Ordering::Relaxed)
        );
        let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        let (send, receive) = async_channel::bounded(1);
        let subscription = connection.subscribe_to_signal(
            Some(PORTAL_DESTINATION),
            Some(REQUEST_INTERFACE),
            Some("Response"),
            Some(&request_path),
            None,
            gio::DBusSignalFlags::NO_MATCH_RULE,
            move |signal| {
                let _ = send.try_send(signal.parameters.clone());
            },
        );
        let options = glib::VariantDict::new(None);
        options.insert_value("handle_token", &token.to_variant());
        proxy
            .call_future(
                "PickColor",
                Some(&glib::Variant::tuple_from_iter([
                    "".to_variant(),
                    options.end(),
                ])),
                gio::DBusCallFlags::NONE,
                -1,
            )
            .await
            .map_err(|error| error.to_string())?;
        let response = receive.recv().await.map_err(|error| error.to_string())?;
        drop(subscription);
        if response.child_value(0).get::<u32>() != Some(0) {
            return Err("Color selection was cancelled".to_string());
        }
        let results = response.child_value(1);
        results
            .iter()
            .find_map(|entry| {
                (entry.child_value(0).get::<String>().as_deref() == Some("color"))
                    .then(|| entry.child_value(1).get::<glib::Variant>())
                    .flatten()
            })
            .and_then(|value| value.get::<(f64, f64, f64)>())
            .map(|(red, green, blue)| [red, green, blue])
            .ok_or_else(|| "The portal did not return a color".to_string())
    }

    pub fn pick_blocking() -> Result<[f64; 3], String> {
        glib::MainContext::new().block_on(pick())
    }

    // Share GTK's MRU across windows and frontends. Systems without the GTK
    // schema keep a session history instead of instantiating a missing schema.
}
#[cfg(not(target_arch = "wasm32"))]
use gio::prelude::SettingsExt;
#[cfg(not(target_arch = "wasm32"))]
use glib::variant::ToVariant;
use panko::Color;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_components_core::color::RECENT_LIMIT;
use std::sync::Mutex;
static SESSION: Mutex<Vec<Color<u8>>> = Mutex::new(Vec::new());
#[cfg(not(target_arch = "wasm32"))]
const CUSTOM_COLORS: &str = "custom-colors";

#[cfg(not(target_arch = "wasm32"))]
fn chooser() -> Option<gio::Settings> {
    let schema =
        gio::SettingsSchemaSource::default()?.lookup("org.gtk.gtk4.Settings.ColorChooser", true)?;
    schema
        .has_key(CUSTOM_COLORS)
        .then(|| gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, None))
}

pub fn recent_colors() -> Vec<Color<u8>> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(settings) = chooser() {
        return read_colors(&settings);
    }
    SESSION.lock().unwrap().clone()
}

#[cfg(not(target_arch = "wasm32"))]
fn read_colors(settings: &gio::Settings) -> Vec<Color<u8>> {
    settings
        .value(CUSTOM_COLORS)
        .iter()
        .filter_map(|v| v.get::<(f64, f64, f64, f64)>())
        .map(|(r, g, b, a)| Color::from_srgba([r as f32, g as f32, b as f32, a as f32]))
        .take(RECENT_LIMIT)
        .collect()
}

pub fn remember_color(color: Color<u8>) {
    use shrimply_components_core::color::remember_color;
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(settings) = chooser() {
        let mut colors = read_colors(&settings);
        remember_color(&mut colors, color);
        let values = colors
            .into_iter()
            .map(|c| {
                let [r, g, b, a] = c.to_array().map(|v| f64::from(v) / 255.);
                (r, g, b, a)
            })
            .collect::<Vec<_>>()
            .to_variant();
        if let Err(error) = settings.set_value(CUSTOM_COLORS, &values) {
            tracing::warn!("could not save recent colors: {error}");
        }
        return;
    }
    remember_color(&mut SESSION.lock().unwrap(), color);
}
