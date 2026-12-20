use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use shrimply_editing_api::bin_drag::BinFiles;
use shrimply_project_document::project::project_directory;

use super::*;
use crate::import_queue::{BatchId, Destination, ImportStart};

pub(crate) fn clipboard_directory() -> PathBuf {
    project_directory().join("media/clipboard")
}
pub const MAX_CLIPBOARD_IMAGE_BYTES: usize = 100 * 1024 * 1024;
pub(crate) use shrimply_media_import::OwnedFile;

pub enum ExternalText {
    Text(String),
    ImageUrl(String),
}

pub struct RemuxPrompt {
    pub title: std::borrow::Cow<'static, str>,
    pub body: std::borrow::Cow<'static, str>,
    pub confirm: std::borrow::Cow<'static, str>,
    pub cancel: std::borrow::Cow<'static, str>,
}

pub fn remux_prompt() -> RemuxPrompt {
    RemuxPrompt {
        title: shrimply_i18n::text("Remux MKV/WebM to MP4?"),
        body: shrimply_i18n::text(
            "MP4 is the supported timeline import format. The file can be remuxed losslessly first.",
        ),
        confirm: shrimply_i18n::text("Remux"),
        cancel: shrimply_i18n::text("Cancel"),
    }
}

fn image_url(text: &str) -> Option<&str> {
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with("https://") || line.starts_with("http://"))
}

pub fn classify_external_text(text: String) -> ExternalText {
    image_url(&text)
        .map(str::to_owned)
        .map_or(ExternalText::Text(text), ExternalText::ImageUrl)
}

pub fn validate_dropped_files(paths: &[PathBuf]) -> Result<Vec<import::FileKind>, String> {
    if paths.is_empty() {
        return Err("drop contains no files".into());
    }
    paths
        .iter()
        .map(|path| match import::file_kind(path) {
            None => Err(format!("{} has an unsupported file type", path.display())),
            Some(import::FileKind::Vtt) => {
                Err("VTT files must be imported through a caption track".into())
            }
            Some(kind) => Ok(kind),
        })
        .collect()
}

/// URI lists can contain comments and GNOME's copy/cut operation header.
pub fn uri_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let url = url::Url::parse(line.trim()).ok()?;
            (url.scheme() == "file")
                .then(|| url.to_file_path().ok())
                .flatten()
        })
        .collect()
}

/// Staged data belongs to this paste until the import queue accepts it.
/// Never take ownership of a file supplied by the clipboard owner.
pub enum ClipboardContent {
    Text(String),
    Files {
        paths: Vec<PathBuf>,
        owned: Vec<OwnedFile>,
    },
}

impl ClipboardContent {
    pub fn image(bytes: &[u8]) -> Result<Self, String> {
        let file = store_clipboard_image(&clipboard_directory(), bytes)?;
        Ok(Self::Files {
            paths: vec![file.path().to_owned()],
            owned: vec![file],
        })
    }

    pub fn text(text: String, file_list: bool) -> Result<Self, String> {
        let mut paths = uri_paths(&text);
        if paths.is_empty() && (!file_list || image_url(&text).is_some()) {
            return Ok(Self::Text(text));
        }
        if file_list {
            paths.retain(|path| crate::import::file_kind(path).is_some());
        }
        Self::files(paths)
    }

    pub fn files(mut paths: Vec<PathBuf>) -> Result<Self, String> {
        validate_dropped_files(&paths)?;
        let mut owned = Vec::new();
        for path in &mut paths {
            if let Some(staged) = store_clipboard_visual_file(path)? {
                *path = staged.path().to_owned();
                owned.push(staged);
            }
        }
        Ok(Self::Files { paths, owned })
    }
}

pub(crate) fn store_clipboard_image(directory: &Path, bytes: &[u8]) -> Result<OwnedFile, String> {
    validate_clipboard_image_length(bytes.len())?;
    let invalid = |error| format!("clipboard image is invalid: {error}");
    let extension = match ika::image::codecs::probe_extension(bytes).map_err(invalid)? {
        Some(extension) => extension,
        None => {
            ika::media::prepare(bytes).map_err(invalid)?;
            "svg"
        }
    };
    store_clipboard_bytes(directory, bytes, extension)
}

fn validate_clipboard_image_length(length: usize) -> Result<(), String> {
    if length == 0 {
        return Err("clipboard image is empty".into());
    }
    if length > MAX_CLIPBOARD_IMAGE_BYTES {
        return Err("clipboard image is larger than 100 MiB".into());
    }
    Ok(())
}

