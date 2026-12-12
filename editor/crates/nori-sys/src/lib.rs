//! Native file selection. Keep the parent alive until the platform releases
//! the handle. Send results to the requesting window through its event loop.
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
pub use rfd::AsyncFileDialog as FileDialog;
use std::{path::PathBuf, sync::Arc};

pub enum Selection {
    Open,
    #[cfg(target_os = "macos")]
    FileOrFolder,
    Folder,
    Save,
}

pub fn choose_file(
    dialog: FileDialog,
    parent: Arc<impl HasWindowHandle + HasDisplayHandle + Send + Sync + 'static>,
    selection: Selection,
    finish: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let dialog = dialog.set_parent(&*parent);
    let task: std::pin::Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> =
        match selection {
            #[cfg(target_os = "macos")]
            Selection::FileOrFolder => Box::pin(dialog.pick_file_or_folder()),
            Selection::Open => Box::pin(dialog.pick_file()),
            Selection::Folder => Box::pin(dialog.pick_folder()),
            Selection::Save => Box::pin(dialog.save_file()),
        };
    std::thread::spawn(move || {
        let result = pollster::block_on(task);
        finish(result.map(|file| file.path().to_owned()));
        drop(parent);
    });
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
