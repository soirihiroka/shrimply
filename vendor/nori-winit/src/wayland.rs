//! Native, parented xdg popups. Winit's seat continues to own all input.
use panko_geometry::Rect;
use std::sync::{Arc, Mutex};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
    protocol::{wl_compositor, wl_surface},
};
use wayland_protocols::{
    wp::viewporter::client::{wp_viewport, wp_viewporter},
    xdg::shell::client::{xdg_popup, xdg_positioner, xdg_surface, xdg_wm_base},
};
use winit::{
    platform::wayland::{PopupData, WindowExtWayland},
    raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, WaylandWindowHandle, WindowHandle,
    },
    window::Window,
};

#[derive(Default)]
struct State {
    blur: bool,
    configured: Option<(i32, i32)>,
    ready: bool,
    closed: bool,
}

delegate_noop!(State: ignore wp_viewporter::WpViewporter);
delegate_noop!(State: ignore wp_viewport::WpViewport);
delegate_noop!(State: ignore xdg_positioner::XdgPositioner);

impl Dispatch<wl_surface::WlSurface, PopupData> for State {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &PopupData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        shell: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}
impl Dispatch<xdg_popup::XdgPopup, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_popup::XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_popup::Event::Configure { x, y, .. } => state.configured = Some((x, y)),
            xdg_popup::Event::PopupDone => state.closed = true,
            _ => {}
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            state.ready = true;
        }
    }
}

pub(crate) struct Popup {
    pub parent: Arc<Window>,
    surface: wl_surface::WlSurface,
    shell: xdg_wm_base::XdgWmBase,
    xdg: xdg_surface::XdgSurface,
    popup: xdg_popup::XdgPopup,
    viewport: wp_viewport::WpViewport,
    compositor: wl_compositor::WlCompositor,
    dispatch: Mutex<(EventQueue<State>, State)>,
}

