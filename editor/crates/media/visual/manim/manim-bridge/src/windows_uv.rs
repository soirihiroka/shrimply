use shrimply_resource_pipeline::fingerprint;
use std::{env, fs, io, path::PathBuf};

const VERSION: &str = "0.12.12";
const ARCHIVE_BYTES: usize = 17_558_567;
const ARCHIVE_SHA256: &str = "3d54912924c36e862c14f427d04f2ed70a99e8001d1c30caa101f6d5711626d5";
const UV_SHA256: &str = "efb9599543b26b3ea5adc1649bef69788633d9cc25c6cfd97b799e4dfa0c2cfb";

pub(super) fn executable() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(uv) = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("uv.exe"))
        .find(|path| path.is_file())
    {
        return Ok(uv);
    }

    let directory = shrimply_path_core::cache_directory()?
        .join("uv")
        .join(VERSION);
    fs::create_dir_all(&directory)?;
    let lock = fs::File::create(directory.join("install.lock"))?;
    lock.lock()?;
    let uv = directory.join("uv.exe");
    if uv.is_file() && fingerprint::copy(fs::File::open(&uv)?, io::sink())?.1 == UV_SHA256 {
        return Ok(uv);
    }

    let url = format!(
        "https://github.com/astral-sh/uv/releases/download/{VERSION}/uv-x86_64-pc-windows-msvc.zip"
    );
    let download = shrimply_dependency_queue::defer(url.clone(), async move {
        shrimply_asset::remote::load(&url, ARCHIVE_BYTES).await
    })?;
    if download.fingerprint != ARCHIVE_SHA256 {
        return Err("uv archive checksum mismatch".into());
    }
    let mut archive = zip::ZipArchive::new(io::Cursor::new(download.bytes.as_slice()))?;
    let mut stage = tempfile::NamedTempFile::new_in(&directory)?;
    let (_, digest) = fingerprint::copy(archive.by_name("uv.exe")?, &mut stage)?;
    if digest != UV_SHA256 {
        return Err("uv executable checksum mismatch".into());
    }
    stage.persist(&uv)?;
    Ok(uv)
}
