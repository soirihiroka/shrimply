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
    let (copy, _) = commands();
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
    pipe(copy, bytes)
}

fn pipe(mut copy: Command, bytes: &[u8]) -> Result<(), String> {
    let mut child = copy
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let written = child
        .stdin
        .take()
        .ok_or("Open clipboard stdin")?
        .write_all(bytes);
    let status = child.wait().map_err(|error| error.to_string())?;
    written.map_err(|error| error.to_string())?;
    status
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

#[cfg(target_os = "linux")]
mod x11;

/// Transfer an encoded image to the native clipboard. May block on the host.
pub fn copy_png(png: Vec<u8>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return x11::publish(png).map_err(|e| e.to_string());
        }
        let mut copy = Command::new("wl-copy");
        copy.args(["--type", "image/png"]);
        pipe(copy, &png)
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
        use objc2_foundation::NSData;
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        pasteboard
            .setData_forType(Some(&NSData::with_bytes(&png)), unsafe {
                NSPasteboardTypePNG
            })
            .then_some(())
            .ok_or_else(|| "Could not copy PNG to the pasteboard".into())
    }
    #[cfg(windows)]
    {
        let mut copy = Command::new("powershell.exe");
        copy.args([
            "-NoProfile",
            "-STA",
            "-Command",
            r#"
            $ErrorActionPreference = 'Stop'
            Add-Type -AssemblyName System.Windows.Forms
            $stream = New-Object System.IO.MemoryStream
            [Console]::OpenStandardInput().CopyTo($stream)
            $stream.Position = 0
            $image = [System.Drawing.Image]::FromStream($stream)
            [System.Windows.Forms.Clipboard]::SetImage($image)
        "#,
        ]);
        pipe(copy, &png)
    }
}

/// The richest supported representation offered by the clipboard owner.
pub enum Content {
    FileUrls(String),
    Image(Vec<u8>),
    Text(String),
}

const TOO_LARGE: &str = "Clipboard content exceeds the size limit";
const EMPTY: &str = "No supported clipboard content";

#[cfg(target_os = "linux")]
fn preferred<'a>(formats: impl Iterator<Item = &'a str>) -> Result<&'a str, &'static str> {
    formats
        .filter_map(|mime| {
            let rank = match mime {
                "x-special/gnome-copied-files" | "text/uri-list" => 0,
                "image/png" => 1,
                other if other.starts_with("image/") => 2,
                "text/plain;charset=utf-8" | "UTF8_STRING" => 3,
                "text/plain" | "TEXT" => 4,
                "STRING" => 5,
                _ => return None,
            };
            Some((rank, mime))
        })
        .min_by_key(|&(rank, _)| rank)
        .map(|(_, mime)| mime)
        .ok_or(EMPTY)
}

#[cfg(target_os = "linux")]
fn decode(mime: &str, bytes: Vec<u8>) -> Result<Content, String> {
    if mime.starts_with("image/") {
        return Ok(Content::Image(bytes));
    }
    if mime == "STRING" {
        return Ok(Content::Text(bytes.into_iter().map(char::from).collect()));
    }
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    Ok(match mime {
        "text/uri-list" | "x-special/gnome-copied-files" => Content::FileUrls(text),
        _ => Content::Text(text),
    })
}

#[cfg(any(target_os = "linux", windows))]
fn read_command(command: &mut Command, limit: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    let result = child
        .stdout
        .take()
        .expect("piped stdout")
        .take(limit.saturating_add(1) as u64)
        .read_to_end(&mut bytes);
    if result.is_err() || bytes.len() > limit {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    result.map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(TOO_LARGE.into());
    }
    if !status.success() {
        return Err("Clipboard read failed".into());
    }
    Ok(bytes)
}

/// Read a file list, image or text on a worker. The limit is in bytes.
#[cfg(target_os = "linux")]
pub fn read(limit: usize) -> Result<Content, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        let (mime, bytes) = x11::read(limit).map_err(|e| e.to_string())?;
        return decode(&mime, bytes);
    }
    let offered = read_command(Command::new("wl-paste").arg("--list-types"), 64 * 1024)?;
    let offered = std::str::from_utf8(&offered).map_err(|e| e.to_string())?;
    let mime = preferred(offered.lines())?;
    let bytes = read_command(
        Command::new("wl-paste").args(["--no-newline", "--type", mime]),
        limit,
    )?;
    decode(mime, bytes)
}

#[cfg(target_os = "macos")]
pub fn read(limit: usize) -> Result<Content, String> {
    use objc2_app_kit::{
        NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeString,
        NSPasteboardTypeTIFF,
    };
    let board = NSPasteboard::generalPasteboard();
    if let Some(items) = board.pasteboardItems() {
        let mut urls = String::new();
        for item in items.iter() {
            if let Some(url) = item.stringForType(unsafe { NSPasteboardTypeFileURL }) {
                urls.push_str(&url.to_string());
                urls.push('\n');
                if urls.len() > limit {
                    return Err(TOO_LARGE.into());
                }
            }
        }
        if !urls.is_empty() {
            return Ok(Content::FileUrls(urls));
        }
    }
    for kind in unsafe { [NSPasteboardTypePNG, NSPasteboardTypeTIFF] } {
        if let Some(data) = board.dataForType(kind) {
            if data.len() > limit {
                return Err(TOO_LARGE.into());
            }
            return Ok(Content::Image(data.to_vec()));
        }
    }
    let text = board
        .stringForType(unsafe { NSPasteboardTypeString })
        .ok_or(EMPTY)?
        .to_string();
    if text.len() > limit {
        return Err(TOO_LARGE.into());
    }
    Ok(Content::Text(text))
}

#[cfg(windows)]
pub fn read(limit: usize) -> Result<Content, String> {
    // Keep binary image data off the PowerShell text pipeline.
    let mut paste = Command::new("powershell.exe");
    paste.args([
        "-NoProfile",
        "-STA",
        "-Command",
        r#"
        $ErrorActionPreference = 'Stop'
        Add-Type -AssemblyName System.Windows.Forms
        $clip = [System.Windows.Forms.Clipboard]
        $out = [Console]::OpenStandardOutput()
        if ($clip::ContainsFileDropList()) {
            $out.WriteByte(1)
            $text = ($clip::GetFileDropList() | ForEach-Object { ([uri]$_).AbsoluteUri }) -join "`n"
        } elseif ($clip::ContainsImage()) {
            $out.WriteByte(2)
            $stream = New-Object System.IO.MemoryStream
            $clip::GetImage().Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
            $stream.WriteTo($out)
            exit 0
        } elseif ($clip::ContainsText()) {
            $out.WriteByte(3)
            $text = $clip::GetText()
        } else { exit 0 }
        $bytes = [Text.Encoding]::UTF8.GetBytes($text)
        $out.Write($bytes, 0, $bytes.Length)
    "#,
    ]);
    let mut bytes = read_command(&mut paste, limit.saturating_add(1))?;
    if bytes.is_empty() {
        return Err(EMPTY.into());
    }
    let kind = bytes.remove(0);
    if kind == 2 {
        return Ok(Content::Image(bytes));
    }
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    match kind {
        1 => Ok(Content::FileUrls(text)),
        3 => Ok(Content::Text(text)),
        _ => Err(EMPTY.into()),
    }
}
