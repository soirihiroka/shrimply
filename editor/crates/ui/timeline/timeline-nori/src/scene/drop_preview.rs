use super::*;
use crate::external_content::OfferedFiles;
use crate::import_queue::{Inspection, Placement, ProjectFileInspection};
use placement::PreviewSpec;
use shrimply_editing_api::bin_drag::BinFiles;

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
    fn estimates(kinds: &[import::FileKind], duration: Time) -> impl Iterator<Item = Self> {
        kinds
            .iter()
            .filter_map(move |&kind| Self::estimate(kind, duration))
    }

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

/// Each file keeps its own estimate until its inspection completes. The
/// entire batch moves from the hover to the queue on release.
pub(crate) struct FilePreview {
    spec: PreviewSpec,
    pub(crate) inspection: Option<Inspection>,
}

impl FilePreview {
    pub(crate) fn estimates(kinds: &[import::FileKind], duration: Time) -> Box<[Self]> {
        PreviewSpec::estimates(kinds, duration)
            .map(|spec| Self {
                spec,
                inspection: None,
            })
            .collect()
    }

    pub(crate) fn poll(files: &mut [Self]) -> bool {
        let mut changed = false;
        for file in files {
            if let Some(job) = &file.inspection
                && let Some(result) = job.result()
            {
                file.inspection = None;
                if let Ok(info) = result {
                    file.spec = PreviewSpec::from_info(&info);
                    changed = true;
                }
            }
        }
        changed
    }
}

impl ImportDrag {
    pub(crate) fn append_files(
        &mut self,
        project: &Project,
        placement: Placement,
        files: &[FilePreview],
    ) {
        self.append(project, placement, files.iter().map(|file| file.spec));
    }
}

impl Scene {
    /// Finish accepted file drops even while the timeline surface is detached.
    pub fn poll_external_content(&mut self) -> bool {
        let mut changed = FilePreview::poll(&mut self.external.file_hover);
        if changed && let Some(point) = self.import_preview.as_ref().and_then(|drag| drag.point) {
            self.update_external_file_preview(None, point);
        }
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

    pub fn update_external_file_preview(&mut self, files: Option<&OfferedFiles>, point: Vec2) {
        let Some(placement) = self.external_drop_placement(point) else {
            self.hide_drop_preview();
            return;
        };
        if self.external.file_hover.is_empty() {
            let Some(files) = files else { return };
            let Ok(kinds) = &files.kinds else { return };
            let duration = self.default_visual_duration();
            let canvas = self.project.borrow().canvas_size;
            let mut previews = FilePreview::estimates(kinds, duration);
            // Never prompt for trust, execute project code or stage files on hover.
            for ((path, &kind), preview) in files.paths().iter().zip(kinds).zip(&mut previews) {
                if !requires_drop(kind)
                    && kind != import::FileKind::Visual(import::VisualMediaKind::Ebi)
                {
                    preview.inspection =
                        Some(import::request_inspection(path.clone(), canvas, duration));
                }
            }
            self.external.file_hover = previews;
        }
        let files = std::mem::take(&mut self.external.file_hover);
        self.set_import_preview(point, placement, files.iter().map(|file| file.spec));
        self.external.file_hover = files;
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
            _ => {
                let duration = self.default_visual_duration();
                PreviewSpec::estimates(&drop.kinds, duration).collect()
            }
        };
        self.set_import_preview(point, placement, specs)
    }
}
