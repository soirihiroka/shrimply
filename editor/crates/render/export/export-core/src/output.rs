use shrimply_project_document::project::Project;
#[cfg(not(target_arch = "wasm32"))]
use std::ffi::CString;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(target_arch = "wasm32"))]
fn temporary_file(path: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    tempfile::Builder::new()
        .prefix(".shrimply-export-")
        .tempfile_in(destination_directory(path))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn temporary_sibling(path: &Path) -> std::io::Result<tempfile::TempPath> {
    temporary_file(path).map(tempfile::NamedTempFile::into_temp_path)
}

/// Publish only a complete export, keeping the previous file on cancellation or error.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_bytes(path: &Path, bytes: &[u8], cancelled: &AtomicBool) -> Result<(), String> {
    let mut file = temporary_file(path).map_err(|e| format!("Could not prepare export: {e}"))?;
    file.write_all(bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|e| format!("Could not write the export: {e}"))?;
    if cancelled.load(Ordering::Acquire) {
        return Err("Export cancelled".into());
    }
    file.persist(path)
        .map(|_| ())
        .map_err(|e| format!("Could not save the export: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn destination_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn needs_global_header(container: &str) -> Result<bool, String> {
    use ffmpeg_next::sys;
    let name = CString::new(container).map_err(|e| e.to_string())?;
    let format = unsafe { sys::av_guess_format(name.as_ptr(), std::ptr::null(), std::ptr::null()) };
    if format.is_null() {
        return Err(format!("FFmpeg output format {container} is unavailable"));
    }
    Ok(unsafe { (*format).flags & sys::AVFMT_GLOBALHEADER != 0 })
}

pub fn default_filename(project: &Project, extension: &str) -> String {
    format!(
        "{}.{extension}",
        strip_timestamp_suffix(project.name.trim())
    )
}

pub fn ensure_extension(mut path: PathBuf, extension: &str) -> PathBuf {
    if !path
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case(extension))
    {
        path.set_extension(extension);
    }
    path
}

fn digits(parts: &[&str], lens: &[usize]) -> bool {
    parts.len() == lens.len()
        && parts
            .iter()
            .zip(lens)
            .all(|(p, &len)| p.len() == len && p.bytes().all(|b| b.is_ascii_digit()))
}

fn strip_timestamp_suffix(name: &str) -> String {
    let mut s = name.trim().to_string();
    loop {
        if let Some((prefix, suffix)) = s.rsplit_once('_') {
            let segs: Vec<_> = suffix.split('-').collect();
            if [&[2, 2, 2][..], &[4, 2, 2]]
                .iter()
                .any(|l| digits(&segs, l))
                || [6, 8].iter().any(|&l| digits(&[suffix], &[l]))
            {
                s = prefix.to_string();
                continue;
            }
        }
        let parts: Vec<_> = s.split('-').collect();
        let drop = [(&[4, 2, 2, 2, 2, 2][..]), &[4, 2, 2]]
            .into_iter()
            .find(|l| parts.len() > l.len() && digits(&parts[parts.len() - l.len()..], l))
            .map_or(0, |l| l.len());
        if drop > 0 {
            s = parts[..parts.len() - drop].join("-");
            continue;
        }
        break;
    }
    if s.is_empty() { "project".into() } else { s }
}
