use crate::app::Event;
#[cfg(target_os = "linux")]
use ika::fonts::typography::SubpixelOrder;
use nori_ui::{WindowButtons, canvas::TextOptions};
use panko::{Color, perceptual::material::Expressive};
use winit::event_loop::EventLoopProxy;
#[cfg(target_os = "linux")]
use zbus::zvariant::OwnedValue;

#[cfg(target_os = "linux")]
type Settings = std::collections::HashMap<String, std::collections::HashMap<String, OwnedValue>>;
#[cfg(target_os = "linux")]
type PortalSettings = std::sync::Arc<std::sync::Mutex<Settings>>;

#[cfg(target_os = "linux")]
struct AbortOnDrop(tokio::task::AbortHandle);

#[cfg(target_os = "linux")]
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(target_os = "macos")]
struct MacObservers {
    colors:
        objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
    display:
        objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
    theme:
        objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
}

#[cfg(target_os = "macos")]
impl Drop for MacObservers {
    fn drop(&mut self) {
        unsafe {
            objc2_foundation::NSNotificationCenter::defaultCenter()
                .removeObserver(self.colors.as_ref());
            objc2_app_kit::NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .removeObserver(self.display.as_ref());
            objc2_foundation::NSDistributedNotificationCenter::defaultCenter()
                .removeObserver(self.theme.as_ref());
        }
    }
}

#[cfg(windows)]
struct WindowsColorWatcher {
    settings: windows::UI::ViewManagement::UISettings,
    token: Option<i64>,
}

#[cfg(windows)]
impl Drop for WindowsColorWatcher {
    fn drop(&mut self) {
        if let Some(token) = self.token {
            let _ = self.settings.RemoveColorValuesChanged(token);
        }
    }
}

