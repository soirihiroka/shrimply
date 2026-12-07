use super::*;
use shrimply_resource_pipeline::{Event, Subscription, TryNext};
use std::path::PathBuf;

use crate::import_queue::{ProjectFileInspection, timeline_drop_row};
use shrimply_editing_api::imports::dragged_bin_file;

#[derive(PartialEq)]
enum DropSource {
    File(PathBuf),
    ProjectFile(PathBuf, String),
}

enum Inspection {
    File(Subscription<import::InspectionKey, (), import::MediaInfo>),
    ProjectFile(ProjectFileInspection),
}

pub(super) struct DropPreview {
    source: DropSource,
    asset: project::Asset,
    kind: import::FileKind,
    point: Option<Vec2>,
    inspection: Option<Inspection>,
    info: Option<Arc<import::MediaInfo>>,
}

impl DropPreview {
    fn poll(&mut self) -> bool {
        match self.inspection.as_mut() {
            Some(Inspection::ProjectFile(inspection)) => inspection.poll(),
            Some(Inspection::File(subscription)) => loop {
                match subscription.try_next() {
                    TryNext::Empty => return false,
                    TryNext::Event(Event::Progress(_)) => continue,
                    TryNext::Event(Event::Finished(info)) => {
                        self.info = Some(info);
                        self.inspection = None;
                        return true;
                    }
                    result => {
                        if let TryNext::Event(Event::Failed(error)) = result {
                            tracing::warn!(path = %self.asset.path().display(), %error, "Could not inspect drag preview");
                        }
                        self.inspection = None;
                        return false;
                    }
                }
            },
            None => false,
        }
    }

    fn info(&self) -> Option<&import::MediaInfo> {
        match &self.inspection {
            Some(Inspection::ProjectFile(inspection)) => inspection.info(),
            _ => self.info.as_deref(),
        }
    }
}

impl Scene {
    pub fn text_preview(
        &self,
        text: String,
        point: Vec2,
    ) -> Option<crate::external_content::TextPreview> {
        if !self.external_drop_target(point) {
            return None;
        }
        let project = self.project.borrow();
        let x = f64::from(point.x);
        let y = f64::from(point.y);
        if text.is_empty() {
            return None;
        }
        let (kind, track_index, _) = items::track_at_y(&project, y + self.view.scroll_y)?;
        let start = Time::from_seconds_f64(x_to_time(x, self.view));
        let start = self.snap_repository.snap(start).unwrap_or(start);
        let mut end = start
            .saturating_add(self.default_visual_duration)
            .snapped(project.frame_step());
        match kind {
            TrackKind::Comment => {
                for item in &project.comment_tracks.get(track_index)?.items {
                    if item.start <= start && start < item.end {
                        return None;
                    }
                    if item.start > start {
                        end = end.min(item.start);
                        break;
                    }
                }
            }
            TrackKind::Caption => {
                for item in &project.caption_tracks.get(track_index)?.items {
                    if item.start <= start && start < item.end {
                        return None;
                    }
                    if item.start > start {
                        end = end.min(item.start);
                        break;
                    }
                }
            }
            TrackKind::Video => {
                for item in &project.video_tracks.get(track_index)?.items {
                    if item.start <= start && start < item.end {
                        return None;
                    }
                    if item.start > start {
                        end = end.min(item.start);
                        break;
                    }
                }
            }
            TrackKind::Audio => return None,
        }
        (end > start).then_some(crate::external_content::TextPreview {
            text,
            kind,
            track_index,
            start,
            end,
        })
    }

    pub fn update_text_drop_preview(&mut self, text: String, point: Vec2) -> bool {
        self.clear_drop_preview();
        self.text_drop_preview = self.text_preview(text, point);
        self.text_drop_preview.is_some()
    }

    pub fn external_drop_target(&self, point: Vec2) -> bool {
        if !self.drop_surface_target(point) {
            return false;
        }
        let rows = items::track_rows(&self.project.borrow());
        timeline_drop_row(&rows, self.external_drop_y(point)).is_ok()
    }

    pub(crate) fn drop_surface_target(&self, point: Vec2) -> bool {
        f64::from(point.x) >= timeline_x(self.view)
            && self.pointer_in_viewport(point)
            && self.scrollbar_at(point).is_none()
    }

    pub fn update_drop_preview(&mut self, path: PathBuf, point: Vec2) -> bool {
        self.update_media_drop_preview(DropSource::File(path), point)
    }

    pub fn update_project_file_preview(&mut self, payload: &str, point: Vec2) -> bool {
        let Some((project_path, path)) = dragged_bin_file(payload) else {
            self.clear_drop_preview();
            return false;
        };
        self.update_media_drop_preview(DropSource::ProjectFile(project_path, path), point)
    }

    pub(crate) fn take_project_file_inspection(
        &mut self,
        project_path: &std::path::Path,
        path: &str,
    ) -> Option<ProjectFileInspection> {
        let preview = self.drop_preview.as_mut()?;
        let DropSource::ProjectFile(project, key) = &preview.source else {
            return None;
        };
        if project.as_path() != project_path || key != path {
            return None;
        }
        match preview.inspection.take() {
            Some(Inspection::ProjectFile(inspection)) => Some(inspection),
            _ => None,
        }
    }

