//! Claim Precision Touchpad contacts before Windows synthesizes wheel messages.
//! Ordinary mice and touchscreen contacts stay with winit.
use nori_input::{TouchPhase, scroll::ScrollInput};
use panko_geometry::Vec2;
use std::{cell::Cell, rc::Rc, sync::Arc};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::DirectManipulation::*,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Input::Pointer::GetPointerType,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                DM_POINTERHITTEST, GetClientRect, PT_TOUCHPAD, WM_POINTERCAPTURECHANGED,
            },
        },
    },
    core::Result,
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub enum TrackpadEvent {
    Scroll {
        phase: TouchPhase,
        delta: Vec2,
        source: ScrollInput,
    },
    Pinch {
        phase: TouchPhase,
        scale: f64,
    },
}

struct Contact {
    window: Arc<Window>,
    viewport: IDirectManipulationViewport,
    active: Cell<bool>,
}

impl Contact {
    fn set_contact(&self, hwnd: HWND, id: u32) -> Result<()> {
        unsafe {
            // Window size and DPI may have changed since the previous gesture.
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect)?;
            if rect != self.viewport.GetViewportRect()? {
                self.viewport.SetViewportRect(&rect)?;
            }
            self.viewport.SetContact(id)
        }
    }
}

unsafe extern "system" fn hit_test(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if matches!(message, DM_POINTERHITTEST | WM_POINTERCAPTURECHANGED) {
            let id = u32::from(wparam.0 as u16);
            let mut kind = Default::default();
            if GetPointerType(id, &mut kind).is_ok() && kind == PT_TOUCHPAD {
                // The subclass is installed and removed on the window thread.
                // Hold a reference across COM calls which can dispatch messages.
                let ptr = data as *const Contact;
                Rc::increment_strong_count(ptr);
                let contact = Rc::from_raw(ptr);
                if message == WM_POINTERCAPTURECHANGED || contact.set_contact(hwnd, id).is_ok() {
                    contact.active.set(true);
                    contact.window.request_redraw();
                    return LRESULT(0);
                }
            }
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

pub struct Trackpad {
    hwnd: HWND,
    manager: IDirectManipulationManager,
    updates: IDirectManipulationUpdateManager,
    contact: Rc<Contact>,
    content: IDirectManipulationContent,
    offset: Vec2,
    scale: f32,
    pinching: bool,
    source: Option<ScrollInput>,
}

impl Trackpad {
    pub fn attach(window: Arc<Window>) -> Result<Self> {
        let RawWindowHandle::Win32(handle) = window.window_handle().expect("live window").as_raw()
        else {
            unreachable!()
        };
        let hwnd = HWND(handle.hwnd.get() as _);
        unsafe {
            // winit initializes OLE on the window thread for drag and drop.
            let manager: IDirectManipulationManager =
                CoCreateInstance(&DirectManipulationManager, None, CLSCTX_INPROC_SERVER)?;
            let updates = manager.GetUpdateManager()?;
            let viewport: IDirectManipulationViewport = manager.CreateViewport(None, hwnd)?;
            let content = viewport.GetPrimaryContent()?;
            let pad = Self {
                hwnd,
                manager,
                updates,
                content,
                contact: Rc::new(Contact {
                    window,
                    viewport,
                    active: Cell::new(false),
                }),
                offset: Vec2::ZERO,
                scale: 1.,
                pinching: false,
                source: None,
            };
            let viewport = &pad.contact.viewport;
            viewport.ActivateConfiguration(
                DIRECTMANIPULATION_CONFIGURATION_INTERACTION
                    | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_X
                    | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_Y
                    | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_INERTIA
                    | DIRECTMANIPULATION_CONFIGURATION_SCALING,
            )?;
            viewport.SetViewportOptions(
                DIRECTMANIPULATION_VIEWPORT_OPTIONS_MANUALUPDATE
                    | DIRECTMANIPULATION_VIEWPORT_OPTIONS_EXPLICITHITTEST,
            )?;
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect)?;
            viewport.SetViewportRect(&rect)?;
            pad.manager.Activate(hwnd)?;
            viewport.Enable()?;
            pad.updates.Update(None)?;
            // The subclass owns a reference until it has been unregistered.
            let ptr = Rc::into_raw(pad.contact.clone());
            let subclass = ptr as usize;
            if let Err(error) = SetWindowSubclass(hwnd, Some(hit_test), subclass, subclass).ok() {
                drop(Rc::from_raw(ptr));
                return Err(error);
            }
            Ok(pad)
        }
    }

    pub fn active(&self) -> bool {
        self.contact.active.get()
    }

    pub fn cancel(&mut self) -> Result<()> {
        if self.active() {
            unsafe { self.contact.viewport.Stop()? };
            self.reset()?;
        }
        Ok(())
    }

    fn reset(&mut self) -> Result<()> {
        self.contact.active.set(false);
        self.source = None;
        self.pinching = false;
        if self.offset != Vec2::ZERO || self.scale != 1. {
            // Restore the identity between interactions, never dispatch the reset.
            unsafe {
                let rect = self.contact.viewport.GetViewportRect()?;
                self.contact.viewport.ZoomToRect(
                    0.,
                    0.,
                    rect.right as f32,
                    rect.bottom as f32,
                    false,
                )?;
                self.updates.Update(None)?;
            }
            self.offset = Vec2::ZERO;
            self.scale = 1.;
        }
        Ok(())
    }

    pub fn poll(&mut self) -> Result<Option<TrackpadEvent>> {
        let mut matrix = [0.; 6];
        let status = unsafe {
            self.updates.Update(None)?;
            self.content.GetContentTransform(&mut matrix)?;
            self.contact.viewport.GetStatus()?
        };
        let source = match status {
            DIRECTMANIPULATION_RUNNING => Some(ScrollInput::Gesture),
            DIRECTMANIPULATION_INERTIA => Some(ScrollInput::Momentum),
            _ => None,
        };
        let [scale, _, _, _, x, y] = matrix;
        let offset = Vec2::new(x, y);
        let delta = offset - self.offset;
        // Ignore roundoff near the identity until scaling actually starts.
        let zoom = scale.is_finite() && scale > 0. && (scale - self.scale).abs() > f32::EPSILON;
        let finished = source.is_none();
        let event = if self.pinching || zoom {
            // The translation already accounts for the zoom center. Applying
            // it again would move the content away from Nori's cursor anchor.
            let phase = if self.pinching {
                TouchPhase::Move
            } else {
                TouchPhase::Begin
            };
            self.pinching = true;
            let ratio = if zoom {
                f64::from(scale) / f64::from(std::mem::replace(&mut self.scale, scale))
            } else {
                1.
            };
            (zoom || finished).then_some(TrackpadEvent::Pinch {
                phase,
                scale: ratio,
            })
        } else if delta != Vec2::ZERO || self.source != source {
            let phase = if finished {
                TouchPhase::End
            } else if self.source.is_none() {
                TouchPhase::Begin
            } else {
                TouchPhase::Move
            };
            Some(TrackpadEvent::Scroll {
                phase,
                source: source.or(self.source).unwrap_or(ScrollInput::Gesture),
                delta: delta / self.contact.window.scale_factor() as f32,
            })
        } else {
            None
        };
        self.offset = offset;
        self.source = source;
        if finished {
            self.reset()?;
        }
        Ok(event)
    }
}

impl Drop for Trackpad {
    fn drop(&mut self) {
        unsafe {
            let ptr = Rc::as_ptr(&self.contact);
            if RemoveWindowSubclass(self.hwnd, Some(hit_test), ptr as usize).as_bool() {
                drop(Rc::from_raw(ptr));
            }
            let _ = self.contact.viewport.Abandon();
            let _ = self.manager.Deactivate(self.hwnd);
        }
    }
}
