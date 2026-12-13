//! Native file selection. Keep the parent alive until the platform releases
//! the handle. Send results to the requesting window through its event loop.
#[cfg(target_os = "android")]
#[path = "../../../../packaging/android-nori/system.rs"]
pub mod android;
#[cfg(target_os = "android")]
pub use android::{FileDialog, choose_file, clipboard};
#[cfg(not(target_os = "android"))]
pub mod clipboard;
#[cfg(not(target_os = "android"))]
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
#[cfg(not(target_os = "android"))]
pub use rfd::AsyncFileDialog as FileDialog;
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::Arc;

pub enum Selection {
    Open,
    #[cfg(target_os = "macos")]
    FileOrFolder,
    Folder,
    Save,
}

#[cfg(not(target_os = "android"))]
pub async fn choose_file(
    dialog: FileDialog,
    parent: Arc<impl HasWindowHandle + HasDisplayHandle + 'static>,
    selection: Selection,
) -> Option<PathBuf> {
    let dialog = dialog.set_parent(&*parent);
    let file = match selection {
        #[cfg(target_os = "macos")]
        Selection::FileOrFolder => dialog.pick_file_or_folder().await,
        Selection::Open => dialog.pick_file().await,
        Selection::Folder => dialog.pick_folder().await,
        Selection::Save => dialog.save_file().await,
    };
    file.map(|file| file.path().to_owned())
}

/// Directory model for hosts without a native mixed file and folder picker.
/// Keep the actual OS paths separate from their display strings.
pub struct PathEntry {
    pub path: PathBuf,
    pub folder: bool,
}

pub fn directory(path: &std::path::Path) -> std::io::Result<Vec<PathEntry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        let kind = if kind.is_symlink() {
            let Ok(target) = path.metadata() else {
                continue;
            };
            target.file_type()
        } else {
            kind
        };
        if kind.is_dir() || kind.is_file() {
            entries.push(PathEntry {
                path,
                folder: kind.is_dir(),
            });
        }
    }
    entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.path.cmp(&b.path)));
    Ok(entries)
}
