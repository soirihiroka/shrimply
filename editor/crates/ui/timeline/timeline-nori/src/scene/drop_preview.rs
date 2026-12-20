use super::*;
use crate::import_queue::{Inspection, Placement, ProjectFileInspection};
use placement::PreviewSpec;
use shrimply_editing_api::bin_drag::BinFiles;
use std::path::PathBuf;

pub(super) struct DropPreview {
    files: BinFiles,
    kinds: Vec<import::FileKind>,
    inspection: Option<ProjectFileInspection>,
}

fn requires_drop(kind: import::FileKind) -> bool {
    matches!(
        kind,
        import::FileKind::RemuxToMp4
            | import::FileKind::Visual(
                import::VisualMediaKind::Manim
                    | import::VisualMediaKind::Blender
                    | import::VisualMediaKind::MotionCanvas
            )
    )
}

impl PreviewSpec {
    fn estimate(kind: import::FileKind, duration: Time) -> Option<Self> {
        use import::{FileKind, VisualMediaKind};
        let (video_streams, audio_streams) = match kind {
            FileKind::Visual(VisualMediaKind::Video) | FileKind::RemuxToMp4 => (1, 1),
            FileKind::Visual(_) => (1, 0),
            FileKind::Audio => (0, 1),
            FileKind::Vtt => return None,
        };
        let icon = match kind {
            FileKind::Visual(VisualMediaKind::Image) => {
                drawing::video_item_icon(&VideoItemContent::Image)
            }
            _ => drawing::video_item_icon(&VideoItemContent::Media),
        };
        Some(Self {
            duration,
            video_streams,
            audio_streams,
            icon,
        })
    }
}

pub(crate) struct FileHover {
    specs: Vec<PreviewSpec>,
    pending: Vec<(usize, Inspection)>,
}

impl FileHover {
    pub(crate) fn estimate(kinds: &[import::FileKind], duration: Time) -> Self {
        Self {
            specs: kinds
                .iter()
                .filter_map(|&kind| PreviewSpec::estimate(kind, duration))
                .collect(),
            pending: Vec::new(),
        }
    }

    pub(crate) fn follow_inspections(&mut self, inspections: &[Option<Inspection>]) {
        self.pending.clear();
        self.pending.extend(
            inspections
                .iter()
                .enumerate()
                .filter_map(|(i, job)| Some((i, job.clone()?))),
        );
    }

    pub(crate) fn poll(&mut self) -> bool {
        let count = self.pending.len();
        self.pending.retain(|(index, job)| {
            let Some(result) = job.result() else {
                return true;
            };
            if let Ok(info) = result {
                self.specs[*index] = PreviewSpec::from_info(&info);
            }
            false
        });
        self.pending.len() != count
    }

    pub(crate) fn append_to(&self, drag: &mut ImportDrag, project: &Project, placement: Placement) {
        drag.append(project, placement, self.specs.iter().copied());
    }
}

impl Scene {
    /// Finish accepted file drops even while the timeline surface is detached.
    pub fn poll_external_content(&mut self) -> bool {
        let mut changed = self.poll_file_preview();
        while let Some(completion) = {
            let mut project = self.project.borrow_mut();
            self.external.imports.poll(&mut project, self.wake.as_ref())
        } {
            changed = true;
            if let Err(error) =
                crate::import::finish_track_import(&self.player, &self.selection, completion)
            {
                self.pending_errors.push_back(error);
            }
        }
        changed |= self.external.imports.preview_changed();
        if changed {
            self.media_refresh.redraw.set(true);
        }
        changed
    }

    pub fn update_external_file_preview(
        &mut self,
        paths: &[PathBuf],
        kinds: &[import::FileKind],
        point: Vec2,
    ) {
        let Some(placement) = self.external_drop_placement(point) else {
            self.hide_drop_preview();
            return;
        };
        if self.external.file_hover.is_none() {
            let duration = self.default_visual_duration();
            let canvas = self.project.borrow().canvas_size;
            let mut hover = FileHover::estimate(kinds, duration);
            if hover.specs.len() != paths.len() {
                self.hide_drop_preview();
                return;
            }
            for (index, (path, &kind)) in paths.iter().zip(kinds).enumerate() {
                // Hover must never prompt for trust, execute project code or stage files.
                if !requires_drop(kind)
                    && kind != import::FileKind::Visual(import::VisualMediaKind::Ebi)
                {
                    hover.pending.push((
                        index,
                        import::request_inspection(path.clone(), canvas, duration),
                    ));
                }
            }
            self.external.file_hover = Some(hover);
        }
        let hover = self.external.file_hover.as_ref().unwrap();
        self.set_import_preview(point, placement, hover.specs.clone());
    }

