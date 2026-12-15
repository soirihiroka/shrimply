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
    std::panic::set_hook(Box::new(|error| startup_error(&error.to_string())));
    wasm_bindgen_futures::spawn_local(async {
        if let Err(error) = launch().await {
            startup_error(&error);
        }
    });
}

#[cfg(target_arch = "wasm32")]
async fn launch() -> Result<(), String> {
    use shrimply_inspector_core::font_cache::activate_browser_family;
    ika::video::configure_worker("./ika-video-worker.js".into())?;
    let gpu = gpu::Gpu::for_canvas(canvas()).await.map_err(|e| {
        format!(
            "WebGPU initialization failed. Check hardware acceleration and browser support. {e}"
        )
    })?;
    for &(family, _) in shrimply_inspector_core::font_cache::BUNDLED {
        activate_browser_family(family).await?;
    }
    ika::fonts::portable::configure_web_fonts("Noto Sans", "JetBrains Mono");
    app::run(gpu).map(drop)
}

#[cfg(target_arch = "wasm32")]
fn startup_status() -> web_sys::Element {
    web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .get_element_by_id("startup")
        .expect("startup status")
}

#[cfg(target_arch = "wasm32")]
fn startup_error(error: &str) {
    web_sys::console::error_1(&error.into());
    let status = startup_status();
    status.set_text_content(Some(error));
    status.remove_attribute("hidden").unwrap();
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
