#![cfg(target_os = "android")]

mod app;
mod editor;
mod gpu;
mod inspect;
mod view;
mod window;

static EVENTS: std::sync::OnceLock<winit::event_loop::EventLoopProxy<app::Event>> =
    std::sync::OnceLock::new();

pub fn request_close() {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(app::Event::Back);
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
