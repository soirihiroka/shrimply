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

    #[cfg(target_os = "macos")]
    {
        let _ = activation_token;
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .is_ok()
    }

    #[cfg(target_os = "android")]
    {
        let _ = (activation_token, path);
        false
    }

    #[cfg(target_os = "linux")]
    {
        use shrimply_local_ipc::portal;
        use std::collections::HashMap;
        use zbus::zvariant::{Fd, Value};

        let Ok(file) = std::fs::File::open(path).inspect_err(|error| {
            tracing::warn!(path = %path.display(), %error, "file reveal fd open failed");
        }) else {
            return false;
        };
        let mut options = HashMap::new();
        if let Some(token) = activation_token {
            options.insert("activation_token", Value::from(token));
        }
        let Ok(runtime) = shrimply_rpc::client_runtime().inspect_err(|error| {
            tracing::warn!(%error, "tokio runtime unavailable for file reveal");
        }) else {
            return false;
        };
        runtime
            .block_on(async {
                let proxy = portal::desktop("org.freedesktop.portal.OpenURI").await?;
                portal::request(&proxy, &mut None, "OpenDirectory", |token| {
                    options.insert("handle_token", Value::from(token));
                    ("", Fd::from(&file), options)
                })
                .await
            })
            .inspect_err(
                |error| tracing::warn!(path = %path.display(), %error, "file reveal portal failed"),
            )
            .is_ok()
    }
}
