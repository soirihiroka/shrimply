use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use shrimply_timeline_nori::external_content::{ClipboardContent, MAX_CLIPBOARD_IMAGE_BYTES};

use super::TimelineRuntime;
use super::external_content::{self, Content};

const FILE_MIME_TYPES: &[&str] = &["x-special/gnome-copied-files", "text/uri-list"];
pub(super) const TIMELINE_MARKER: &str = shrimply_timeline_nori::TIMELINE_CLIPBOARD_MARKER;

pub(super) fn paste(area: &gtk::GLArea, runtime: &Rc<RefCell<TimelineRuntime>>) {
    let clipboard = area.display().clipboard();
    let paste = runtime.borrow().scene.clipboard_paste();
    let area = area.clone();
    let runtime = runtime.clone();
    glib::spawn_future_local(async move {
        let result = read(clipboard)
            .await
            .and_then(|content| runtime.borrow_mut().scene.paste_content(&paste, content));
        match result {
            Ok(Some(import)) if import.needs_remux => {
                external_content::confirm_remux(&area, &runtime, import.batch)
            }
            Ok(_) => area.queue_render(),
            Err(error) => super::interaction::show_error_dialog(
                &area,
                "Could not paste timeline content",
                &error,
            ),
        }
    });
}

async fn read(clipboard: gdk::Clipboard) -> Result<ClipboardContent, String> {
    let formats = clipboard.formats();
    if formats.contains_type(gdk::FileList::static_type()) {
        let value = clipboard
            .read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT)
            .await
            .map_err(|e| e.to_string())?;
        return match external_content::from_value(&value) {
            Some(Content::Files(paths)) => prepare(move || ClipboardContent::files(paths)).await,
            Some(Content::Url(url)) => Ok(ClipboardContent::Text(url)),
            _ => Err("No supported files on the clipboard".into()),
        };
    }

    let files = FILE_MIME_TYPES
        .iter()
        .any(|mime| formats.contain_mime_type(mime));
    let mime_types = formats.mime_types();
    let has_texture = formats.contains_type(gdk::Texture::static_type());
    let mut images: Vec<_> = mime_types
        .iter()
        .filter(|mime| mime.starts_with("image/"))
        .map(|mime| mime.as_str())
        .collect();
    images.sort_by_key(|&mime| mime != "image/png");
    if files || (!images.is_empty() && (!has_texture || images[0] == "image/png")) {
        let types = if files { FILE_MIME_TYPES } else { &images };
        let (stream, _) = clipboard
            .read_future(types, glib::Priority::DEFAULT)
            .await
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        while bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES {
            let to_read = (MAX_CLIPBOARD_IMAGE_BYTES + 1 - bytes.len()).min(64 * 1024);
            let chunk = stream
                .read_bytes_future(to_read, glib::Priority::DEFAULT)
                .await
                .map_err(|e| e.to_string())?;
            if chunk.is_empty() {
                break;
            }
            bytes.extend_from_slice(chunk.as_ref());
        }
        if bytes.len() > MAX_CLIPBOARD_IMAGE_BYTES {
            return Err("Clipboard content exceeds the size limit".into());
        }
        return prepare(move || {
            if files {
                ClipboardContent::text(String::from_utf8(bytes).map_err(|e| e.to_string())?, true)
            } else {
                ClipboardContent::image(&bytes)
            }
        })
        .await;
    }
    if has_texture {
        let texture = clipboard
            .read_texture_future()
            .await
            .map_err(|e| e.to_string())?
            .ok_or("Clipboard has no image")?;
        return prepare(move || ClipboardContent::image(texture.save_to_png_bytes().as_ref()))
            .await;
    }
    let text = clipboard
        .read_text_future()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Clipboard has no text")?;
    prepare(move || ClipboardContent::text(text.into(), false)).await
}

async fn prepare(
    work: impl FnOnce() -> Result<ClipboardContent, String> + Send + 'static,
) -> Result<ClipboardContent, String> {
    gio::spawn_blocking(work)
        .await
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}