pub struct Preferences {
    pub buttons: WindowButtons,
    #[cfg(not(target_arch = "wasm32"))]
    pub wallpaper: Option<super::wallpaper::Source>,
    pub cursor_size: f32,
    pub blink: nori_ui::text_entry::CursorBlink,
    pub titlebar: nori_winit::Titlebar,
    pub dark: Option<bool>,
    pub accent: Option<Color<u8>>,
    pub material: Option<[Expressive; 2]>,
    pub glass: nori_ui::theme::GlassSettings,
    pub text: TextOptions,
    #[cfg(target_os = "linux")]
    _monitor: Option<AbortOnDrop>,
    #[cfg(target_os = "linux")]
    portal: PortalSettings,
    #[cfg(target_os = "macos")]
    _observer: MacObservers,
    #[cfg(windows)]
    windows: Option<WindowsColorWatcher>,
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
        #[cfg(target_os = "linux")]
        let portal: PortalSettings = Default::default();
        #[cfg(target_os = "linux")]
        let monitor = shrimply_rpc::client_runtime()
            .inspect_err(|error| tracing::warn!(%error, "tokio runtime unavailable"))
            .ok()
            .map(|runtime| {
                let portal = portal.clone();
                let proxy = proxy.clone();
                AbortOnDrop(
                    runtime
                        .spawn(async move {
                            if let Err(error) = watch_settings(portal, proxy).await {
                                tracing::warn!(%error, "desktop settings unavailable");
                            }
                        })
                        .abort_handle(),
                )
            });
        #[cfg(target_os = "macos")]
        let observer = watch_macos_preferences(proxy.clone());
        #[cfg(windows)]
        let windows = watch_windows_colors(proxy.clone());
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        let _ = proxy;
        #[cfg_attr(not(any(windows, target_os = "android")), allow(unused_mut))]
        let mut prefs = Self {
            buttons: WindowButtons::from_layout(layout),
            #[cfg(not(target_arch = "wasm32"))]
            wallpaper: None,
            cursor_size: 24.,
            blink: Default::default(),
            titlebar: Default::default(),
            dark: None,
            accent: None,
            material: None,
            #[cfg(target_os = "macos")]
            glass: macos_glass_settings(),
            #[cfg(not(target_os = "macos"))]
            glass: nori_ui::theme::GlassSettings::default(),
            text: TextOptions::default(),
            #[cfg(target_os = "linux")]
            _monitor: monitor,
            #[cfg(target_os = "linux")]
            portal,
            #[cfg(target_os = "macos")]
            _observer: observer,
            #[cfg(windows)]
            windows,
        };
        #[cfg(any(windows, target_os = "android"))]
        prefs.reload();
        prefs
    }

    #[cfg(target_os = "macos")]
    pub fn reload_macos(&mut self, dark: bool) {
        self.accent = macos_accent(dark);
        self.glass = macos_glass_settings();
    }

    #[cfg(windows)]
    pub fn reload(&mut self) {
        self.accent = self
            .windows
            .as_ref()
            .and_then(|w| windows_accent(&w.settings));
    }

    #[cfg(target_os = "android")]
    pub fn reload(&mut self) {
        let settings = nori_sys::android::call("touchSettings", "")
            .expect("read Android touch settings")
            .expect("missing Android touch settings");
        let (slop, timeout): (f32, u64) =
            serde_json::from_str(&settings).expect("Android touch settings");
        nori::input::set_touch_settings(slop, std::time::Duration::from_millis(timeout));
        self.dark = nori_sys::android::call("dark", "")
            .ok()
            .flatten()
            .map(|value| value == "true");
        self.accent = nori_sys::android::call("accent", "")
            .ok()
            .flatten()
            .and_then(|value| panko::parse_css_color(&value))
            .filter(|color| color.a == 255);
        self.material = nori_sys::android::call("materialPalette", "")
            .ok()
            .flatten()
            .and_then(|json| parse_android_material(&json));
    }

    #[cfg(target_os = "linux")]
    pub fn reload(&mut self) {
        use std::time::Duration;
        let settings = self.portal.lock().expect("desktop settings poisoned");
        let [portal, wm, mouse, ui, background] = GROUPS;
        let get = |group: &str, key: &str| settings.get(group)?.get(key);
        let string = |group: &str, key: &str| <&str>::try_from(get(group, key)?).ok();
        let number = |group, key| u64::try_from(i32::try_from(get(group, key)?).ok()?).ok();
        let interface = |key| string(ui, key);
        let layout = string(wm, "button-layout");
        self.cursor_size = number(ui, "cursor-size")
            .filter(|&size| size > 0)
            .unwrap_or(24) as f32;
        self.blink = Default::default();
        if let Some(ms) = number(ui, "cursor-blink-time") {
            self.blink.period = Duration::from_millis(ms);
        }
        if get(ui, "cursor-blink").and_then(|v| bool::try_from(v).ok()) == Some(false) {
            self.blink.period = Duration::ZERO;
        }
        if let Some(seconds) = number(ui, "cursor-blink-timeout") {
            self.blink.timeout = Duration::from_secs(seconds);
        }
        self.titlebar = Default::default();
        if let Some(ms) = number(mouse, "double-click") {
            self.titlebar.double_click = Duration::from_millis(ms);
        }
        if let Some(px) = number(mouse, "drag-threshold") {
            self.titlebar.drag_threshold = px as f32;
        }
        use nori_winit::TitleAction;
        let action = |key, fallback| match string(wm, key) {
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
        self.buttons = WindowButtons::from_layout(layout.unwrap_or(":close"));
        self.dark = match get(portal, "color-scheme").and_then(|v| u32::try_from(v).ok()) {
            Some(1) => Some(true),
            Some(2) => Some(false),
            _ => match interface("color-scheme") {
                Some("prefer-dark") => Some(true),
                Some("prefer-light") => Some(false),
                _ => None,
            },
        };
        self.wallpaper = super::wallpaper::Source::gnome(
            |key| string(background, key).map(str::to_owned),
            self.dark.unwrap_or(false),
        );
        self.accent = get(portal, "accent-color")
            .and_then(|v| <(f64, f64, f64)>::try_from(v.clone()).ok())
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
        let scale = get(ui, "text-scaling-factor")
            .and_then(|v| f64::try_from(v).ok())
            .map(|v| v as f32)
            .filter(|scale| scale.is_finite() && *scale > 0.)
            .unwrap_or(1.);
        self.text = TextOptions::new(scale);
        self.text.subpixel = if interface("font-antialiasing") == Some("rgba") {
            match interface("font-rgba-order") {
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
}

#[cfg(target_os = "macos")]
fn watch_macos_preferences(proxy: EventLoopProxy<Event>) -> MacObservers {
    use block2::RcBlock;
    use objc2_app_kit::{
        NSSystemColorsDidChangeNotification, NSWorkspace,
        NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
    };
    use objc2_foundation::{
        NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, ns_string,
    };
    use std::ptr::NonNull;

    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        let _ = proxy.send_event(Event::WindowPreferences);
    });
    let colors = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSSystemColorsDidChangeNotification),
            None,
            None,
            &block,
        )
    };
    let display = unsafe {
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                None,
                &block,
            )
    };
    let theme = unsafe {
        NSDistributedNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(ns_string!("AppleInterfaceThemeChangedNotification")),
            None,
            None,
            &block,
        )
    };
    MacObservers {
        colors,
        display,
        theme,
    }
}

