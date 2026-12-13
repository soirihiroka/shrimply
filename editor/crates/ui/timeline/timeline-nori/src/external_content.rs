use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc;

use shrimply_player_core as player_state;
use shrimply_project_document::project::project_directory;

use super::*;

const CLIPBOARD_MEDIA_DIR: &str = "media/clipboard";
pub const MAX_CLIPBOARD_IMAGE_BYTES: usize = 100 * 1024 * 1024;

pub enum ExternalText {
    Text(String),
    ImageUrl(String),
}

pub enum ExternalDrop {
    Files(Vec<PathBuf>),
    ProjectFile(String),
    Text(String),
    ImageUrl(String),
    Mask(String),
    NativeImage,
    NativeFiles,
    ImageBytes(Vec<u8>),
}

impl ExternalDrop {
    pub fn plain_text(text: String) -> Self {
        match classify_external_text(text) {
            ExternalText::Text(text) => Self::Text(text),
            ExternalText::ImageUrl(url) => Self::ImageUrl(url),
        }
    }
}

pub enum ExternalDropAction {
    Complete,
    Importing(crate::import_queue::BatchId),
    ConfirmRemux { batch: crate::import_queue::BatchId },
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

pub struct ExternalImportEvent {
    pub batch: crate::import_queue::BatchId,
    pub retained_paths: Option<Vec<PathBuf>>,
}

pub(crate) struct PendingDownload {
    receiver: mpsc::Receiver<Result<(OwnedFile, String), String>>,
    placement: crate::import_queue::Placement,
    batch: crate::import_queue::BatchId,
}

pub const MASK_DRAG_MIME: &str = "application/x-shrimply-mask-modifier";
pub use shrimply_editing_api::imports::PROJECT_FILE_DRAG_MIME;
use shrimply_editing_api::imports::dragged_bin_files;

pub(crate) use shrimply_media_import::OwnedFile;

fn image_url(text: &str) -> Option<&str> {
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with("https://") || line.starts_with("http://"))
}

pub fn classify_external_text(text: String) -> ExternalText {
    let url = image_url(&text).map(str::to_owned);
    url.map_or(ExternalText::Text(text), ExternalText::ImageUrl)
}

