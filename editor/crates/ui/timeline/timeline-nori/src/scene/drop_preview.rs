use super::*;
use crate::import_queue::ProjectFileInspection;
use shrimply_editing_api::imports::dragged_bin_files;
use std::path::PathBuf;

pub(super) struct DropPreview {
    project_path: PathBuf,
    paths: Vec<String>,
    asset: project::Asset,
    kind: import::FileKind,
    point: Option<Vec2>,
    inspection: Option<ProjectFileInspection>,
}

impl Scene {
    pub fn update_project_file_preview(&mut self, payload: &str, point: Vec2) -> bool {
        let Some((project_path, paths)) = dragged_bin_files(payload) else {
            self.clear_drop_preview();
            return false;
        };
        if !self.external_drop_target(point) {
            if let Some(preview) = self
                .drop_preview
                .as_mut()
                .filter(|drop| drop.project_path == project_path && drop.paths == paths)
            {
                preview.point = None;
                self.import_preview = None;
                self.media_refresh.redraw.set(true);
            } else {
                self.clear_drop_preview();
            }
            return false;
        }
        if let Some(preview) = self
            .drop_preview
            .as_mut()
            .filter(|drop| drop.project_path == project_path && drop.paths == paths)
        {
            preview.point = Some(point);
        } else {
            let preview = self.begin_drop_preview(project_path, paths, point);
            self.clear_drop_preview();
            match preview {
                Ok(preview) => self.drop_preview = preview,
                Err(()) => return false,
            }
        }
        self.media_refresh.redraw.set(true);
        self.poll_drop_preview();
        self.drop_preview.as_ref().is_none_or(|p| {
            !matches!(p.inspection, Some(ProjectFileInspection::Ready(Err(_))))
        })
    }

    pub(crate) fn take_project_file_inspection(
        &mut self,
        project_path: &std::path::Path,
        paths: &[String],
    ) -> Option<ProjectFileInspection> {
        let preview = self.drop_preview.as_mut()?;
        (preview.project_path == project_path && preview.paths == paths)
            .then(|| preview.inspection.take())
            .flatten()
    }

    fn begin_drop_preview(
        &self,
        project_path: PathBuf,
        paths: Vec<String>,
        point: Vec2,
    ) -> Result<Option<DropPreview>, ()> {
        let project = self.project.borrow();
        let indexed;
        let project = if paths.iter().any(|path| {
            !project.asset_files.contains_key(path) && project.text_files.get(path).is_none()
        }) {
            indexed = project.indexed_assets().map_err(|_| ())?;
            indexed.as_ref()
        } else {
            &project
        };
        let first = paths.first().expect("decoded project file drag is nonempty");
        let asset = if let Some(asset) = project.asset_files.get(first) {
            asset.clone().with_project_path(first.as_str())
        } else {
            let asset = project::Asset::new(PathBuf::from(first));
            if project.text_files.get(first).is_none()
                || import::file_kind(asset.path())
                    != Some(import::FileKind::Visual(import::VisualMediaKind::Ebi))
            {
                return Err(());
            }
            asset
        };
        let kind = import::file_kind(asset.path()).ok_or(())?;
        if kind == import::FileKind::Vtt {
            return Ok(None);
        }
        let requires_drop = |k| {
            matches!(
                k,
                import::FileKind::RemuxToMp4
                    | import::FileKind::Visual(
                        import::VisualMediaKind::Manim | import::VisualMediaKind::Blender
                    )
            )
        };
        let inspection = (!paths.iter().any(|path| {
            project
                .asset_files
                .get(path)
                .and_then(|a| import::file_kind(a.path()))
                .is_some_and(requires_drop)
        }))
        .then(|| {
            ProjectFileInspection::start(
                project,
                &paths,
                self.default_visual_duration,
                self.wake.clone(),
            )
        });
        Ok(Some(DropPreview {
            project_path,
            paths,
            asset,
            kind,
            point: Some(point),
            inspection,
        }))
    }

    pub(super) fn poll_drop_preview(&mut self) -> bool {
        let Some(drop) = self.drop_preview.as_mut() else {
            return false;
        };
        let changed = drop.inspection.as_mut().is_some_and(ProjectFileInspection::poll);
        if matches!(drop.inspection, Some(ProjectFileInspection::Ready(Err(_)))) {
            self.import_preview = None;
            return changed;
        }
        let Some(point) = drop.point else {
            return false;
        };
        let spec = if let Some(info) = drop.inspection.as_ref().and_then(ProjectFileInspection::info)
        {
            placement::PreviewSpec {
                source: info.source.clone(),
                duration: info.duration,
                visual_kind: info.visual_kind,
                video_streams: info.video_streams,
                audio_streams: info.audio_streams,
            }
        } else {
            let (visual_kind, video_streams, audio_streams) = match drop.kind {
                import::FileKind::Visual(import::VisualMediaKind::Video)
                | import::FileKind::RemuxToMp4 => (Some(import::VisualMediaKind::Video), 1, 1),
                import::FileKind::Visual(kind) => (Some(kind), 1, 0),
                import::FileKind::Audio => (None, 0, 1),
                import::FileKind::Vtt => return false,
            };
            placement::PreviewSpec {
                source: drop.asset.clone(),
                duration: self.default_visual_duration,
                visual_kind,
                video_streams,
                audio_streams,
            }
        };
        if spec.video_streams == 0 && spec.audio_streams == 0 {
            self.import_preview = None;
            return changed;
        }
        self.set_import_preview(point, spec);
        changed
    }
}
