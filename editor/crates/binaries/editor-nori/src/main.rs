#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod app;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod editor;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod gpu;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod inspect;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod view;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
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

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn main() {
    panic!("The Nori desktop host requires Linux, Windows or macOS");
}