impl Popup {
    pub fn create(
        parent: Arc<Window>,
        panel: Rect,
        anchor: Rect,
        margin: i32,
    ) -> Result<(Self, Rect), String> {
        let objects = parent.xdg_surface().ok_or("Missing xdg parent")?;
        let globals = objects.globals;
        let mut queue = objects.connection.new_event_queue::<State>();
        let qh = queue.handle();
        let bind_error = |e: wayland_client::globals::BindError| e.to_string();
        let compositor = objects.compositor;
        let viewporter: wp_viewporter::WpViewporter =
            globals.bind(&qh, 1..=1, ()).map_err(bind_error)?;
        let shell: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=3, ()).map_err(bind_error)?;
        let surface = compositor.create_surface(
            &qh,
            PopupData {
                parent: objects.surface,
                offset: Mutex::default(),
            },
        );
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        viewporter.destroy();
        let xdg = shell.get_xdg_surface(&surface, &qh, ());
        let positioner = shell.create_positioner(&qh, ());
        let width = panel.width().ceil() as i32;
        let height = panel.height().ceil() as i32;
        let inset = parent.client_shadow().unwrap_or(0) as i32;
        let size = parent.inner_size().to_logical::<i32>(parent.scale_factor());
        let max_x = (size.width - 2 * inset).max(1);
        let max_y = (size.height - 2 * inset).max(1);
        let left = (anchor.left().floor() as i32).clamp(0, max_x - 1);
        let right = (anchor.right().ceil() as i32).clamp(left + 1, max_x);
        let top = (anchor.top().floor() as i32).clamp(0, max_y - 1);
        let bottom = (anchor.bottom().ceil() as i32).clamp(top + 1, max_y);
        // Reserve the arrow inside the popup geometry. An offset alone
        // is not reflected when the compositor flips the anchor.
        let overlaps = panel.top() < anchor.bottom() && panel.bottom() > anchor.top();
        let gap = (panel.top() - anchor.bottom()).round().max(0.) as i32;
        positioner.set_size(width, height + gap);
        positioner.set_anchor_rect(left, top, right - left, bottom - top);
        positioner.set_anchor(xdg_positioner::Anchor::Bottom);
        positioner.set_gravity(xdg_positioner::Gravity::Bottom);
        // An over-selection menu must preserve the signed displacement of
        // the selected row. Only slide it if it would cross an output edge.
        let dy = if overlaps {
            panel.top().round() as i32 - bottom
        } else {
            0
        };
        positioner.set_offset(panel.center().x.round() as i32 - (right + left) / 2, dy);
        use xdg_positioner::ConstraintAdjustment as Adjust;
        let mut adjust = Adjust::SlideX | Adjust::SlideY;
        if !overlaps {
            adjust |= Adjust::FlipY;
        }
        positioner.set_constraint_adjustment(adjust);
        let popup = xdg.get_popup(Some(&objects.xdg), &positioner, &qh, ());
        positioner.destroy();
        surface.commit();
        let mut state = State::default();
        let configured = queue.roundtrip(&mut state);
        let position = state.configured.filter(|_| state.ready && !state.closed);
        let host = Self {
            parent,
            surface,
            shell,
            xdg,
            popup,
            viewport,
            compositor,
            dispatch: Mutex::new((queue, state)),
        };
        configured.map_err(|e| e.to_string())?;
        let (x, y) = position.ok_or("No initial xdg popup configure")?;
        let below = y >= bottom;
        let y = if below { y + gap } else { y };
        let margin2 = margin * 2;
        host.viewport
            .set_destination(width + margin2, height + margin2);
        host.xdg.set_window_geometry(
            margin,
            if below { margin - gap } else { margin },
            width,
            height + gap,
        );
        let data = host.surface.data::<PopupData>().expect("popup surface");
        *data.offset.lock().unwrap() = ((x + inset - margin) as f64, (y + inset - margin) as f64);
        Ok((
            host,
            Rect::from_xywh(x as f32, y as f32, width as f32, height as f32),
        ))
    }
    pub fn input_region(&self, visible: Rect, panel: Rect, margin: i32) {
        let qh = self.dispatch.lock().unwrap().0.handle();
        let region = self.compositor.create_region(&qh, ());
        region.add(
            margin,
            margin + (visible.top() - panel.top()) as i32,
            visible.width() as i32,
            visible.height() as i32,
        );
        self.surface.set_input_region(Some(&region));
        region.destroy();
    }

    pub fn closed(&self) -> bool {
        let mut dispatch = self.dispatch.lock().unwrap();
        let (queue, state) = &mut *dispatch;
        queue.dispatch_pending(state).is_err() || state.closed
    }
}

impl HasWindowHandle for Popup {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = WaylandWindowHandle::new(
            std::ptr::NonNull::new(self.surface.id().as_ptr().cast())
                .ok_or(HandleError::Unavailable)?,
        );
        // The drawable and its display are owned for the lifetime of this host.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Wayland(raw)) })
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.popup.destroy();
        self.xdg.destroy();
        self.viewport.destroy();
        self.surface.destroy();
        self.shell.destroy();
    }
}

use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1 as manager, ext_background_effect_surface_v1 as effect,
};
delegate_noop!(State: ignore wayland_client::protocol::wl_region::WlRegion);
delegate_noop!(State: ignore effect::ExtBackgroundEffectSurfaceV1);
impl Dispatch<manager::ExtBackgroundEffectManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &manager::ExtBackgroundEffectManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Capabilities { flags } = event {
            state.blur = matches!(flags,wayland_client::WEnum::Value(bits) if bits.contains(manager::Capability::Blur));
        }
    }
}

pub(crate) struct Blur {
    queue: EventQueue<State>,
    state: State,
    compositor: wl_compositor::WlCompositor,
    manager: manager::ExtBackgroundEffectManagerV1,
    effect: effect::ExtBackgroundEffectSurfaceV1,
    previous: Option<Rect>,
}

