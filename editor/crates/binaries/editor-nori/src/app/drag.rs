use super::*;
use nori_ui::drag::{Accept, DragDrop, DropTarget, Operation};
use shrimply_editing_api::bin_drag::BinFiles;
use shrimply_inspector_core::{InspectorControl, InspectorTarget};
use shrimply_timeline_nori::scene::TimelineContextTarget;
use winit::window::CursorIcon;

pub(crate) type InspectorDrag = DragDrop<Source, BinFiles, Destination>;

#[derive(PartialEq, Eq)]
pub(crate) enum Destination {
    Tracks,
    Clip(shrimply_project_document::project::ItemAddress),
}

pub(crate) enum Source {
    File {
        path: Box<str>,
        sequence: Option<uuid::Uuid>,
        icon: Box<str>,
    },
    Mask {
        owner: InspectorTarget,
        modifier: uuid::Uuid,
    },
}

impl App {
    pub(super) fn draggable_file(&self, index: usize) -> Option<&InspectorControl> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        let (_, files) = editor.document.media_bin()?;
        files.get(index).filter(|file| file.draggable)
    }

    pub(super) fn arm_drag(&mut self, action: Action, point: Vec2) -> bool {
        let Screen::Editor(editor) = &self.screen else {
            return false;
        };
        let source = match action {
            Action::MediaFile(index) => {
                let Some(file) = self.draggable_file(index) else {
                    return false;
                };
                Source::File {
                    path: file.label.as_str().into(),
                    sequence: file.target_id,
                    icon: file.prefix_icon.as_str().into(),
                }
            }
            Action::Property(index, 0) => {
                let Some(modifier) = self.inspector_control(index).and_then(|c| c.mask_source)
                else {
                    return false;
                };
                Source::Mask {
                    owner: editor.document.target.clone(),
                    modifier,
                }
            }
            _ => return false,
        };
        self.ui.drag.arm(source, point);
        true
    }

    pub(super) fn leave_drag(&mut self) {
        if self.ui.drag.leave() == Some(Destination::Tracks)
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.timeline.hide_drop_preview();
        }
    }

    pub(super) fn cancel_drag(&mut self) {
        if self.ui.drag.active().is_some() {
            if let Screen::Editor(editor) = &mut self.screen {
                editor.timeline.clear_drop_preview();
            }
            self.set_cursor(CursorIcon::Default);
        }
        self.ui.drag.cancel();
    }

    pub(super) fn drag_inspector(&mut self, point: Vec2, release: bool) -> bool {
        if self.ui.drag.is_idle() {
            return false;
        }
        let Some(layout) = self.layout().filter(|_| self.ui.no_overlay()) else {
            self.cancel_drag();
            return false;
        };
        let Screen::Editor(editor) = &mut self.screen else {
            self.cancel_drag();
            return false;
        };
        let Some(_) = self.ui.drag.start(point, |source| match source {
            Source::File {
                path,
                sequence: None,
                ..
            } => editor
                .files
                .drag_payload(path, editor.document.media_bin()?.1),
            _ => None,
        }) else {
            if release {
                self.ui.drag.cancel();
            }
            return false;
        };
        if self.ui.controls.captured().is_some() {
            self.ui.cancel_controls();
        }
        let targets = layout.tracks.into_iter().flat_map(|bounds| {
            [
                DropTarget {
                    bounds,
                    operation: Operation::Link,
                    accept: Accept::SourceOnly(&|editor: &mut Editor, source, local| {
                        let Source::Mask { owner, modifier } = source else {
                            return None;
                        };
                        if *owner != editor.document.target {
                            return None;
                        }
                        let TimelineContextTarget::Item { address, .. } =
                            editor.timeline.context_target(local)?
                        else {
                            return None;
                        };
                        editor
                            .inspector
                            .can_set_mask_source(owner, *modifier, &address)
                            .then_some(Destination::Clip(address))
                    }),
                },
                DropTarget {
                    bounds,
                    operation: Operation::Copy,
                    accept: Accept::SourceOnly(&|editor: &mut Editor, source, local| {
                        let Source::File {
                            sequence: Some(id), ..
                        } = source
                        else {
                            return None;
                        };
                        editor
                            .timeline
                            .preview_sequence(*id, local)
                            .then_some(Destination::Tracks)
                    }),
                },
                DropTarget {
                    bounds,
                    operation: Operation::Copy,
                    accept: Accept::Payload(&|editor: &mut Editor, files, local| {
                        editor
                            .timeline
                            .update_project_file_preview(files, local)
                            .then_some(Destination::Tracks)
                    }),
                },
            ]
        });
        if release {
            let result =
                if let Some(transfer) = self.ui.drag.release(point, editor.as_mut(), targets) {
                    match (transfer.hit.id, transfer.drag.source, transfer.drag.payload) {
                        (
                            Destination::Tracks,
                            Source::File {
                                sequence: Some(id), ..
                            },
                            _,
                        ) => editor.timeline.drop_sequence(id, transfer.hit.point),
                        (Destination::Tracks, Source::File { .. }, Some(files)) => {
                            editor.timeline.drop_bin_files(files, transfer.hit.point)
                        }
                        (Destination::Clip(address), Source::Mask { owner, modifier }, _) => {
                            editor.inspector.set_mask_source(&owner, modifier, &address)
                        }
                        _ => unreachable!("receiver accepted an incompatible drag"),
                    }
                } else {
                    editor.timeline.clear_drop_preview();
                    Ok(())
                };
            self.set_cursor(CursorIcon::Default);
            self.report_err(result);
        } else {
            if self.ui.drag.update(point, editor.as_mut(), targets) == Some(Destination::Tracks) {
                editor.timeline.hide_drop_preview();
            }
            let cursor = match self.ui.drag.target().map(|hit| hit.operation) {
                None => CursorIcon::NoDrop,
                Some(Operation::Link) => CursorIcon::Alias,
                Some(Operation::Copy) => CursorIcon::Copy,
                Some(Operation::Move) => CursorIcon::Move,
            };
            self.set_cursor(cursor);
        }
        true
    }
}
