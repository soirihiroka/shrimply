use super::*;
use crate::import_queue::timeline_drop_row;

pub(super) struct PreviewSpec {
    pub source: project::Asset,
    pub duration: Time,
    pub visual_kind: Option<import::VisualMediaKind>,
    pub video_streams: usize,
    pub audio_streams: usize,
}

impl PreviewSpec {
    pub(super) fn from_info(info: &import::MediaInfo) -> Self {
        Self {
            source: info.source.clone(),
            duration: info.duration,
            visual_kind: info.visual_kind,
            video_streams: info.video_streams,
            audio_streams: info.audio_streams,
        }
    }
}

fn project_drop_row(project: &Project, y: f64) -> Result<Option<usize>, &'static str> {
    if project.expanded_sequence_paths.is_empty() {
        let count = crate::rows::row_count(project);
        return Ok(crate::math::track_row_at_y(y).filter(|&i| i < count));
    }
    timeline_drop_row(&crate::rows::rows(project), y)
}

impl Scene {
    pub fn external_placement(&self, point: Option<Vec2>) -> crate::import_queue::Placement {
        match point {
            Some(point) => {
                let start = crate::math::time_at_x(self.view, point.x.into());
                crate::import_queue::Placement {
                    start: self.snap_repository.snap(start).unwrap_or(start),
                    target: crate::items::NewItemTarget::AtY(self.external_drop_y(point)),
                    collision: self.drag_collision_mode,
                }
            }
            None => crate::import_queue::Placement {
                start: player_state::current_time(&self.player),
                target: crate::items::NewItemTarget::Automatic,
                collision: self.drag_collision_mode,
            },
        }
    }

    pub(crate) fn external_drop_y(&self, point: Vec2) -> f64 {
        pointer::content_y(self.view, f64::from(point.y))
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.pending_errors.pop_front()
    }

    pub fn external_drop_target(&self, point: Vec2) -> bool {
        self.drop_surface_target(point)
            && project_drop_row(&self.project.borrow(), self.external_drop_y(point)).is_ok()
    }

    pub(crate) fn drop_surface_target(&self, point: Vec2) -> bool {
        f64::from(point.x) >= self.view.timeline_x()
            && self.pointer_in_viewport(point)
            && self.scrollbar_at(point).is_none()
    }

    pub fn clear_drop_preview(&mut self) {
        self.media_refresh.redraw.set(true);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.external.drop_preview = None;
        }
        self.import_preview = None;
    }

    pub(super) fn set_import_preview(&mut self, point: Vec2, spec: PreviewSpec) -> bool {
        let project = self.project.borrow();
        let placement = self.external_placement(Some(point));
        let y = self.external_drop_y(point);
        let target = match project_drop_row(&project, y) {
            Ok(Some(row)) => items::NewItemTarget::AtY(crate::math::row_y(row)),
            Ok(None) => items::NewItemTarget::Automatic,
            Err(_) => {
                self.import_preview = None;
                return false;
            }
        };
        self.import_preview = Some(TimelineImportPreview {
            source: spec.source,
            duration: spec.duration,
            visual_kind: spec.visual_kind,
            preview: import::preview(
                &project,
                spec.duration,
                spec.video_streams,
                spec.audio_streams,
                placement.start,
                target,
                placement.collision,
            ),
        });
        true
    }

    #[cfg(target_arch = "wasm32")]
    fn bin_info(&self, path: &str) -> Option<Arc<import::MediaInfo>> {
        let project = self.project.borrow();
        let mut info = self
            .media_info
            .get(project.asset_files.get(path)?.path())?
            .clone();
        if info.source.project_path() != Some(path) {
            Arc::make_mut(&mut info).source = project.asset_files[path]
                .clone()
                .with_project_path(path.to_owned());
        }
        Some(info)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn update_project_file_preview(&mut self, payload: &str, point: Vec2) -> bool {
        self.clear_drop_preview();
        if !self.external_drop_target(point) {
            return false;
        }
        let Some((_, paths)) = shrimply_editing_api::bin_drag::dragged_bin_files(payload) else {
            return false;
        };
        if self.project.borrow().text_files.get(&paths[0]).is_some() {
            return self.set_import_preview(
                point,
                PreviewSpec {
                    source: project::Asset::default(),
                    duration: self.default_visual_duration,
                    visual_kind: Some(import::VisualMediaKind::Ebi),
                    video_streams: 1,
                    audio_streams: 0,
                },
            );
        }
        let Some(info) = self.bin_info(&paths[0]) else {
            return false;
        };
        self.set_import_preview(point, PreviewSpec::from_info(&info))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn drop_bin_files(&mut self, payload: String, point: Vec2) -> Result<(), String> {
        self.clear_drop_preview();
        let (_, paths) = shrimply_editing_api::bin_drag::dragged_bin_files(&payload)
            .ok_or("Invalid project file")?;
        let project = self.project.borrow().clone();
        let files = paths
            .iter()
            .map(|path| {
                if project.text_files.get(path).is_some() {
                    return import::inspect_project_ebi(
                        &project,
                        path,
                        self.default_visual_duration,
                    )
                    .map(Arc::new);
                }
                self.bin_info(path)
                    .ok_or_else(|| format!("Missing project file {path}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.import_media(
            project,
            files,
            Some(self.external_placement(Some(point))),
            None,
        )
    }
}
