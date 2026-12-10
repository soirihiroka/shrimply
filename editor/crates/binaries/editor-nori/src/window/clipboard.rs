use std::{
    io::Write,
    process::{Command, Stdio},
};

fn commands() -> (Command, Command) {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let mut copy = Command::new("wl-copy");
            copy.args(["--type", "text/plain;charset=utf-8"]);
            let mut paste = Command::new("wl-paste");
            paste.args(["--no-newline", "--type", "text"]);
            (copy, paste)
        } else {
            let mut copy = Command::new("xsel");
            copy.args(["--clipboard", "--input"]);
            let mut paste = Command::new("xsel");
            paste.args(["--clipboard", "--output"]);
            (copy, paste)
        }
    }
    #[cfg(target_os = "macos")]
    {
        (Command::new("pbcopy"), Command::new("pbpaste"))
    }
    #[cfg(windows)]
    {
        let copy = Command::new("clip.exe");
        let mut paste = Command::new("powershell.exe");
        paste.args([
            "-NoProfile",
            "-Command",
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Clipboard -Raw",
        ]);
        (copy, paste)
    }
}

pub fn copy(text: &str) -> Result<(), String> {
    let (mut copy, _) = commands();
    #[cfg(windows)]
    let unicode: Vec<u8> = [0xfeff_u16]
        .into_iter()
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    #[cfg(windows)]
    let bytes = &unicode;
    #[cfg(not(windows))]
    let bytes = text.as_bytes();
    let mut child = copy
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    child
        .stdin
        .take()
        .ok_or("Open clipboard stdin")?
        .write_all(bytes)
        .map_err(|error| error.to_string())?;
    child
        .wait()
        .map_err(|error| error.to_string())?
        .success()
        .then_some(())
        .ok_or_else(|| "Clipboard copy failed".into())
}

pub fn paste() -> Result<String, String> {
    let (_, mut paste) = commands();
    let result = paste.output().map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err("Clipboard paste failed".into());
    }
    String::from_utf8(result.stdout).map_err(|error| error.to_string())
}