fn store_clipboard_visual_file(path: &Path) -> Result<Option<OwnedFile>, String> {
    use crate::import::VisualMediaKind;
    let Some(kind) = crate::import::image_kind(path) else {
        return Ok(None);
    };
    if kind == VisualMediaKind::LayeredImage {
        return Ok(None);
    }
    let directory = clipboard_directory();
    if path.starts_with(&directory) {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|error| {
            format!(
                "could not open clipboard visual {}: {error}",
                path.display()
            )
        })?
        .take((MAX_CLIPBOARD_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            format!(
                "could not read clipboard visual {}: {error}",
                path.display()
            )
        })?;
    if matches!(
        kind,
        VisualMediaKind::Image | VisualMediaKind::Gif | VisualMediaKind::Svg
    ) {
        return store_clipboard_image(&directory, &bytes).map(Some);
    }
    validate_clipboard_image_length(bytes.len())?;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or("clipboard visual file has no extension")?;
    store_clipboard_bytes(&directory, &bytes, extension).map(Some)
}

fn store_clipboard_bytes(
    directory: &Path,
    bytes: &[u8],
    extension: &str,
) -> Result<OwnedFile, String> {
    fs::create_dir_all(directory)
        .map_err(|error| format!("could not create clipboard media directory: {error}"))?;
    let file = OwnedFile::new(directory.join(format!("{}.{}", uuid::Uuid::new_v4(), extension)));
    fs::write(file.path(), bytes)
        .map_err(|error| format!("could not store clipboard image: {error}"))?;
    Ok(file)
}

impl crate::scene::Scene {
    pub fn paste_content(
        &mut self,
        paste: &crate::scene::ClipboardPaste,
        content: ClipboardContent,
    ) -> Result<Option<ImportStart>, String> {
        match content {
            ClipboardContent::Text(text) => {
                self.paste_text_at(paste, text)?;
                Ok(None)
            }
            ClipboardContent::Files { paths, owned } => {
                let placement = self.check_paste(paste)?;
                let destination =
                    crate::import_queue::destination(&self.project.borrow(), placement);
                self.enqueue_files(paths, owned, destination).map(Some)
            }
        }
    }

    pub fn enqueue_external_files(
        &mut self,
        paths: Vec<PathBuf>,
        destination: Destination,
    ) -> Result<ImportStart, String> {
        self.enqueue_files(paths, Vec::new(), destination)
    }

    pub fn external_files_destination(&self, point: Vec2) -> Result<Destination, String> {
        let placement = self
            .external_drop_placement(point)
            .ok_or("files cannot be inserted at this timeline position")?;
        let mut destination = crate::import_queue::destination(&self.project.borrow(), placement);
        // Keep active requests alive until the import queue can join them after path validation.
        destination.preview_inspections = self.pending_file_inspections();
        Ok(destination)
    }

    fn enqueue_files(
        &mut self,
        paths: Vec<PathBuf>,
        files: Vec<OwnedFile>,
        destination: Destination,
    ) -> Result<ImportStart, String> {
        self.external.imports.enqueue_destination(
            paths,
            files,
            destination,
            self.default_visual_duration(),
        )
    }

    pub fn confirm_import_remux(&mut self, batch: BatchId, accepted: bool) -> Result<(), String> {
        self.external.imports.confirm_remux(batch, accepted)
    }

    /// Finish accepted file drops even while the timeline surface is detached.
    pub fn poll_external_content(&mut self) -> bool {
        let mut changed = self.poll_file_preview();
        while let Some(completion) = {
            let mut project = self.project.borrow_mut();
            self.external.imports.poll(&mut project, self.wake.as_ref())
        } {
            match crate::import::finish_track_import(&self.player, &self.selection, completion) {
                Ok(()) => changed = true,
                Err(error) => self.pending_errors.push_back(error),
            }
        }
        changed
    }

    pub fn drop_bin_files(&mut self, files: BinFiles, point: Vec2) -> Result<(), String> {
        let preparation = self.take_project_file_inspection(&files);
        self.clear_drop_preview();
        if !files.is_current() {
            return Err("Files belong to a different project".into());
        }
        let destination = self.external_files_destination(point)?;
        self.external.imports.enqueue_project_files(
            files,
            destination,
            self.default_visual_duration(),
            preparation,
        );
        Ok(())
    }
}
