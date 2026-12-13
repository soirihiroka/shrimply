use std::ffi::CString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use shrimply_project_document::project::Project;

pub(crate) fn temporary_sibling(path: &Path) -> Result<tempfile::TempPath, std::io::Error> {
    tempfile::Builder::new()
        .prefix(".shrimply-export-")
        .tempfile_in(destination_directory(path))
        .map(tempfile::NamedTempFile::into_temp_path)
}

/// Publish only a complete PNG, keeping the previous file on cancellation or error.
pub fn save_frame(path: &Path, png: &[u8], cancelled: &AtomicBool) -> Result<(), String> {
    let mut file = tempfile::Builder::new()
        .prefix(".shrimply-frame-")
        .tempfile_in(destination_directory(path))
        .map_err(|error| format!("Could not prepare frame export: {error}"))?;
    file.write_all(png)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|error| format!("Could not write the frame: {error}"))?;
    if cancelled.load(Ordering::Acquire) {
        return Err("Frame capture cancelled".into());
    }
    file.persist(path)
        .map_err(|error| format!("Could not save the frame: {error}"))?;
    Ok(())
}

pub(crate) fn destination_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub(crate) fn needs_global_header(container: &str) -> Result<bool, String> {
    use ffmpeg_next::sys;
    let name = CString::new(container).map_err(|error| error.to_string())?;
    let format = unsafe { sys::av_guess_format(name.as_ptr(), std::ptr::null(), std::ptr::null()) };
    if format.is_null() {
        return Err(format!("FFmpeg output format {container} is unavailable"));
    }
    Ok(unsafe { (*format).flags & sys::AVFMT_GLOBALHEADER != 0 })
}

pub fn default_filename(project: &Project, extension: &str) -> String {
    let base = strip_human_timestamp_suffix(project.name.trim());
    let base = if base.is_empty() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or(0);
        format!("project_{ts}")
    } else {
        base
    };
    format!("{base}.{extension}")
}

pub fn ensure_extension(mut path: PathBuf, extension: &str) -> PathBuf {
    if !path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
    {
        path.set_extension(extension);
    }
    path
}

fn digits_pattern(parts: &[&str], lens: &[usize]) -> bool {
    parts.len() == lens.len()
        && parts
            .iter()
            .zip(lens)
            .all(|(p, &len)| p.len() == len && p.bytes().all(|b| b.is_ascii_digit()))
}

fn strip_human_timestamp_suffix(name: &str) -> String {
    let mut candidate = name.trim().to_string();
    loop {
        if let Some((prefix, suffix)) = candidate.rsplit_once('_') {
            let segs: Vec<_> = suffix.split('-').collect();
            if digits_pattern(&segs, &[2, 2, 2])
                || digits_pattern(&segs, &[4, 2, 2])
                || digits_pattern(&[suffix], &[6])
                || digits_pattern(&[suffix], &[8])
            {
                candidate = prefix.to_string();
                continue;
            }
        }
        let parts: Vec<_> = candidate.split('-').collect();
        let drop =
            if parts.len() >= 6 && digits_pattern(&parts[parts.len() - 6..], &[4, 2, 2, 2, 2, 2]) {
                6
            } else if parts.len() >= 3 && digits_pattern(&parts[parts.len() - 3..], &[4, 2, 2]) {
                3
            } else {
                0
            };
        if drop > 0 && parts.len() > drop {
            candidate = parts[..parts.len() - drop].join("-");
            continue;
        }
        break;
    }
    if candidate.is_empty() {
        "project".into()
    } else {
        candidate
    }
}
