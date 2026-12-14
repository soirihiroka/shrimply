//! Popup coordinates stay relative to the parent's content, including when
//! the compositor permits a popup surface outside the toplevel.
use crate::WindowHost;
use panko_geometry::{Rect, Vec2};
use std::sync::Arc;
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::ActiveEventLoop,
    window::Window,
};

#[derive(Clone)]
pub struct PopupSpace {
    pub available: Rect,
    pub scale: f32,
    origin: Vec2,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    parent: Option<Arc<Window>>,
    pub composited: bool,
}

pub use crate::menu_bar::NativeMenuItem;

impl WindowHost {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub fn popup_space(&self) -> Option<PopupSpace> {
        let native = self.native();
        let scale = native.scale_factor() as f32;
        let monitor = native.current_monitor()?;
        let dimensions = monitor.size();
        let extent = Vec2::new(dimensions.width as f32, dimensions.height as f32) / scale;
        #[cfg(target_os = "linux")]
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match native.window_handle().ok()?.as_raw() {
                RawWindowHandle::Wayland(_) => {
                    // Global origins are private. Constrain the width but leave
                    // vertical flipping and sliding to the xdg positioner.
                    return Some(PopupSpace {
                        available: Rect::from_min_size(
                            Vec2::ZERO,
                            Vec2::new(extent.x, extent.y * 2.),
                        ),
                        scale,
                        origin: Vec2::ZERO,
                        composited: true,
                        parent: Some(self.surface_handle()),
                    });
                }
                RawWindowHandle::Xlib(_) => {}
                _ => return None,
            }
        }
        let position = native.inner_position().ok()?;
        let origin =
            Vec2::new(position.x as f32, position.y as f32) + Vec2::splat(self.inset() * scale);
        let pos = monitor.position();
        #[cfg(target_os = "linux")]
        let (parent, composited) = (None, self.compositor.is_some());
        #[cfg(target_os = "macos")]
        let (parent, composited) = (Some(self.surface_handle()), true);
        Some(PopupSpace {
            scale,
            origin,
            parent,
            composited,
            available: Rect::from_min_size(
                (Vec2::new(pos.x as f32, pos.y as f32) - origin) / scale,
                extent,
            ),
        })
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn popup_space(&self) -> Option<PopupSpace> {
        None
    }

    /// Show a native macOS `NSMenu` context menu anchored at `point` (logical content coordinates).
    /// Returns the chosen `NativeMenuItem::Action::id`, or `None` if dismissed.
    #[cfg(target_os = "macos")]
    pub fn show_context_menu(&self, point: Vec2, items: &[NativeMenuItem]) -> Option<usize> {
        crate::menu_bar::macos::show_context_menu(
            self.native(),
            point + self.content_origin(),
            items,
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: PhysicalPosition<i32>,
    pub size: PhysicalSize<u32>,
    pub offset: Vec2,
}

#[derive(Clone, Copy, PartialEq)]
pub struct PopupLayout {
    pub panel: Rect,
    pub anchor: Rect,
    pub arrow: Option<Rect>,
    /// Keep a search field stationary as its filtered list shrinks.
    pub fixed_top: bool,
    pub radius: f32,
    pub margin: i32,
}

impl PopupSpace {
    fn place(&self, panel: Rect, margin: i32) -> Placement {
        let rect = if self.composited {
            panel.outset(Vec2::splat(margin as f32))
        } else {
            panel
        };
        let offset = (rect.min * self.scale).floor();
        let size = (rect.max * self.scale).ceil() - offset;
        let pos = self.origin + offset;
        Placement {
            position: PhysicalPosition::new(pos.x.round() as i32, pos.y.round() as i32),
            size: PhysicalSize::new(size.x as u32, size.y as u32),
            offset,
        }
    }

    pub fn create(
        &self,
        event_loop: &ActiveEventLoop,
        layout: PopupLayout,
    ) -> Result<Arc<PopupWindow>, String> {
        let PopupLayout {
            panel,
            arrow,
            margin,
            ..
        } = layout;
        #[cfg(target_os = "linux")]
        if let Some(parent) = &self.parent {
            let (popup, actual) =
                crate::wayland::Popup::create(parent.clone(), panel, layout.anchor, margin)?;
            let mut placement = self.place(actual, margin);
            placement.offset = (actual.min - Vec2::splat(margin as f32)) * self.scale;
            return Ok(Arc::new(PopupWindow {
                kind: Kind::Wayland(Box::new(popup)),
                placement,
                panel: actual,
            }));
        }
        let outer = if !self.composited
            && let Some(tip) = arrow
        {
            Rect::from_min_max(panel.min.min(tip.min), panel.max.max(tip.max))
        } else {
            panel
        };
        let placement = self.place(outer, margin);
        let attributes = Window::default_attributes()
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(self.composited)
            .with_active(false)
            .with_visible(false)
            .with_position(placement.position)
            .with_inner_size(placement.size);
        #[cfg(target_os = "linux")]
        let attributes = {
            use winit::platform::x11::{WindowAttributesExtX11, WindowType};
            attributes
                .with_override_redirect(true)
                .with_x11_window_type(vec![WindowType::PopupMenu])
        };
        #[cfg(target_os = "macos")]
        let attributes = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attributes
                .with_has_shadow(false)
                .with_window_level(winit::window::WindowLevel::AlwaysOnTop)
        };
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?;
        #[cfg(target_os = "macos")]
        macos_popup::configure(&window);
        Ok(Arc::new(PopupWindow {
            kind: Kind::Window(
                Box::new(window),
                #[cfg(target_os = "linux")]
                Box::new(x11rb::connect(None).map_err(|e| e.to_string())?.0),
                #[cfg(target_os = "macos")]
                self.parent.clone(),
            ),
            placement,
            panel,
        }))
    }
}

use winit::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
enum Kind {
    Window(
        Box<Window>,
        #[cfg(target_os = "linux")] Box<x11rb::rust_connection::RustConnection>,
        #[cfg(target_os = "macos")] Option<Arc<Window>>,
    ),
    #[cfg(target_os = "linux")]
    Wayland(Box<crate::wayland::Popup>),
}
pub struct PopupWindow {
    kind: Kind,
    pub placement: Placement,
    pub panel: Rect,
}
impl PopupWindow {
    /// Update the interactive area in place while pages slide inside a stable surface.
    #[cfg(target_os = "linux")]
    pub fn shape(
        &self,
        space: &PopupSpace,
        layout: PopupLayout,
        shrink: f32,
        initial: bool,
    ) -> Result<(), String> {
        let mut panel = self.panel;
        if layout.fixed_top || panel.center().y >= layout.anchor.center().y {
            panel.max.y -= shrink;
        } else {
            panel.min.y += shrink;
        }
        match &self.kind {
            Kind::Wayland(popup) => {
                popup.input_region(panel, self.panel, layout.margin);
                Ok(())
            }
            Kind::Window(window, connection) => {
                let local = |r: Rect| {
                    Rect::from_min_max(
                        r.min * space.scale - self.placement.offset,
                        r.max * space.scale - self.placement.offset,
                    )
                };
                crate::x11::shape_popup(
                    connection,
                    window,
                    local(panel),
                    layout.arrow.map(local),
                    layout.radius * space.scale,
                    space.composited,
                    initial,
                )
            }
        }
    }

