use std::path::PathBuf;

use super::item_address::{SequenceTrack, TimelineItem, TimelineTrack};
use super::*;

#[derive(Clone, Debug)]
pub enum BinItem {
    Sequence(Uuid),
    File(Box<str>),
}

/// Parsed foreign timeline, before frame-grid validation and media conversion.
pub struct InterchangeDocument {
    pub project: serde_json::Value,
    pub warnings: Vec<String>,
}

pub enum ProjectValidationOutcome {
    Valid(Project),
    FrameGridRepair(Project),
}

impl ProjectValidationOutcome {
    fn map_project(mut self, prepare: impl FnOnce(&mut Project)) -> Self {
        match &mut self {
            Self::Valid(project) | Self::FrameGridRepair(project) => prepare(project),
        }
        self
    }
}

pub fn from_json_value_with_frame_grid_repair(
    value: serde_json::Value,
) -> Result<ProjectValidationOutcome, String> {
    let project: Project = serde_json::from_value(value)
        .map_err(|error| format!("could not decode imported project: {error}"))?;
    let outcome = validate_with_frame_grid_repair(project.upgrade_recorded_controls())
        .map_err(|error| format!("could not validate imported project: {error}"))?;
    Ok(outcome.map_project(|project| {
        project.ensure_ids();
        project.normalize_media_relative_transforms();
    }))
}

pub(super) fn validate_with_frame_grid_repair(
    project: Project,
) -> Result<ProjectValidationOutcome, String> {
    project.validate_without_frame_alignment()?;
    if validate_project_frame_alignment(&project).is_ok() {
        return Ok(ProjectValidationOutcome::Valid(project));
    }
    let mut repaired = project;
    if !repaired.repair_frame_grid() {
        return Err("project is not aligned to the project frame grid".to_string());
    }
    repaired.validate()?;
    Ok(ProjectValidationOutcome::FrameGridRepair(repaired))
}

#[cfg(all(feature = "editor", not(target_arch = "wasm32")))]
pub(super) fn prepare_validation_outcome(
    outcome: ProjectValidationOutcome,
    directory: &Path,
) -> ProjectValidationOutcome {
    outcome.map_project(|project| project.prepare_local(directory))
}

#[cfg(all(feature = "editor", not(target_arch = "wasm32")))]
impl Project {
    pub fn prepare_local(&mut self, directory: &Path) {
        self.migrate_gaussian_items();
        self.resolve_media_paths(directory);
        self.ensure_ids();
        self.normalize_media_relative_transforms();
    }
}

fn repair_tracks_frame_grid<'a, T: TimelineTrack + 'a>(
    tracks: impl Iterator<Item = &'a mut T>,
    fps: Fraction,
    frame_step: Time,
) -> bool {
    let mut changed = false;
    for track in tracks {
        let mut previous_end = None;
        for item in track.items_mut() {
            let (start, end) = item.times_mut();
            changed |= repair_frame_aligned_times(start, end, &mut previous_end, fps, frame_step);
        }
    }
    changed
}

fn validate_tracks_frame_alignment<'a, T: TimelineTrack + 'a>(
    tracks: impl Iterator<Item = &'a T>,
    frame_step: Time,
) -> Result<(), String> {
    for (track_index, track) in tracks.enumerate() {
        for (item_index, item) in track.items().iter().enumerate() {
            let (start, end) = (item.start(), item.end());
            if start != start.snapped(frame_step) || end != end.snapped(frame_step) {
                return Err(format!(
                    "{} track {}, item {} is not aligned to the project frame grid",
                    T::KIND_NAME,
                    track_index + 1,
                    item_index + 1,
                ));
            }
        }
    }
    Ok(())
}

fn ensure_track_ids<'a, T: TimelineTrack + 'a>(
    tracks: impl Iterator<Item = &'a mut T>,
    seen: &mut HashSet<Uuid>,
) {
    for track in tracks {
        ensure_unique_id(track.id_mut(), seen);
    }
}

fn ensure_item_ids<'a, T: TimelineTrack + 'a>(
    tracks: impl Iterator<Item = &'a mut T>,
    seen: &mut HashSet<Uuid>,
    mut extra: impl FnMut(&mut T::Item),
) {
    for item in tracks.flat_map(TimelineTrack::items_mut) {
        ensure_unique_id(item.id_mut(), seen);
        extra(item);
    }
}

