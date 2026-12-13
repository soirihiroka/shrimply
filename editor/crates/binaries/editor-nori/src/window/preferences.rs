use crate::app::Event;
#[cfg(target_os = "linux")]
use gio::prelude::*;
#[cfg(target_os = "linux")]
use ika::fonts::typography::SubpixelOrder;
use nori_ui::{WindowButtons, canvas::TextOptions};
use panko::Color;
use winit::event_loop::EventLoopProxy;

#[cfg(target_os = "linux")]
type AppearanceSettings = std::collections::HashMap<String, gio::glib::Variant>;
#[cfg(target_os = "linux")]
type PortalSettings = std::sync::Arc<std::sync::Mutex<AppearanceSettings>>;

pub struct Preferences {
    pub buttons: WindowButtons,
    #[cfg(not(target_arch = "wasm32"))]
    pub wallpaper: Option<super::wallpaper::Source>,
    pub cursor_size: f32,
    pub blink: nori_ui::text_entry::CursorBlink,
    pub titlebar: nori_winit::Titlebar,
    dark: Option<bool>,
    accent: Option<Color<u8>>,
    pub text: TextOptions,
    #[cfg(target_os = "linux")]
    monitor: gio::Cancellable,
    #[cfg(target_os = "linux")]
    portal: PortalSettings,
}

impl Preferences {
    pub fn watch(proxy: &EventLoopProxy<Event>) -> Self {
        let layout = if cfg!(any(target_arch = "wasm32", target_os = "android")) {
            ":"
        } else if cfg!(target_os = "macos") {
            "close,minimize,maximize:"
        } else if cfg!(windows) {
            ":minimize,maximize,close"
        } else {
            ":close"
        };
        let preferences = Self {
            buttons: WindowButtons::from_layout(layout),
            #[cfg(not(target_arch = "wasm32"))]
            wallpaper: None,
            cursor_size: 24.,
            blink: Default::default(),
            titlebar: Default::default(),
            dark: None,
            accent: None,
            text: TextOptions::default(),
            #[cfg(target_os = "linux")]
            monitor: gio::Cancellable::new(),
            #[cfg(target_os = "linux")]
            portal: Default::default(),
        };
        #[cfg(target_os = "linux")]
        {
            // GSettings delivers notifications on the creating thread's
            // GLib context. Keep one cancellable context alongside winit.
            let mut preferences = preferences;
            let cancel = preferences.monitor.clone();
            let portal = preferences.portal.clone();
            let proxy = proxy.clone();
            std::thread::spawn(move || {
                // The file-backed GSettings backend also dispatches file
                // notifications on GLib's default context.
                let context = gio::glib::MainContext::default();
                context.block_on(async move {
                    let settings = schemas();
                    for schema in settings.iter().flatten() {
                        let proxy = proxy.clone();
                        schema.connect_changed(None, move |_, _| {
                            let _ = proxy.send_event(Event::WindowPreferences);
                        });
                        // GSettings subscribes to changes only for keys read
                        // after the handler was attached.
                        if let Some(keys) = schema.settings_schema() {
                            for key in keys.list_keys() {
                                let _ = schema.value(&key);
                            }
                        }
                    }
                    let _subscription = watch_appearance(portal, proxy.clone(), &cancel);
                    // Read once after subscribing in case the first snapshot
                    // raced a change while the worker was starting.
                    let _ = proxy.send_event(Event::WindowPreferences);
                    cancel.future().await;
                });
            });
            preferences.reload();
            preferences
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = proxy;
            preferences
        }
    }

