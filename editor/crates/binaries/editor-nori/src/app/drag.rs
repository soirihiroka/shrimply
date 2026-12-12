use super::*;
use nori_ui::{
    ControlEvent,
    drag::{DragDrop, DropTarget, Operation},
};
use shrimply_timeline_nori::external_content::ExternalDrop;
use winit::window::CursorIcon;

impl App {
    pub(super) fn cancel_drag(&mut self) {
        if self.ui.drag.cancel().is_some()
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.timeline.clear_drop_preview();
        }
    }

    pub(super) fn drag_media(&mut self, point: Vec2, release: bool) -> bool {
        if matches!(self.ui.drag, DragDrop::Idle) {
            return false;
        }
        if self.ui.dialog.is_some() || self.ui.dropdown.is_some() {
            self.cancel_drag();
            return false;
        }
        let Some(layout) = self.layout() else {
            self.cancel_drag();
            return false;
        };
        let Screen::Editor(editor) = &mut self.screen else {
            unreachable!()
        };
        let active = self.ui.drag.start(point, |path| {
            let (_, files) = editor.document.media_bin()?;
            files.iter().find(|file| &file.path == path)?;
            editor.files.drag_payload(
                path,
                files
                    .iter()
                    .map(|file| (file.path.as_str(), file.drag_payload.as_str())),
            )
        });
        if !active {
            if release {
                self.ui.drag.cancel();
            }
            return false;
        }
        self.ui.controls.dispatch(ControlEvent::Cancel);
        let tracks = layout.tracks.map(|bounds| DropTarget {
            id: Pane::Timeline,
            bounds,
            operation: Operation::Copy,
        });
        let accepts = |payload: &String, _, local, _| {
            editor.timeline.update_project_file_preview(payload, local)
        };
        if release {
            let transfer = self.ui.drag.release(point, tracks, accepts);
            if let Some(transfer) = transfer {
                if let Err(error) = editor.timeline.perform_external_drop(
                    ExternalDrop::ProjectFile(transfer.payload),
                    Some(transfer.point),
                ) {
                    self.report(error);
                }
            } else {
                editor.timeline.clear_drop_preview();
            }
            self.window().set_cursor(CursorIcon::Default);
        } else {
            let left = self.ui.drag.update(point, tracks, accepts);
            if left.is_some() {
                editor.timeline.clear_drop_preview();
            }
            self.window()
                .set_cursor(if self.ui.drag.target().is_some() {
                    CursorIcon::Copy
                } else {
                    CursorIcon::NoDrop
                });
        }
        true
    }
}
