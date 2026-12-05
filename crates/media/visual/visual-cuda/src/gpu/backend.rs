use shrimply_gpu_cuda::sys;
use std::os::unix::process::CommandExt;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    VulkanVaapi,
    VulkanNvdec,
    LegacyCuda,
}
static BACKEND: OnceLock<Backend> = OnceLock::new();
const VULKAN_PREFERENCE_BOOTSTRAP: &str = "SHRIMPLY_VULKAN_PREFERENCE_BOOTSTRAP";

/// Select the composition device before any Linux render worker starts.
pub fn configure_gtk_backend() -> Result<(), String> {
    let preference = if std::env::var_os("SHRIMPLY_GPU").is_none() {
        shrimply_preferences_core::snapshot(&shrimply_preferences_core::open_with_defaults())
            .acceleration_device
    } else {
        String::new()
    };
    let intel_preference = preference
        .starts_with("intel:")
        .then_some(preference.as_str());
    // Resolving the saved UUID also enumerates Vulkan. Filter before that work,
    // but remember the attempt through CUDA fallback if this device disappeared.
    if BACKEND.get().is_none()
        && intel_preference.is_some()
        && std::env::var_os(VULKAN_PREFERENCE_BOOTSTRAP).as_deref()
            != intel_preference.map(std::ffi::OsStr::new)
    {
        configure_vulkan_loader(true, intel_preference)?;
    }
    let selected = if preference.is_empty() {
        None
    } else {
        match super::devices::acceleration_devices() {
            Ok(devices) => {
                let selected = devices.into_iter().find(|device| device.id == preference);
                if selected.is_none() {
                    tracing::warn!(device = %preference, "Saved acceleration device is unavailable; selecting automatically");
                }
                selected
            }
            Err(error) => {
                tracing::warn!(%error, "Could not resolve the saved acceleration device");
                None
            }
        }
    };
    let backend = match selected.map(|device| device.selection) {
        Some(super::devices::Selection::Cuda(ordinal)) => {
            shrimply_gpu_cuda::select_device(ordinal)?;
            Backend::VulkanNvdec
        }
        Some(super::devices::Selection::Intel(path)) => {
            shrimply_render_vulkan::device::Device::select_render_device(path)?;
            Backend::VulkanVaapi
        }
        None => match std::env::var("SHRIMPLY_GPU").as_deref() {
            Ok("intel") => Backend::VulkanVaapi,
            Ok("cuda" | "nvdec") => {
                probe_cuda().map_err(cuda_unavailable)?;
                Backend::VulkanNvdec
            }
            Ok("legacy-cuda") => {
                probe_cuda().map_err(cuda_unavailable)?;
                Backend::LegacyCuda
            }
            Ok("auto" | "vulkan") | Err(std::env::VarError::NotPresent) => match probe_cuda() {
                Ok(()) => Backend::VulkanNvdec,
                Err(cuda_error) => {
                    shrimply_render_vulkan::device::Device::render_device_path().map_err(
                        |vulkan_error| format!("{} {vulkan_error}.", cuda_unavailable(cuda_error)),
                    )?;
                    tracing::debug!(%cuda_error, "NVDEC unavailable; using Vulkan with VA-API");
                    Backend::VulkanVaapi
                }
            },
            value => {
                return Err(format!(
                    "Invalid SHRIMPLY_GPU value {value:?}; expected auto, vulkan, nvdec or intel"
                ));
            }
        },
    };
    if BACKEND.set(backend).is_err() && BACKEND.get() != Some(&backend) {
        return Err("GTK GPU backend cannot change after initialization".into());
    }
    if backend == Backend::VulkanNvdec {
        shrimply_render_vulkan::device::Device::select_nvdec();
    }
    configure_vulkan_loader(backend == Backend::VulkanVaapi, intel_preference)?;
    tracing::info!(
        backend = match backend {
            Backend::VulkanVaapi => "vulkan-vaapi",
            Backend::VulkanNvdec => "vulkan-nvdec",
            Backend::LegacyCuda => "legacy-cuda",
        },
        "Linux GPU backend selected"
    );
    Ok(())
}

fn probe_cuda() -> Result<(), shrimply_gpu_cuda::DriverError> {
    let result = unsafe { sys::cuInit(0) };
    if result != sys::CUDA_SUCCESS {
        return Err(shrimply_gpu_cuda::DriverError(result));
    }
    let mut device = 0;
    let result = unsafe { sys::cuDeviceGet(&mut device, 0) };
    (result == sys::CUDA_SUCCESS)
        .then_some(())
        .ok_or(shrimply_gpu_cuda::DriverError(result))
}

fn cuda_unavailable(error: shrimply_gpu_cuda::DriverError) -> String {
    let mut message = format!("CUDA initialization failed ({error}).");
    if std::env::var_os("FLATPAK_ID").is_some() && std::path::Path::new("/dev/nvidiactl").exists() {
        message
            .push_str(" Check that the Flatpak NVIDIA driver extension matches the host driver.");
    }
    message
}

pub fn intel_backend_selected() -> bool {
    BACKEND.get() == Some(&Backend::VulkanVaapi)
}

pub fn vulkan_backend_selected() -> bool {
    matches!(
        BACKEND.get(),
        Some(Backend::VulkanVaapi | Backend::VulkanNvdec)
    )
}

