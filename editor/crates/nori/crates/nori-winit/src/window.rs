use crate::ResizeBorder;
use nori_input::pointer::ClickSequence;
use panko_geometry::Vec2;
use std::{cell::Cell, sync::Arc, time::Duration};
use winit::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition},
    error::OsError,
    event::{TouchPhase, WindowEvent},
    event_loop::ActiveEventLoop,
    window::{CursorGrabMode, CursorIcon, ImePurpose, ResizeDirection, Window},
};

#[derive(Clone, Copy)]
pub struct Titlebar {
    pub double_click: Duration,
    pub drag_threshold: f32,
    pub action: TitleAction,
    pub middle: TitleAction,
    pub right: TitleAction,
}
impl Titlebar {
    pub fn click_count(self, clicks: &mut ClickSequence, point: Vec2, limit: u8) -> u8 {
        clicks.press(point, self.double_click, self.drag_threshold, limit)
    }
}
impl Default for Titlebar {
    fn default() -> Self {
        Self {
            double_click: Duration::from_millis(400),
            drag_threshold: 8.,
            action: TitleAction::Maximize,
            middle: TitleAction::None,
            right: TitleAction::Menu,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleAction {
    Maximize,
    Minimize,
    Menu,
    Lower,
    None,
}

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
    #[cfg(target_arch = "wasm32")]
    canvas: Option<web_sys::HtmlCanvasElement>,
    title: String,
    size: LogicalSize<f32>,
    minimum: Option<LogicalSize<f32>>,
    position: Option<LogicalPosition<i32>>,
    close_only: bool,
    resize_border: Option<ResizeBorder>,
    transparent: bool,
    application_id: Option<(String, String)>,
    #[cfg(windows)]
    parent: Option<Arc<Window>>,
}

impl WindowBuilder {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            #[cfg(target_arch = "wasm32")]
            canvas: None,
            title: title.into(),
            size: LogicalSize::new(800.0, 600.0),
            minimum: None,
            position: None,
            close_only: false,
            resize_border: None,
            transparent: false,
            application_id: None,
            #[cfg(windows)]
            parent: None,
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

    pub fn position(mut self, [x, y]: [i32; 2]) -> Self {
        self.position = Some(LogicalPosition::new(x, y));
        self
    }

    pub fn close_only(mut self, close_only: bool) -> Self {
        self.close_only = close_only;
        self
    }

    pub fn client_decorations(mut self, resize_border: ResizeBorder) -> Self {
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

    /// A nonmodal, independently movable toplevel owned by another window.
    #[cfg(windows)]
    pub fn owned_by(mut self, owner: &WindowHost) -> Self {
        self.parent = Some(owner.surface_handle());
        self
    }

    #[cfg(target_arch = "wasm32")]
    pub fn canvas(mut self, canvas: web_sys::HtmlCanvasElement) -> Self {
        self.canvas = Some(canvas);
        self
    }

    pub fn build(self, event_loop: &ActiveEventLoop) -> Result<WindowHost, OsError> {
        #[cfg(target_os = "linux")]
        use winit::platform::wayland::ActiveEventLoopExtWayland;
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
        if let Some(position) = self.position {
            attributes = attributes.with_position(position);
        }
        if self.close_only {
            attributes = attributes.with_enabled_buttons(winit::window::WindowButtons::CLOSE);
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
        #[cfg(windows)]
        {
            use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
            if let Ok(icon) = winit::window::Icon::from_resource(1, None) {
                attributes = attributes
                    .with_window_icon(Some(icon.clone()))
                    .with_taskbar_icon(Some(icon));
            }
            if let Some(parent) = &self.parent {
                use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let RawWindowHandle::Win32(handle) =
                    parent.window_handle().expect("live owner").as_raw()
                {
                    attributes = attributes.with_owner_window(handle.hwnd.get());
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowAttributesExtWebSys;
            attributes = attributes
                .with_canvas(self.canvas)
                .with_prevent_default(true);
        }
        let native = Arc::new(event_loop.create_window(attributes)?);
        #[cfg(target_os = "macos")]
        configure_macos_window(&native, self.resize_border.is_some(), self.close_only);
        #[cfg(target_os = "linux")]
        let compositor = if self.resize_border.is_some() && self.transparent {
            crate::x11::Compositor::detect(&native)
        } else {
            None
        };
        Ok(WindowHost {
            native,
            native_drag: Cell::new(false),
            #[cfg(target_os = "linux")]
            size: self.size,
            #[cfg(target_os = "linux")]
            minimum: self.minimum,
            resize_border: self.resize_border,
            requested_transparency: self.transparent,
            #[cfg(target_os = "linux")]
            compositor,
            client_gutter: 0.0,
            safe_insets: Cell::new([0.0; 4]),
            caption_insets: Cell::new([0.0; 3]),
            last_title_press: Cell::default(),
            pending_move: Cell::new(None),
            ime_purpose: Cell::new(None),
            ime_rect: Cell::new(None),
            #[cfg(target_os = "macos")]
            caption_inset: Cell::new(None),
            #[cfg(target_os = "macos")]
            close_before_sheet: Cell::new(None),
            #[cfg(target_os = "macos")]
            drag_event: std::cell::RefCell::new(None),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DragSource {
    Mouse,
    Touch(u64),
}

pub struct WindowHost {
    native: Arc<Window>,
    #[cfg(target_os = "linux")]
    size: LogicalSize<f32>,
    #[cfg(target_os = "linux")]
    minimum: Option<LogicalSize<f32>>,
    resize_border: Option<ResizeBorder>,
    requested_transparency: bool,
    #[cfg(target_os = "linux")]
    pub(crate) compositor: Option<crate::x11::Compositor>,
    native_drag: Cell<bool>,
    client_gutter: f32,
    safe_insets: Cell<[f32; 4]>,
    caption_insets: Cell<[f32; 3]>,
    last_title_press: Cell<ClickSequence>,
    pending_move: Cell<Option<(Vec2, f32, DragSource)>>,
    ime_purpose: Cell<Option<ImePurpose>>,
    ime_rect: Cell<Option<(Vec2, Vec2)>>,
    #[cfg(target_os = "macos")]
    caption_inset: Cell<Option<f32>>,
    #[cfg(target_os = "macos")]
    close_before_sheet: Cell<Option<bool>>,
    #[cfg(target_os = "macos")]
    drag_event: std::cell::RefCell<Option<objc2::rc::Retained<objc2_app_kit::NSEvent>>>,
}

/// A relative drag owns the native grab. Dropping it also handles cancellation
/// and destruction of the active component.
pub struct PointerLock {
    window: Arc<Window>,
    restore: LogicalPosition<f32>,
    confined: Option<ConfinedMotion>,
    origin: Vec2,
}

// An X11 grab can report each raw XI2 event twice, and absolute
// devices report coordinates as raw values. Use the grabbed window's
// accelerated coordinates and recenter only near the edge.
struct ConfinedMotion {
    previous: Vec2,
    min: Vec2,
    max: Vec2,
    warp: Option<Vec2>,
}

impl PointerLock {
    pub fn uses_raw_motion(&self) -> bool {
        self.confined.is_none()
    }

    pub fn cursor_moved(&mut self, position: PhysicalPosition<f64>) -> Option<Vec2> {
        let motion = self.confined.as_mut()?;
        let point = Vec2::new(position.x as f32, position.y as f32);
        let previous = std::mem::replace(&mut motion.previous, point);
        if motion.warp == Some(point) {
            motion.warp = None;
            return None;
        }
        if motion.warp.is_none() && (point - motion.min).min(motion.max - point).min_element() <= 2.
        {
            let center = ((motion.min + motion.max) * 0.5).round();
            if self
                .window
                .set_cursor_position(PhysicalPosition::new(center.x, center.y))
                .is_ok()
            {
                motion.warp = Some(center);
            }
        }
        Some((point - previous) / self.window.scale_factor() as f32)
    }

    pub fn restore_at(&mut self, point: Vec2) {
        let point = point + self.origin;
        self.restore = LogicalPosition::new(point.x, point.y);
    }
}

impl Drop for PointerLock {
    fn drop(&mut self) {
        // Wayland accepts the position hint only while locked.
        let _ = self.window.set_cursor_position(self.restore);
        let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        self.window.set_cursor_visible(true);
    }
}

impl WindowHost {
    pub fn lock_pointer(&self, point: Vec2) -> Option<PointerLock> {
        let origin = self.content_origin();
        let confined = if self.native.set_cursor_grab(CursorGrabMode::Locked).is_ok() {
            None
        } else {
            let mut min = Vec2::ZERO;
            let size = self.native.inner_size();
            let mut max = Vec2::new(size.width as f32, size.height as f32);
            if let Some(monitor) = self.native.current_monitor()
                && let Ok(origin) = self.native.inner_position()
            {
                let start = monitor.position();
                let extent = monitor.size();
                let offset = Vec2::new((start.x - origin.x) as f32, (start.y - origin.y) as f32);
                min = min.max(offset);
                max = max.min(offset + Vec2::new(extent.width as f32, extent.height as f32));
            }
            self.native.set_cursor_grab(CursorGrabMode::Confined).ok()?;
            Some(ConfinedMotion {
                previous: (point + origin) * self.native.scale_factor() as f32,
                min,
                max,
                warp: None,
            })
        };
        self.native.set_cursor_visible(false);
        let restore = point + origin;
        Some(PointerLock {
            confined,
            window: self.native.clone(),
            origin,
            restore: LogicalPosition::new(restore.x, restore.y),
        })
    }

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
        }
        #[cfg(target_os = "linux")]
        if transparent_surface && self.has_exterior_frame() {
            self.client_gutter = self.resize_border.map_or(0.0, ResizeBorder::width);
            let margin = self.client_gutter * 2.0;
            let outer = |size: LogicalSize<f32>| {
                LogicalSize::new(size.width + margin, size.height + margin)
            };
            self.native.set_min_inner_size(self.minimum.map(outer));
            let _ = self.native.request_inner_size(outer(self.size));
        }
        #[cfg(target_os = "linux")]
        if transparent_surface && let Some(border) = self.resize_border {
            use winit::platform::wayland::WindowExtWayland;
            // Adwaita's outer shadow has 5px spread and 14px CSS blur radius.
            self.native
                .set_client_shadow(5 + 3 * 7, border.width().ceil() as u32);
        }
        self.sync_geometry();
        self.native.set_visible(true);
        #[cfg(target_os = "macos")]
        self.caption_inset.set(None);
    }

    /// AppKit disables only the parent close button during an attached sheet.
    /// Preserve its prior state without modifying the window's style mask.
    #[cfg(target_os = "macos")]
    pub fn set_sheet_visible(&self, visible: bool) {
        let previous = self.close_before_sheet.get();
        if previous.is_some() == visible {
            return;
        }
        let Some(close) = macos_view(&self.native)
            .and_then(|view| view.window())
            .and_then(|window| {
                window.standardWindowButton(objc2_app_kit::NSWindowButton::CloseButton)
            })
        else {
            return;
        };
        self.close_before_sheet
            .set(visible.then(|| close.isEnabled()));
        close.setEnabled(previous.unwrap_or(false));
    }

    /// Leading and trailing widths occupied by native titlebar controls over the content, in logical units.
    pub fn native_caption_insets(&self) -> Option<(f32, f32)> {
        #[cfg(target_os = "macos")]
        {
            self.resize_border?;
            if let Some(inset) = self.caption_inset.get() {
                return Some((inset, 0.0));
            }
            if self.native.fullscreen().is_some() {
                self.caption_inset.set(Some(0.0));
                return Some((0.0, 0.0));
            }
            let inset = macos_caption_inset(&self.native);
            if let Some(inset) = inset {
                self.caption_inset.set(Some(inset));
            }
            Some((inset.unwrap_or_default(), 0.0))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let [leading, trailing, height] = self.caption_insets();
            (height > 0.0 || leading > 0.0 || trailing > 0.0).then_some((leading, trailing))
        }
    }

    #[cfg(target_os = "linux")]
    fn has_exterior_frame(&self) -> bool {
        self.compositor
            .as_ref()
            .is_some_and(crate::x11::Compositor::supports_extents)
    }

    fn sync_geometry(&self) {
        #[cfg(target_os = "linux")]
        if let Some(compositor) = &self.compositor {
            compositor.sync((f64::from(self.inset()) * self.native.scale_factor()).round() as u32);
        }
        #[cfg(target_os = "macos")]
        self.caption_inset.set(None);
    }

    /// A compositor can temporarily take keyboard focus for an interactive
    /// move or resize. Keep the active chrome while it owns the pointer.
    pub fn active(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowExtWayland;
            if let Some(active) = self.native.xdg_active() {
                return active;
            }
        }
        self.native_drag.get() || self.native.has_focus()
    }

    /// On Wayland every content-type update commits a text-input transaction.
    /// Keep the active purpose per window, independent of paint and caret blink.
    pub fn set_ime(&self, purpose: Option<ImePurpose>) {
        let previous = self.ime_purpose.replace(purpose);
        if previous == purpose {
            return;
        }
        self.ime_rect.set(None);
        if let Some(purpose) = purpose {
            self.native.set_ime_purpose(purpose);
        }
        if previous.is_some() != purpose.is_some() {
            self.native.set_ime_allowed(purpose.is_some());
        }
    }

    pub fn ime_cursor(&self, origin: Vec2, size: Vec2) {
        let rect = Some((origin, size));
        if self.ime_rect.replace(rect) != rect {
            self.native.set_ime_cursor_area(
                LogicalPosition::new(origin.x, origin.y),
                LogicalSize::new(size.x, size.y),
            );
        }
    }

    fn move_if_dragged(&self, source: DragSource, position: PhysicalPosition<f64>) {
        if let Some((origin, threshold, owner)) = self.pending_move.get()
            && owner == source
            && (self.content_position(position) - origin)
                .abs()
                .max_element()
                > threshold
        {
            self.pending_move.set(None);
            self.last_title_press.take();
            self.start_drag(source, None);
        }
    }

    pub fn process_event(&self, event: &WindowEvent) {
        match event {
            WindowEvent::MouseInput { .. } => {
                self.pending_move.set(None);
                self.clear_drag_event();
            }
            WindowEvent::Focused(false) | WindowEvent::Occluded(true) => {
                self.pending_move.set(None);
                self.last_title_press.take();
                self.clear_drag_event();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.move_if_dragged(DragSource::Mouse, *position)
            }
            WindowEvent::Touch(touch) => {
                let source = DragSource::Touch(touch.id);
                match touch.phase {
                    TouchPhase::Moved => self.move_if_dragged(source, touch.location),
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if self
                            .pending_move
                            .get()
                            .is_some_and(|(_, _, owner)| owner == source)
                        {
                            self.pending_move.set(None);
                        }
                        self.native_drag.set(false);
                    }
                    TouchPhase::Started => {}
                }
            }
            WindowEvent::Ime(winit::event::Ime::Enabled)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Focused(true) => self.ime_rect.set(None),
            _ => {}
        }
        match event {
            WindowEvent::Focused(true)
            | WindowEvent::MouseInput { .. }
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::KeyboardInput { .. }
            | WindowEvent::Occluded(true) => self.native_drag.set(false),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.sync_geometry()
            }
            _ => {}
        }
    }

    pub fn uses_client_shadow(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowExtWayland;
            self.has_exterior_frame() || self.native.client_shadow().is_some()
        }
        #[cfg(not(target_os = "linux"))]
        false
    }

    pub fn fills_surface(&self) -> bool {
        cfg!(target_arch = "wasm32")
            || self.native.is_maximized()
            || self.native.fullscreen().is_some()
    }

    pub fn inset(&self) -> f32 {
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowExtWayland;
            if let Some(inset) = self.native.client_shadow() {
                return inset as f32;
            }
        }
        if self.fills_surface() {
            0.0
        } else {
            self.client_gutter
        }
    }

    pub fn set_safe_insets(&self, physical: [f32; 4]) -> bool {
        let clamped = physical.map(|v| v.max(0.0));
        self.safe_insets.replace(clamped) != clamped
    }

    pub fn safe_insets(&self) -> [f32; 4] {
        let scale = self.native.scale_factor() as f32;
        self.safe_insets.get().map(|v| v / scale)
    }

    pub fn set_caption_insets(&self, physical: [f32; 3]) -> bool {
        let clamped = physical.map(|v| v.max(0.0));
        self.caption_insets.replace(clamped) != clamped
    }

    pub fn caption_insets(&self) -> [f32; 3] {
        let scale = self.native.scale_factor() as f32;
        self.caption_insets.get().map(|v| v / scale)
    }

    pub fn content_origin(&self) -> Vec2 {
        let inset = self.inset();
        let [left, top, ..] = self.safe_insets();
        Vec2::new(inset + left, inset + top)
    }

    pub fn content_size(&self, surface_size: Vec2) -> Vec2 {
        let inset = 2.0 * self.inset();
        let [left, top, right, bottom] = self.safe_insets();
        (surface_size - Vec2::new(inset + left + right, inset + top + bottom)).max(Vec2::ZERO)
    }

    pub fn touch_change(&self, touch: winit::event::Touch) -> nori_input::TouchChange {
        let phase = crate::touch_phase(touch.phase);
        #[cfg(target_os = "android")]
        nori_input::scroll::sample(
            touch.id,
            phase,
            touch.event_time_nanos,
            touch.location.y as f32,
        );
        nori_input::TouchChange {
            id: touch.id,
            point: self.content_position(touch.location),
            phase,
        }
    }

    pub fn content_position(&self, point: PhysicalPosition<f64>) -> Vec2 {
        let point = point.to_logical::<f32>(self.native.scale_factor());
        Vec2::new(point.x, point.y) - self.content_origin()
    }

    pub fn apply(&self, command: Command) -> Outcome {
        match command {
            Command::Minimize => self.native.set_minimized(true),
            Command::Maximize if self.native.fullscreen().is_some() => {
                self.native.set_fullscreen(None);
                #[cfg(target_os = "macos")]
                self.caption_inset.set(None);
            }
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
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowExtWayland;
            if self.requested_transparency && self.native.client_shadow() == Some(0) {
                return None;
            }
        }
        let size = self
            .native
            .inner_size()
            .to_logical::<f32>(self.native.scale_factor());
        let content = self.content_size(Vec2::new(size.width, size.height));
        self.resize_border?.direction(point, content, self.inset())
    }

    fn start_drag(&self, source: DragSource, edge: Option<ResizeDirection>) -> bool {
        let started = match source {
            DragSource::Mouse => match edge {
                Some(direction) => self.native.drag_resize_window(direction).is_ok(),
                None => {
                    #[cfg(target_os = "macos")]
                    {
                        if let Some(event) = self.drag_event.borrow_mut().take() {
                            macos_drag_window(&self.native, &event)
                        } else {
                            self.native.drag_window().is_ok()
                        }
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        self.native.drag_window().is_ok()
                    }
                }
            },
            #[cfg(target_os = "linux")]
            DragSource::Touch(id) => {
                use winit::platform::wayland::WindowExtWayland;
                self.native.touch_drag(id, edge)
            }
            #[cfg(not(target_os = "linux"))]
            DragSource::Touch(_) => false,
        };
        self.native_drag.set(started);
        started
    }

    pub fn resize_from_edge(&self, point: Vec2, source: DragSource) -> bool {
        self.resize_direction(point)
            .is_some_and(|direction| self.start_drag(source, Some(direction)))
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

    /// Starting the compositor grab on the first press swallows the release
    /// on several window managers. Let clicks resolve before starting a move.
    pub fn title_press(&self, point: Vec2, source: Option<DragSource>, config: Titlebar) {
        let mut clicks = self.last_title_press.take();
        if config.click_count(&mut clicks, point, 2) == 2 {
            self.pending_move.set(None);
            self.title_action(point, config.action);
        } else {
            self.last_title_press.set(clicks);
            self.arm_move(point, source, config);
        }
    }

    pub fn title_action(&self, point: Vec2, action: TitleAction) {
        self.last_title_press.take();
        match action {
            TitleAction::Maximize => {
                self.apply(Command::Maximize);
            }
            TitleAction::Minimize => {
                self.apply(Command::Minimize);
            }
            TitleAction::Menu => {
                let point = point + self.content_origin();
                self.native
                    .show_window_menu(winit::dpi::LogicalPosition::new(point.x, point.y))
            }
            TitleAction::Lower => {
                #[cfg(target_os = "linux")]
                crate::x11::lower(&self.native);
            }
            TitleAction::None => {}
        }
    }

    fn clear_drag_event(&self) {
        #[cfg(target_os = "macos")]
        {
            *self.drag_event.borrow_mut() = None;
        }
    }

    fn arm_move(&self, point: Vec2, source: Option<DragSource>, config: Titlebar) {
        self.pending_move
            .set(source.map(|source| (point, config.drag_threshold, source)));
        #[cfg(target_os = "macos")]
        {
            *self.drag_event.borrow_mut() = if matches!(source, Some(DragSource::Mouse)) {
                macos_current_mouse_down()
            } else {
                None
            };
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_view(window: &Window) -> Option<&objc2_app_kit::NSView> {
    use objc2_app_kit::NSView;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // Winit lends the AppKit content view for the lifetime of the native window.
    // Nori calls this from the window event thread.
    Some(unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() })
}

#[cfg(target_os = "macos")]
fn macos_current_mouse_down() -> Option<objc2::rc::Retained<objc2_app_kit::NSEvent>> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEventType};

    let mtm = MainThreadMarker::new()?;
    let event = NSApplication::sharedApplication(mtm).currentEvent()?;
    (event.r#type() == NSEventType::LeftMouseDown).then_some(event)
}

#[cfg(target_os = "macos")]
fn macos_drag_window(window: &Window, event: &objc2_app_kit::NSEvent) -> bool {
    let Some(ns_window) = macos_view(window).and_then(|view| view.window()) else {
        return false;
    };
    ns_window.performWindowDragWithEvent(event);
    true
}

#[cfg(target_os = "macos")]
fn configure_macos_window(window: &Window, custom_titlebar: bool, close_only: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSToolbar, NSViewLayerContentsPlacement, NSWindowButton, NSWindowToolbarStyle,
    };

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(view) = macos_view(window) else {
        return;
    };
    // Prevent CoreAnimation from stretching the previous Metal drawable during live resize.
    view.setLayerContentsPlacement(NSViewLayerContentsPlacement::TopLeft);
    let Some(ns_window) = view.window() else {
        return;
    };
    if close_only {
        for kind in [
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = ns_window.standardWindowButton(kind) {
                button.setHidden(true);
            }
        }
    }
    if !custom_titlebar {
        return;
    }
    let toolbar = NSToolbar::init(mtm.alloc());
    ns_window.setToolbar(Some(&toolbar));
    ns_window.setToolbarStyle(NSWindowToolbarStyle::Unified);
}

#[cfg(target_os = "macos")]
fn macos_caption_inset(window: &Window) -> Option<f32> {
    use objc2_app_kit::NSWindowButton;

    let view = macos_view(window)?;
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

#[cfg(target_os = "macos")]
use nori_input::scroll::ScrollInput;

/// Inspects the AppKit event currently being dispatched to distinguish direct
/// trackpad touch, post-release momentum, and non-phased mouse wheels.
/// Returns `None` when winit drains a queued scroll event after AppKit's
/// `currentEvent` is no longer that scroll wheel event.
#[cfg(target_os = "macos")]
pub fn macos_scroll_phase() -> Option<ScrollInput> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEventPhase, NSEventType};

    let mtm = MainThreadMarker::new()?;
    let event = NSApplication::sharedApplication(mtm).currentEvent()?;
    if event.r#type() != NSEventType::ScrollWheel {
        return None;
    }
    if event.momentumPhase() != NSEventPhase::None {
        Some(ScrollInput::Momentum)
    } else if event.phase() != NSEventPhase::None {
        Some(ScrollInput::Gesture)
    } else {
        Some(ScrollInput::Wheel)
    }
}
