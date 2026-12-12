//! Native file selection. Keep the parent alive until the platform releases
//! the handle. Send results to the requesting window through its event loop.
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
pub use rfd::AsyncFileDialog as FileDialog;
use std::{path::PathBuf, sync::Arc};

pub enum Selection {
    Open,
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