pub(super) fn validate_dropped_files(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("drop contains no files".into());
    }
    for path in paths {
        match crate::import::file_kind(path) {
            None => return Err(format!("{} has an unsupported file type", path.display())),
            Some(crate::import::FileKind::Vtt) => {
                return Err("VTT files must be imported through a caption track".into());
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn download_image(url: &str) -> Result<(OwnedFile, String), String> {
    let source = shrimply_asset::remote::public_source_url(url)?;
    let response = shrimply_asset::remote::load(url, MAX_CLIPBOARD_IMAGE_BYTES)?;
    let file = OwnedFile::new(store_clipboard_image(&response.bytes)?);
    Ok((file, source))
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
        let path = store_clipboard_image(bytes)?;
        Ok(Self::Files {
            paths: vec![path.clone()],
            owned: vec![OwnedFile::new(path)],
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
            if let Some(staged) = store_clipboard_visual_file(path)?
                && staged != *path
            {
                *path = staged.clone();
                owned.push(OwnedFile::new(staged));
            }
        }
        Ok(Self::Files { paths, owned })
    }
}

pub fn store_clipboard_image(bytes: &[u8]) -> Result<PathBuf, String> {
    validate_clipboard_image_length(bytes.len())?;
    let invalid = |error| format!("clipboard image is invalid: {error}");
    let extension = match ika::image::codecs::probe_extension(bytes).map_err(invalid)? {
        Some(extension) => extension,
        None => {
            ika::media::prepare(bytes).map_err(invalid)?;
            "svg"
        }
    };
    store_clipboard_bytes(bytes, extension)
}

pub fn validate_clipboard_image_length(length: usize) -> Result<(), String> {
    if length == 0 {
        return Err("clipboard image is empty".into());
    }
    if length > MAX_CLIPBOARD_IMAGE_BYTES {
        return Err("clipboard image is larger than 100 MiB".into());
    }
    Ok(())
}

pub fn store_clipboard_visual_file(path: &Path) -> Result<Option<PathBuf>, String> {
    use crate::import::VisualMediaKind;
    let Some(kind) = crate::import::image_kind(path) else {
        return Ok(None);
    };
    if kind == VisualMediaKind::LayeredImage {
        return Ok(None);
    }
    let directory = project_directory().join(CLIPBOARD_MEDIA_DIR);
    if path.starts_with(&directory) {
        return Ok(Some(path.to_owned()));
    }
    let bytes = read_clipboard_file(path)?;
    if matches!(
        kind,
        VisualMediaKind::Image | VisualMediaKind::Gif | VisualMediaKind::Svg
    ) {
        return store_clipboard_image(&bytes).map(Some);
    }

    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or("clipboard visual file has no extension")?;
    if bytes.is_empty() {
        return Err("clipboard visual file is empty".into());
    }
    store_clipboard_bytes(&bytes, extension).map(Some)
}

fn read_clipboard_file(path: &Path) -> Result<Vec<u8>, String> {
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
    validate_clipboard_image_length(bytes.len())?;
    Ok(bytes)
}

fn store_clipboard_bytes(bytes: &[u8], extension: &str) -> Result<PathBuf, String> {
    let directory = project_directory().join(CLIPBOARD_MEDIA_DIR);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create clipboard media directory: {error}"))?;
    let path = directory.join(format!("{}.{}", uuid::Uuid::new_v4(), extension));
    let partial = OwnedFile::new(path.clone());
    fs::write(&path, bytes).map_err(|error| format!("could not store clipboard image: {error}"))?;
    partial.keep();
    Ok(path)
}

#[derive(Clone)]
pub struct TextPreview {
    pub text: String,
    pub kind: TrackKind,
    pub track_index: usize,
    pub start: Time,
    pub end: Time,
}

impl crate::scene::Scene {
    pub fn preview_external_drop(&mut self, content: Option<ExternalDrop>, point: Vec2) -> bool {
        match content {
            Some(ExternalDrop::Files(paths)) => self.update_external_files_preview(&paths, point),
            Some(ExternalDrop::ProjectFile(payload)) => {
                self.update_project_file_preview(&payload, point)
            }
            Some(ExternalDrop::Text(text)) => self.update_text_drop_preview(text, point),
            other => {
                self.clear_drop_preview();
                match other {
                    Some(ExternalDrop::Mask(mask)) => mask
                        .parse()
                        .is_ok_and(|id| self.mask_drop_target(id, point)),
                    Some(
                        ExternalDrop::ImageUrl(_)
                        | ExternalDrop::NativeImage
                        | ExternalDrop::ImageBytes(_)
                        | ExternalDrop::NativeFiles,
                    ) => self.external_drop_target(point),
                    _ => false,
                }
            }
        }
    }

    fn update_external_files_preview(&mut self, paths: &[PathBuf], point: Vec2) -> bool {
        if validate_dropped_files(paths).is_err() {
            self.clear_drop_preview();
            return false;
        }
        let Some(path) = paths.first() else {
            self.clear_drop_preview();
            return false;
        };
        self.update_drop_preview(path.clone(), point)
    }

    pub fn paste_content(
        &mut self,
        paste: &crate::scene::ClipboardPaste,
        content: ClipboardContent,
    ) -> Result<Option<crate::import_queue::ImportStart>, String> {
        match content {
            ClipboardContent::Text(text) => {
                self.paste_text_at(paste, text)?;
                Ok(None)
            }
            ClipboardContent::Files { paths, owned } => {
                self.check_paste(paste)?;
                let destination =
                    crate::import_queue::destination(&self.project.borrow(), paste.placement)?;
                self.enqueue_files(paths, owned, destination).map(Some)
            }
        }
    }

    pub fn paste_context_text(&mut self, text: String) -> Result<(), String> {
        self.paste_text_at(&self.clipboard_paste(), text)
    }

    fn drop_project_files(
        &mut self,
        payload: &str,
        point: Vec2,
    ) -> Result<crate::import_queue::BatchId, String> {
        let files = dragged_bin_files(payload);
        let preparation = files.as_ref().and_then(|(project_path, paths)| {
            self.take_project_file_inspection(project_path, paths)
        });
        let (project_path, paths) =
            files.ok_or("Invalid drag payload or files belong to a different project")?;
        let destination = self.external_files_destination(Some(point))?;
        Ok(self.external_imports.enqueue_project_files(
            project_path,
            paths,
            destination,
            self.default_visual_duration,
            preparation,
        ))
    }

    pub fn enqueue_external_files(
        &mut self,
        paths: Vec<PathBuf>,
        point: Option<Vec2>,
    ) -> Result<crate::import_queue::ImportStart, String> {
        let destination = self.external_files_destination(point)?;
        self.enqueue_files(paths, Vec::new(), destination)
    }

    pub fn external_files_destination(
        &self,
        point: Option<Vec2>,
    ) -> Result<crate::import_queue::Destination, String> {
        if point.is_some_and(|point| !self.drop_surface_target(point)) {
            return Err("files cannot be inserted at this timeline position".into());
        }
        crate::import_queue::destination(&self.project.borrow(), self.external_placement(point))
    }

    /// Retain provider copies and their captured destination until the import commits or fails.
    pub fn enqueue_external_owned_files(
        &mut self,
        files: Vec<OwnedFile>,
        destination: crate::import_queue::Destination,
    ) -> Result<crate::import_queue::ImportStart, String> {
        let paths = files.iter().map(|file| file.path().to_path_buf()).collect();
        self.enqueue_files(paths, files, destination)
    }

    fn enqueue_files(
        &mut self,
        paths: Vec<PathBuf>,
        files: Vec<OwnedFile>,
        mut destination: crate::import_queue::Destination,
    ) -> Result<crate::import_queue::ImportStart, String> {
        if !files.is_empty() && files.len() == paths.len() {
            destination = destination.staged_sources();
        }
        let started = self.external_imports.enqueue_destination(
            paths,
            &self.project.borrow(),
            destination,
            self.default_visual_duration,
        )?;
        if !files.is_empty() {
            self.external_owned_files.insert(started.batch, files);
        }
        Ok(started)
    }

    pub fn perform_external_drop(
        &mut self,
        content: ExternalDrop,
        point: Option<Vec2>,
    ) -> Result<ExternalDropAction, String> {
        let result = self.insert_external_drop(content, point);
        self.clear_drop_preview();
        result
    }

    fn insert_external_drop(
        &mut self,
        content: ExternalDrop,
        point: Option<Vec2>,
    ) -> Result<ExternalDropAction, String> {
        match content {
            ExternalDrop::NativeImage | ExternalDrop::NativeFiles => {
                return Err("Missing native data for the drop".into());
            }
            ExternalDrop::ImageBytes(bytes) => {
                let destination = self.external_files_destination(point)?;
                let file = OwnedFile::new(store_clipboard_image(&bytes)?);
                let import = self.enqueue_external_owned_files(vec![file], destination)?;
                return Ok(ExternalDropAction::Importing(import.batch));
            }
            ExternalDrop::Files(paths) => {
                let started = self.enqueue_external_files(paths, point)?;
                return Ok(if started.needs_remux {
                    ExternalDropAction::ConfirmRemux {
                        batch: started.batch,
                    }
                } else {
                    ExternalDropAction::Importing(started.batch)
                });
            }
            ExternalDrop::ProjectFile(payload) => {
                return self
                    .drop_project_files(&payload, point.ok_or("Missing timeline drop position")?)
                    .map(ExternalDropAction::Importing);
            }
            ExternalDrop::Text(text) => {
                if !self.insert_external_text(text, point) {
                    return Err("text cannot be inserted at this timeline position".into());
                }
            }
            ExternalDrop::ImageUrl(url) => {
                if point.is_some_and(|point| !self.external_drop_target(point)) {
                    return Err("image cannot be inserted at this timeline position".into());
                }
                return Ok(ExternalDropAction::Importing(
                    self.enqueue_external_image_url(url, point),
                ));
            }
            ExternalDrop::Mask(modifier_id) => {
                let modifier_id = modifier_id
                    .parse()
                    .map_err(|error| format!("invalid mask modifier ID: {error}"))?;
                if !self.assign_mask_source_at(
                    modifier_id,
                    point.ok_or("mask drops require a timeline position")?,
                )? {
                    return Err("mask source requires a compatible video item".into());
                }
            }
        }
        Ok(ExternalDropAction::Complete)
    }

    pub fn confirm_import_remux(
        &mut self,
        batch: crate::import_queue::BatchId,
        accepted: bool,
    ) -> Result<(), String> {
        self.external_imports.confirm_remux(batch, accepted)
    }

    pub fn enqueue_external_image_url(
        &mut self,
        url: String,
        point: Option<Vec2>,
    ) -> crate::import_queue::BatchId {
        self.download_at(url, self.external_placement(point))
    }

    pub(crate) fn download_at(
        &mut self,
        url: String,
        placement: crate::import_queue::Placement,
    ) -> crate::import_queue::BatchId {
        let batch = self.external_imports.reserve_batch();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(download_image(&url));
        });
        self.external_downloads.push_back(PendingDownload {
            receiver,
            placement,
            batch,
        });
        batch
    }

    /// Finish accepted file drops even while the timeline surface is detached.
    pub fn poll_external_content(&mut self) -> bool {
        let mut changed = false;
        if let Some(download) = self.external_downloads.front() {
            match download.receiver.try_recv() {
                Ok(result) => {
                    let pending = self
                        .external_downloads
                        .pop_front()
                        .expect("external download exists");
                    match result.and_then(|(file, url)| {
                        self.external_owned_files.insert(pending.batch, vec![file]);
                        let path = self.external_owned_files[&pending.batch][0]
                            .path()
                            .to_path_buf();
                        self.external_imports.enqueue_reserved(
                            pending.batch,
                            vec![path],
                            &self.project.borrow(),
                            pending.placement,
                            self.default_visual_duration,
                            shrimply_project_document::project::AssetOrigin::Internet { url },
                        )
                    }) {
                        Ok(_) => changed = true,
                        Err(error) => {
                            self.external_owned_files.remove(&pending.batch);
                            self.external_import_events.push_back(ExternalImportEvent {
                                batch: pending.batch,
                                retained_paths: None,
                            });
                            self.pending_errors.push_back(error);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    let pending = self
                        .external_downloads
                        .pop_front()
                        .expect("external download exists");
                    self.external_import_events.push_back(ExternalImportEvent {
                        batch: pending.batch,
                        retained_paths: None,
                    });
                    self.pending_errors
                        .push_back("Image download worker stopped unexpectedly".into());
                }
            }
        }
        loop {
            let completion = self
                .external_imports
                .poll(&mut self.project.borrow_mut(), self.wake.as_ref());
            let Some(completion) = completion else {
                break;
            };
            if completion.cancelled {
                self.external_owned_files.remove(&completion.batch);
                self.external_import_events.push_back(ExternalImportEvent {
                    batch: completion.batch,
                    retained_paths: None,
                });
                continue;
            }
            match crate::import::finish_track_import(
                &self.player,
                &self.selection,
                completion.result,
            ) {
                Ok(()) => {
                    self.external_imports.finish_owned_sources(
                        self.external_owned_files
                            .remove(&completion.batch)
                            .unwrap_or_default(),
                        &completion.paths,
                    );
                    self.external_import_events.push_back(ExternalImportEvent {
                        batch: completion.batch,
                        retained_paths: Some(completion.paths),
                    });
                    changed = true;
                }
                Err(error) => {
                    self.external_owned_files.remove(&completion.batch);
                    self.external_import_events.push_back(ExternalImportEvent {
                        batch: completion.batch,
                        retained_paths: None,
                    });
                    self.pending_errors.push_back(error);
                }
            }
        }
        changed
    }

    pub fn drain_external_import_events(
        &mut self,
    ) -> impl Iterator<Item = ExternalImportEvent> + '_ {
        self.external_import_events.drain(..)
    }

    pub fn take_source_deletion(&mut self) -> Option<crate::import_queue::SourceDeletion> {
        self.external_imports.take_source_deletion()
    }

    pub fn mask_drop_target(&self, modifier_id: uuid::Uuid, point: Vec2) -> bool {
        if !self.drop_surface_target(point) {
            return false;
        }
        let project = self.project.borrow();
        let Some(source @ project::ItemAddress::Video { .. }) =
            crate::folded_sequence::hit_projected_item(
                &project,
                self.view(),
                f64::from(point.x),
                f64::from(point.y),
            )
            .map(|hit| hit.key)
        else {
            return false;
        };
        mask_owner(&project, &source, modifier_id).is_ok()
    }

    pub fn assign_mask_source_at(
        &mut self,
        modifier_id: uuid::Uuid,
        point: Vec2,
    ) -> Result<bool, String> {
        if !self.drop_surface_target(point) {
            return Ok(false);
        }
        let source = {
            let project = self.project.borrow();
            crate::folded_sequence::hit_projected_item(
                &project,
                self.view(),
                f64::from(point.x),
                f64::from(point.y),
            )
            .map(|hit| hit.key)
        };
        let Some(source @ project::ItemAddress::Video { .. }) = source else {
            return Ok(false);
        };
        let changed = set_mask_source(&mut self.project.borrow_mut(), &source, modifier_id)?;
        if changed {
            player_state::refresh_project(
                &self.player,
                player_state::ProjectChange {
                    video: true,
                    inspector: true,
                    ..Default::default()
                },
            );
        }
        Ok(true)
    }

    pub fn insert_external_text(&mut self, text: String, point: Option<Vec2>) -> bool {
        let Some(point) = point else {
            return self.insert_text_at_playhead(text, player_state::current_time(&self.player));
        };
        let Some(preview) = self.text_preview(text, point) else {
            return false;
        };
        self.insert_text_range(
            preview.text,
            Some((preview.kind, preview.track_index)),
            preview.start,
            preview.end,
        )
    }
}

fn set_mask_source(
    project: &mut Project,
    source: &project::ItemAddress,
    modifier_id: uuid::Uuid,
) -> Result<bool, String> {
    use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};

    let project::ItemAddress::Video { .. } = source else {
        return Err("mask source is not a video item".into());
    };
    if project.video_item(source).is_none() {
        return Err("mask source item is no longer available".into());
    }
    let owner = mask_owner(project, source, modifier_id)?;
    let mask = project
        .video_item_mut(&owner)
        .and_then(|item| {
            item.modifiers
                .iter_mut()
                .find(|modifier| modifier.id == modifier_id)
        })
        .and_then(|modifier| match &mut modifier.effect {
            ModifierEffect::Raster(effect) => match &mut **effect {
                RasterModifierEffect::Mask(mask) => Some(mask),
                _ => None,
            },
            _ => None,
        })
        .ok_or("mask modifier is no longer available")?;
    if mask.item_id == Some(source.item_id()) {
        return Ok(false);
    }
    mask.item_id = Some(source.item_id());
    project::commit_edit(project, "edit-mask-source");
    Ok(true)
}

fn mask_owner(
    project: &Project,
    source: &project::ItemAddress,
    modifier_id: uuid::Uuid,
) -> Result<project::ItemAddress, String> {
    use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};

    let owner = project
        .video_tracks_for_path(source.sequence_path())
        .ok_or("mask source sequence is no longer available")?
        .iter()
        .find_map(|track| {
            track.items.iter().find_map(|item| {
                item.modifiers
                    .iter()
                    .any(|modifier| {
                        modifier.id == modifier_id
                            && matches!(
                                modifier.effect,
                                ModifierEffect::Raster(ref effect)
                                    if matches!(&**effect, RasterModifierEffect::Mask(_))
                            )
                    })
                    .then(|| project::ItemAddress::Video {
                        sequence_path: source.sequence_path().to_vec(),
                        track_id: track.id,
                        item_id: item.id,
                    })
            })
        })
        .ok_or("mask modifier is no longer available")?;
    if owner.item_id() == source.item_id() {
        return Err("a mask source cannot be its own item".into());
    }
    Ok(owner)
}

impl crate::scene::Scene {
    pub fn drop_bin_files(&mut self, payload: String, point: Vec2) -> Result<(), String> {
        self.perform_external_drop(ExternalDrop::ProjectFile(payload), Some(point))
            .map(|_| ())
    }
}
