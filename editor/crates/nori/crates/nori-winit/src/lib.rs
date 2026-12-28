//! Native windows and client-side window geometry for Nori applications.

#[cfg(not(target_arch = "wasm32"))]
pub mod accessibility;
mod input;
pub use input::{cursor_icon, keyboard_event, modifiers, physical_digit, pointer_button};
pub mod menu_bar;
pub mod popup;
mod resize;
#[cfg(windows)]
mod touchpad;
mod window;
#[cfg(windows)]
pub use touchpad::{Trackpad, TrackpadEvent};
#[cfg(target_os = "linux")]
mod x11;

use nori_input::scroll::{ScrollEvent, ScrollSession};
pub use resize::ResizeBorder;
pub use window::{
    Command, DragSource, Outcome, PointerLock, TitleAction, Titlebar, WindowBuilder, WindowHost,
};
use winit::event::TouchPhase;

pub fn touch_phase(phase: TouchPhase) -> nori_input::TouchPhase {
    match phase {
        TouchPhase::Started => nori_input::TouchPhase::Begin,
        TouchPhase::Moved => nori_input::TouchPhase::Move,
        TouchPhase::Ended => nori_input::TouchPhase::End,
        TouchPhase::Cancelled => nori_input::TouchPhase::Cancel,
    }
}

/// AppKit reports inertia directly. Queued events and other hosts only
/// provide phases, so use the time since finger lift for those events.
pub fn scroll_events(
    session: &mut ScrollSession,
    phase: nori_input::TouchPhase,
) -> impl Iterator<Item = ScrollEvent> + use<> {
    #[cfg(target_os = "macos")]
    let source = window::macos_scroll_phase();
    #[cfg(not(target_os = "macos"))]
    let source = None;
    let window = std::time::Duration::from_millis(if cfg!(target_os = "macos") { 80 } else { 40 });
    session.update(phase, source, window)
}

#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
pub use wayland::{Trackpad, TrackpadEvent};

/// Blur only the translucent client content. Returns false when the
/// compositor cannot supply the backdrop so the caller can use its own.
#[derive(Default)]
pub struct BackgroundBlur {
    #[cfg(not(target_os = "macos"))]
    enabled: bool,
    #[cfg(target_os = "linux")]
    wayland: Option<Option<wayland::Blur>>,
    #[cfg(target_os = "macos")]
    macos: macos_blur::Backdrop,
}
impl BackgroundBlur {
    pub fn update(&mut self, host: &WindowHost, area: Option<panko_geometry::Rect>) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.macos.update(host.native(), area)
        }
        #[cfg(not(target_os = "macos"))]
        {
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
                    return ext.update(
                        area.map(|a| a.translated(panko_geometry::Vec2::splat(host.inset()))),
                    );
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
}

#[cfg(target_os = "macos")]
mod macos_blur {
    use objc2::{MainThreadMarker, rc::Retained};
    use objc2_app_kit::{
        NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
        NSVisualEffectView, NSWindowOrderingMode,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use panko_geometry::Rect;
    use winit::{
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::Window,
    };

    #[derive(Default)]
    pub(super) struct Backdrop {
        view: Option<Retained<NSVisualEffectView>>,
        last: Option<NSRect>,
    }

    impl Backdrop {
        pub(super) fn update(&mut self, window: &Window, area: Option<Rect>) -> bool {
            let Some(area) = area else {
                if let Some(effect) = self.view.take()
                    && MainThreadMarker::new().is_some()
                {
                    effect.removeFromSuperview();
                }
                self.last = None;
                return false;
            };
            let Some(mtm) = MainThreadMarker::new() else {
                return false;
            };
            let Ok(handle) = window.window_handle() else {
                return false;
            };
            let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
                return false;
            };
            let ns_view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
            let Some(superview) = (unsafe { ns_view.superview() }) else {
                return false;
            };
            let bounds = ns_view.bounds();
            let y = if ns_view.isFlipped() {
                f64::from(area.min.y)
            } else {
                bounds.size.height - f64::from(area.max.y)
            };
            let local = NSRect::new(
                NSPoint::new(f64::from(area.min.x), y),
                NSSize::new(f64::from(area.width()), f64::from(area.height())),
            );
            let frame = superview.convertRect_fromView(local, Some(ns_view));
            if self.last == Some(frame) && self.view.is_some() {
                return true;
            }
            if let Some(effect) = &self.view {
                effect.setFrame(frame);
            } else {
                let effect = NSVisualEffectView::initWithFrame(mtm.alloc(), frame);
                effect.setMaterial(NSVisualEffectMaterial::Sidebar);
                effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                effect.setState(NSVisualEffectState::FollowsWindowActiveState);
                superview.addSubview_positioned_relativeTo(
                    &effect,
                    NSWindowOrderingMode::Below,
                    Some(ns_view),
                );
                self.view = Some(effect);
            }
            self.last = Some(frame);
            true
        }
    }

    impl Drop for Backdrop {
        fn drop(&mut self) {
            if MainThreadMarker::new().is_some()
                && let Some(effect) = self.view.take()
            {
                effect.removeFromSuperview();
            }
        }
    }
}
