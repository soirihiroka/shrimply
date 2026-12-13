use super::*;
use crate::import_queue::timeline_drop_row;
impl Scene {
    pub(crate) fn external_placement(&self, point: Option<Vec2>) -> crate::import_queue::Placement {
        match point {
            Some(point) => {
                let start = crate::math::time_at_x(self.view(), point.x.into());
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
        f64::from(point.y).max(crate::metrics::RULER_HEIGHT) + self.view().scroll_y
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.pending_errors.pop_front()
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

    pub fn clear_drop_preview(&mut self) {
        self.media_refresh.redraw.set(true);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.drop_preview = None;
            self.text_drop_preview = None;
        }
        self.import_preview = None;
    }

    pub(super) fn set_import_preview(
        &mut self,
        point: Vec2,
        source: project::Asset,
        duration: Time,
        visual_kind: Option<import::VisualMediaKind>,
        video_streams: usize,
        audio_streams: usize,
    ) -> bool {
        let project = self.project.borrow();
        let placement = self.external_placement(Some(point));
        let y = self.external_drop_y(point);
        let rows = items::track_rows(&project);
        let target = match timeline_drop_row(&rows, y) {
            Ok(Some(row)) => items::NewItemTarget::AtY(crate::drawing::row_y(row)),
            Ok(None) => items::NewItemTarget::Automatic,
            Err(_) => {
                self.import_preview = None;
                return false;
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
            // Do not compile the script at pointer-move frequency.
            return self.set_import_preview(
                point,
                project::Asset::default(),
                self.default_visual_duration,
                Some(import::VisualMediaKind::Ebi),
                1,
                0,
            );
        }
        let Some(info) = self.bin_info(&paths[0]) else {
            return false;
        };
        self.set_import_preview(
            point,
            info.source.clone(),
            info.duration,
            info.visual_kind,
            info.video_streams,
            info.audio_streams,
        )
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
        self.import_media(project, files, Some(point), None)
    }
}
