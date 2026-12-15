#![cfg(target_os = "android")]

#[path = "../demo.rs"]
mod demo;
use std::sync::Mutex;
use winit::event_loop::EventLoopProxy;

static FRAMES: Mutex<Option<EventLoopProxy<demo::HostEvent>>> = Mutex::new(None);

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_nori_DemoActivity_frameReady(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    ime_bottom: i32,
    scheduled: bool,
    keyboard_closed: bool,
) {
    send(demo::HostEvent::Frame {
        insets: [left, top, right, bottom],
        ime_bottom,
        scheduled,
        keyboard_closed,
    });
}

fn send(event: demo::HostEvent) {
    if let Some(proxy) = FRAMES.lock().unwrap().as_ref() {
        let _ = proxy.send_event(event);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_nori_DemoActivity_back(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
) {
    send(demo::HostEvent::Back);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_nori_DemoActivity_preview(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    progress: f32,
    edge: i32,
    delta_y: f32,
    cancelled: bool,
) {
    send(demo::HostEvent::Preview((!cancelled).then_some(
        nori_components::BackPreview {
            progress,
            swipe_edge: edge as u8,
            delta_y,
        },
    )));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_nori_DemoActivity_themeChanged(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
) {
    send(demo::HostEvent::ThemeChanged);
}
