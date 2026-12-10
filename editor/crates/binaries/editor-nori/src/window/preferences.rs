use super::Command;
use crate::app::Event;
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
    adwaita: WindowButtons,
    fluent: WindowButtons,
    material: WindowButtons,
    dark: Option<bool>,
    accent: Option<Color<u8>>,
    subpixel: Option<SubpixelOrder>,
    #[cfg(target_os = "linux")]
    monitors: Vec<std::process::Child>,
}

impl Preferences {
    pub fn buttons(&self, style: Style) -> &WindowButtons {
        match style {
            Style::Adwaita => &self.adwaita,
            Style::Fluent => &self.fluent,
            Style::MaterialExpressive | Style::LiquidGlass => &self.material,
        }
    }

    pub fn watch(proxy: &EventLoopProxy<Event>) -> Self {
        let layout = if cfg!(target_os = "macos") {
            "close,minimize,maximize:"
        } else if cfg!(windows) {
            ":minimize,maximize,close"
        } else {
            ":close"
        };
        let preferences = Self {
            adwaita: WindowButtons::from_layout(layout),
            fluent: WindowButtons::from_layout(":minimize,maximize,close"),
            material: WindowButtons::from_layout("close,minimize,maximize:"),
            dark: None,
            accent: None,
            subpixel: None,
            #[cfg(target_os = "linux")]
            monitors: Vec::new(),
        };
        #[cfg(target_os = "linux")]
        {
            use std::{
                io::{BufRead, BufReader},
                process::{Command, Stdio},
            };
            let mut preferences = preferences;
            for schema in [
                "org.gnome.desktop.wm.preferences",
                "org.gnome.desktop.interface",
            ] {
                let Ok(mut monitor) = Command::new("gsettings")
                    .args(["monitor", schema])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                else {
                    continue;
                };
                let output = monitor.stdout.take().expect("piped GNOME settings monitor");
                let proxy = proxy.clone();
                std::thread::spawn(move || {
                    for line in BufReader::new(output).lines().map_while(Result::ok) {
                        if matches!(
                            line.split_once(':').map(|(key, _)| key),
                            Some(
                                "button-layout"
                                    | "color-scheme"
                                    | "accent-color"
                                    | "font-antialiasing"
                                    | "font-rgba-order"
                            )
                        ) && proxy.send_event(Event::DesktopPreferences).is_err()
                        {
                            break;
                        }
                    }
                });
                preferences.monitors.push(monitor);
            }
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
        let get = |schema, key| {
            let result = std::process::Command::new("gsettings")
                .args(["get", schema, key])
                .stderr(std::process::Stdio::null())
                .output()
                .ok()?;
            if !result.status.success() {
                return None;
            }
            Some(
                String::from_utf8(result.stdout)
                    .ok()?
                    .trim()
                    .trim_matches('\'')
                    .to_owned(),
            )
        };
        let interface = |key| get("org.gnome.desktop.interface", key);
        let layout = get("org.gnome.desktop.wm.preferences", "button-layout");
        self.adwaita = WindowButtons::from_layout(layout.as_deref().unwrap_or(":close"));
        self.dark = match interface("color-scheme").as_deref() {
            Some("prefer-dark") => Some(true),
            Some("prefer-light") => Some(false),
            _ => None,
        };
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
                    (*name == key).then(|| Color::<u8>::from_rgb_u32(color.to_rgba_u32() >> 8))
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
        for monitor in &mut self.monitors {
            let _ = monitor.kill();
            let _ = monitor.wait();
        }
    }
}
