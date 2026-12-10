use crate::ResizeBorder;
use panko_geometry::Vec2;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    error::OsError,
    event_loop::ActiveEventLoop,
    window::{CursorIcon, ResizeDirection, Window},
};

const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(450);
const DOUBLE_CLICK_DISTANCE: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    Minimize,
    Maximize,
    Close,
}

#[derive(PartialEq, Eq)]
pub enum Outcome {
    Applied,
    CloseRequested,
}

/// Builds a native window. Dimensions describe its content in logical pixels.
#[must_use]
pub struct WindowBuilder {
    title: String,
    size: LogicalSize<f32>,
    minimum: Option<LogicalSize<f32>>,
    resize_border: Option<ResizeBorder>,
    transparent: bool,
    application_id: Option<(String, String)>,
}

impl WindowBuilder {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            size: LogicalSize::new(800.0, 600.0),
            minimum: None,
            resize_border: None,
            transparent: false,
            application_id: None,
        }
    }

    pub fn size(mut self, [width, height]: [u32; 2]) -> Self {
        self.size = LogicalSize::new(width as f32, height as f32);
        self
    }

    pub fn minimum_size(mut self, [width, height]: [u32; 2]) -> Self {
        self.minimum = Some(LogicalSize::new(width as f32, height as f32));
        self
    }

    pub fn borderless(mut self, resize_border: ResizeBorder) -> Self {
        self.resize_border = Some(resize_border);
        self
    }

    pub fn transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    pub fn application_id(
        mut self,
        application: impl Into<String>,
        instance: impl Into<String>,
    ) -> Self {
        self.application_id = Some((application.into(), instance.into()));
        self
    }

    pub fn build(self, event_loop: &ActiveEventLoop) -> Result<DesktopWindow, OsError> {
        #[cfg(target_os = "linux")]
        use winit::platform::wayland::ActiveEventLoopExtWayland;
        // Winit's Wayland window geometry includes the entire surface. An exterior
        // resize gutter would move the compositor's visible edge away from ours.
        #[cfg(target_os = "linux")]
        let outside_resize_border = !event_loop.is_wayland();
        #[cfg(not(target_os = "linux"))]
        let outside_resize_border = false;
        let mut attributes = Window::default_attributes()
            .with_title(self.title)
            .with_decorations(self.resize_border.is_none())
            .with_visible(false)
            .with_transparent(self.transparent)
            .with_inner_size(self.size);
        #[cfg(target_os = "macos")]
        if self.resize_border.is_some() {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attributes = attributes
                .with_decorations(true)
                .with_titlebar_transparent(true)
                .with_fullsize_content_view(true)
                .with_title_hidden(true);
        }
        if let Some(minimum) = self.minimum {
            attributes = attributes.with_min_inner_size(minimum);
        }
        #[cfg(target_os = "linux")]
        if let Some((name, instance)) = self.application_id {
            use winit::platform::wayland::WindowAttributesExtWayland;
            attributes = if event_loop.is_wayland() {
                WindowAttributesExtWayland::with_name(attributes, name, instance)
            } else {
                winit::platform::x11::WindowAttributesExtX11::with_name(attributes, name, instance)
            };
        }
        Ok(DesktopWindow {
            native: Arc::new(event_loop.create_window(attributes)?),
            size: self.size,
            minimum: self.minimum,
            resize_border: self.resize_border,
            requested_transparency: self.transparent,
            outside_resize_border,
            client_gutter: 0.0,
            last_title_press: None,
        })
    }
}

pub struct DesktopWindow {
    native: Arc<Window>,
    size: LogicalSize<f32>,
    minimum: Option<LogicalSize<f32>>,
    resize_border: Option<ResizeBorder>,
    requested_transparency: bool,
    outside_resize_border: bool,
    client_gutter: f32,
    last_title_press: Option<(Instant, Vec2)>,
}

impl DesktopWindow {
    pub fn native(&self) -> &Window {
        &self.native
    }

    pub fn surface_handle(&self) -> Arc<Window> {
        self.native.clone()
    }