impl Blur {
    pub fn connect(window: &Window) -> Option<Self> {
        let objects = window.xdg_surface()?;
        let globals = objects.globals;
        let mut queue = objects.connection.new_event_queue::<State>();
        let qh = queue.handle();
        let manager: manager::ExtBackgroundEffectManagerV1 = globals.bind(&qh, 1..=1, ()).ok()?;
        let effect = manager.get_background_effect(&objects.surface, &qh, ());
        let mut state = State::default();
        queue.roundtrip(&mut state).ok()?;
        Some(Self {
            queue,
            state,
            compositor: objects.compositor,
            manager,
            effect,
            previous: None,
        })
    }

    pub fn update(&mut self, area: Option<Rect>) -> bool {
        if self.queue.dispatch_pending(&mut self.state).is_err() {
            return false;
        }
        if area != self.previous {
            self.previous = area;
            if let Some(rect) = area {
                let region = self.compositor.create_region(&self.queue.handle(), ());
                region.add(
                    rect.left().round() as i32,
                    rect.top().round() as i32,
                    rect.width().round() as i32,
                    rect.height().round() as i32,
                );
                self.effect.set_blur_region(Some(&region));
                region.destroy();
            } else {
                self.effect.set_blur_region(None);
            }
        }
        self.state.blur && area.is_some()
    }
}
impl Drop for Blur {
    fn drop(&mut self) {
        self.effect.destroy();
        self.manager.destroy();
    }
}

use wayland_protocols_plasma::appmenu::client::{
    org_kde_kwin_appmenu::OrgKdeKwinAppmenu, org_kde_kwin_appmenu_manager::OrgKdeKwinAppmenuManager,
};

delegate_noop!(State: ignore OrgKdeKwinAppmenuManager);
delegate_noop!(State: ignore OrgKdeKwinAppmenu);

pub(crate) struct AppMenu {
    connection: wayland_client::Connection,
    _queue: EventQueue<State>,
    manager: OrgKdeKwinAppmenuManager,
    menu: OrgKdeKwinAppmenu,
}

impl AppMenu {
    pub fn supported(window: &Window) -> bool {
        use wayland_client::Proxy;
        let Some(objects) = window.xdg_surface() else {
            return false;
        };
        let name = OrgKdeKwinAppmenuManager::interface().name;
        objects
            .globals
            .contents()
            .with_list(|list| list.iter().any(|g| g.interface == name))
    }

    pub fn attach(window: &Window, service: &str, path: &str) -> Option<Self> {
        let objects = window.xdg_surface()?;
        let queue = objects.connection.new_event_queue::<State>();
        let qh = queue.handle();
        let manager: OrgKdeKwinAppmenuManager = objects.globals.bind(&qh, 1..=2, ()).ok()?;
        let menu = manager.create(&objects.surface, &qh, ());
        menu.set_address(service.to_string(), path.to_string());
        let _ = objects.connection.flush();
        Some(Self {
            connection: objects.connection,
            _queue: queue,
            manager,
            menu,
        })
    }
}

impl Drop for AppMenu {
    fn drop(&mut self) {
        self.menu.release();
        if self.manager.version() >= 2 {
            self.manager.release();
        }
        let _ = self.connection.flush();
    }
}

use wayland_client::protocol::{wl_pointer, wl_seat};
use wayland_protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1,
    zwp_pointer_gestures_v1::ZwpPointerGesturesV1,
};

#[derive(Clone, Copy, Debug)]
pub struct TrackpadEvent {
    pub phase: winit::event::TouchPhase,
    pub pan: panko_geometry::Vec2,
    pub scale: f64,
}

struct TrackpadState {
    surface_id: wayland_client::backend::ObjectId,
    gestures: ZwpPointerGesturesV1,
    pointer: Option<(wl_pointer::WlPointer, ZwpPointerGesturePinchV1)>,
    active: bool,
    last_scale: f64,
    pending: Vec<TrackpadEvent>,
}

delegate_noop!(TrackpadState: ignore ZwpPointerGesturesV1);
delegate_noop!(TrackpadState: ignore wl_pointer::WlPointer);