fn restart_command() -> Result<std::process::Command, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut arguments = std::env::args_os();
    let mut command = std::process::Command::new(&executable);
    // The executable path resolves symlinks. Preserve the invoked name for Ebi dispatch.
    command
        .arg0(
            arguments
                .next()
                .unwrap_or_else(|| executable.into_os_string()),
        )
        .args(arguments);
    Ok(command)
}

/// Intel rendering does not use NVIDIA's Vulkan ICD. Avoid loading it unless
/// the user selected their own loader configuration, and undo only our filter
/// when restarting with CUDA. Re-exec keeps driver thread environments intact.
fn configure_vulkan_loader(intel: bool, intel_preference: Option<&str>) -> Result<(), String> {
    const DISABLE: &str = "VK_LOADER_DRIVERS_DISABLE";
    const MANAGED: &str = "SHRIMPLY_MANAGED_VK_DRIVERS_DISABLE";
    const NVIDIA: &str = "*nvidia*";
    let disabled = std::env::var_os(DISABLE);
    let marker = std::env::var_os(MANAGED);
    let managed = marker.as_deref() == Some(std::ffi::OsStr::new(NVIDIA)) && disabled == marker;
    let explicit = [
        "VK_LOADER_DRIVERS_SELECT",
        "VK_DRIVER_FILES",
        "VK_ICD_FILENAMES",
        "VK_ADD_DRIVER_FILES",
    ]
    .iter()
    .any(|key| std::env::var_os(key).is_some())
        || disabled.is_some() && !managed;
    let filter = intel && !explicit;
    let environment = [
        (
            DISABLE,
            if filter {
                Some(std::ffi::OsStr::new(NVIDIA))
            } else if managed {
                None
            } else {
                disabled.as_deref()
            },
        ),
        (MANAGED, filter.then(|| std::ffi::OsStr::new(NVIDIA))),
        (
            VULKAN_PREFERENCE_BOOTSTRAP,
            if explicit {
                None
            } else {
                intel_preference.map(std::ffi::OsStr::new)
            },
        ),
    ];
    if environment
        .iter()
        .all(|(key, value)| std::env::var_os(key).as_deref() == *value)
    {
        return Ok(());
    }
    let mut command = restart_command()?;
    for (key, value) in environment {
        if let Some(value) = value {
            command.env(key, value);
        } else {
            command.env_remove(key);
        }
    }
    Err(format!(
        "Restart with selected Vulkan drivers: {}",
        command.exec()
    ))
}

/// Apply native PRIME selection before GTK loads its OpenGL driver. Re-exec
/// instead of changing the process environment after GPU driver threads exist.
pub fn configure_gtk_presentation() -> Result<(), String> {
    if BACKEND.get().is_none() {
        return Err("Select the GTK GPU backend before configuring presentation".into());
    }
    let intel = intel_backend_selected();
    let prime = if intel {
        let path = shrimply_render_vulkan::device::Device::render_device_path()?
            .canonicalize()
            .map_err(|error| format!("Resolve Intel DRM render device: {error}"))?;
        let node = path.file_name().ok_or("Intel DRM device has no name")?;
        let pci = std::path::Path::new("/sys/class/drm")
            .join(node)
            .join("device")
            .canonicalize()
            .map_err(|error| format!("Find Intel presentation device: {error}"))?;
        let address = pci
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Intel PCI address is not UTF-8")?;
        Some(format!("pci-{}", address.replace([':', '.'], "_")))
    } else {
        None
    };
    let mut command = restart_command()?;
    let mut restart = false;
    let provider = std::env::var("__NV_PRIME_RENDER_OFFLOAD_PROVIDER").ok();
    for (key, value) in [
        ("DRI_PRIME", prime.as_deref()),
        (
            "__NV_PRIME_RENDER_OFFLOAD",
            Some(if intel { "0" } else { "1" }),
        ),
        (
            "__GLX_VENDOR_LIBRARY_NAME",
            Some(if intel { "mesa" } else { "nvidia" }),
        ),
        (
            "__NV_PRIME_RENDER_OFFLOAD_PROVIDER",
            provider.as_deref().filter(|_| !intel),
        ),
    ] {
        if std::env::var_os(key).as_deref() == value.map(std::ffi::OsStr::new) {
            continue;
        }
        restart = true;
        if let Some(value) = value {
            command.env(key, value);
        } else {
            command.env_remove(key);
        }
    }
    // GTK's UI and GLArea can share one OpenGL device and context family.
    // Retain an explicitly requested GSK renderer.
    if std::env::var_os("GSK_RENDERER").is_none() {
        command.env("GSK_RENDERER", "gl");
        restart = true;
    }
    // GLArea requires desktop OpenGL. NVIDIA cannot share its textures with
    // GTK's default GLES context, so select the same API for the whole display.
    let disabled = std::env::var("GDK_DISABLE").unwrap_or_default();
    if !disabled
        .split([':', ';', ',', ' ', '\t'])
        .any(|feature| feature == "gles-api" || feature == "all")
    {
        command.env(
            "GDK_DISABLE",
            if disabled.is_empty() {
                "gles-api".into()
            } else {
                format!("{disabled},gles-api")
            },
        );
        restart = true;
    }
    if restart {
        return Err(format!(
            "Restart with selected GTK presentation device: {}",
            command.exec()
        ));
    }
    Ok(())
}
