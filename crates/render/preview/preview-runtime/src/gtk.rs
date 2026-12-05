//! Match GTK's OpenGL presentation context to the Vulkan render adapter.
use ika_video_render::device::Device;
use std::{ffi::OsStr, os::unix::process::CommandExt, path::Path, process::Command};

pub fn configure_presentation(adapter: &str) -> Result<(), String> {
    Device::select_adapter(adapter)?;
    let device = Device::get()?;
    let nvidia = device.drm_path.is_none();
    let prime = if let Some(node) = device.drm_path.as_ref() {
        let name = node.canonicalize().map_err(|error| error.to_string())?;
        let path = Path::new("/sys/class/drm")
            .join(name.file_name().ok_or("DRM render node has no name")?)
            .join("device")
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let pci = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or("Invalid DRM PCI address")?;
        Some(format!("pci-{}", pci.replace([':', '.'], "_")))
    } else {
        None
    };
    let disabled = std::env::var("GDK_DISABLE").unwrap_or_default();
    let disable_gles = if disabled
        .split([':', ';', ',', ' ', '\t'])
        .any(|part| matches!(part, "gles-api" | "all"))
    {
        disabled
    } else if disabled.is_empty() {
        "gles-api".into()
    } else {
        format!("{disabled},gles-api")
    };
    let provider = std::env::var("__NV_PRIME_RENDER_OFFLOAD_PROVIDER").ok();
    let renderer = std::env::var("GSK_RENDERER").unwrap_or_else(|_| "gl".into());
    let environment = [
        ("DRI_PRIME", prime.as_deref()),
        (
            "__NV_PRIME_RENDER_OFFLOAD",
            Some(if nvidia { "1" } else { "0" }),
        ),
        (
            "__GLX_VENDOR_LIBRARY_NAME",
            Some(if nvidia { "nvidia" } else { "mesa" }),
        ),
        (
            "__NV_PRIME_RENDER_OFFLOAD_PROVIDER",
            provider.as_deref().filter(|_| nvidia),
        ),
        ("GDK_DISABLE", Some(disable_gles.as_str())),
        ("GSK_RENDERER", Some(renderer.as_str())),
    ];
    if environment
        .iter()
        .all(|(key, value)| std::env::var_os(key).as_deref() == value.map(OsStr::new))
    {
        return Ok(());
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut args = std::env::args_os();
    let mut restart = Command::new(&executable);
    restart
        .arg0(args.next().unwrap_or_else(|| executable.into_os_string()))
        .args(args);
    for (key, value) in environment {
        if let Some(value) = value {
            restart.env(key, value);
        } else {
            restart.env_remove(key);
        }
    }
    Err(format!(
        "Restart with the OpenGL presentation adapter: {}",
        restart.exec()
    ))
}