impl Dispatch<wl_seat::WlSeat, ()> for TrackpadState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: wayland_client::WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    let pointer = seat.get_pointer(qh, ());
                    let pinch = state.gestures.get_pinch_gesture(&pointer, qh, ());
                    state.pointer = Some((pointer, pinch));
                }
            } else if let Some((pointer, pinch)) = state.pointer.take() {
                if state.active {
                    state.active = false;
                    state.last_scale = 1.0;
                    state.pending.push(TrackpadEvent {
                        phase: winit::event::TouchPhase::Cancelled,
                        pan: panko_geometry::Vec2::ZERO,
                        scale: 1.0,
                    });
                }
                pinch.destroy();
                if pointer.version() >= 3 {
                    pointer.release();
                }
            }
        }
    }
}

impl Dispatch<ZwpPointerGesturePinchV1, ()> for TrackpadState {
    fn event(
        state: &mut Self,
        _: &ZwpPointerGesturePinchV1,
        event: wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_pinch_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_pinch_v1::Event as PinchEvent;
        use winit::event::TouchPhase;
        match event {
            PinchEvent::Begin { surface, .. } => {
                state.active = surface.id() == state.surface_id;
                state.last_scale = 1.0;
                if state.active {
                    state.pending.push(TrackpadEvent {
                        phase: TouchPhase::Started,
                        pan: panko_geometry::Vec2::ZERO,
                        scale: 1.0,
                    });
                }
            }
            PinchEvent::Update { dx, dy, scale, .. } if state.active => {
                let ratio = if state.last_scale > 0.0 && scale > 0.0 && scale.is_finite() {
                    scale / state.last_scale
                } else {
                    1.0
                };
                if scale > 0.0 && scale.is_finite() {
                    state.last_scale = scale;
                }
                state.pending.push(TrackpadEvent {
                    phase: TouchPhase::Moved,
                    pan: panko_geometry::Vec2::new(dx as f32, dy as f32),
                    scale: ratio,
                });
            }
            PinchEvent::End { cancelled, .. } if state.active => {
                state.active = false;
                state.last_scale = 1.0;
                state.pending.push(TrackpadEvent {
                    phase: if cancelled != 0 {
                        TouchPhase::Cancelled
                    } else {
                        TouchPhase::Ended
                    },
                    pan: panko_geometry::Vec2::ZERO,
                    scale: 1.0,
                });
            }
            _ => {}
        }
    }
}

/// Native Wayland trackpad pinch+pan listener (`zwp_pointer_gestures_v1`).
pub struct Trackpad {
    connection: Connection,
    queue: EventQueue<TrackpadState>,
    state: TrackpadState,
    seat: wl_seat::WlSeat,
}

impl Trackpad {
    pub fn attach(window: &Window) -> Option<Self> {
        let objects = window.xdg_surface()?;
        let mut queue = objects.connection.new_event_queue::<TrackpadState>();
        let qh = queue.handle();
        let gestures: ZwpPointerGesturesV1 = objects.globals.bind(&qh, 1..=3, ()).ok()?;
        let seat: wl_seat::WlSeat = objects.globals.bind(&qh, 1..=9, ()).ok()?;
        let mut state = TrackpadState {
            surface_id: objects.surface.id(),
            gestures,
            pointer: None,
            active: false,
            last_scale: 1.0,
            pending: Vec::new(),
        };
        queue.roundtrip(&mut state).ok()?;
        let _ = objects.connection.flush();
        Some(Self {
            connection: objects.connection,
            queue,
            state,
            seat,
        })
    }

    pub fn poll(&mut self, mut on_event: impl FnMut(TrackpadEvent)) {
        if self.queue.dispatch_pending(&mut self.state).is_err() {
            return;
        }
        for event in self.state.pending.drain(..) {
            on_event(event);
        }
    }
}

impl Drop for Trackpad {
    fn drop(&mut self) {
        if let Some((pointer, pinch)) = self.state.pointer.take() {
            pinch.destroy();
            if pointer.version() >= 3 {
                pointer.release();
            }
        }
        if self.seat.version() >= 5 {
            self.seat.release();
        }
        if self.state.gestures.version() >= 2 {
            self.state.gestures.release();
        }
        let _ = self.connection.flush();
    }
}
