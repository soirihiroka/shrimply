#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod app;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod cross_ui;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod editor;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod framegraph;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod gpu;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod inspect;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod view;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
))]
mod window;

#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
fn main() -> std::process::ExitCode {
    if let Some(status) = shrimply_cli::run_if_requested() {
        return status.into();
    }
    match app::run() {
        Ok(status) => status.into(),
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_arch = "wasm32"
)))]
fn main() {
    panic!("The Nori desktop host requires Linux, Windows or macOS");
}

#[cfg(target_arch = "wasm32")]
fn main() {
    std::panic::set_hook(Box::new(|e| {
        web_sys::console::error_1(&e.to_string().into())
    }));
    wasm_bindgen_futures::spawn_local(async {
        ika::video::configure_worker("./ika-video-worker.js".into()).expect("Ika video worker");
        let gpu = gpu::Gpu::for_canvas(canvas())
            .await
            .expect("WebGPU is required by Shrimply");
        use shrimply_inspector_core::font_cache::activate_browser_family;
        for family in ["Noto Sans", "Urbanist", "JetBrains Mono"] {
            activate_browser_family(family)
                .await
                .expect("Load bundled editor font");
        }
        ika::fonts::portable::configure_web_fonts("Noto Sans", "JetBrains Mono");
        app::run(gpu).expect("launch Shrimply");
    });
}
#[cfg(target_arch = "wasm32")]
fn canvas() -> web_sys::HtmlCanvasElement {
    use wasm_bindgen::JsCast;
    web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .get_element_by_id("shrimply")
        .expect("Shrimply canvas")
        .unchecked_into()
}
