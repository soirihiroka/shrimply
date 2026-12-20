use super::*;
use crate::import_queue::Placement;
#[cfg(target_arch = "wasm32")]
use shrimply_editing_api::bin_drag::BinFiles;

#[derive(Default)]
pub(crate) struct ImportDrag {
    // Released files stay at their snapped destination until the batch finishes.
    pub point: Option<Vec2>,
    pub clips: Vec<(import::ImportPreview, drawing::decoration::Icon)>,
    pub virtual_tracks: Vec<(TrackKind, usize)>,
}

#[derive(Clone, Copy)]
pub(super) struct PreviewSpec {
    pub icon: drawing::decoration::Icon,
    pub duration: Time,
    pub video_streams: usize,
    pub audio_streams: usize,
}

impl PreviewSpec {
    pub(super) fn from_info(info: &import::MediaInfo) -> Self {
        Self {
            icon: drawing::video_item_icon(&import::video_content_for_import(info)),
            duration: info.duration,
            video_streams: info.video_streams,
            audio_streams: info.audio_streams,
        }
    }
}

impl ImportDrag {
    pub(super) fn append(
        &mut self,
        project: &Project,
        placement: Placement,
        specs: impl IntoIterator<Item = PreviewSpec>,
    ) -> bool {
        let mut start = placement.start;
        for spec in specs {
            if spec.video_streams == 0 && spec.audio_streams == 0 {
                return false;
            }
            let preview = import::preview(
                project,
                spec.duration,
                spec.video_streams,
                spec.audio_streams,
                start,
                placement.target,
                placement.collision,
            );
            for &track in &preview.virtual_tracks {
                if !self.virtual_tracks.contains(&track) {
                    self.virtual_tracks.push(track);
                }
            }
            start = preview.end;
            self.clips.push((preview, spec.icon));
        }
        true
    }
}

impl Scene {
    pub(crate) fn external_placement(&self, point: Option<Vec2>) -> Placement {
        let tools = self.preferences.tools.get();
        match point {
            Some(point) => {
                let view = self.presented_view();
                let start = crate::math::time_at_x(view, point.x.into());
                Placement {
                    start: if tools.snap_radius_px.is_some() {
                        self.snap_repository.snap(start).unwrap_or(start)
                    } else {
                        start
                    },
                    target: NewItemTarget::AtY(pointer::content_y(view, point.y.into())),
                    collision: tools.drag_collision,
                }
            }
            None => Placement {
                start: player_state::current_time(&self.player),
                target: NewItemTarget::Automatic,
                collision: tools.drag_collision,
            },
        }
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.pending_errors.pop_front()
    }

    pub fn external_drop_placement(&self, point: Vec2) -> Option<Placement> {
        if !self.drop_surface_target(point) {
            return None;
        }
        let mut placement = self.external_placement(Some(point));
        let NewItemTarget::AtY(y) = placement.target else {
            return None;
        };
        let project = self.project.borrow();
        let row = crate::math::track_row_at_y(y).filter(|&i| i < crate::rows::root_count(&project));
        placement.target = row.map_or(NewItemTarget::Automatic, |row| {
            NewItemTarget::AtY(crate::math::row_y(row))
        });
        Some(placement)
    }

    pub(crate) fn drop_surface_target(&self, point: Vec2) -> bool {
        f64::from(point.x) >= self.view.timeline_x()
            && self.pointer_in_viewport(point)
            && self.scrollbar_at(point).is_none()
    }

    pub fn clear_drop_preview(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.external.drop_preview = None;
            self.external.file_hover = None;
        }
        self.hide_drop_preview();
    }

    pub fn hide_drop_preview(&mut self) {
        if self.import_preview.take().is_some() {
            self.drags.move_preview = Default::default();
            self.media_refresh.redraw.set(true);
        }
    }

    pub(super) fn set_import_preview(
        &mut self,
        point: Vec2,
        placement: Placement,
        specs: impl IntoIterator<Item = PreviewSpec>,
    ) -> bool {
        let mut drag = ImportDrag {
            point: Some(point),
            ..Default::default()
        };
        if !drag.append(&self.project.borrow(), placement, specs) {
            self.hide_drop_preview();
            return false;
        }
        self.media_refresh.redraw.set(true);
        self.import_preview = Some(drag);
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
    pub fn update_project_file_preview(&mut self, files: &BinFiles, point: Vec2) -> bool {
        self.clear_drop_preview();
        if !files.is_current() {
            return false;
        }
        let Some(placement) = self.external_drop_placement(point) else {
            return false;
        };
        let first = files.first();
        if self.project.borrow().text_files.get(first).is_some() {
            return self.set_import_preview(
                point,
                placement,
                [PreviewSpec {
                    icon: drawing::decoration::Icon("code-symbolic"),
                    duration: self.default_visual_duration(),
                    video_streams: 1,
                    audio_streams: 0,
                }],
            );
        }
        let Some(info) = self.bin_info(first) else {
            return false;
        };
        !info.caption_cues.is_empty()
            || self.set_import_preview(point, placement, [PreviewSpec::from_info(&info)])
    }

    #[cfg(target_arch = "wasm32")]
    pub fn drop_bin_files(&mut self, files: BinFiles, point: Vec2) -> Result<(), String> {
        self.clear_drop_preview();
        if !files.is_current() {
            return Err("Files belong to a different project".into());
        }
        let project = self.project.borrow().clone();
        let files = files
            .paths()
            .map(|path| {
                if project.text_files.get(path).is_some() {
                    return import::inspect_project_ebi(
                        &project,
                        path,
                        self.default_visual_duration(),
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