#[cfg(target_os = "macos")]
fn macos_glass_settings() -> nori_ui::theme::GlassSettings {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSUserDefaults, ns_string};

    let defaults = NSUserDefaults::standardUserDefaults();
    let raw = defaults.doubleForKey(ns_string!("NSGlassTintAmount"));
    let tint = if raw.is_finite() {
        raw.clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let reduce_transparency =
        NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
    nori_ui::theme::GlassSettings {
        tint,
        reduce_transparency,
    }
}

#[cfg(target_os = "macos")]
fn macos_accent(dark: bool) -> Option<Color<u8>> {
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
    };

    let read = || {
        let color =
            NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let channel = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(Color::new(
            channel(color.redComponent()),
            channel(color.greenComponent()),
            channel(color.blueComponent()),
            255,
        ))
    };
    let name = unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    if let Some(appearance) = NSAppearance::appearanceNamed(name) {
        let slot = std::cell::Cell::new(None);
        let block = block2::StackBlock::new(|| slot.set(read()));
        appearance.performAsCurrentDrawingAppearance(&block);
        if let Some(color) = slot.get() {
            return Some(color);
        }
    }
    read()
}

#[cfg(windows)]
fn watch_windows_colors(proxy: EventLoopProxy<Event>) -> Option<WindowsColorWatcher> {
    use std::sync::Mutex;
    use windows::{
        Foundation::TypedEventHandler, UI::ViewManagement::UISettings, core::IInspectable,
    };

    let settings = UISettings::new()
        .inspect_err(|error| tracing::warn!(%error, "Windows UISettings unavailable"))
        .ok()?;
    let proxy = Mutex::new(proxy);
    let handler = TypedEventHandler::<UISettings, IInspectable>::new(move |_, _| {
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(Event::WindowPreferences);
        }
        Ok(())
    });
    let token = settings
        .ColorValuesChanged(&handler)
        .inspect_err(|error| tracing::warn!(%error, "Windows color change listener unavailable"))
        .ok();
    Some(WindowsColorWatcher { settings, token })
}

#[cfg(windows)]
fn windows_accent(settings: &windows::UI::ViewManagement::UISettings) -> Option<Color<u8>> {
    use windows::UI::ViewManagement::UIColorType;

    let color = settings.GetColorValue(UIColorType::Accent).ok()?;
    Some(Color::new(color.R, color.G, color.B, 255))
}

#[cfg(target_os = "android")]
fn parse_android_material(json: &str) -> Option<[Expressive; 2]> {
    const ROLES: usize = 16;
    let schemes: [[String; ROLES]; 2] = serde_json::from_str(json).ok()?;
    let parse_scheme = |values: &[String; ROLES]| -> Option<Expressive> {
        let mut parsed = [Color::TRANSPARENT; ROLES];
        for (dst, raw) in parsed.iter_mut().zip(values.iter()) {
            let color = panko::parse_css_color(raw).filter(|c| c.a == 255)?;
            *dst = Color::from(color);
        }
        Some(Expressive {
            surface: parsed[0],
            surface_bright: parsed[1],
            surface_container_highest: parsed[2],
            outline: parsed[3],
            surface_container: parsed[4],
            surface_container_low: parsed[5],
            on_surface: parsed[6],
            on_surface_variant: parsed[7],
            outline_variant: parsed[8],
            primary: parsed[9],
            on_primary: parsed[10],
            secondary_container: parsed[11],
            on_secondary_container: parsed[12],
            primary_container: parsed[13],
            on_primary_container: parsed[14],
            surface_container_high: parsed[15],
        })
    };
    Some([parse_scheme(&schemes[0])?, parse_scheme(&schemes[1])?])
}

#[cfg(target_os = "linux")]
const GROUPS: [&str; 5] = [
    "org.freedesktop.appearance",
    "org.gnome.desktop.wm.preferences",
    "org.gnome.desktop.peripherals.mouse",
    "org.gnome.desktop.interface",
    "org.gnome.desktop.background",
];

#[cfg(target_os = "linux")]
async fn watch_settings(portal: PortalSettings, proxy: EventLoopProxy<Event>) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let settings = shrimply_local_ipc::portal::desktop("org.freedesktop.portal.Settings").await?;
    let mut changes = settings.receive_signal("SettingChanged").await?;
    let initial: Settings = settings.call("ReadAll", &(GROUPS.as_slice(),)).await?;
    *portal.lock().expect("desktop settings poisoned") = initial;
    let _ = proxy.send_event(Event::WindowPreferences);
    while let Some(signal) = changes.next().await {
        let (group, key, value): (String, String, OwnedValue) = signal.body().deserialize()?;
        if GROUPS.contains(&group.as_str()) {
            portal
                .lock()
                .expect("desktop settings poisoned")
                .entry(group)
                .or_default()
                .insert(key, value);
            if proxy.send_event(Event::WindowPreferences).is_err() {
                break;
            }
        }
    }
    Ok(())
}
