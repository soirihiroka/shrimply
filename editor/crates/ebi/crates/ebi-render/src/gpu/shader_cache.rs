//! Bounded persistent disk cache for baked Ebi `ShaderTexture` RGBA8 pixels.
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

const MAGIC: &[u8; 8] = b"EBISHDR\0";
const TRAILER_BYTES: usize = 16;
const CACHE_VERSION: u32 = 1;
const MAX_CACHE_BYTES: u64 = 256 * 1024 * 1024;
const TRIM_INTERVAL: u64 = 32;
const TOUCH_INTERVAL: Duration = Duration::from_secs(60);
const STALE_TMP_AGE: Duration = Duration::from_secs(300);

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
static WRITE_COUNT: AtomicU64 = AtomicU64::new(0);
static WRITTEN_BYTES: AtomicU64 = AtomicU64::new(0);

fn cache_dir() -> Option<PathBuf> {
    ika::gpu::wgpu_util::default_pipeline_cache_dir()
        .and_then(|dir| dir.parent().map(|parent| parent.join("ebi-shaders")))
}

pub(super) fn key(wgsl: &str, size: [u32; 2], inputs: &[f32]) -> String {
    let mut payload = Vec::with_capacity(16 + std::mem::size_of_val(inputs) + wgsl.len());
    payload.extend_from_slice(&CACHE_VERSION.to_le_bytes());
    payload.extend_from_slice(&size[0].to_le_bytes());
    payload.extend_from_slice(&size[1].to_le_bytes());
    payload.extend_from_slice(&(inputs.len() as u32).to_le_bytes());
    for value in inputs {
        payload.extend_from_slice(&value.to_bits().to_le_bytes());
    }
    payload.extend_from_slice(wgsl.as_bytes());
    ebi_core::digest(&payload)
}

pub(super) fn get(key: &str, size: [u32; 2]) -> Option<Vec<u8>> {
    let dir = cache_dir()?;
    get_in(&dir, key, size)
}

pub(super) fn put(key: &str, size: [u32; 2], pixels: &[u8]) {
    let Some(dir) = cache_dir() else {
        return;
    };
    put_in(&dir, key, size, pixels, MAX_CACHE_BYTES);
}

fn expected_pixel_bytes(size: [u32; 2]) -> Option<usize> {
    (size[0] as usize)
        .checked_mul(size[1] as usize)?
        .checked_mul(4)
}

fn entry_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.bin"))
}

fn get_in(dir: &Path, key: &str, size: [u32; 2]) -> Option<Vec<u8>> {
    let expected = expected_pixel_bytes(size)?;
    let path = entry_path(dir, key);
    let mut data = fs::read(&path).ok()?;
    if data.len() != expected.checked_add(TRAILER_BYTES)? {
        return None;
    }
    let trailer = &data[expected..];
    if &trailer[..8] != MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(trailer[8..12].try_into().ok()?);
    let height = u32::from_le_bytes(trailer[12..16].try_into().ok()?);
    if [width, height] != size {
        return None;
    }
    touch_throttled(&path);
    data.truncate(expected);
    Some(data)
}

fn put_in(dir: &Path, key: &str, size: [u32; 2], pixels: &[u8], max_bytes: u64) {
    let Some(expected) = expected_pixel_bytes(size) else {
        return;
    };
    let entry_bytes = (expected + TRAILER_BYTES) as u64;
    if pixels.len() != expected || entry_bytes > max_bytes {
        return;
    }
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let mut trailer = [0u8; TRAILER_BYTES];
    trailer[..8].copy_from_slice(MAGIC);
    trailer[8..12].copy_from_slice(&size[0].to_le_bytes());
    trailer[12..16].copy_from_slice(&size[1].to_le_bytes());

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{key}.tmp.{}.{seq}", std::process::id()));
    let path = entry_path(dir, key);
    let write_ok = File::create(&tmp)
        .and_then(|mut file| {
            file.write_all(pixels)?;
            file.write_all(&trailer)
        })
        .is_ok();
    if !write_ok || fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    let count = WRITE_COUNT.fetch_add(1, Ordering::Relaxed);
    let bytes = WRITTEN_BYTES.fetch_add(entry_bytes, Ordering::Relaxed) + entry_bytes;
    if count.is_multiple_of(TRIM_INTERVAL) || bytes >= (max_bytes / 4).max(1) {
        WRITTEN_BYTES.store(0, Ordering::Relaxed);
        trim_dir(dir, max_bytes);
    }
}

fn touch_throttled(path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    let should_touch = meta
        .modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_none_or(|elapsed| elapsed >= TOUCH_INTERVAL);
    if should_touch && let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn trim_dir(dir: &Path, max_bytes: u64) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total = 0u64;
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if path.extension().and_then(|ext| ext.to_str()) != Some("bin") {
            let is_tmp = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains(".tmp."));
            if is_tmp && now.duration_since(modified).unwrap_or_default() >= STALE_TMP_AGE {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        let len = meta.len();
        total = total.saturating_add(len);
        entries.push((path, len, modified));
    }
    if total <= max_bytes {
        return;
    }
    entries.sort_by_key(|(_, _, modified)| *modified);
    for (path, len, _) in entries {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        let k = key("fn main() {}", [2, 2], &[0.5, 1.0]);
        assert!(get_in(dir.path(), &k, [2, 2]).is_none());

        let pixels: Vec<u8> = (0..16).collect();
        put_in(dir.path(), &k, [2, 2], &pixels, MAX_CACHE_BYTES);
        assert_eq!(
            get_in(dir.path(), &k, [2, 2]).as_deref(),
            Some(pixels.as_slice())
        );
        assert!(get_in(dir.path(), &k, [4, 1]).is_none());

        // Corrupt file is ignored cleanly.
        fs::write(entry_path(dir.path(), &k), b"truncated").unwrap();
        assert!(get_in(dir.path(), &k, [2, 2]).is_none());
    }

    #[test]
    fn trim_evicts_oldest_entries_and_stale_temps() {
        let dir = tempfile::tempdir().unwrap();
        let pixels = vec![42u8; 64]; // 4x4 RGBA = 64 bytes -> 80 bytes on disk
        let k1 = key("s1", [4, 4], &[]);
        let k2 = key("s2", [4, 4], &[]);
        let k3 = key("s3", [4, 4], &[]);
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let stale_tmp = dir.path().join("orphan.tmp.1.0");
        fs::write(&stale_tmp, b"partial").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&stale_tmp)
            .unwrap()
            .set_modified(old)
            .unwrap();

        put_in(dir.path(), &k1, [4, 4], &pixels, 200);
        fs::OpenOptions::new()
            .write(true)
            .open(entry_path(dir.path(), &k1))
            .unwrap()
            .set_modified(old)
            .unwrap();
        put_in(dir.path(), &k2, [4, 4], &pixels, 200);
        put_in(dir.path(), &k3, [4, 4], &pixels, 200);
        trim_dir(dir.path(), 170);
        assert!(!stale_tmp.exists());
        assert!(get_in(dir.path(), &k1, [4, 4]).is_none());
        assert!(get_in(dir.path(), &k2, [4, 4]).is_some());
        assert!(get_in(dir.path(), &k3, [4, 4]).is_some());
    }
}
