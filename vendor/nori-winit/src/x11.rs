//! X11 compositors opt in to exterior client shadows through _GTK_FRAME_EXTENTS.
//! Leave the resize band inside the window on an uncomposited display.
use std::cell::Cell;
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{Atom, AtomEnum, ConnectionExt, PropMode},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

pub struct Compositor {
    connection: RustConnection,
    window: u32,
    atom: Option<Atom>,
    last: Cell<Option<u32>>,
}

impl Compositor {
    pub fn detect(native: &Window) -> Option<Self> {
        let RawWindowHandle::Xlib(handle) = native.window_handle().ok()?.as_raw() else {
            return None;
        };
        let (connection, screen) = x11rb::connect(None).ok()?;
        let atom = |name: &str| {
            connection
                .intern_atom(true, name.as_bytes())
                .ok()?
                .reply()
                .ok()
                .map(|reply| reply.atom)
                .filter(|&a| a != 0)
        };
        let compositor = atom(&format!("_NET_WM_CM_S{screen}"))?;
        if connection
            .get_selection_owner(compositor)
            .ok()?
            .reply()
            .ok()?
            .owner
            == 0
        {
            return None;
        }
        let extents = (|| {
            let extents = atom("_GTK_FRAME_EXTENTS")?;
            let root = connection.setup().roots.get(screen)?.root;
            let supported = connection
                .get_property(
                    false,
                    root,
                    atom("_NET_SUPPORTED")?,
                    AtomEnum::ATOM,
                    0,
                    u32::MAX,
                )
                .ok()?
                .reply()
                .ok()?;
            supported
                .value32()?
                .any(|id| id == extents)
                .then_some(extents)
        })();
        Some(Self {
            connection,
            window: handle.window as u32,
            atom: extents,
            last: Cell::new(None),
        })
    }

    pub fn supports_extents(&self) -> bool {
        self.atom.is_some()
    }

    pub fn sync(&self, inset: u32) {
        let Some(atom) = self.atom else { return };
        if self.last.get() == Some(inset) {
            return;
        }
        if self
            .connection
            .change_property32(
                PropMode::REPLACE,
                self.window,
                atom,
                AtomEnum::CARDINAL,
                &[inset; 4],
            )
            .is_ok()
            && self.connection.flush().is_ok()
        {
            self.last.set(Some(inset));
        }
    }
}

pub fn lower(window: &Window) {
    use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};
    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Xlib(handle) = handle.as_raw()
        && let Ok((connection, _)) = x11rb::connect(None)
    {
        let _ = connection.configure_window(
            handle.window as u32,
            &ConfigureWindowAux::new().stack_mode(StackMode::BELOW),
        );
        let _ = connection.flush();
    }
}

/// Without per-pixel alpha, the input shape also clips the visible surface.
pub fn shape_popup(
    conn: &RustConnection,
    window: &Window,
    panel: panko_geometry::Rect,
    arrow: Option<panko_geometry::Rect>,
    radius: f32,
    composited: bool,
    initial: bool,
) -> Result<(), String> {
    use x11rb::protocol::{
        shape::{ConnectionExt as _, SK, SO},
        xproto::{ClipOrdering, Rectangle},
    };
    let RawWindowHandle::Xlib(handle) = window.window_handle().map_err(|e| e.to_string())?.as_raw()
    else {
        return Err("Expected an X11 window".into());
    };
    let mut rects = Vec::new();
    let mut band = |center: f32, width: f32, y: f32, height: f32| {
        let x = (center - width * 0.5).round();
        rects.push(Rectangle {
            x: x as i16,
            y: y.round() as i16,
            width: (center + width * 0.5 - x).round().max(1.) as u16,
            height: height as u16,
        });
    };
    let radius = radius
        .round()
        .min((panel.height().min(panel.width()) * 0.5).floor());
    let h = panel.bottom().round() - panel.top().round() - 2. * radius;
    if h > 0. {
        band(
            panel.center().x,
            panel.width(),
            panel.top().round() + radius,
            h,
        );
    }
    for row in 0..radius as i32 {
        let d = radius - row as f32 - 0.5;
        let w = panel.width() - 2. * (radius - (radius * radius - d * d).sqrt());
        for y in [
            panel.top().round() + row as f32,
            panel.bottom().round() - 1. - row as f32,
        ] {
            band(panel.center().x, w, y, 1.);
        }
    }
    if let Some(tip) = arrow {
        let below = tip.top() < panel.top();
        let height = tip.bottom().round() - tip.top().round();
        for row in 0..height as i32 {
            let y = if below {
                tip.top().round() + row as f32
            } else {
                tip.bottom().round() - 1. - row as f32
            };
            band(
                tip.center().x,
                tip.width() * (row as f32 + 0.5) / height,
                y,
                1.,
            );
        }
    }
    let request = conn
        .shape_rectangles(
            SO::SET,
            if composited { SK::INPUT } else { SK::BOUNDING },
            ClipOrdering::UNSORTED,
            handle.window as u32,
            0,
            0,
            &rects,
        )
        .map_err(|e| e.to_string())?;
    if initial {
        request.check().map_err(|e| e.to_string())
    } else {
        // The shape extension and window have already been validated.
        // Do not wait for the X server on every frame of a transition.
        request.ignore_error();
        conn.flush().map_err(|e| e.to_string())
    }
}

pub(crate) fn window_id(native: &Window) -> Option<u32> {
    match native.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => Some(handle.window as u32),
        _ => None,
    }
}

pub(crate) fn set_appmenu_properties(native: &Window, service: &str, path: &str) -> Option<u32> {
    let window = window_id(native)?;
    let (connection, _) = x11rb::connect(None).ok()?;
    let utf8 = connection
        .intern_atom(false, b"UTF8_STRING")
        .ok()?
        .reply()
        .ok()?
        .atom;
    for (name, value) in [
        ("_KDE_NET_WM_APPMENU_SERVICE_NAME", service),
        ("_KDE_NET_WM_APPMENU_OBJECT_PATH", path),
    ] {
        let atom = connection
            .intern_atom(false, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom;
        let _ = connection.change_property8(
            PropMode::REPLACE,
            window,
            atom,
            utf8,
            value.as_bytes(),
        );
    }
    let _ = connection.flush();
    Some(window)
}
