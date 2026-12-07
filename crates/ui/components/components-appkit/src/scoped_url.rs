use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2_foundation::NSURL;

pub struct ScopedUrl {
    url: Retained<NSURL>,
    path: PathBuf,
    scoped: bool,
}

impl ScopedUrl {
    pub fn new(url: Retained<NSURL>) -> Result<Self, String> {
        let path = url
            .to_file_path()
            .ok_or("Only local files can be imported")?;
        let scoped = unsafe { url.startAccessingSecurityScopedResource() };
        Ok(Self { url, path, scoped })
    }
}

impl Clone for ScopedUrl {
    fn clone(&self) -> Self {
        let scoped = unsafe { self.url.startAccessingSecurityScopedResource() };
        Self {
            url: self.url.clone(),
            path: self.path.clone(),
            scoped,
        }
    }
}

impl AsRef<Path> for ScopedUrl {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedUrl {
    fn drop(&mut self) {
        if self.scoped {
            unsafe { self.url.stopAccessingSecurityScopedResource() };
        }
    }
}