    /// Show the popup window without stealing key focus from its parent on macOS.
    pub fn show(&self) {
        #[cfg(target_os = "macos")]
        {
            let Kind::Window(window, parent) = &self.kind;
            if let Some(parent) = parent {
                macos_popup::attach_above(parent, window);
            } else {
                macos_popup::order_front(window);
            }
        }
        #[cfg(not(target_os = "macos"))]
        if let Some(window) = self.native() {
            window.set_visible(true);
        }
    }

    pub fn has_focus(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            let Kind::Window(window, ..) = &self.kind;
            let scale = window.scale_factor() as f32;
            let origin = self.panel.min - self.placement.offset / scale;
            let local_panel = Rect::from_min_size(origin, self.panel.size());
            window.has_focus() || macos_popup::pointer_inside_active(window, local_panel)
        }
        #[cfg(not(target_os = "macos"))]
        self.native().is_some_and(Window::has_focus)
    }

    pub fn native(&self) -> Option<&Window> {
        match &self.kind {
            Kind::Window(w, ..) => Some(w),
            #[cfg(target_os = "linux")]
            Kind::Wayland(_) => None,
        }
    }
    pub fn closed(&self) -> bool {
        match &self.kind {
            Kind::Window(..) => false,
            #[cfg(target_os = "linux")]
            Kind::Wayland(w) => w.closed(),
        }
    }
}
impl HasWindowHandle for PopupWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        match &self.kind {
            Kind::Window(w, ..) => w.window_handle(),
            #[cfg(target_os = "linux")]
            Kind::Wayland(w) => w.window_handle(),
        }
    }
}
impl HasDisplayHandle for PopupWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        match &self.kind {
            Kind::Window(w, ..) => w.display_handle(),
            #[cfg(target_os = "linux")]
            Kind::Wayland(w) => w.parent.display_handle(),
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for PopupWindow {
    fn drop(&mut self) {
        if let Some(window) = self.native() {
            macos_popup::detach(window);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_popup {
    use objc2_app_kit::{NSPopUpMenuWindowLevel, NSView, NSWindow, NSWindowOrderingMode};
    use winit::{
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::Window,
    };

    fn ns_window(window: &Window) -> Option<objc2::rc::Retained<NSWindow>> {
        let _mtm = objc2::MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
        view.window()
    }

    pub(super) fn configure(popup: &Window) {
        let Some(child) = ns_window(popup) else {
            return;
        };
        child.setLevel(NSPopUpMenuWindowLevel);
        child.setHidesOnDeactivate(true);
    }

    pub(super) fn attach_above(parent: &Window, popup: &Window) {
        if let (Some(parent), Some(child)) = (ns_window(parent), ns_window(popup)) {
            unsafe {
                parent.addChildWindow_ordered(&child, NSWindowOrderingMode::Above);
            }
            child.setLevel(NSPopUpMenuWindowLevel);
        }
    }

    pub(super) fn order_front(popup: &Window) {
        if let Some(child) = ns_window(popup) {
            child.setLevel(NSPopUpMenuWindowLevel);
            child.orderFront(None);
        }
    }

    pub(super) fn pointer_inside_active(popup: &Window, panel: super::Rect) -> bool {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return false;
        };
        if !objc2_app_kit::NSApplication::sharedApplication(mtm).isActive() {
            return false;
        }
        let Some(child) = ns_window(popup) else {
            return false;
        };
        let frame = child.frame();
        let pt = objc2_app_kit::NSEvent::mouseLocation();
        let left = frame.origin.x + f64::from(panel.min.x);
        let right = frame.origin.x + f64::from(panel.max.x);
        let top = frame.origin.y + frame.size.height - f64::from(panel.min.y);
        let bottom = frame.origin.y + frame.size.height - f64::from(panel.max.y);
        pt.x >= left && pt.x <= right && pt.y >= bottom && pt.y <= top
    }

    pub(super) fn detach(popup: &Window) {
        if let Some(child) = ns_window(popup)
            && let Some(parent) = child.parentWindow()
        {
            parent.removeChildWindow(&child);
        }
    }
}
