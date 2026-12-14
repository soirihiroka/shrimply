//! Native windows and client-side window geometry for Nori applications.

#[cfg(not(target_arch = "wasm32"))]
pub mod accessibility;
pub mod menu_bar;
pub mod popup;
mod resize;
pub mod slider;
mod window;
#[cfg(target_os = "linux")]
mod x11;

pub use resize::ResizeBorder;
pub use window::{
    Command, DragSource, Outcome, PointerLock, TitleAction, Titlebar, WindowBuilder, WindowHost,
};

#[cfg(target_os = "linux")]
mod wayland;

/// Blur only the translucent client content. Returns false when the
/// compositor cannot supply the backdrop so the caller can use its own.
#[derive(Default)]
pub struct BackgroundBlur {
    enabled: bool,
    #[cfg(target_os = "linux")]
    wayland: Option<Option<wayland::Blur>>,
}
impl BackgroundBlur {
    pub fn update(&mut self, host: &WindowHost, area: Option<panko_geometry::Rect>) -> bool {
        if area.is_none() && !self.enabled {
            return false;
        }
        let changed = self.enabled != area.is_some();
        self.enabled = area.is_some();
        let window = host.native();
        #[cfg(target_os = "linux")]
        {
            if let Some(ext) = self
                .wayland
                .get_or_insert_with(|| wayland::Blur::connect(window))
            {
                return ext
                    .update(area.map(|a| a.translated(panko_geometry::Vec2::splat(host.inset()))));
            }
            use winit::platform::wayland::WindowExtWayland;
            if !window.xdg_surface().is_some_and(|info| info.kde_blur) {
                return false;
            }
        }
        if changed {
            #[cfg(windows)]
            {
                use winit::platform::windows::{BackdropType, WindowExtWindows};
                window.set_system_backdrop(if self.enabled {
                    BackdropType::TransientWindow
                } else {
                    BackdropType::None
                });
            }
            #[cfg(not(windows))]
            window.set_blur(self.enabled);
        }
        self.enabled
    }
}