    fn poll_file_preview(&mut self) -> bool {
        let Some(hover) = &mut self.external.file_hover else {
            return false;
        };
        if !hover.poll() {
            return false;
        }
        if let Some(point) = self.import_preview.as_ref().and_then(|drag| drag.point) {
            let specs = hover.specs.clone();
            if let Some(placement) = self.external_drop_placement(point) {
                self.set_import_preview(point, placement, specs);
            } else {
                self.hide_drop_preview();
            }
        }
        true
    }

    pub fn update_project_file_preview(&mut self, files: &BinFiles, point: Vec2) -> bool {
        if !files.is_current() {
            self.clear_drop_preview();
            return false;
        }
        let Some(placement) = self.external_drop_placement(point) else {
            self.hide_drop_preview();
            return false;
        };
        if let Some(preview) = self
            .external
            .drop_preview
            .as_mut()
            .filter(|p| &p.files == files)
        {
            if let Some(inspection) = &mut preview.inspection {
                inspection.poll();
            }
        } else {
            self.clear_drop_preview();
            self.external.drop_preview = self.begin_drop_preview(files);
        }
        self.refresh_drop_preview(point, placement)
    }

    pub(crate) fn take_project_file_inspection(
        &mut self,
        files: &BinFiles,
    ) -> Option<ProjectFileInspection> {
        self.external
            .drop_preview
            .take()
            .filter(|p| &p.files == files)?
            .inspection
    }

    fn begin_drop_preview(&self, files: &BinFiles) -> Option<DropPreview> {
        let project = self.project.borrow();
        let indexed;
        let project = if files.paths().any(|path| {
            !project.asset_files.contains_key(path) && project.text_files.get(path).is_none()
        }) {
            indexed = project.indexed_assets().ok()?;
            indexed.as_ref()
        } else {
            &project
        };
        let kinds = files
            .paths()
            .map(|path| {
                if let Some(asset) = project.asset_files.get(path) {
                    import::file_kind(asset.path())
                } else {
                    import::file_kind(std::path::Path::new(path)).filter(|kind| {
                        *kind == import::FileKind::Visual(import::VisualMediaKind::Ebi)
                            && project.text_files.get(path).is_some()
                    })
                }
            })
            .collect::<Option<Vec<_>>>()?;
        let inspection = (kinds[0] != import::FileKind::Vtt
            && !kinds.iter().copied().any(requires_drop))
        .then(|| {
            ProjectFileInspection::start(
                project,
                files,
                self.default_visual_duration(),
                self.wake.clone(),
            )
        });
        Some(DropPreview {
            files: files.clone(),
            kinds,
            inspection,
        })
    }

    /// A completed inspection can revoke acceptance without pointer motion.
    pub fn drop_inspection_changed(&mut self) -> bool {
        self.external.drop_preview.as_mut().is_some_and(|drop| {
            !drop.files.is_current()
                || drop
                    .inspection
                    .as_mut()
                    .is_some_and(ProjectFileInspection::poll)
        })
    }

    fn refresh_drop_preview(&mut self, point: Vec2, placement: Placement) -> bool {
        let Some(drop) = &self.external.drop_preview else {
            return false;
        };
        if matches!(drop.inspection, Some(ProjectFileInspection::Ready(Err(_)))) {
            // A rejected drag must not restart inspection when it re-enters the track.
            self.hide_drop_preview();
            return false;
        }
        if drop.kinds[0] == import::FileKind::Vtt {
            return true;
        }
        let specs: Vec<_> = match &drop.inspection {
            Some(ProjectFileInspection::Ready(Ok(files))) => files
                .iter()
                .map(|file| PreviewSpec::from_info(&file.info))
                .collect(),
            _ => FileHover::estimate(&drop.kinds, self.default_visual_duration()).specs,
        };
        self.set_import_preview(point, placement, specs)
    }
}
