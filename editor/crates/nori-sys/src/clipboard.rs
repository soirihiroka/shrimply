use std::{
    io::Write,
    process::{Command, Stdio},
};

#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;
#[cfg(target_os = "linux")]
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
#[cfg(target_os = "linux")]
const TIMED_OUT: &str = "Clipboard owner did not respond";

#[cfg(target_os = "linux")]
pub use wayland::{DragPhase, FileDrag, FileDrop, FileReader, PendingPng, attach};

/// Claim Wayland clipboard ownership immediately under the active click/key serial
/// so asynchronous PNG encoding still succeeds after button release or focus changes.
#[cfg(target_os = "linux")]
pub fn reserve_png() -> Result<Option<PendingPng>, String> {
    if wayland::is_attached() {
        return wayland::reserve_png().map(Some);
    }
    Ok(None)
}

pub fn copy(text: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if wayland::is_attached() {
            return wayland::copy_text(text);
        }
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let mut copy = Command::new("wl-copy");
            copy.args(["--type", "text/plain;charset=utf-8"]);
            return pipe(copy, text.as_bytes());
        }
        x11::publish(x11::Payload::Text(text.as_bytes().to_vec())).map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        pipe(Command::new("pbcopy"), text.as_bytes())
    }
    #[cfg(windows)]
    {
        let unicode: Vec<u8> = [0xfeff_u16]
            .into_iter()
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        pipe(Command::new("clip.exe"), &unicode)
    }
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

fn output_text(mut paste: Command) -> Result<String, String> {
    let result = paste.output().map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err("Clipboard paste failed".into());
    }
    String::from_utf8(result.stdout).map_err(|error| error.to_string())
}

pub fn paste() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let (mime, bytes) = if wayland::is_attached() {
            wayland::receive(MAX_TEXT_BYTES, true)?
        } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let mut paste = Command::new("wl-paste");
            paste.args(["--no-newline", "--type", "text"]);
            return output_text(paste);
        } else {
            x11::read(MAX_TEXT_BYTES, true).map_err(|e| e.to_string())?
        };
        decode_text(&mime, bytes)
    }
    #[cfg(target_os = "macos")]
    {
        output_text(Command::new("pbpaste"))
    }
    #[cfg(windows)]
    {
        let mut paste = Command::new("powershell.exe");
        paste.args([
            "-NoProfile",
            "-Command",
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Clipboard -Raw",
        ]);
        output_text(paste)
    }
}

/// Transfer an encoded image to the native clipboard. May block on the host.
pub fn copy_png(png: Vec<u8>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if wayland::is_attached() {
            return wayland::copy_png(png);
        }
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let mut copy = Command::new("wl-copy");
            copy.args(["--type", "image/png"]);
            return pipe(copy, &png);
        }
        x11::publish(x11::Payload::Png(png)).map_err(|e| e.to_string())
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
fn text_rank(mime: &str) -> Option<u8> {
    match mime {
        "text/plain;charset=utf-8" | "UTF8_STRING" => Some(3),
        "text/plain" | "TEXT" => Some(4),
        "STRING" => Some(5),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn preferred<'a>(
    formats: impl Iterator<Item = &'a str>,
    text_only: bool,
) -> Result<&'a str, &'static str> {
    formats
        .filter_map(|mime| {
            let rank = if text_only {
                text_rank(mime)?
            } else {
                match mime {
                    "x-special/gnome-copied-files" | "text/uri-list" => 0,
                    "image/png" => 1,
                    other if other.starts_with("image/") => 2,
                    _ => text_rank(mime)?,
                }
            };
            Some((rank, mime))
        })
        .min_by_key(|&(rank, _)| rank)
        .map(|(_, mime)| mime)
        .ok_or(EMPTY)
}

#[cfg(target_os = "linux")]
fn decode_text(mime: &str, bytes: Vec<u8>) -> Result<String, String> {
    if mime == "STRING" {
        return Ok(bytes.into_iter().map(char::from).collect());
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn decode(mime: &str, bytes: Vec<u8>) -> Result<Content, String> {
    if mime.starts_with("image/") {
        return Ok(Content::Image(bytes));
    }
    let text = decode_text(mime, bytes)?;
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
    let (mime, bytes) = if wayland::is_attached() {
        wayland::receive(limit, false)?
    } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let offered = read_command(Command::new("wl-paste").arg("--list-types"), 64 * 1024)?;
        let offered = std::str::from_utf8(&offered).map_err(|e| e.to_string())?;
        let mime = preferred(offered.lines(), false)?;
        let bytes = read_command(
            Command::new("wl-paste").args(["--no-newline", "--type", mime]),
            limit,
        )?;
        (mime.to_owned(), bytes)
    } else {
        x11::read(limit, false).map_err(|e| e.to_string())?
    };
    decode(&mime, bytes)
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
