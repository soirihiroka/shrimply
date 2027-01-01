use std::path::PathBuf;
use std::process::{Command, Output};
#[cfg(unix)]
use std::{fs, path::Path};

pub(crate) fn managed_by_windows() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::APPMODEL_ERROR_NO_PACKAGE,
            Storage::Packaging::Appx::GetCurrentPackageFullName,
        };
        // MSIX owns the execution alias and the package directory is read-only.
        unsafe { GetCurrentPackageFullName(&mut 0, None) != APPMODEL_ERROR_NO_PACKAGE }
    }
    #[cfg(not(windows))]
    false
}

/// Inspect or install the running distribution's Shrimply and Ebi terminal commands.
pub(crate) fn configure(install: bool) -> Result<Option<String>, String> {
    #[cfg(unix)]
    {
        if let Some(id) = std::env::var_os("FLATPAK_ID") {
            let launcher = if install {
                flatpak_launcher_command(&id)?
            } else {
                String::new()
            };
            let path = output(
                flatpak_host_command("/bin/sh")
                    .args([
                        "-c",
                        include_str!("cli-unix.sh"),
                        "shrimply-cli",
                        if install { "install" } else { "status" },
                        &launcher,
                    ])
                    .output()
                    .map_err(|e| format!("Configure CLI: {e}"))?,
            )?;
            return Ok((!path.is_empty()).then_some(path));
        }
        unix_native(install)
    }
    #[cfg(windows)]
    {
        windows_configure(install)
    }
}

fn output(output: Output) -> Result<String, String> {
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if error.is_empty() {
            format!("CLI setup exited with {}", output.status)
        } else {
            error
        });
    }
    String::from_utf8(output.stdout)
        .map(|value| value.trim().to_owned())
        .map_err(|e| format!("Read CLI setup result: {e}"))
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::env::split_paths(&path_var).find_map(|dir| {
            let candidate = dir.join(name);
            let meta = candidate.metadata().ok()?;
            (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(candidate)
        })
    }
    #[cfg(windows)]
    {
        let exts: Vec<String> = std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect();
        std::env::split_paths(&path_var).find_map(|dir| {
            exts.iter().find_map(|ext| {
                let candidate = dir.join(format!("{name}{ext}"));
                candidate.is_file().then_some(candidate)
            })
        })
    }
}

