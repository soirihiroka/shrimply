use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use shrimply_components_gtk::{drag_drop::ProjectFileDrag, ui::I18nAlertDialogExt};

use super::TimelineRuntime;
use super::interaction::show_error_dialog;

use shrimply_timeline_nori::external_content::ExternalDrop;

pub(super) enum Content {
    Text(String),
    Files(Vec<PathBuf>),
    ProjectFile(String),
    Mask(String),
    Image(glib::Bytes),
    Texture(gdk::Texture),
    Url(String),
}

#[derive(Clone, Copy)]
pub(super) enum Origin {
    Clipboard,
    Drop,
    Hover,
}

impl Content {
    pub(super) fn normalize(self, origin: Origin) -> Result<ExternalDrop, String> {
        Ok(match self {
            Self::Text(text) => ExternalDrop::plain_text(text),
            Self::ProjectFile(payload) => ExternalDrop::ProjectFile(payload),
            Self::Mask(mask) => ExternalDrop::Mask(mask),
            Self::Url(url) => ExternalDrop::ImageUrl(url),
            Self::Files(paths) => ExternalDrop::Files(stage_clipboard_paths(paths, origin)?),
            Self::Image(_) | Self::Texture(_) if matches!(origin, Origin::Hover) => {
                ExternalDrop::NativeImage
            }
            Self::Image(bytes) => ExternalDrop::ImageBytes(bytes.as_ref().to_vec()),
            Self::Texture(texture) => {
                ExternalDrop::ImageBytes(texture.save_to_png_bytes().as_ref().to_vec())
            }
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum Placement {
    Playhead,
    Timeline { x: f64, y: f64 },
}

pub(super) fn insert(
    area: &gtk::GLArea,
    runtime: &Rc<RefCell<TimelineRuntime>>,
    content: Content,
    origin: Origin,
    placement: Placement,
) -> bool {
    let point = match placement {
        Placement::Playhead => None,
        Placement::Timeline { x, y } => Some(super::vec2(x as f32, y as f32)),
    };
    let result = content.normalize(origin).and_then(|content| {
        runtime
            .borrow_mut()
            .scene
            .perform_external_drop(content, point)
    });
    match result {
        Ok(shrimply_timeline_nori::external_content::ExternalDropAction::Complete) => {
            area.queue_render();
            true
        }
        Ok(shrimply_timeline_nori::external_content::ExternalDropAction::Importing(_)) => {
            area.queue_render();
            true
        }
        Ok(shrimply_timeline_nori::external_content::ExternalDropAction::ConfirmRemux {
            batch,
        }) => {
            confirm_remux(area, runtime, batch);
            true
        }
        Err(error) => {
            show_error_dialog(area, "Could not insert timeline content", &error);
            false
        }
    }
}

pub(crate) fn confirm_remux(
    area: &gtk::GLArea,
    runtime: &Rc<RefCell<TimelineRuntime>>,
    batch: shrimply_timeline_nori::import_queue::BatchId,
) {
    let prompt = shrimply_timeline_nori::external_content::remux_prompt();
    let dialog = adw::AlertDialog::new(Some(&prompt.title), Some(&prompt.body));
    dialog.add_responses(&[("cancel", &prompt.cancel), ("remux", &prompt.confirm)]);
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("remux"));
    dialog.set_response_appearance("remux", adw::ResponseAppearance::Suggested);
    let response_area = area.downgrade();
    let runtime = Rc::downgrade(runtime);
    dialog.choose(
        Some(area.upcast_ref::<gtk::Widget>()),
        None::<&gio::Cancellable>,
        move |response| {
            let (Some(area), Some(runtime)) = (response_area.upgrade(), runtime.upgrade()) else {
                return;
            };
            let result = runtime
                .borrow_mut()
                .scene
                .confirm_import_remux(batch, response.as_str() == "remux");
            if let Err(error) = result {
                show_error_dialog(&area, "Could not remux source file", &error);
            }
            area.queue_render();
        },
    );
}

pub(super) fn confirm_source_deletion(
    area: &gtk::GLArea,
    request: shrimply_timeline_nori::import_queue::SourceDeletion,
    dialog_open: Rc<std::cell::Cell<bool>>,
) {
    let dialog = adw::AlertDialog::new(
        Some("Delete original file?"),
        Some("The file was remuxed. Delete the original to keep only the MP4 copy?"),
    );
    dialog.set_extra_child(Some(
        &gtk::Label::builder()
            .label(request.source().display().to_string())
            .wrap(true)
            .selectable(true)
            .build(),
    ));
    dialog.add_responses_i18n(&[("keep", "Keep"), ("delete", "Delete")]);
    dialog.set_close_response("keep");
    dialog.set_default_response(Some("keep"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    let response_area = area.downgrade();
    dialog.choose(
        Some(area.upcast_ref::<gtk::Widget>()),
        None::<&gio::Cancellable>,
        move |response| {
            dialog_open.set(false);
            let Some(area) = response_area.upgrade() else {
                return;
            };
            if response.as_str() == "delete"
                && let Err(error) = request.delete()
            {
                show_error_dialog(&area, "Could not delete original file", &error);
            }
        },
    );
}

fn stage_clipboard_paths(paths: Vec<PathBuf>, origin: Origin) -> Result<Vec<PathBuf>, String> {
    if !matches!(origin, Origin::Clipboard) {
        return Ok(paths);
    }
    paths
        .into_iter()
        .map(|path| {
            shrimply_timeline_nori::external_content::store_clipboard_visual_file(&path)
                .map(|stored| stored.unwrap_or(path))
        })
        .collect()
}

pub(super) fn from_value(value: &glib::Value) -> Option<Content> {
    value
        .get::<gdk::FileList>()
        .ok()
        .and_then(|files| content_from_files(files.files()))
        .or_else(|| {
            value
                .get::<gio::File>()
                .ok()
                .and_then(|file| content_from_files([file]))
        })
        .or_else(|| {
            value
                .get::<ProjectFileDrag>()
                .ok()
                .map(|payload| Content::ProjectFile(payload.0))
        })
        .or_else(|| value.get::<gdk::Texture>().ok().map(Content::Texture))
        .or_else(|| {
            let bytes = value.get::<glib::Bytes>().ok()?;
            let text = std::str::from_utf8(bytes.as_ref()).ok()?.to_owned();
            Some(Content::Mask(text))
        })
        .or_else(|| value.get::<String>().ok().map(content_from_text))
}

fn content_from_files(files: impl IntoIterator<Item = gio::File>) -> Option<Content> {
    let mut paths = Vec::new();
    let mut url = None;
    for file in files {
        if let Some(path) = file_path(&file) {
            paths.push(path);
        } else {
            let uri = file.uri();
            if url.is_none() && (uri.starts_with("https://") || uri.starts_with("http://")) {
                url = Some(uri.into());
            }
        }
    }
    if paths.is_empty() {
        url.map(Content::Url)
    } else {
        Some(Content::Files(paths))
    }
}

pub(super) fn content_from_text(text: String) -> Content {
    let paths = uri_paths(&text);
    if !paths.is_empty() {
        return Content::Files(paths);
    }
    Content::Text(text)
}

pub(super) fn supported_uri_paths(text: &str) -> Vec<PathBuf> {
    uri_paths(text)
        .into_iter()
        .filter(|path| shrimply_timeline_nori::import::file_kind(path).is_some())
        .collect()
}

fn file_path(file: &gio::File) -> Option<PathBuf> {
    file.path().or_else(|| {
        let uri = file.uri();
        glib::filename_from_uri(uri.as_str())
            .ok()
            .map(|(path, _)| path)
    })
}

fn uri_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line == "copy" || line == "cut" {
                return None;
            }
            glib::filename_from_uri(line).ok().map(|(path, _)| path)
        })
        .collect()
}
