use super::*;
use crate::import_queue::{Placement, timeline_drop_row};
use crate::rows::TrackLayout;
#[cfg(target_arch = "wasm32")]
use shrimply_editing_api::bin_drag::BinFiles;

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
        let row = if project.expanded_sequence_paths.is_empty() {
            crate::math::track_row_at_y(y).filter(|&i| i < crate::rows::root_count(&project))
        } else {
            let fresh;
            let layout = if let Some(layout) = &self.track_layout
                && self.revision == player_state::snapshot(&self.player).revision
                && self.expanded_paths == project.expanded_sequence_paths
            {
                layout
            } else {
                fresh = TrackLayout::build(&project, &[]);
                &fresh
            };
            timeline_drop_row(layout, y).ok()?.map(|(index, _)| index)
        };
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
        }
        self.hide_drop_preview();
    }

    pub fn hide_drop_preview(&mut self) {
        if self.import_preview.take().is_some() {
            self.media_refresh.redraw.set(true);
        }
    }

    pub(super) fn set_import_preview(&mut self, placement: Placement, spec: PreviewSpec) -> bool {
        if spec.video_streams == 0 && spec.audio_streams == 0 {
            self.hide_drop_preview();
            return false;
        }
        self.media_refresh.redraw.set(true);
        self.import_preview = Some(TimelineImportPreview {
            source: spec.source,
            duration: spec.duration,
            visual_kind: spec.visual_kind,
            preview: import::preview(
                &self.project.borrow(),
                spec.duration,
                spec.video_streams,
                spec.audio_streams,
                placement.start,
                placement.target,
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
                placement,
                PreviewSpec {
                    source: project::Asset::default(),
                    duration: self.default_visual_duration(),
                    visual_kind: Some(import::VisualMediaKind::Ebi),
                    video_streams: 1,
                    audio_streams: 0,
                },
            );
        }
        let Some(info) = self.bin_info(first) else {
            return false;
        };
        !info.caption_cues.is_empty()
            || self.set_import_preview(placement, PreviewSpec::from_info(&info))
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
