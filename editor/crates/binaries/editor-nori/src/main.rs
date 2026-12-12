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
mod editor;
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
    app::run().expect("launch Shrimply");
}