    #[cfg(target_os = "linux")]
    pub fn reload(&mut self) {
        use std::time::Duration;
        let [wm, mouse, ui, background] = schemas();
        let get = |schema: &Option<gio::Settings>, key: &str| {
            let settings = schema.as_ref()?;
            settings
                .settings_schema()?
                .has_key(key)
                .then(|| settings.value(key))
        };
        let string = |schema: &Option<gio::Settings>, key: &str| get(schema, key)?.get::<String>();
        let number = |schema: &Option<gio::Settings>, key: &str| {
            get(schema, key)?.get::<i32>()?.try_into().ok()
        };
        let interface = |key| string(&ui, key);
        let layout = string(&wm, "button-layout");
        self.cursor_size = number(&ui, "cursor-size")
            .filter(|&size| size > 0)
            .unwrap_or(24) as f32;
        self.blink = Default::default();
        if let Some(ms) = number(&ui, "cursor-blink-time") {
            self.blink.period = Duration::from_millis(ms);
        }
        if get(&ui, "cursor-blink").and_then(|v| v.get::<bool>()) == Some(false) {
            self.blink.period = Duration::ZERO;
        }
        if let Some(seconds) = number(&ui, "cursor-blink-timeout") {
            self.blink.timeout = Duration::from_secs(seconds);
        }
        self.titlebar = Default::default();
        if let Some(ms) = number(&mouse, "double-click") {
            self.titlebar.double_click = Duration::from_millis(ms);
        }
        if let Some(px) = number(&mouse, "drag-threshold") {
            self.titlebar.drag_threshold = px as f32;
        }
        use nori_winit::TitleAction;
        let action = |key, fallback| match string(&wm, key).as_deref() {
            None => fallback,
            Some(s) if s.starts_with("toggle-maximize") => TitleAction::Maximize,
            Some("minimize") => TitleAction::Minimize,
            Some("menu") => TitleAction::Menu,
            Some("lower") => TitleAction::Lower,
            _ => TitleAction::None,
        };
        self.titlebar.action = action("action-double-click-titlebar", self.titlebar.action);
        self.titlebar.middle = action("action-middle-click-titlebar", self.titlebar.middle);
        self.titlebar.right = action("action-right-click-titlebar", self.titlebar.right);
        self.buttons = WindowButtons::from_layout(layout.as_deref().unwrap_or(":close"));
        // Flatpak's GSettings backend can report defaults instead of the host theme.
        let portal = self.portal.lock().expect("appearance settings poisoned");
        self.dark = match portal.get("color-scheme").and_then(|v| v.get::<u32>()) {
            Some(1) => Some(true),
            Some(2) => Some(false),
            _ => match interface("color-scheme").as_deref() {
                Some("prefer-dark") => Some(true),
                Some("prefer-light") => Some(false),
                _ => None,
            },
        };
        self.wallpaper = super::wallpaper::Source::gnome(
            |key| string(&background, key),
            self.dark.unwrap_or(false),
        );
        self.accent = portal
            .get("accent-color")
            .and_then(|v| v.get::<(f64, f64, f64)>())
            .map(|(r, g, b)| [r as f32, g as f32, b as f32])
            .filter(|rgb| rgb.iter().all(|c| (0.0..=1.0).contains(c)))
            .map(Color::from_srgb)
            .or_else(|| {
                std::env::var("XDG_CURRENT_DESKTOP")
                    .ok()
                    .filter(|desktop| {
                        desktop
                            .split(':')
                            .any(|name| name.eq_ignore_ascii_case("GNOME"))
                    })
                    .and_then(|_| interface("accent-color"))
                    .and_then(|accent| {
                        let key = format!("ACCENT_{}", accent.to_ascii_uppercase());
                        Color::ADWAITA.iter().find_map(|(name, color)| {
                            (*name == key).then(|| Color::<u8>::from_srgba(color.to_array()))
                        })
                    })
            });
        let scale = portal
            .get(TEXT_SCALE)
            .cloned()
            .or_else(|| get(&ui, TEXT_SCALE))
            .and_then(|v| v.get::<f64>())
            .map(|v| v as f32)
            .filter(|scale| scale.is_finite() && *scale > 0.)
            .unwrap_or(1.);
        self.text = TextOptions::new(scale);
        self.text.subpixel = if interface("font-antialiasing").as_deref() == Some("rgba") {
            match interface("font-rgba-order").as_deref() {
                Some("rgb") => Some(SubpixelOrder::Rgb),
                Some("bgr") => Some(SubpixelOrder::Bgr),
                Some("vrgb") => Some(SubpixelOrder::VerticalRgb),
                Some("vbgr") => Some(SubpixelOrder::VerticalBgr),
                _ => None,
            }
        } else {
            None
        };
    }

    pub fn prefer_dark(&self) -> Option<bool> {
        self.dark
    }
    pub fn accent_color(&self) -> Option<Color<u8>> {
        self.accent
    }
}

#[cfg(target_os = "linux")]
impl Drop for Preferences {
    fn drop(&mut self) {
        self.monitor.cancel();
    }
}

#[cfg(target_os = "linux")]
const INTERFACE: &str = "org.gnome.desktop.interface";
#[cfg(target_os = "linux")]
const TEXT_SCALE: &str = "text-scaling-factor";

#[cfg(target_os = "linux")]
fn watch_appearance(
    portal: PortalSettings,
    proxy: EventLoopProxy<Event>,
    cancel: &gio::Cancellable,
) -> Option<gio::SignalSubscription> {
    const BUS: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SETTINGS: &str = "org.freedesktop.portal.Settings";
    const APPEARANCE: &str = "org.freedesktop.appearance";

    let bus = gio::bus_get_sync(gio::BusType::Session, Some(cancel)).ok()?;
    let changes = portal.clone();
    let subscription = bus.subscribe_to_signal(
        Some(BUS),
        Some(SETTINGS),
        Some("SettingChanged"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some((group, key, value)) = signal
                .parameters
                .get::<(String, String, gio::glib::Variant)>()
                && (group == APPEARANCE || (group == INTERFACE && key == TEXT_SCALE))
            {
                changes
                    .lock()
                    .expect("appearance settings poisoned")
                    .insert(key, value);
                let _ = proxy.send_event(Event::WindowPreferences);
            }
        },
    );
    // The watcher owns the GLib context, so changes queued during ReadAll run
    // after this snapshot and never block the window thread.
    if let Ok(reply) = bus.call_sync(
        Some(BUS),
        PATH,
        SETTINGS,
        "ReadAll",
        Some(&(&[APPEARANCE, INTERFACE][..],).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        Some(cancel),
    ) && let Some((mut groups,)) =
        reply.get::<(std::collections::HashMap<String, AppearanceSettings>,)>()
    {
        let mut values = groups.remove(APPEARANCE).unwrap_or_default();
        if let Some(scale) = groups
            .get_mut(INTERFACE)
            .and_then(|ui| ui.remove(TEXT_SCALE))
        {
            values.insert(TEXT_SCALE.into(), scale);
        }
        *portal.lock().expect("appearance settings poisoned") = values;
    }
    Some(subscription)
}

#[cfg(target_os = "linux")]
fn schemas() -> [Option<gio::Settings>; 4] {
    let source = gio::SettingsSchemaSource::default();
    [
        "org.gnome.desktop.wm.preferences",
        "org.gnome.desktop.peripherals.mouse",
        INTERFACE,
        "org.gnome.desktop.background",
    ]
    .map(|name| {
        let schema = source.as_ref()?.lookup(name, true)?;
        Some(gio::Settings::new_full(
            &schema,
            None::<&gio::SettingsBackend>,
            None,
        ))
    })
}
