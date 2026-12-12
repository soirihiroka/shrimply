use super::Command;
use crate::app::Event;
#[cfg(target_os = "linux")]
use gio::prelude::*;
use ika::fonts::typography::SubpixelOrder;
use panko::Color;
use shrimply_components_nori::theme::Style;
use winit::event_loop::EventLoopProxy;

#[derive(Default)]
pub struct WindowButtons {
    pub leading: Vec<Command>,
    pub trailing: Vec<Command>,
}

impl WindowButtons {
    pub fn from_layout(layout: &str) -> Self {
        let (leading, trailing) = layout.split_once(':').unwrap_or((layout, ""));
        let mut seen = Vec::new();
        let mut buttons = |list: &str| {
            list.split(',')
                .filter_map(|token| match token.trim() {
                    "close" => Some(Command::Close),
                    "minimize" => Some(Command::Minimize),
                    "maximize" => Some(Command::Maximize),
                    _ => None,
                })
                .filter(|action| {
                    if seen.contains(action) {
                        return false;
                    }
                    seen.push(*action);
                    true
                })
                .collect()
        };
        Self {
            leading: buttons(leading),
            trailing: buttons(trailing),
        }
    }
}

pub struct Preferences {
    buttons: WindowButtons,
    pub wallpaper: Option<super::wallpaper::Source>,
    pub cursor_size: f32,
    pub blink: nori_ui::text_entry::CursorBlink,
    pub titlebar: nori_winit::Titlebar,
    dark: Option<bool>,
    accent: Option<Color<u8>>,
    subpixel: Option<SubpixelOrder>,
    #[cfg(target_os = "linux")]
    monitor: gio::Cancellable,
}

impl Preferences {
    pub fn watch(proxy: &EventLoopProxy<Event>) -> Self {
        let layout = if cfg!(target_os = "macos") {
            "close,minimize,maximize:"
        } else if cfg!(windows) {
            ":minimize,maximize,close"
        } else {
            ":close"
        };
        let preferences = Self {
            buttons: WindowButtons::from_layout(layout),
            wallpaper: None,
            cursor_size: 24.,
            blink: Default::default(),
            titlebar: Default::default(),
            dark: None,
            accent: None,
            subpixel: None,
            #[cfg(target_os = "linux")]
            monitor: gio::Cancellable::new(),
        };
        #[cfg(target_os = "linux")]
        {
            // GSettings delivers notifications on the creating thread's
            // GLib context. Keep one cancellable context alongside winit.
            let mut preferences = preferences;
            let cancel = preferences.monitor.clone();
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
        self.titlebar.action = match string(&wm, "action-double-click-titlebar").as_deref() {
            None => TitleAction::Maximize,
            Some(s) if s.starts_with("toggle-maximize") => TitleAction::Maximize,
            Some("minimize") => TitleAction::Minimize,
            Some("menu") => TitleAction::Menu,
            Some("lower") => TitleAction::Lower,
            _ => TitleAction::None,
        };
        self.buttons = WindowButtons::from_layout(layout.as_deref().unwrap_or(":close"));
        self.dark = match interface("color-scheme").as_deref() {
            Some("prefer-dark") => Some(true),
            Some("prefer-light") => Some(false),
            _ => None,
        };
        self.wallpaper = super::wallpaper::Source::gnome(
            |key| string(&background, key),
            self.dark.unwrap_or(false),
        );
        self.accent = std::env::var("XDG_CURRENT_DESKTOP")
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
            });
        self.subpixel = if interface("font-antialiasing").as_deref() == Some("rgba") {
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

    pub fn buttons(&self, style: Style) -> &WindowButtons {
        use std::sync::LazyLock;
        static FLUENT: LazyLock<WindowButtons> =
            LazyLock::new(|| WindowButtons::from_layout(":minimize,maximize,close"));
        static MAC: LazyLock<WindowButtons> =
            LazyLock::new(|| WindowButtons::from_layout("close,minimize,maximize:"));
        match style {
            Style::Fluent => &FLUENT,
            Style::LiquidGlass => &MAC,
            _ => &self.buttons,
        }
    }

    pub fn prefer_dark(&self) -> Option<bool> {
        self.dark
    }
    pub fn accent_color(&self) -> Option<Color<u8>> {
        self.accent
    }
    pub fn subpixel_order(&self) -> Option<SubpixelOrder> {
        self.subpixel
    }
}

#[cfg(target_os = "linux")]
impl Drop for Preferences {
    fn drop(&mut self) {
        self.monitor.cancel();
    }
}

#[cfg(target_os = "linux")]
fn schemas() -> [Option<gio::Settings>; 4] {
    let source = gio::SettingsSchemaSource::default();
    [
        "org.gnome.desktop.wm.preferences",
        "org.gnome.desktop.peripherals.mouse",
        "org.gnome.desktop.interface",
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
