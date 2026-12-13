#![cfg(target_os = "android")]

mod app;
mod editor;
mod gpu;
mod inspect;
mod view;
mod window;

static EVENTS: std::sync::OnceLock<winit::event_loop::EventLoopProxy<app::Event>> =
    std::sync::OnceLock::new();

pub fn request_back() {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(app::Event::Back);
    }
}

pub fn back_progress(progress: f32, swipe_edge: i32) {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(app::Event::BackProgress(
            progress.clamp(0.0, 1.0),
            swipe_edge as u8,
        ));
    }
}

pub fn back_cancel() {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(app::Event::BackCancel);
    }
}

pub fn set_safe_insets(insets: [f32; 4]) {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(app::Event::SafeInsets(insets));
    }
}

#[unsafe(no_mangle)]
pub fn android_main(activity: winit::platform::android::activity::AndroidApp) {
    nori_sys::android::attach(activity.clone());
    if let Err(error) = app::run(activity) {
        eprintln!("Shrimply Nori: {error}");
        let _ = nori_sys::android::call("error", &error);
    }
    nori_sys::android::detach();
}
