//! Keep the generated file available to native font maps for the process lifetime.
use std::{io::Write, path::Path, sync::OnceLock};
use tempfile::NamedTempFile;
#[path = "fixture.rs"]
mod fixture;
pub(super) use fixture::bytes;

pub(super) fn path() -> &'static Path {
    static FILE: OnceLock<NamedTempFile> = OnceLock::new();
    FILE.get_or_init(|| {
        let mut file = NamedTempFile::with_suffix(".ttf").unwrap();
        file.write_all(&bytes()).unwrap();
        file
    })
    .path()
}
