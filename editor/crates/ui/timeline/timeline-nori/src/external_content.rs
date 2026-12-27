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

#[cfg(not(target_os = "android"))]
mod link;
#[cfg(not(target_os = "android"))]
pub use link::MediaLink;

fn is_pixabay_page(url: &url::Url) -> bool {
    matches!(url.host_str(), Some("pixabay.com" | "www.pixabay.com"))
        && !url.path().starts_with("/get/")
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

/// A file offer may be valid for a path field or the launcher even when the
/// timeline rejects it. Keep classification paired with the original order.
pub struct OfferedFiles {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) kinds: Result<Box<[import::FileKind]>, String>,
}

impl OfferedFiles {
    pub fn new(paths: Vec<PathBuf>) -> Result<Self, String> {
        if paths.is_empty() {
            return Err("Drop contains no local files".into());
        }
        let kinds = paths.iter().map(|path| Self::timeline_kind(path)).collect();
        Ok(Self { paths, kinds })
    }

    fn timeline_kind(path: &Path) -> Result<import::FileKind, String> {
        match import::file_kind(path) {
            None => Err(format!("{} has an unsupported file type", path.display())),
            Some(import::FileKind::Vtt) => {
                Err("VTT files must be imported through a caption track".into())
            }
            Some(kind) => Ok(kind),
        }
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn into_paths(self) -> Vec<PathBuf> {
        self.paths
    }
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
        files: OfferedFiles,
        owned: Vec<OwnedFile>,
    },
}

impl ClipboardContent {
    pub fn image(bytes: &[u8]) -> Result<Self, String> {
        let file = store_clipboard_image(&clipboard_directory(), bytes)?;
        Ok(Self::Files {
            files: OfferedFiles::new(vec![file.path().to_owned()])?,
            owned: vec![file],
        })
    }

    pub fn text(text: String, file_list: bool) -> Result<Self, String> {
        let mut paths = uri_paths(&text);
        if paths.is_empty() {
            if !file_list {
                return Ok(Self::Text(text));
            }
            // URI lists may include comments or a desktop copy/cut header.
            if let Some(url) = text
                .lines()
                .map(str::trim)
                .find(|line| shrimply_asset::remote::is_url(line))
            {
                return Ok(Self::Text(url.to_owned()));
            }
        }
        if file_list {
            paths.retain(|path| crate::import::file_kind(path).is_some());
        }
        Self::files(paths)
    }

    pub fn files(paths: Vec<PathBuf>) -> Result<Self, String> {
        let mut files = OfferedFiles::new(paths)?;
        let kinds = files.kinds.as_mut().map_err(std::mem::take)?;
        let mut owned = Vec::new();
        for (path, kind) in files.paths.iter_mut().zip(kinds) {
            if let Some(staged) = store_clipboard_visual_file(path)? {
                *kind = OfferedFiles::timeline_kind(staged.path())?;
                *path = staged.path().to_owned();
                owned.push(staged);
            }
        }
        Ok(Self::Files { files, owned })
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
    pub(crate) fn paste_destination(
        &self,
        paste: &crate::scene::ClipboardPaste,
    ) -> Result<Destination, String> {
        let placement = self.check_paste(paste)?;
        Ok(crate::import_queue::destination(
            &self.project.borrow(),
            placement,
        ))
    }

    pub fn paste_content(
        &mut self,
        paste: &crate::scene::ClipboardPaste,
        content: ClipboardContent,
    ) -> Result<Option<ImportStart>, String> {
        match content {
            ClipboardContent::Text(text) => {
                let line = text.trim();
                // Pixabay item pages are ordinary text. Only direct file links
                // reach the media prompt, and HTML must not be fetched as an image.
                if shrimply_asset::remote::is_url(line)
                    && !line.contains(char::is_whitespace)
                    && let Ok(url) = url::Url::parse(line)
                    && !is_pixabay_page(&url)
                {
                    self.external.imports.enqueue_image(
                        line.to_owned(),
                        self.paste_destination(paste)?,
                        self.default_visual_duration(),
                    )?;
                } else {
                    self.paste_text_at(paste, text)?;
                }
                Ok(None)
            }
            ClipboardContent::Files { files, owned } => self
                .enqueue_files(files, owned, self.paste_destination(paste)?)
                .map(Some),
        }
    }

    pub fn enqueue_external_files(
        &mut self,
        files: OfferedFiles,
        destination: Destination,
    ) -> Result<ImportStart, String> {
        self.enqueue_files(files, Vec::new(), destination)
    }

    pub fn external_files_destination(&mut self, point: Vec2) -> Result<Destination, String> {
        let placement = self
            .external_drop_placement(point)
            .ok_or("files cannot be inserted at this timeline position")?;
        let mut destination = crate::import_queue::destination(&self.project.borrow(), placement);
        // Keep active requests alive until the import queue can join them after path validation.
        destination.preview = std::mem::take(&mut self.external.file_hover);
        Ok(destination)
    }

    fn enqueue_files(
        &mut self,
        files: OfferedFiles,
        owned: Vec<OwnedFile>,
        destination: Destination,
    ) -> Result<ImportStart, String> {
        self.external.imports.enqueue_destination(
            files,
            owned,
            destination,
            self.default_visual_duration(),
        )
    }

    pub fn confirm_import_remux(&mut self, batch: BatchId, accepted: bool) -> Result<(), String> {
        self.external.imports.confirm_remux(batch, accepted)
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
        // Commit a ready hover inspection before the next input event.
        self.poll_external_content();
        Ok(())
    }
}