    /// Complete window setup once the renderer knows its surface alpha mode.
    pub fn show(&mut self, transparent_surface: bool) {
        if self.requested_transparency && !transparent_surface {
            self.native.set_transparent(false);
        } else if self.requested_transparency && self.outside_resize_border {
            self.client_gutter = self.resize_border.map_or(0.0, ResizeBorder::width);
            let margin = self.client_gutter * 2.0;
            let outer = |size: LogicalSize<f32>| {
                LogicalSize::new(size.width + margin, size.height + margin)
            };
            self.native.set_min_inner_size(self.minimum.map(outer));
            let _ = self.native.request_inner_size(outer(self.size));
        }
        self.native.set_visible(true);
    }

    /// Width occupied by native titlebar controls over the content, in logical units.
    pub fn native_caption_inset(&self) -> Option<f32> {
        #[cfg(target_os = "macos")]
        {
            self.resize_border?;
            Some(if self.native.fullscreen().is_some() {
                0.0
            } else {
                macos_caption_inset(&self.native).unwrap_or_default()
            })
        }
        #[cfg(not(target_os = "macos"))]
        None
    }

    pub fn inset(&self) -> f32 {
        if self.native.is_maximized() || self.native.fullscreen().is_some() {
            0.0
        } else {
            self.client_gutter
        }
    }

    pub fn content_size(&self, surface_size: Vec2) -> Vec2 {
        (surface_size - Vec2::splat(2.0 * self.inset())).max(Vec2::ZERO)
    }

    pub fn content_position(&self, point: PhysicalPosition<f64>) -> Vec2 {
        let point = point.to_logical::<f32>(self.native.scale_factor());
        Vec2::new(point.x, point.y) - Vec2::splat(self.inset())
    }

    pub fn apply(&self, command: Command) -> Outcome {
        match command {
            Command::Minimize => self.native.set_minimized(true),
            Command::Maximize => self.native.set_maximized(!self.native.is_maximized()),
            Command::Close => return Outcome::CloseRequested,
        }
        Outcome::Applied
    }

    fn resize_direction(&self, point: Vec2) -> Option<ResizeDirection> {
        if cfg!(target_os = "macos")
            || self.native.is_maximized()
            || self.native.fullscreen().is_some()
        {
            return None;
        }
        let size = self
            .native
            .inner_size()
            .to_logical::<f32>(self.native.scale_factor());
        let content = self.content_size(Vec2::new(size.width, size.height));
        self.resize_border?.direction(point, content, self.inset())
    }

    pub fn resize_from_edge(&self, point: Vec2) -> bool {
        self.resize_direction(point)
            .is_some_and(|direction| self.native.drag_resize_window(direction).is_ok())
    }

    pub fn resize_cursor(&self, point: Vec2) -> Option<CursorIcon> {
        use ResizeDirection::*;
        Some(match self.resize_direction(point)? {
            North | South => CursorIcon::NsResize,
            West | East => CursorIcon::EwResize,
            NorthWest | SouthEast => CursorIcon::NwseResize,
            NorthEast | SouthWest => CursorIcon::NeswResize,
        })
    }

    pub fn start_title_drag(&mut self, point: Vec2, native: bool) {
        let now = Instant::now();
        let double_click = self.last_title_press.take().is_some_and(|(last, origin)| {
            now.duration_since(last) <= DOUBLE_CLICK_TIME
                && origin.distance(point) <= DOUBLE_CLICK_DISTANCE
        });
        if double_click {
            self.apply(Command::Maximize);
        } else {
            self.last_title_press = Some((now, point));
            self.drag(native);
        }
    }

    pub fn drag(&self, native: bool) {
        if native {
            let _ = self.native.drag_window();
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_caption_inset(window: &Window) -> Option<f32> {
    use objc2_app_kit::{NSView, NSWindowButton};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // Winit lends the AppKit content view for the lifetime of the native window.
    // Nori calls this from the window event thread.
    let view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
    let window = view.window()?;
    let right = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ]
    .into_iter()
    .filter_map(|kind| window.standardWindowButton(kind))
    .filter(|button| !button.isHidden())
    .map(|button| {
        let frame = view.convertRect_fromView(button.bounds(), Some(&button));
        (frame.origin.x + frame.size.width) as f32
    })
    .fold(0.0, f32::max);
    Some(right)
}
