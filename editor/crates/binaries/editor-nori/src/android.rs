#![cfg(target_os = "android")]
#![recursion_limit = "256"]

pub use shrimply_editing_runtime::live_recording::android as camera;
mod app;
mod cross_ui;
mod editor;
mod framegraph;
mod gpu;
mod inspect;
mod view;
mod window;

static EVENTS: std::sync::OnceLock<winit::event_loop::EventLoopProxy<app::Event>> =
    std::sync::OnceLock::new();

fn send(event: app::Event) {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(event);
    }
}

pub fn frame_ready() {
    send(app::Event::FrameReady);
}

pub fn login_edit(data: &str) {
    send(app::Event::LoginEdit(
        serde_json::from_str(data).expect("Android login edit"),
    ));
}

pub fn request_back() {
    send(app::Event::Back);
}

pub fn back_progress(progress: f32, swipe_edge: i32, touch_y: f32) {
    send(app::Event::BackProgress(
        progress.clamp(0.0, 1.0),
        swipe_edge as u8,
        touch_y,
    ));
}

pub fn back_cancel() {
    send(app::Event::BackCancel);
}

pub fn set_window_insets(safe: [f32; 4], caption: [f32; 3]) {
    send(app::Event::WindowInsets(safe, caption));
}

pub fn theme_changed() {
    send(app::Event::WindowPreferences);
}

#[unsafe(no_mangle)]
pub fn android_main(activity: winit::platform::android::activity::AndroidApp) {
    nori_sys::android::attach(activity.clone());
    shrimply_project_document::project::DOCUMENT_PUBLISHER.get_or_init(|| {
        |path| nori_sys::android::call("publishDocument", &path.to_string_lossy()).map(drop)
    });
    camera::register_devices();
    if let Err(error) = app::run(activity) {
        eprintln!("Shrimply: {error}");
        let _ = nori_sys::android::call("error", &error);
    }
    nori_sys::android::detach();
}
