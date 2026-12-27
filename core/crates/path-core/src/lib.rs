use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

#[cfg(not(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "android",
    target_arch = "wasm32",
    windows
)))]
compile_error!("shrimply-path-core supports only Linux, macOS, Windows, and Android");

#[cfg(target_os = "android")]
static ANDROID_DIRECTORIES: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();

/// Android supplies its sandbox directories; environment variables are neither
/// present nor safe to mutate after native workers have started.
#[cfg(target_os = "android")]
pub fn initialize_android_directories(config: PathBuf, cache: PathBuf) -> Result<(), String> {
    if !config.is_absolute() || !cache.is_absolute() {
        return Err("Android application directories must be absolute".into());
    }
    if let Some(existing) = ANDROID_DIRECTORIES.get() {
        return if existing == &(config, cache) {
            Ok(())
        } else {
            Err("Android application directories are already initialized".into())
        };
    }
    ANDROID_DIRECTORIES
        .set((config, cache))
        .map_err(|_| "Android application directories were initialized concurrently".into())
}

#[cfg(target_os = "linux")]
const APPLICATION_DIRECTORY: &str = "shrimply";
#[cfg(all(target_os = "macos", debug_assertions))]
const MACOS_APPLICATION_DIRECTORY: &str = "Shrimply Debug";
#[cfg(all(target_os = "macos", not(debug_assertions)))]
const MACOS_APPLICATION_DIRECTORY: &str = "Shrimply";

#[cfg(not(target_arch = "wasm32"))]
#[cached::proc_macro::cached]
pub fn config_directory() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        ANDROID_DIRECTORIES
            .get()
            .expect("initialize Android application directories before using native services")
            .0
            .clone()
    }
    #[cfg(target_os = "linux")]
    {
        user_directory("XDG_CONFIG_HOME", ".config")
            .expect("XDG_CONFIG_HOME or HOME must provide a settings directory")
            .join(APPLICATION_DIRECTORY)
    }

    #[cfg(target_os = "macos")]
    {
        macos_directory(objc2_foundation::NSSearchPathDirectory::ApplicationSupportDirectory)
    }

    #[cfg(windows)]
    {
        windows_directory("APPDATA")
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn documents_directory() -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(path) = std::process::Command::new("xdg-user-dir")
        .arg("DOCUMENTS")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|path| PathBuf::from(path.trim_end()))
        .filter(|path| path.is_absolute())
    {
        return path;
    }
    let home = std::env::home_dir().unwrap_or_else(config_directory);
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

#[cfg(not(target_arch = "wasm32"))]
#[cached::proc_macro::cached]
pub fn cache_directory() -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        ANDROID_DIRECTORIES
            .get()
            .map(|directories| directories.1.clone())
            .ok_or_else(|| "Android application directories are not initialized".into())
    }
    #[cfg(target_os = "linux")]
    {
        user_directory("XDG_CACHE_HOME", ".cache")
            .map(|directory| directory.join(APPLICATION_DIRECTORY))
            .ok_or_else(|| "neither XDG_CACHE_HOME nor HOME is set".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        Ok(macos_directory(
            objc2_foundation::NSSearchPathDirectory::CachesDirectory,
        ))
    }

    #[cfg(windows)]
    {
        Ok(windows_directory("LOCALAPPDATA"))
    }
}

static ACTIVE_PROJECT_PATH: OnceLock<RwLock<PathBuf>> = OnceLock::new();

pub fn set_active_project_path(path: &Path) {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    *ACTIVE_PROJECT_PATH
        .get_or_init(|| RwLock::new(PathBuf::new()))
        .write()
        .unwrap_or_else(|_| panic!("active project path lock died")) = path;
}

pub fn active_project_path() -> PathBuf {
    ACTIVE_PROJECT_PATH
        .get_or_init(|| RwLock::new(PathBuf::new()))
        .read()
        .unwrap_or_else(|_| panic!("active project path lock died"))
        .clone()
}

pub fn project_directory() -> PathBuf {
    project_directory_for(&active_project_path())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn remote_sessions_directory() -> PathBuf {
    config_directory().join("project-sessions")
}

#[cfg(not(target_arch = "wasm32"))]
fn remote_session_data(target: &Path) -> Option<PathBuf> {
    let sessions = remote_sessions_directory();
    target
        .strip_prefix(&sessions)
        .or_else(|error| {
            sessions
                .canonicalize()
                .map_err(|_| error)
                .and_then(|canonical| target.strip_prefix(canonical))
        })
        .ok()
        .map(|path| Path::new("project-session-data").join(path.with_extension("")))
}

pub fn is_remote_session_path(target: &Path) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        remote_session_data(target).is_some()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = target;
        false
    }
}

pub fn project_directory_for(target: &Path) -> PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(relative) = remote_session_data(target) {
        // Pending edits and undo can still reference these originals after a
        // failed upload. Only derived files belong under the cache root.
        return config_directory().join(relative);
    }
    target.parent().unwrap_or_else(|| Path::new(".")).to_owned()
}

pub fn recording_directory() -> Result<PathBuf, String> {
    let directory = project_directory().join("media/recordings");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    Ok(directory)
}

pub fn project_cache_directory() -> PathBuf {
    let path = active_project_path();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(relative) = remote_session_data(&path) {
        return cache_directory()
            .expect("a remote project needs an app cache directory")
            .join(relative)
            .join("media/.cache");
    }
    let project_directory = path.parent().unwrap_or_else(|| Path::new("."));
    let root = if project_directory
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name == "shrimp")
    {
        project_directory
            .parent()
            .expect("shrimp project directory must have a parent")
    } else {
        project_directory
    };
    root.join("media/.cache")
}

#[cfg(target_os = "linux")]
fn user_directory(xdg: &str, home_fallback: &str) -> Option<PathBuf> {
    std::env::var_os(xdg)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(home_fallback)))
}

#[cfg(target_os = "macos")]
fn macos_directory(directory: objc2_foundation::NSSearchPathDirectory) -> PathBuf {
    use objc2_foundation::{NSFileManager, NSSearchPathDomainMask};

    let url = NSFileManager::defaultManager()
        .URLForDirectory_inDomain_appropriateForURL_create_error(
            directory,
            NSSearchPathDomainMask::UserDomainMask,
            None,
            true,
        )
        .expect("macOS application directory should be available");
    let path = url
        .path()
        .expect("macOS application directory URL should be a file path");
    PathBuf::from(path.to_string()).join(MACOS_APPLICATION_DIRECTORY)
}

#[cfg(windows)]
fn windows_directory(variable: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| panic!("{variable} must provide an absolute application directory"))
        .join("Shrimply")
}