    fn update_media_drop_preview(&mut self, source: DropSource, point: Vec2) -> bool {
        if !self.external_drop_target(point) {
            if let Some(preview) = self
                .drop_preview
                .as_mut()
                .filter(|drop| drop.source == source)
            {
                preview.point = None;
                self.import_preview = None;
                self.media_refresh.redraw.set(true);
            } else {
                self.clear_drop_preview();
            }
            return false;
        }
        self.text_drop_preview = None;
        if let Some(preview) = self
            .drop_preview
            .as_mut()
            .filter(|drop| drop.source == source)
        {
            preview.point = Some(point);
        } else {
            let preview = self.begin_drop_preview(source, point);
            self.clear_drop_preview();
            match preview {
                Ok(preview) => self.drop_preview = preview,
                Err(()) => return false,
            }
        }
        self.media_refresh.redraw.set(true);
        self.poll_drop_preview();
        true
    }

    fn begin_drop_preview(
        &self,
        source: DropSource,
        point: Vec2,
    ) -> Result<Option<DropPreview>, ()> {
        let project = self.project.borrow();
        let asset = match &source {
            DropSource::File(path) => project::Asset::new(path.clone()),
            DropSource::ProjectFile(_, path) => {
                if let Some(asset) = project.asset_files.get(path) {
                    asset.clone().with_project_path(path.as_str())
                } else if project.text_files.get(path).is_some() {
                    let asset = project::Asset::new(PathBuf::from(path));
                    if import::file_kind(asset.path())
                        != Some(import::FileKind::Visual(import::VisualMediaKind::Ebi))
                    {
                        return Err(());
                    }
                    asset
                } else {
                    let indexed = project.indexed_assets().map_err(|_| ())?;
                    indexed
                        .asset_files
                        .get(path)
                        .ok_or(())?
                        .clone()
                        .with_project_path(path.as_str())
                }
            }
        };
        let kind = import::file_kind(asset.path()).ok_or(())?;
        if kind == import::FileKind::Vtt {
            return if matches!(source, DropSource::ProjectFile(..)) {
                Ok(None)
            } else {
                Err(())
            };
        }
        let inspection = (!matches!(
            kind,
            import::FileKind::RemuxToMp4
                | import::FileKind::Visual(
                    import::VisualMediaKind::Manim | import::VisualMediaKind::Blender
                )
        ))
        .then(|| match &source {
            DropSource::File(path) => Inspection::File(import::request_inspection(
                path.clone(),
                project.canvas_size,
                self.default_visual_duration,
            )),
            DropSource::ProjectFile(_, path) => {
                Inspection::ProjectFile(ProjectFileInspection::start(
                    &project,
                    path,
                    self.default_visual_duration,
                    self.wake.clone(),
                ))
            }
        });
        Ok(Some(DropPreview {
            source,
            asset,
            kind,
            point: Some(point),
            inspection,
            info: None,
        }))
    }

    pub fn clear_drop_preview(&mut self) {
        self.media_refresh.redraw.set(true);
        self.drop_preview = None;
        self.import_preview = None;
        self.text_drop_preview = None;
    }

    pub(super) fn poll_drop_preview(&mut self) -> bool {
        let Some(drop) = self.drop_preview.as_mut() else {
            return false;
        };
        let changed = drop.poll();
        let Some(point) = drop.point else {
            return false;
        };
        let (source, duration, visual_kind, video_streams, audio_streams) =
            if let Some(info) = drop.info() {
                (
                    info.source.clone(),
                    info.duration,
                    info.visual_kind,
                    info.video_streams,
                    info.audio_streams,
                )
            } else {
                let (visual_kind, video_streams, audio_streams) = match drop.kind {
                    import::FileKind::Visual(import::VisualMediaKind::Video)
                    | import::FileKind::RemuxToMp4 => (Some(import::VisualMediaKind::Video), 1, 1),
                    import::FileKind::Visual(kind) => (Some(kind), 1, 0),
                    import::FileKind::Audio => (None, 0, 1),
                    import::FileKind::Vtt => return false,
                };

                (
                    drop.asset.clone(),
                    self.default_visual_duration,
                    visual_kind,
                    video_streams,
                    audio_streams,
                )
            };
        if video_streams == 0 && audio_streams == 0 {
            self.import_preview = None;
            return changed;
        }

        let project = self.project.borrow();
        let placement = self.external_placement(Some(point));
        let y = self.external_drop_y(point);
        let rows = items::track_rows(&project);
        let target = match timeline_drop_row(&rows, y) {
            Ok(Some(row)) => items::NewItemTarget::AtY(crate::drawing::row_y(row)),
            Ok(None) => items::NewItemTarget::Automatic,
            Err(_) => {
                self.import_preview = None;
                return changed;
            }
        };
        self.import_preview = Some(TimelineImportPreview {
            source,
            duration,
            visual_kind,
            preview: import::preview(
                &project,
                duration,
                video_streams,
                audio_streams,
                placement.start,
                target,
                placement.collision,
            ),
            y,
        });
        changed
    }
}
