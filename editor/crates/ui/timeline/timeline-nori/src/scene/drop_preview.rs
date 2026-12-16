use super::*;
use crate::import_queue::{Placement, ProjectFileInspection};
use shrimply_editing_api::bin_drag::BinFiles;
use std::path::PathBuf;

pub(super) struct DropPreview {
    files: BinFiles,
    asset: project::Asset,
    kind: import::FileKind,
    point: Vec2,
    inspection: Option<ProjectFileInspection>,
}

impl Scene {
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
            preview.point = point;
            if let Some(inspection) = &mut preview.inspection {
                inspection.poll();
            }
        } else {
            self.clear_drop_preview();
            self.external.drop_preview = self.begin_drop_preview(files, point);
        }
        self.refresh_drop_preview(placement)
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

    fn begin_drop_preview(&self, files: &BinFiles, point: Vec2) -> Option<DropPreview> {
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
        let first = files.first();
        let asset = project.asset_files.get(first);
        let kind =
            import::file_kind(asset.map_or(std::path::Path::new(first), project::Asset::path))?;
        let asset = if let Some(asset) = asset {
            asset.clone().with_project_path(first)
        } else if kind == import::FileKind::Visual(import::VisualMediaKind::Ebi)
            && project.text_files.get(first).is_some()
        {
            project::Asset::new(PathBuf::from(first))
        } else {
            return None;
        };
        let requires_drop = |k| {
            matches!(
                k,
                import::FileKind::RemuxToMp4
                    | import::FileKind::Visual(
                        import::VisualMediaKind::Manim | import::VisualMediaKind::Blender
                    )
            )
        };
        let inspection = (kind != import::FileKind::Vtt
            && !requires_drop(kind)
            && !files.paths().skip(1).any(|path| {
                project
                    .asset_files
                    .get(path)
                    .and_then(|a| import::file_kind(a.path()))
                    .is_some_and(requires_drop)
            }))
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
            asset,
            kind,
            point,
            inspection,
        })
    }

    pub(super) fn poll_drop_preview(&mut self) -> bool {
        let Some(drop) = self.external.drop_preview.as_mut() else {
            return false;
        };
        if !drop.files.is_current() {
            self.clear_drop_preview();
            return true;
        }
        if self.import_preview.is_none()
            || !drop
                .inspection
                .as_mut()
                .is_some_and(ProjectFileInspection::poll)
        {
            return false;
        }
        let point = drop.point;
        if let Some(placement) = self.external_drop_placement(point) {
            self.refresh_drop_preview(placement);
        } else {
            self.hide_drop_preview();
        }
        true
    }

    fn refresh_drop_preview(&mut self, placement: Placement) -> bool {
        let Some(drop) = &self.external.drop_preview else {
            return false;
        };
        if matches!(drop.inspection, Some(ProjectFileInspection::Ready(Err(_)))) {
            // A rejected drag must not restart inspection when it re-enters the track.
            self.hide_drop_preview();
            return false;
        }
        let spec = if let Some(info) = drop
            .inspection
            .as_ref()
            .and_then(ProjectFileInspection::info)
        {
            placement::PreviewSpec::from_info(info)
        } else {
            let (visual_kind, video_streams, audio_streams) = match drop.kind {
                import::FileKind::Visual(import::VisualMediaKind::Video)
                | import::FileKind::RemuxToMp4 => (Some(import::VisualMediaKind::Video), 1, 1),
                import::FileKind::Visual(kind) => (Some(kind), 1, 0),
                import::FileKind::Audio => (None, 0, 1),
                import::FileKind::Vtt => return true,
            };
            placement::PreviewSpec {
                source: drop.asset.clone(),
                duration: self.default_visual_duration(),
                visual_kind,
                video_streams,
                audio_streams,
            }
        };
        self.set_import_preview(placement, spec)
    }
}
