use std::path::{Path, PathBuf};

use objc2::{ClassType, rc::Retained};
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{NSArray, NSURL};

pub fn pasteboard_file_urls(pasteboard: &NSPasteboard) -> Vec<Retained<NSURL>> {
    // NSURL lets AppKit perform percent decoding and preserve file-system paths.
    unsafe {
        pasteboard.readObjectsForClasses_options(&NSArray::from_slice(&[NSURL::class()]), None)
    }
    .map(|objects| {
        objects
            .iter()
            .filter_map(|object| object.downcast::<NSURL>().ok())
            .filter(|url| url.isFileURL())
            .collect()
    })
    .unwrap_or_default()
}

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