impl Project {
    fn all_tracks<'a, T: SequenceTrack + 'a>(&'a self) -> impl Iterator<Item = &'a T> {
        T::root_tracks(self).iter().chain(
            self.folded_sequences
                .iter()
                .chain(self.sequence_view.iter().map(|v| &v.main))
                .flat_map(T::folded_tracks),
        )
    }

    fn all_tracks_mut<'a, T: SequenceTrack + 'a>(&'a mut self) -> impl Iterator<Item = &'a mut T> {
        let (root, folded, main) = T::split_tracks_mut(self);
        root.iter_mut()
            .chain(folded.iter_mut().chain(main).flat_map(T::folded_tracks_mut))
    }

    fn all_comment_tracks(&self) -> impl Iterator<Item = &CommentTrack> {
        self.comment_tracks.iter().chain(
            self.folded_sequences
                .iter()
                .chain(self.sequence_view.iter().map(|v| &v.main))
                .flat_map(|s| &s.comment_tracks),
        )
    }

    fn all_comment_tracks_mut(&mut self) -> impl Iterator<Item = &mut CommentTrack> {
        let main = self.sequence_view.as_mut().map(|v| &mut v.main);
        self.comment_tracks.iter_mut().chain(
            self.folded_sequences
                .iter_mut()
                .chain(main)
                .flat_map(|s| &mut s.comment_tracks),
        )
    }

    #[cfg(feature = "editor")]
    pub fn rename(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err("Enter a project name".into());
        }
        if self.name != name {
            let original = std::mem::replace(&mut self.name, name.to_owned());
            if let Err(error) = commit_edit_checked(self, "Rename project") {
                self.name = original;
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn set_video_settings(
        &mut self,
        canvas_size: CanvasSize,
        frame_rate: Fraction,
    ) -> Result<(), String> {
        shrimply_project_types::validate_video_settings(canvas_size, frame_rate)?;
        self.canvas_size = canvas_size;
        self.fps = frame_rate;
        Ok(())
    }

    pub fn frame_step(&self) -> Time {
        panko_core::time_from_frame(1, self.fps).expect("project frame rate must be positive")
    }

    pub fn repair_frame_grid(&mut self) -> bool {
        let (fps, step) = (self.fps, self.frame_step());
        repair_tracks_frame_grid(self.all_comment_tracks_mut(), fps, step)
            | repair_tracks_frame_grid(self.caption_tracks.iter_mut(), fps, step)
            | repair_tracks_frame_grid(self.all_tracks_mut::<VisualTrack>(), fps, step)
            | repair_tracks_frame_grid(self.all_tracks_mut::<AudioTrack>(), fps, step)
    }

    pub fn has_timeline_items(&self) -> bool {
        self.caption_tracks.iter().any(|t| !t.items.is_empty())
            || self
                .all_tracks::<VisualTrack>()
                .any(|t| !t.items.is_empty())
            || self.all_tracks::<AudioTrack>().any(|t| !t.items.is_empty())
    }

    pub fn normalize_clip_transitions(&mut self) {
        self.all_tracks_mut::<VisualTrack>()
            .for_each(normalize_clip_transitions);
        self.all_tracks_mut::<AudioTrack>()
            .for_each(normalize_clip_transitions);
    }

    // A sequence edit changes the available source, never an instance's trim.
    pub(super) fn update_sequence_duration(&mut self, id: Uuid, duration: Time) {
        fn update<T: SequenceTrack>(project: &mut Project, id: Uuid, duration: Time) {
            let uses =
                |item: &T::Item| T::sequence_reference(item).is_some_and(|r| r.sequence_id == id);
            for track in project.all_tracks_mut::<T>() {
                if track.items().iter().any(uses) {
                    for item in track.items_mut().iter_mut().filter(|i| uses(i)) {
                        *T::source_duration_mut(item) = duration;
                    }
                }
            }
        }
        update::<VisualTrack>(self, id, duration);
        update::<AudioTrack>(self, id, duration);
    }

    pub fn folded_sequence(&self, id: Uuid) -> Option<&FoldedSequence> {
        self.folded_sequences.iter().find(|s| s.id == id)
    }

    pub fn folded_sequence_mut(&mut self, id: Uuid) -> Option<&mut FoldedSequence> {
        self.folded_sequences.iter_mut().find(|s| s.id == id)
    }

    pub(super) fn can_insert_sequence_reference(
        &self,
        sequence_id: Uuid,
        parent_sequence_id: Option<Uuid>,
    ) -> bool {
        let Some(parent_sequence_id) = parent_sequence_id else {
            return true;
        };
        let mut pending = vec![sequence_id];
        let mut visited = HashSet::new();
        while let Some(id) = pending.pop() {
            if id == parent_sequence_id {
                return false;
            }
            if !visited.insert(id) {
                continue;
            }
            let Some(sequence) = self.folded_sequence(id) else {
                return false;
            };
            pending.extend(
                sequence_references(&sequence.video_tracks, &sequence.audio_tracks)
                    .map(|r| r.sequence_id),
            );
        }
        true
    }

    /// Prepare a single undoable edit. Only the project manifest and clips
    /// change. A file's backing on disk is never removed.
    pub fn without_bin_item(&self, item: &BinItem) -> Result<(Self, usize), String> {
        let mut edited = self.main_snapshot();
        let mut removed = HashSet::new();
        match item {
            BinItem::Sequence(id) => {
                let index = edited
                    .folded_sequences
                    .iter()
                    .position(|s| s.id == *id)
                    .ok_or("Sequence no longer exists")?;
                edited.folded_sequences.remove(index);
                removed.extend(edited.video_items().filter_map(|clip| {
                    VisualTrack::sequence_reference(clip)
                        .filter(|r| r.sequence_id == *id)
                        .map(|_| clip.id)
                }));
                removed.extend(edited.audio_items().filter_map(|clip| {
                    AudioTrack::sequence_reference(clip)
                        .filter(|r| r.sequence_id == *id)
                        .map(|_| clip.id)
                }));
            }
            BinItem::File(path) => {
                let path = path.as_ref();
                edited.index_assets()?;
                if let Some(text) = edited.text_files.get(path) {
                    let digest = text_digest(text);
                    edited.text_files.remove(path, &digest)?;
                } else {
                    let id = edited.asset_id(path);
                    std::sync::Arc::make_mut(&mut edited.asset_files)
                        .remove(path)
                        .ok_or("Media file no longer exists")?;
                    std::sync::Arc::make_mut(&mut edited.asset_origins).remove(path);
                    std::sync::Arc::make_mut(&mut edited.asset_ids).remove(path);
                    std::sync::Arc::make_mut(&mut edited.asset_originals).remove(path);
                    edited.asset_import_sources.remove(&id);
                    edited.asset_source_revision = edited.asset_source_revision.wrapping_add(1);
                }
                for clip in edited.video_items() {
                    let mut used = clip.project_text_path() == Some(path);
                    clip.visit_assets(&mut |asset| used |= asset.project_path() == Some(path));
                    if used {
                        removed.insert(clip.id);
                    }
                }
                for clip in edited.audio_items() {
                    let mut used = clip.project_text_path() == Some(path);
                    clip.visit_assets(&mut |asset| used |= asset.project_path() == Some(path));
                    if used {
                        removed.insert(clip.id);
                    }
                }
            }
        }
        fn remove_clips<T: TimelineTrack>(track: &mut T, removed: &HashSet<Uuid>) {
            if track.items().iter().any(|i| removed.contains(&i.id())) {
                track.items_mut().retain(|i| !removed.contains(&i.id()));
            }
        }
        let durations: Vec<_> = edited
            .folded_sequences
            .iter()
            .map(FoldedSequence::duration)
            .collect();
        for track in edited.all_tracks_mut::<VisualTrack>() {
            remove_clips(track, &removed);
        }
        for track in edited.all_tracks_mut::<AudioTrack>() {
            remove_clips(track, &removed);
        }
        for (index, previous) in durations.into_iter().enumerate() {
            let sequence = &edited.folded_sequences[index];
            let duration = sequence.duration();
            if previous != duration {
                edited.update_sequence_duration(sequence.id, duration);
            }
        }
        edited.copy_view_state_from(self);
        Ok((edited, removed.len()))
    }

    pub fn prune_folded_sequences(&mut self) {
        let mut pending: Vec<_> =
            sequence_references(&self.video_tracks, &self.audio_tracks).collect();
        let mut reachable = HashSet::new();
        while let Some(reference) = pending.pop() {
            if reachable.insert(reference.sequence_id)
                && let Some(sequence) = self.folded_sequence(reference.sequence_id)
            {
                pending.extend(sequence_references(
                    &sequence.video_tracks,
                    &sequence.audio_tracks,
                ));
            }
        }
        self.folded_sequences.retain(|s| reachable.contains(&s.id));
    }

    #[cfg(all(feature = "editor", not(target_arch = "wasm32")))]
    fn migrate_gaussian_items(&mut self) {
        for item in self.video_items_mut() {
            let ply = item
                .file
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ply"));
            if !ply || !matches!(item.content, VideoItemContent::Obj(_)) {
                continue;
            }
            let VideoItemContent::Obj(scene) = std::mem::take(&mut item.content) else {
                unreachable!();
            };
            item.content = VideoItemContent::Gaussian(Box::new(shrimply_3dgs::GaussianScene {
                model: scene.model,
                camera: shrimply_3dgs::Camera3d {
                    source: scene.camera.source,
                    projection: scene.camera.projection,
                    position: scene.camera.position,
                    rotation_degrees: scene.camera.rotation_degrees,
                    vertical_fov_degrees: scene.camera.vertical_fov_degrees,
                    orthographic_height: scene.camera.orthographic_height,
                    focus_distance: scene.camera.focus_distance,
                    f_stop: scene.camera.f_stop,
                    exposure_ev: scene.camera.exposure_ev,
                },
            }));
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.sequence_view.is_some() {
            if !self.caption_tracks.is_empty() {
                return Err("Caption tracks belong to the main sequence".into());
            }
            return self.main_snapshot().validate();
        }
        self.validate_without_frame_alignment()?;
        validate_project_frame_alignment(self)
    }

    pub fn validate_shared(&self) -> Result<(), String> {
        let external = self
            .video_items()
            .filter(|i| {
                matches!(i.content, VideoItemContent::Ebi(_)) && i.project_text_path().is_none()
            })
            .map(|i| &i.file)
            .chain(
                self.audio_items()
                    .filter(|i| {
                        matches!(i.source, AudioSource::Ebi(_)) && i.project_text_path().is_none()
                    })
                    .map(|i| &i.file),
            );
        if let Some(file) = external.into_iter().next() {
            return Err(format!(
                "Shared source projects require project-owned Ebi files. Import {} into the project",
                file.path().display()
            ));
        }
        for clip in self.video_items() {
            match &clip.content {
                VideoItemContent::Browser { .. } | VideoItemContent::WebAnimation(_) => {
                    return Err("Export web clips to video before sharing the project".into());
                }
                VideoItemContent::Manim(_) | VideoItemContent::Blender(_) => {
                    return Err(format!(
                        "Shared source projects require a media export before importing {}",
                        clip.file.path().display()
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn validate_without_frame_alignment(&self) -> Result<(), String> {
        if self.format_version != PROJECT_FORMAT_VERSION {
            return Err(format!(
                "unsupported project format {}; expected {}",
                self.format_version, PROJECT_FORMAT_VERSION,
            ));
        }
        self.validate_text_files()?;
        self.validate_asset_files()?;
        validate_video_tracks(&self.video_tracks, None)?;
        validate_audio_tracks(&self.audio_tracks, false)?;
        for (i, track) in self.comment_tracks.iter().enumerate() {
            validate_track_times("comment", i, &track.items)?;
        }
        for (i, track) in self.caption_tracks.iter().enumerate() {
            validate_track_times("caption", i, &track.items)?;
        }
        let mut sequence_ids = HashSet::new();
        for sequence in &self.folded_sequences {
            if !sequence_ids.insert(sequence.id) {
                return Err(format!("duplicate folded sequence id {}", sequence.id));
            }
            for (i, track) in sequence.comment_tracks.iter().enumerate() {
                validate_track_times("comment", i, &track.items)?;
            }
            validate_video_tracks(&sequence.video_tracks, Some(sequence.id))?;
            validate_audio_tracks(&sequence.audio_tracks, true)?;
        }
        validate_sequence_references(self)
    }

    pub fn resolve_media_paths(&mut self, directory: &Path) {
        self.visit_assets_mut(|asset| {
            if !asset.as_os_str().is_empty() {
                *asset = asset.resolve_against(directory);
            }
        });
    }

    #[cfg(all(feature = "editor", not(target_arch = "wasm32")))]
    pub(super) fn make_asset_paths_portable(&mut self, directory: &Path) {
        self.visit_assets_mut(|asset| {
            if !asset.path().is_relative()
                && !asset.as_os_str().is_empty()
                && let Ok(relative) = asset.path().strip_prefix(directory)
                && !relative.as_os_str().is_empty()
            {
                *asset = Asset::new(relative);
            }
        });
    }

    pub fn ensure_ids(&mut self) {
        let mut seen_track_ids = HashSet::new();
        ensure_track_ids(self.all_comment_tracks_mut(), &mut seen_track_ids);
        ensure_track_ids(self.caption_tracks.iter_mut(), &mut seen_track_ids);
        ensure_track_ids(self.all_tracks_mut::<VisualTrack>(), &mut seen_track_ids);
        ensure_track_ids(self.all_tracks_mut::<AudioTrack>(), &mut seen_track_ids);

        let mut seen_item_ids = HashSet::new();
        let mut seen_inspectable_ids = HashSet::new();
        ensure_item_ids(self.all_comment_tracks_mut(), &mut seen_item_ids, |_| {});
        ensure_item_ids(self.caption_tracks.iter_mut(), &mut seen_item_ids, |_| {});
        ensure_item_ids(
            self.all_tracks_mut::<VisualTrack>(),
            &mut seen_item_ids,
            |item| {
                item.ensure_ids(&mut seen_inspectable_ids);
                for marker in &mut item.markers {
                    ensure_unique_id(&mut marker.id, &mut seen_inspectable_ids);
                }
            },
        );
        ensure_item_ids(
            self.all_tracks_mut::<AudioTrack>(),
            &mut seen_item_ids,
            |item| {
                item.ensure_ids(&mut seen_inspectable_ids);
                for marker in &mut item.markers {
                    ensure_unique_id(&mut marker.id, &mut seen_inspectable_ids);
                }
            },
        );
    }

    pub fn regenerate_video_property_ids(item: &mut VideoItem) {
        regenerate_property_ids(item);
        for marker in &mut item.markers {
            marker.id = Uuid::new_v4();
        }
    }

    pub fn regenerate_audio_property_ids(item: &mut AudioItem) {
        regenerate_property_ids(item);
        for marker in &mut item.markers {
            marker.id = Uuid::new_v4();
        }
    }

    pub fn normalize_media_relative_transforms(&mut self) {
        let canvas = Vec2::new(
            self.canvas_size.width.max(1) as f32,
            self.canvas_size.height.max(1) as f32,
        );
        for item in self.video_items_mut().filter(|item| item.is_media()) {
            let Some(media) = video_item_media_size(item, canvas) else {
                continue;
            };
            if item.source_width == 0 || item.source_height == 0 {
                let size = media_size_components(media);
                item.source_width = size.x;
                item.source_height = size.y;
            }
            for transform in std::iter::once(&mut item.transform).chain(&mut item.default_transform)
            {
                if let Some(mode) = media_transform_normalization(transform, canvas, media) {
                    normalize_transform_to_media(transform, mode, canvas, media);
                }
            }
        }
    }

    pub fn duration(&self) -> Time {
        [
            max_track_end(&self.video_tracks),
            max_track_end(&self.audio_tracks),
            max_track_end(&self.caption_tracks),
        ]
        .into_iter()
        .max()
        .unwrap_or(Time::ZERO)
    }

    pub fn video_items(&self) -> impl Iterator<Item = &VideoItem> {
        self.all_tracks::<VisualTrack>()
            .flat_map(|track| &track.items)
    }

    pub fn video_items_mut(&mut self) -> impl Iterator<Item = &mut VideoItem> {
        self.all_tracks_mut::<VisualTrack>()
            .flat_map(|track| &mut track.items)
    }

    pub fn audio_items(&self) -> impl Iterator<Item = &AudioItem> {
        self.all_audio_tracks().flat_map(|track| &track.items)
    }

    pub fn all_audio_tracks(&self) -> impl Iterator<Item = &AudioTrack> {
        self.all_tracks::<AudioTrack>()
    }

    pub fn audio_items_mut(&mut self) -> impl Iterator<Item = &mut AudioItem> {
        self.all_tracks_mut::<AudioTrack>()
            .flat_map(|track| &mut track.items)
    }

    pub fn video_item_by_id(&self, id: Uuid) -> Option<&VideoItem> {
        self.video_items().find(|item| item.id == id)
    }

    pub fn video_item_by_id_mut(&mut self, id: Uuid) -> Option<&mut VideoItem> {
        self.find_video_item_mut(|item| item.id == id)
    }

    pub(super) fn find_video_item_mut(
        &mut self,
        matches: impl Fn(&VideoItem) -> bool,
    ) -> Option<&mut VideoItem> {
        self.all_tracks_mut::<VisualTrack>()
            .find_map(|track| track.find_item_mut(&matches))
    }

    pub fn executable_sources(&self) -> Vec<PathBuf> {
        self.video_items()
            .filter(|item| {
                matches!(
                    item.content,
                    VideoItemContent::Manim(_) | VideoItemContent::Blender(_)
                )
            })
            .map(|item| item.file.path().to_path_buf())
            .collect()
    }

    pub fn assets(&self) -> Vec<&Asset> {
        self.asset_files
            .values()
            .chain(self.asset_originals.values())
            .chain(self.captured_http_assets.values())
            .chain(
                self.timeline_assets()
                    .into_iter()
                    .filter(|a| a.project_path().is_none()),
            )
            .collect()
    }

    pub fn timeline_assets(&self) -> Vec<&Asset> {
        let mut assets = Vec::new();
        self.visit_assets(|asset| {
            if !asset.as_os_str().is_empty() {
                assets.push(asset);
            }
        });
        assets
    }

    pub(super) fn inherit_asset_readers(&mut self, source: &Project) {
        let readers: std::collections::HashMap<_, _> = source
            .assets()
            .into_iter()
            .filter(|asset| asset.has_bound_reader())
            .map(|asset| (asset.path().to_path_buf(), asset))
            .collect();
        self.visit_assets_mut(|asset| {
            if let Some(source) = readers.get(asset.path()) {
                *asset = (*source).clone();
            }
        });
    }

    pub fn watch_assets(&self) -> Result<(), String> {
        for asset in self.assets() {
            asset.watch()?;
        }
        Ok(())
    }

    pub fn uses_video_asset(&self, path: &Path) -> bool {
        let mut used = false;
        self.video_items()
            .for_each(|item| item.visit_assets(&mut |a| used |= a.path() == path));
        used || self
            .video_items()
            .any(|clip| clip.project_text_path().is_some())
            && self.asset_files.values().any(|asset| asset.path() == path)
    }

    pub fn uses_audio_asset(&self, path: &Path) -> bool {
        let mut used = false;
        self.audio_items()
            .for_each(|item| item.visit_assets(&mut |a| used |= a.path() == path));
        used || self.audio_items().any(|i| i.project_text_path().is_some())
            && self.asset_files.values().any(|asset| asset.path() == path)
    }

    fn visit_assets<'a>(&'a self, mut visit: impl FnMut(&'a Asset)) {
        self.video_items().for_each(|i| i.visit_assets(&mut visit));
        self.audio_items().for_each(|i| i.visit_assets(&mut visit));
    }

    pub fn visit_assets_mut(&mut self, mut visit: impl FnMut(&mut Asset)) {
        for asset in self.captured_http_assets.values_mut() {
            visit(asset);
        }
        for asset in std::sync::Arc::make_mut(&mut self.asset_files).values_mut() {
            visit(asset);
        }
        for asset in std::sync::Arc::make_mut(&mut self.asset_originals).values_mut() {
            visit(asset);
        }
        self.visit_timeline_assets_mut(|asset| {
            if asset.project_path().is_none() {
                visit(asset);
            }
        });
        self.bind_project_files();
    }

    pub(super) fn visit_timeline_assets_mut(&mut self, mut visit: impl FnMut(&mut Asset)) {
        for item in self.video_items_mut() {
            item.visit_assets_mut(&mut visit);
        }
        for item in self.audio_items_mut() {
            item.visit_assets_mut(&mut visit);
        }
    }

    pub fn replace_from_json(&mut self, value: serde_json::Value) -> serde_json::Result<()> {
        let mut replacement: Self = serde_json::from_value(value)?;
        replacement.inherit_asset_readers(self);
        *self = replacement;
        Ok(())
    }
}

pub(super) fn replace_preserving_readers<T: serde::de::DeserializeOwned>(
    current: &mut T,
    value: serde_json::Value,
    visit: impl Fn(&mut T, &mut dyn FnMut(&mut Asset)),
) -> serde_json::Result<T> {
    let mut replacement = serde_json::from_value(value)?;
    let mut readers = std::collections::HashMap::new();
    let asset_key = |asset: &Asset| {
        asset
            .project_path()
            .map_or_else(|| asset.path().to_owned(), PathBuf::from)
    };
    visit(current, &mut |asset| {
        if asset.has_bound_reader() || asset.project_path().is_some() {
            readers.insert(asset_key(asset), asset.clone());
        }
    });
    if !readers.is_empty() {
        visit(&mut replacement, &mut |asset| {
            if let Some(bound) = readers.get(&asset_key(asset)) {
                *asset = bound.clone();
            }
        });
    }
    Ok(std::mem::replace(current, replacement))
}

macro_rules! visit_generation_assets {
    ($settings:expr, $visit:expr, $values:ident $(, $m:ident)?) => {
        if let Some(settings) = &$($m)? $settings {
            for value in settings.inputs.$values() {
                if let shrimply_video_generation::VideoGenerationValue::Media { items } = value {
                    for media in items {
                        ($visit)(&$($m)? media.value);
                    }
                }
            }
        }
    };
}

macro_rules! visit_video_assets_body {
    ($self:expr, $visit:expr, $values:ident, $iter:ident, $as_ref:ident $(, $m:ident)?) => {
        if $self.uses_file_asset() {
            ($visit)(&$($m)? $self.file);
        }
        visit_generation_assets!($self.video_generation, $visit, $values $(, $m)?);
        if let VideoItemContent::Paint(paint) = &$($m)? $self.content {
            for texture in paint.palette.$iter().filter_map(|e| e.texture.$as_ref()) {
                ($visit)(&$($m)? texture.image_path);
            }
        }
        if let VideoItemContent::Obj(scene) = &$($m)? $self.content
            && let Some(environment) = &$($m)? scene.environment.file
        {
            ($visit)(environment);
        }
        for modifier in &$($m)? $self.modifiers {
            if let ModifierEffect::Inochi2D(model) = &$($m)? modifier.effect
                && let Some(file) = &$($m)? model.file {
                ($visit)(file);
            }
            if let ModifierEffect::Scene3d(effect) = &$($m)? modifier.effect
                && let shrimply_visual_modifiers::scene_3d::Scene3dModifierEffect::Object(object) =
                    &$($m)? **effect
                && let Some(file) = &$($m)? object.file
            {
                ($visit)(file);
            }
        }
    };
}

macro_rules! visit_audio_assets_body {
    ($self:expr, $visit:expr, $values:ident $(, $m:ident)?) => {
        if $self.uses_file_asset() {
            ($visit)(&$($m)? $self.file);
        }
        visit_generation_assets!($self.audio_generation, $visit, $values $(, $m)?);
        if let AudioSource::Tts(settings) = &$($m)? $self.source {
            for value in settings.inputs.$values() {
                if let shrimply_tts::TtsValue::Audio { value } = value {
                    ($visit)(value);
                }
            }
        }
    };
}

impl VideoItem {
    fn visit_assets<'a>(&'a self, visit: &mut impl FnMut(&'a Asset)) {
        visit_video_assets_body!(self, visit, values, iter, as_ref);
    }

    pub(super) fn visit_assets_mut(&mut self, visit: &mut dyn FnMut(&mut Asset)) {
        visit_video_assets_body!(self, visit, values_mut, iter_mut, as_mut, mut);
    }
}

impl AudioItem {
    fn visit_assets<'a>(&'a self, visit: &mut impl FnMut(&'a Asset)) {
        visit_audio_assets_body!(self, visit, values);
    }

    pub(super) fn visit_assets_mut(&mut self, visit: &mut dyn FnMut(&mut Asset)) {
        visit_audio_assets_body!(self, visit, values_mut, mut);
    }
}

fn validate_sequence_tracks<T: SequenceTrack>(
    tracks: &[T],
    time_label: &str,
    mut validate_item: impl FnMut(usize, usize, &T::Item) -> Result<(), String>,
    validate_transition: impl Fn(&T::Item) -> Result<(), String>,
) -> Result<(), String> {
    for (track_index, track) in tracks.iter().enumerate() {
        for (item_index, item) in track.items().iter().enumerate() {
            validate_item(track_index, item_index, item)?;
        }
        validate_track_times(time_label, track_index, track.items())?;
        validate_clip_transitions::<T>(track_index, track.items(), &validate_transition)?;
    }
    Ok(())
}

fn validate_video_tracks(tracks: &[VisualTrack], folded: Option<Uuid>) -> Result<(), String> {
    validate_sequence_tracks(
        tracks,
        if folded.is_some() {
            "folded visual"
        } else {
            "visual"
        },
        |track_index, item_index, item| {
            item.modifier_output_kind().map_err(|error| match folded {
                Some(seq_id) => format!(
                    "invalid modifier chain in folded sequence {seq_id} visual track {}, item {}: {error}",
                    track_index + 1, item_index + 1,
                ),
                None => format!(
                    "invalid modifier chain at visual track {}, item {}: {error}",
                    track_index + 1, item_index + 1,
                ),
            })?;
            let wrap = |what: &str, error: String| match folded {
                Some(_) => error,
                None => format!(
                    "invalid {what} at visual track {}, item {}: {error}",
                    track_index + 1,
                    item_index + 1,
                ),
            };
            validate_visual_alpha_masks(item).map_err(|e| wrap("alpha mask", e))?;
            validate_visual_transitions(item).map_err(|e| wrap("transition", e))?;
            paint::validate_item(item).map_err(|e| wrap("paint", e))
        },
        |item| {
            validate_visual_clip_transition_config(
                item.transitions
                    .to_next
                    .as_ref()
                    .expect("validated transition"),
            )
        },
    )
}

fn validate_audio_tracks(tracks: &[AudioTrack], folded: bool) -> Result<(), String> {
    validate_sequence_tracks(
        tracks,
        if folded { "folded audio" } else { "audio" },
        |track_index, item_index, item| {
            if let super::AudioSource::Keyboard(k) = &item.source {
                let mut ids = HashSet::new();
                if !(20..=400).contains(&k.bpm)
                    || k.notes.iter().any(|n| {
                        n.pitch > 127
                            || !(1..=127).contains(&n.velocity)
                            || !(-1.0..=1.).contains(&n.pan)
                            || n.length == 0
                            || n.start.checked_add(n.length).is_none()
                            || !ids.insert(n.id)
                    })
                {
                    return Err(format!(
                        "invalid keyboard tempo or notes in clip {}",
                        item.id
                    ));
                }
            }
            validate_transition_durations(
                item.end.saturating_sub(item.start),
                item.transitions.intro.as_ref().map(|v| v.duration),
                item.transitions.outro.as_ref().map(|v| v.duration),
            )
            .map_err(|error| {
                if folded {
                    error
                } else {
                    format!(
                        "invalid transition at audio track {}, item {}: {error}",
                        track_index + 1,
                        item_index + 1
                    )
                }
            })
        },
        |_| Ok(()),
    )
}

fn regenerate_property_ids<T: VisitTimelines + Clone>(item: &mut T) {
    let mut seen = HashSet::new();
    item.clone().ensure_ids(&mut seen);
    item.ensure_ids(&mut seen);
}

macro_rules! check {
    ($cond:expr, $msg:expr) => {
        if !($cond) {
            return Err($msg.into());
        }
    };
}

fn in_unit_vec2(v: Vec2) -> bool {
    v.is_finite() && (0.0..=1.0).contains(&v.x) && (0.0..=1.0).contains(&v.y)
}

pub fn validate_visual_transitions(item: &VisualItem) -> Result<(), String> {
    validate_transition_durations(
        item.end.saturating_sub(item.start),
        item.transitions.intro.as_ref().map(|v| v.duration),
        item.transitions.outro.as_ref().map(|v| v.duration),
    )?;
    check!(
        !matches!(
            item.content,
            VisualSource::Obj(_) | VisualSource::Gaussian(_)
        ) || (item.transitions.intro.is_none() && item.transitions.outro.is_none()),
        "2D visual transitions are not supported for 3D scene items"
    );
    for (side, t) in [
        (TransitionSide::Intro, item.transitions.intro.as_ref()),
        (TransitionSide::Outro, item.transitions.outro.as_ref()),
    ]
    .into_iter()
    .filter_map(|(s, t)| t.map(|t| (s, t)))
    {
        check!(
            t.slide_rotation_degrees.is_finite()
                && t.slide_distance.is_finite()
                && t.slide_distance >= 0.0,
            "slide parameters must be finite and distance must be nonnegative"
        );
        check!(
            [
                t.effect_amount,
                t.effect_detail,
                t.effect_angle_degrees,
                t.effect_softness
            ]
            .into_iter()
            .all(f32::is_finite)
                && t.effect_amount >= 0.0
                && t.effect_detail >= 0.0
                && t.effect_softness >= 0.0,
            "transition effect parameters must be finite and nonnegative"
        );
        check!(
            (0.01..=0.99).contains(&t.grid_midpoint_radius),
            "grid midpoint radius must be between 1% and 99%"
        );
        check!(
            (0.0..=1.0).contains(&t.grid_direction_strength)
                && (0.0..=1.0).contains(&t.grid_growth_feather),
            "grid direction strength and growth feather must be between 0 and 1"
        );
        check!(
            in_unit_vec2(t.iris_center),
            "iris center must be between 0 and 1"
        );
        check!(
            (-1.0..=1.0).contains(&t.drawing_stroke_overlap)
                && (0.0..=1.0).contains(&t.drawing_stroke_length_weight),
            "drawing transition overlap must be between -1 and 1 and length weight must be between 0 and 1"
        );
        check!(
            !t.effect_evolve_seed || t.effect_seed_frequency != 0,
            "transition seed frequency must be positive when evolution is enabled"
        );
        check!(
            !matches!(
                (side, t.kind),
                (TransitionSide::Intro, VisualTransitionKind::Diffusion)
                    | (
                        TransitionSide::Outro,
                        VisualTransitionKind::ReverseDiffusion
                    )
            ),
            "Diffusion is only supported for outros and Reverse Diffusion is only supported for intros"
        );
        check!(
            t.kind != VisualTransitionKind::Morph || matches!(item.content, VisualSource::Text(_)),
            "Morph transitions are only supported for text"
        );
        check!(
            t.kind != VisualTransitionKind::Drawing
                || matches!(item.content, VisualSource::Paint(_)),
            "Drawing transitions are only supported for paint items"
        );
        check!(
            !matches!(
                t.kind,
                VisualTransitionKind::Write
                    | VisualTransitionKind::Create
                    | VisualTransitionKind::FacetAssembly
                    | VisualTransitionKind::Coalesce
                    | VisualTransitionKind::ContourCurrent
                    | VisualTransitionKind::SoftRefraction
                    | VisualTransitionKind::MorphologicalResolve
                    | VisualTransitionKind::LivingFill
                    | VisualTransitionKind::Diffusion
                    | VisualTransitionKind::ReverseDiffusion
            ) || item.supports_vector_transitions(),
            "Vector transitions are only supported for SVGs, text, and shapes"
        );
    }
    Ok(())
}

fn validate_transition_durations(
    item_duration: Time,
    intro: Option<Time>,
    outro: Option<Time>,
) -> Result<(), String> {
    if intro.is_some_and(|d| d < Time::ZERO) || outro.is_some_and(|d| d < Time::ZERO) {
        return Err("transition duration must be nonnegative".into());
    }
    if intro
        .unwrap_or(Time::ZERO)
        .saturating_add(outro.unwrap_or(Time::ZERO))
        > item_duration
    {
        return Err("intro and outro durations overlap".into());
    }
    Ok(())
}

fn validate_track_times<I: TimelineItem>(
    kind: &str,
    track_index: usize,
    items: &[I],
) -> Result<(), String> {
    let mut previous_end = None;
    for (item_index, item) in items.iter().enumerate() {
        let (start, end) = (item.start(), item.end());
        if start >= end {
            return Err(format!(
                "{kind} track {}, item {} has a non-positive duration",
                track_index + 1,
                item_index + 1
            ));
        }
        if previous_end.is_some_and(|prev| prev > start) {
            return Err(format!(
                "{kind} track {}, item {} overlaps the preceding item",
                track_index + 1,
                item_index + 1
            ));
        }
        previous_end = Some(end);
    }
    Ok(())
}

fn repair_frame_aligned_times(
    start: &mut Time,
    end: &mut Time,
    previous_end: &mut Option<Time>,
    fps: Fraction,
    frame_step: Time,
) -> bool {
    let (original_start, original_end) = (*start, *end);
    let duration_frames = original_end
        .saturating_sub(original_start)
        .as_frame_ceil(fps)
        .max(1);
    let duration = panko_core::time_from_frame(duration_frames, fps)
        .expect("validated project duration must fit the frame grid");
    *start = original_start.snapped(frame_step);
    if let Some(prev) = previous_end {
        *start = (*start).max(*prev);
    }
    *end = original_end
        .snapped(frame_step)
        .max(start.saturating_add(duration));
    *previous_end = Some(*end);
    *start != original_start || *end != original_end
}

fn validate_project_frame_alignment(project: &Project) -> Result<(), String> {
    let step = project.frame_step();
    validate_tracks_frame_alignment(project.all_comment_tracks(), step)?;
    validate_tracks_frame_alignment(project.caption_tracks.iter(), step)?;
    validate_tracks_frame_alignment(project.all_tracks::<VisualTrack>(), step)?;
    validate_tracks_frame_alignment(project.all_tracks::<AudioTrack>(), step)
}

fn validate_visual_clip_transition_config(t: &VisualClipTransition) -> Result<(), String> {
    use VisualClipTransitionKind as K;
    check!(
        !matches!(t.kind, K::Wipe | K::ClockWipe | K::Slide | K::Push)
            || t.direction_degrees.is_finite(),
        "visual clip transition direction must be finite"
    );
    check!(
        t.incoming.is_none() || t.kind.is_motion(),
        "only motion transitions can have independent incoming settings"
    );
    if t.kind.is_motion() {
        for motion in [Some(t.motion()), t.incoming].into_iter().flatten() {
            check!(
                motion.kind.is_motion()
                    && motion.direction_degrees.is_finite()
                    && (!matches!(motion.kind, K::WhipPan | K::BouncePush)
                        || [0.0, 180.0, 90.0, -90.0].contains(&motion.direction_degrees))
                    && (0.0..=1.0).contains(&motion.strength),
                "invalid clip transition motion settings"
            );
        }
    }
    let max_softness = match t.kind {
        K::ClockWipe => Some(MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS),
        K::Wipe | K::Iris => Some(MAX_VISUAL_CLIP_TRANSITION_SOFTNESS),
        _ => None,
    };
    check!(
        !max_softness.is_some_and(|max| !(0.0..=max).contains(&t.softness)),
        "visual clip transition softness is out of range"
    );
    check!(
        !(t.kind.is_motion() || matches!(t.kind, K::Iris | K::ClockWipe | K::Zoom))
            || in_unit_vec2(t.center),
        "visual clip transition center must be between 0 and 1"
    );
    check!(
        t.kind != K::FadeThroughColor || t.fade_color.a == u8::MAX,
        "fade-through color must be opaque"
    );
    check!(
        t.kind != K::Dissolve
            || (1..=MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE)
                .contains(&t.dissolve_grain_size),
        "visual clip transition grain size is out of range"
    );
    check!(
        t.kind != K::Zoom
            || (0.0..=MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE).contains(&t.zoom_start_scale),
        "visual clip transition zoom scale is out of range"
    );
    Ok(())
}

fn normalize_clip_transitions<T: SequenceTrack>(track: &mut T) {
    for index in 0..track.items().len() {
        let outgoing = &track.items()[index];
        let out_info = T::clip_transition_info(outgoing);
        let Some((target_id, duration)) = out_info.to_next else {
            continue;
        };
        let maximum = track.items().get(index + 1).and_then(|incoming| {
            let in_info = T::clip_transition_info(incoming);
            (target_id == incoming.id()
                && outgoing.end() == incoming.start()
                && out_info.outro.is_none()
                && in_info.intro.is_none())
            .then(|| {
                panko_media::maximum_clip_transition_duration(
                    outgoing.end().saturating_sub(outgoing.start()),
                    incoming.end().saturating_sub(incoming.start()),
                    out_info.intro,
                    in_info.outro,
                )
            })
        });
        let normalized = duration.min(maximum.unwrap_or(Time::ZERO));
        if normalized <= Time::ZERO {
            T::clear_to_next(&mut track.items_mut()[index]);
        } else if normalized < duration {
            T::set_to_next_duration(&mut track.items_mut()[index], normalized);
        }
    }
}

fn validate_clip_transitions<T: SequenceTrack>(
    track_index: usize,
    items: &[T::Item],
    validate_extra: &impl Fn(&T::Item) -> Result<(), String>,
) -> Result<(), String> {
    let two = Fraction::from(2_u8);
    for (item_index, pair) in items.windows(2).enumerate() {
        let (outgoing, incoming) = (&pair[0], &pair[1]);
        let out_info = T::clip_transition_info(outgoing);
        let Some((target_item_id, duration)) = out_info.to_next else {
            continue;
        };
        let in_info = T::clip_transition_info(incoming);
        let label = format!(
            "{} track {}, item {}",
            T::KIND_NAME,
            track_index + 1,
            item_index + 1
        );
        if target_item_id != incoming.id() || outgoing.end() != incoming.start() {
            return Err(format!("{label} has a transition to a non-adjacent item"));
        }
        if out_info.outro.is_some() || in_info.intro.is_some() {
            return Err(format!(
                "{label} has an edit-point transition overlapping an outro or intro"
            ));
        }
        if duration <= Time::ZERO {
            return Err(format!("{label} has a non-positive edit-point transition"));
        }
        let out_dur = outgoing.end().saturating_sub(outgoing.start());
        let in_dur = incoming.end().saturating_sub(incoming.start());
        if duration.seconds * two > out_dur.min(in_dur).seconds {
            return Err(format!(
                "{label} edit-point transition exceeds half the shorter item"
            ));
        }
        if out_info
            .intro
            .is_some_and(|i| i.seconds * two + duration.seconds > out_dur.seconds * two)
            || in_info
                .outro
                .is_some_and(|o| o.seconds * two + duration.seconds > in_dur.seconds * two)
        {
            return Err(format!(
                "{label} edit-point transition overlaps another transition"
            ));
        }
        validate_extra(outgoing)?;
    }
    if items
        .last()
        .is_some_and(|item| T::clip_transition_info(item).to_next.is_some())
    {
        return Err(format!(
            "{} track {}, last item has a transition to a missing next item",
            T::KIND_NAME,
            track_index + 1
        ));
    }
    Ok(())
}

fn validate_visual_alpha_masks(item: &VideoItem) -> Result<(), String> {
    for modifier in &item.modifiers {
        if modifier.alpha_mask.is_some() && !matches!(modifier.effect, ModifierEffect::Raster(_)) {
            return Err(format!(
                "modifier {} has an alpha mask outside the raster stage",
                modifier.id
            ));
        }
        if let Some(mask) = &modifier.alpha_mask {
            validate_visual_alpha_mask(mask)?;
        }
    }
    if let Some(mask) = &item.compositing.alpha_mask {
        validate_visual_alpha_mask(mask)?;
        if mask.enabled
            && item.modifier_output_kind()? != shrimply_visual_modifiers::VisualKind::Raster
        {
            return Err("enabled compositing alpha mask requires raster output".to_string());
        }
    }
    Ok(())
}

fn validate_visual_alpha_mask(mask: &VisualAlphaMask) -> Result<(), String> {
    if mask.shape == AlphaMaskShape::Polygon
        && (mask.vertices.len() < 3 || mask.vertices.iter().any(|point| !point.is_finite()))
    {
        return Err("polygon alpha mask requires at least three finite vertices".to_string());
    }
    Ok(())
}

fn validate_sequence_references(project: &Project) -> Result<(), String> {
    fn visit(
        project: &Project,
        id: Uuid,
        visiting: &mut Vec<Uuid>,
        visited: &mut HashSet<Uuid>,
    ) -> Result<(), String> {
        if visited.contains(&id) {
            return Ok(());
        }
        if visiting.contains(&id) {
            return Err(format!("cyclic folded sequence reference involving {id}"));
        }
        let sequence = project
            .folded_sequence(id)
            .ok_or_else(|| format!("missing folded sequence {id}"))?;
        visiting.push(id);
        for reference in sequence_references(&sequence.video_tracks, &sequence.audio_tracks) {
            visit(project, reference.sequence_id, visiting, visited)?;
        }
        visiting.pop();
        visited.insert(id);
        Ok(())
    }

    for reference in sequence_references(&project.video_tracks, &project.audio_tracks) {
        if project.folded_sequence(reference.sequence_id).is_none() {
            return Err(format!("missing folded sequence {}", reference.sequence_id));
        }
    }
    let (mut visiting, mut visited) = (Vec::new(), HashSet::new());
    for sequence in &project.folded_sequences {
        visit(project, sequence.id, &mut visiting, &mut visited)?;
    }
    Ok(())
}

pub(super) fn sequence_references<'a>(
    video_tracks: &'a [VisualTrack],
    audio_tracks: &'a [AudioTrack],
) -> impl Iterator<Item = SequenceReference> + 'a {
    video_tracks
        .iter()
        .flat_map(|track| &track.items)
        .filter_map(VisualTrack::sequence_reference)
        .chain(
            audio_tracks
                .iter()
                .flat_map(|track| &track.items)
                .filter_map(AudioTrack::sequence_reference),
        )
}
