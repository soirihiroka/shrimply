use std::path::{Path, PathBuf};

pub enum Action {
    Open(PathBuf),
    FocusRevealed(PathBuf),
}

pub fn prepare(path: &Path, activation_token: Option<&str>) -> Result<Action, String> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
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
            .inspect_err(
                |error| tracing::warn!(path = %path.display(), %error, "file reveal failed"),
            )
            .is_ok()
    }

    #[cfg(unix)]
    {
        use gio::prelude::DBusProxyExt;
        use glib::variant::ToVariant;

        let Ok(file) = std::fs::File::open(path).inspect_err(|error| {
            tracing::warn!(path = %path.display(), %error, "file reveal fd open failed");
        }) else {
            return false;
        };
        let fd_list = gio::UnixFDList::from_array([file]);
        let options = glib::VariantDict::default();
        if let Some(token) = activation_token {
            options.insert("activation_token", token);
        }
        let parameters = ("", glib::variant::Handle::from(0), options).to_variant();
        gio::DBusProxy::for_bus_sync(
            gio::BusType::Session,
            gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES
                | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS,
            None,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.OpenURI",
            gio::Cancellable::NONE,
        )
        .and_then(|proxy| {
            proxy.call_with_unix_fd_list_sync(
                "OpenDirectory",
                Some(&parameters),
                gio::DBusCallFlags::NONE,
                -1,
                Some(&fd_list),
                gio::Cancellable::NONE,
            )
        })
        .inspect_err(|error| {
            tracing::warn!(path = %path.display(), %error, "file reveal portal failed");
        })
        .is_ok()
    }
}