#[cfg(unix)]
fn unix_native(install: bool) -> Result<Option<String>, String> {
    use std::io::Write;
    use std::os::unix::fs::{MetadataExt, symlink};

    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or("The host HOME directory is not set")?;
    if !home.is_absolute() {
        return Err("The host HOME directory must be absolute".into());
    }
    let bin = home.join(".local/bin");
    let target = bin.join("shrimply");
    if !install {
        let found = if target.symlink_metadata().is_ok() {
            Some(target)
        } else {
            find_on_path("shrimply")
        };
        return Ok(found.map(|p| p.to_string_lossy().into_owned()));
    }
    let launcher = std::env::current_exe()
        .map_err(|e| format!("Locate Shrimply: {e}"))?
        .with_file_name("shrimply");
    #[cfg(target_os = "macos")]
    if launcher
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Err(
            "Move Shrimply.app to Applications and reopen it before installing the CLI".into(),
        );
    }
    if !launcher.is_file() {
        return Err(format!(
            "Shrimply launcher not found: {}",
            launcher.display()
        ));
    }
    if target.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(format!(
            "{} is a directory; it cannot be replaced",
            target.display()
        ));
    }
    let ebi = bin.join("ebi");
    if let Ok(meta) = ebi.symlink_metadata() {
        let valid = meta.file_type().is_symlink()
            && fs::read_link(&ebi).is_ok_and(|dest| dest == Path::new("shrimply"));
        if !valid {
            return Err(format!(
                "{} already exists and does not link to shrimply",
                ebi.display()
            ));
        }
    }
    fs::create_dir_all(&bin).map_err(|e| format!("Configure CLI: {e}"))?;
    let same_file = match (target.metadata(), launcher.metadata()) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    };
    if !same_file {
        let stage = tempfile::tempdir_in(&bin).map_err(|e| format!("Configure CLI: {e}"))?;
        let staged = stage.path().join("shrimply");
        symlink(&launcher, &staged).map_err(|e| format!("Configure CLI: {e}"))?;
        fs::rename(&staged, &target).map_err(|e| format!("Configure CLI: {e}"))?;
    }
    if ebi.symlink_metadata().is_err() {
        symlink("shrimply", &ebi).map_err(|e| format!("Configure CLI: {e}"))?;
    }
    const MARKER: &str = "# Shrimply CLI PATH";
    const SETUP: &str = "\n# Shrimply CLI PATH\ncase \"$PATH\" in \"$HOME/.local/bin\"|\"$HOME/.local/bin\":*) ;; *) export PATH=\"$HOME/.local/bin:$PATH\" ;; esac\n";
    let add_path = |file: PathBuf| -> Result<(), String> {
        if fs::read_to_string(&file).is_ok_and(|c| c.contains(MARKER)) {
            return Ok(());
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
            .map_err(|e| format!("Configure CLI: {e}"))?;
        f.write_all(SETUP.as_bytes())
            .map_err(|e| format!("Configure CLI: {e}"))
    };
    add_path(home.join(".profile"))?;
    add_path(home.join(".bashrc"))?;
    let bash_profile = home.join(".bash_profile");
    let bash_login = home.join(".bash_login");
    if bash_profile.is_file() {
        add_path(bash_profile)?;
    } else if bash_login.is_file() {
        add_path(bash_login)?;
    }
    let zdotdir = std::env::var_os("ZDOTDIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone());
    if find_on_path("zsh").is_some() || zdotdir.join(".zshrc").exists() {
        add_path(zdotdir.join(".zprofile"))?;
        add_path(zdotdir.join(".zshrc"))?;
    }
    let fish_dir = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("fish");
    if find_on_path("fish").is_some() || fish_dir.is_dir() {
        let conf_d = fish_dir.join("conf.d");
        fs::create_dir_all(&conf_d).map_err(|e| format!("Configure CLI: {e}"))?;
        fs::write(
            conf_d.join("shrimply-cli.fish"),
            "# Shrimply CLI PATH\nfish_add_path --prepend --move \"$HOME/.local/bin\"\n",
        )
        .map_err(|e| format!("Configure CLI: {e}"))?;
    }
    Ok(Some(target.to_string_lossy().into_owned()))
}

#[cfg(unix)]
fn flatpak_host_command(program: &str) -> Command {
    let mut command = Command::new("flatpak-spawn");
    command.args(["--host", "--directory=/", program]);
    command
}

#[cfg(unix)]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(unix)]
fn flatpak_launcher(scope: &str, reference: &str) -> String {
    // Resolve the installed reference on every invocation, including after an update.
    // A deployment path, commit, process ID or runtime socket must never be installed here.
    format!(
        "case \"${{0##*/}}\" in ebi) cli=ebi ;; *) cli=shrimply ;; esac\nshrimply_cli_filesystem=\"$PWD:rw\"\n[ \"$PWD\" != / ] || shrimply_cli_filesystem=host\nexec flatpak run {} --command=\"$cli\" --cwd=\"$PWD\" --filesystem=/tmp --filesystem=\"$shrimply_cli_filesystem\" {} \"$@\"",
        quote(scope),
        quote(reference),
    )
}

#[cfg(unix)]
fn flatpak_launcher_command(id: &std::ffi::OsStr) -> Result<String, String> {
    let metadata = fs::read_to_string("/.flatpak-info")
        .map_err(|e| format!("Read Flatpak installation: {e}"))?;
    let (mut section, mut arch, mut branch, mut orig_path, mut app_path) =
        ("", None, None, None, None);
    for line in metadata.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if section == "[Instance]"
            && let Some((key, value)) = line.split_once('=')
        {
            match key {
                "arch" => arch = Some(value),
                "branch" => branch = Some(value),
                "original-app-path" => orig_path = Some(value),
                "app-path" => app_path = Some(value),
                _ => {}
            }
        }
    }
    let arch = arch.ok_or("Flatpak architecture is missing")?;
    let branch = branch.ok_or("Flatpak branch is missing")?;
    let app_path = orig_path
        .or(app_path)
        .ok_or("Flatpak application path is missing")?;
    let deployment = Path::new(app_path)
        .parent()
        .and_then(Path::parent)
        .ok_or("Flatpak application path is invalid")?;
    let reference = format!(
        "{}/{arch}/{branch}",
        id.to_str().ok_or("Flatpak app ID is not UTF-8")?
    );
    let installations = output(
        flatpak_host_command("flatpak")
            .args(["list", "--app", "--columns=installation:full"])
            .output()
            .map_err(|e| format!("List Flatpak installations: {e}"))?,
    )?;
    for installation in installations.lines().map(str::trim) {
        let scope = match installation {
            "user" => "--user".to_owned(),
            "system" => "--system".to_owned(),
            name => format!("--installation={name}"),
        };
        let loc = flatpak_host_command("flatpak")
            .args(["info", &scope, "--show-location", &reference])
            .output()
            .map_err(|e| format!("Locate Flatpak installation: {e}"))?;
        if let Ok(loc) = output(loc)
            && Path::new(&loc).parent() == Some(deployment)
        {
            return Ok(flatpak_launcher(&scope, &reference));
        }
    }
    Err("The running Flatpak installation could not be found on the host".into())
}

#[cfg(windows)]
fn windows_configure(install: bool) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;
    let launcher = std::env::current_exe().map_err(|e| format!("Locate Shrimply: {e}"))?;
    if !install {
        let name = launcher
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("Invalid launcher name")?;
        return Ok(find_on_path(name).map(|p| p.to_string_lossy().into_owned()));
    }
    let path = output(
        Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("cli-windows.ps1"),
            ])
            .env("SHRIMPLY_CLI_LAUNCHER", launcher)
            .creation_flags(CREATE_NO_WINDOW.0)
            .output()
            .map_err(|e| format!("Configure CLI: {e}"))?,
    )?;
    Ok((!path.is_empty()).then_some(path))
}

#[cfg(all(test, unix))]
#[path = "cli/tests.rs"]
mod tests;
