#[cfg(unix)]
use gio::prelude::DBusProxyExt;
#[cfg(unix)]
use glib::variant::ToVariant;
#[cfg(unix)]
use std::fs::File;
use std::path::{Path, PathBuf};

#[cfg(unix)]
const DEFAULT_DBUS_TIMEOUT: i32 = -1;

pub enum Action {
    Open(PathBuf),
    FocusRevealed(PathBuf),
}

pub fn prepare(path: &Path, activation_token: Option<&str>) -> Result<Action, String> {
    let path = absolute_path(path);
    let metadata = path
        .metadata()
        .map_err(|error| format!("Unable to inspect {}: {error}", path.display()))?;
    if metadata.is_dir() {
        return Ok(Action::Open(path));
    }

    let folder = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    Ok(if reveal_file(&path, activation_token) {
        Action::FocusRevealed(folder)
    } else {
        Action::Open(folder)
    })
}

fn reveal_file(path: &Path, activation_token: Option<&str>) -> bool {
    #[cfg(windows)]
    {
        let _ = activation_token;
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .inspect_err(|error| tracing::warn!(path=%path.display(),%error,"file reveal failed"))
            .is_ok()
    }

    #[cfg(unix)]
    {
        let path_display = path.display();
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) => {
                tracing::warn!("file reveal fd open failed path={path_display}: {error}");
                return false;
            }
        };
        let fd_list = gio::UnixFDList::from_array([file]);
        let options = glib::VariantDict::default();
        if let Some(token) = activation_token {
            options.insert("activation_token", token);
        } else {
            tracing::debug!("file reveal activation token unavailable path={path_display}");
        }
        let parameters = ("", glib::variant::Handle::from(0), options).to_variant();
        let proxy = gio::DBusProxy::for_bus_sync(
            gio::BusType::Session,
            gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES
                | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS,
            None,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.OpenURI",
            gio::Cancellable::NONE,
        );
        let result = proxy.and_then(|proxy| {
            proxy
                .call_with_unix_fd_list_sync(
                    "OpenDirectory",
                    Some(&parameters),
                    gio::DBusCallFlags::NONE,
                    DEFAULT_DBUS_TIMEOUT,
                    Some(&fd_list),
                    gio::Cancellable::NONE,
                )
                .map(|_| ())
        });
        result
            .inspect_err(|error| {
                tracing::warn!("file reveal portal failed path={path_display}: {error}")
            })
            .is_ok()
    }
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}
