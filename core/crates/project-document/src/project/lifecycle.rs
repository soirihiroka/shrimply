use std::path::PathBuf;

use super::item_address::{SequenceTrack, TimelineItem, TimelineTrack};
use super::*;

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
    outcome.map_project(|project| {
        project.migrate_gaussian_items();
        project.resolve_media_paths(directory);
        project.ensure_ids();
        project.normalize_media_relative_transforms();
    })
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
    fn all_tracks<T: SequenceTrack>(&self) -> impl Iterator<Item = &T> {
        T::root_tracks(self)
            .iter()
            .chain(self.folded_sequences.iter().flat_map(T::folded_tracks))
    }

    fn all_tracks_mut<T: SequenceTrack>(&mut self) -> impl Iterator<Item = &mut T> {
        T::root_tracks_mut(self)
            .iter_mut()
            .chain(self.folded_sequences.iter_mut().flat_map(T::folded_tracks_mut))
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
        repair_tracks_frame_grid(self.comment_tracks.iter_mut(), fps, step)
            | repair_tracks_frame_grid(self.caption_tracks.iter_mut(), fps, step)
            | repair_tracks_frame_grid(self.all_tracks_mut::<VisualTrack>(), fps, step)
            | repair_tracks_frame_grid(self.all_tracks_mut::<AudioTrack>(), fps, step)
    }

    pub fn has_timeline_items(&self) -> bool {
        self.caption_tracks.iter().any(|t| !t.items.is_empty())
            || self.all_tracks::<VisualTrack>().any(|t| !t.items.is_empty())
            || self.all_tracks::<AudioTrack>().any(|t| !t.items.is_empty())
    }

    pub fn normalize_clip_transitions(&mut self) {
        for track in self.all_tracks_mut::<VisualTrack>() {
            normalize_clip_transitions::<VisualTrack>(&mut track.items);
        }
        for track in self.all_tracks_mut::<AudioTrack>() {
            normalize_clip_transitions::<AudioTrack>(&mut track.items);
        }
    }

    pub fn folded_sequence(&self, id: Uuid) -> Option<&FoldedSequence> {
        self.folded_sequences.iter().find(|sequence| sequence.id == id)
    }

    pub fn folded_sequence_mut(&mut self, id: Uuid) -> Option<&mut FoldedSequence> {
        self.folded_sequences
            .iter_mut()
            .find(|sequence| sequence.id == id)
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
                    .map(|reference| reference.sequence_id),
            );
        }
        true
    }

    pub fn prune_folded_sequences(&mut self) {
        let mut pending =
            sequence_reference_items(&self.video_tracks, &self.audio_tracks).collect::<Vec<_>>();
        let mut reachable_sequences = HashSet::new();
        let mut reachable_items = HashSet::new();
        while let Some((item_id, reference)) = pending.pop() {
            reachable_items.insert(item_id);
            if !reachable_sequences.insert(reference.sequence_id) {
                continue;
            }
            if let Some(sequence) = self.folded_sequence(reference.sequence_id) {
                pending.extend(sequence_reference_items(
                    &sequence.video_tracks,
                    &sequence.audio_tracks,
                ));
            }
        }
        self.folded_sequences
            .retain(|sequence| reachable_sequences.contains(&sequence.id));
        self.expanded_sequence_paths.retain(|path| {
            !path.is_empty() && path.iter().all(|item| reachable_items.contains(item))
        });
    }

    #[cfg(all(feature = "editor", not(target_arch = "wasm32")))]
    fn migrate_gaussian_items(&mut self) {
        use shrimply_3dgs_core::CameraProjection as GsProj;
        use shrimply_scene_3d::CameraProjection as SceneProj;
        for item in self.video_items_mut() {
            let ply = item
                .file
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("ply"));
            if !ply || !matches!(item.content, VideoItemContent::Obj(_)) {
                continue;
            }
            let VideoItemContent::Obj(scene) = std::mem::take(&mut item.content) else {
                unreachable!();
            };
            item.content =
                VideoItemContent::Gaussian(Box::new(shrimply_3dgs_core::GaussianScene {
                    model: scene.model,
                    camera: shrimply_3dgs_core::Camera3d {
                        source: scene.camera.source,
                        projection: match scene.camera.projection {
                            SceneProj::Perspective => GsProj::Perspective,
                            SceneProj::Orthographic => GsProj::Orthographic,
                            SceneProj::Equirectangular => GsProj::Equirectangular,
                            SceneProj::Cylindrical => GsProj::Cylindrical,
                            SceneProj::Fisheye => GsProj::Fisheye,
                        },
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
        self.validate_without_frame_alignment()?;
        validate_project_frame_alignment(self)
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
            if asset.path().is_relative() || asset.as_os_str().is_empty() {
                return;
            }
            if let Ok(relative) = asset.path().strip_prefix(directory)
                && !relative.as_os_str().is_empty()
            {
                *asset = Asset::new(relative);
            }
        });
    }

    pub fn ensure_ids(&mut self) {
        let mut seen_track_ids = HashSet::new();
        ensure_track_ids(self.comment_tracks.iter_mut(), &mut seen_track_ids);
        ensure_track_ids(self.caption_tracks.iter_mut(), &mut seen_track_ids);
        ensure_track_ids(self.all_tracks_mut::<VisualTrack>(), &mut seen_track_ids);
        ensure_track_ids(self.all_tracks_mut::<AudioTrack>(), &mut seen_track_ids);

        let mut seen_item_ids = HashSet::new();
        let mut seen_inspectable_ids = HashSet::new();
        ensure_item_ids(self.comment_tracks.iter_mut(), &mut seen_item_ids, |_| {});
        ensure_item_ids(self.caption_tracks.iter_mut(), &mut seen_item_ids, |_| {});
        ensure_item_ids(self.all_tracks_mut::<VisualTrack>(), &mut seen_item_ids, |item| {
            ensure_video_property_ids(item, &mut seen_inspectable_ids);
        });
        ensure_item_ids(self.all_tracks_mut::<AudioTrack>(), &mut seen_item_ids, |item| {
            ensure_audio_property_ids(item, &mut seen_inspectable_ids);
        });
    }

    pub fn regenerate_video_property_ids(item: &mut VideoItem) {
        let mut seen = HashSet::new();
        ensure_video_property_ids(&mut item.clone(), &mut seen);
        ensure_video_property_ids(item, &mut seen);
    }

    pub fn regenerate_audio_property_ids(item: &mut AudioItem) {
        let mut seen = HashSet::new();
        ensure_audio_property_ids(&mut item.clone(), &mut seen);
        ensure_audio_property_ids(item, &mut seen);
    }

    pub fn normalize_media_relative_transforms(&mut self) {
        let canvas = Vec2::new(
            self.canvas_size.width.max(1) as f32,
            self.canvas_size.height.max(1) as f32,
        );
        for item in self.video_items_mut() {
            if !item.is_media() {
                continue;
            }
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
        self.video_tracks
            .iter()
            .flat_map(|t| t.items.iter().map(|i| i.end))
            .chain(self.audio_tracks.iter().flat_map(|t| t.items.iter().map(|i| i.end)))
            .chain(self.caption_tracks.iter().flat_map(|t| t.items.iter().map(|i| i.end)))
            .max()
            .unwrap_or(Time::ZERO)
    }

    pub fn video_items(&self) -> impl Iterator<Item = &VideoItem> {
        self.all_tracks::<VisualTrack>().flat_map(|track| &track.items)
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
        self.video_items_mut().find(|item| item.id == id)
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
                    .filter(|asset| asset.project_path().is_none()),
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
        let readers = source
            .assets()
            .into_iter()
            .filter(|asset| asset.has_bound_reader())
            .map(|asset| (asset.path().to_path_buf(), asset))
            .collect::<std::collections::HashMap<_, _>>();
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
        self.visit_video_assets(|asset| used |= asset.path() == path);
        used || self.video_items().any(|clip| clip.project_text_path().is_some())
            && self.asset_files.values().any(|asset| asset.path() == path)
    }

    pub fn uses_audio_asset(&self, path: &Path) -> bool {
        let mut used = false;
        self.visit_audio_assets(|asset| used |= asset.path() == path);
        used
    }

    fn visit_assets<'a>(&'a self, mut visit: impl FnMut(&'a Asset)) {
        self.visit_video_assets(&mut visit);
        self.visit_audio_assets(visit);
    }

    fn visit_video_assets<'a>(&'a self, mut visit: impl FnMut(&'a Asset)) {
        for item in self.video_items() {
            item.visit_assets(&mut visit);
        }
    }

    fn visit_audio_assets<'a>(&'a self, mut visit: impl FnMut(&'a Asset)) {
        for item in self.audio_items() {
            item.visit_assets(&mut visit);
        }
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
) -> serde_json::Result<()> {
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
    *current = replacement;
    Ok(())
}

macro_rules! visit_video_assets_body {
    ($self:expr, $visit:expr, $values:ident, $iter:ident, $as_ref:ident $(, $m:ident)?) => {
        if $self.uses_file_asset() {
            ($visit)(&$($m)? $self.file);
        }
        if let Some(settings) = &$($m)? $self.video_generation {
            for value in settings.inputs.$values() {
                if let shrimply_video_generation::VideoGenerationValue::Media { items } = value {
                    for media in items {
                        ($visit)(&$($m)? media.value);
                    }
                }
            }
        }
        if let VideoItemContent::Paint(paint) = &$($m)? $self.content {
            for texture in paint.palette.$iter().filter_map(|entry| entry.texture.$as_ref()) {
                ($visit)(&$($m)? texture.image_path);
            }
        }
        if let VideoItemContent::Obj(scene) = &$($m)? $self.content
            && let Some(environment) = &$($m)? scene.environment.file
        {
            ($visit)(environment);
        }
        for modifier in &$($m)? $self.modifiers {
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

fn validate_video_tracks(tracks: &[VisualTrack], folded: Option<Uuid>) -> Result<(), String> {
    let time_label = if folded.is_some() { "folded visual" } else { "visual" };
    for (track_index, track) in tracks.iter().enumerate() {
        for (item_index, item) in track.items.iter().enumerate() {
            item.modifier_output_kind().map_err(|error| match folded {
                Some(seq_id) => format!(
                    "invalid modifier chain in folded sequence {seq_id} visual track {}, item {}: {error}",
                    track_index + 1,
                    item_index + 1,
                ),
                None => format!(
                    "invalid modifier chain at visual track {}, item {}: {error}",
                    track_index + 1,
                    item_index + 1,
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
            paint::validate_item(item).map_err(|e| wrap("paint", e))?;
        }
        validate_track_times(time_label, track_index, &track.items)?;
        validate_clip_transitions::<VisualTrack>(track_index, &track.items, |item| {
            validate_visual_clip_transition_config(
                item.transitions.to_next.as_ref().expect("validated transition"),
            )
        })?;
    }
    Ok(())
}

fn validate_audio_tracks(tracks: &[AudioTrack], folded: bool) -> Result<(), String> {
    let time_label = if folded { "folded audio" } else { "audio" };
    for (track_index, track) in tracks.iter().enumerate() {
        for (item_index, item) in track.items.iter().enumerate() {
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
                        item_index + 1,
                    )
                }
            })?;
        }
        validate_track_times(time_label, track_index, &track.items)?;
        validate_clip_transitions::<AudioTrack>(track_index, &track.items, |_| Ok(()))?;
    }
    Ok(())
}

pub fn validate_visual_transitions(item: &VisualItem) -> Result<(), String> {
    validate_transition_durations(
        item.end.saturating_sub(item.start),
        item.transitions.intro.as_ref().map(|v| v.duration),
        item.transitions.outro.as_ref().map(|v| v.duration),
    )?;
    if matches!(item.content, VisualSource::Obj(_) | VisualSource::Gaussian(_))
        && (item.transitions.intro.is_some() || item.transitions.outro.is_some())
    {
        return Err("2D visual transitions are not supported for 3D scene items".into());
    }
    for (side, transition) in [
        (TransitionSide::Intro, item.transitions.intro.as_ref()),
        (TransitionSide::Outro, item.transitions.outro.as_ref()),
    ]
    .into_iter()
    .filter_map(|(side, t)| t.map(|t| (side, t)))
    {
        if !transition.slide_rotation_degrees.is_finite()
            || !transition.slide_distance.is_finite()
            || transition.slide_distance < 0.0
        {
            return Err("slide parameters must be finite and distance must be nonnegative".into());
        }
        if !transition.effect_amount.is_finite()
            || !transition.effect_detail.is_finite()
            || !transition.effect_angle_degrees.is_finite()
            || !transition.effect_softness.is_finite()
            || transition.effect_amount < 0.0
            || transition.effect_detail < 0.0
            || transition.effect_softness < 0.0
        {
            return Err("transition effect parameters must be finite and nonnegative".into());
        }
        if !(0.0..=1.0).contains(&transition.circle_direction_strength)
            || !(0.0..=1.0).contains(&transition.circle_growth_feather)
        {
            return Err(
                "circle direction strength and growth feather must be between 0 and 1".into(),
            );
        }
        if !transition.iris_center.is_finite()
            || !(0.0..=1.0).contains(&transition.iris_center.x)
            || !(0.0..=1.0).contains(&transition.iris_center.y)
        {
            return Err("iris center must be between 0 and 1".into());
        }
        if !transition.drawing_stroke_overlap.is_finite()
            || !(-1.0..=1.0).contains(&transition.drawing_stroke_overlap)
            || !transition.drawing_stroke_length_weight.is_finite()
            || !(0.0..=1.0).contains(&transition.drawing_stroke_length_weight)
        {
            return Err(
                "drawing transition overlap must be between -1 and 1 and length weight must be between 0 and 1"
                    .into(),
            );
        }
        if transition.effect_evolve_seed && transition.effect_seed_frequency == 0 {
            return Err(
                "transition seed frequency must be positive when evolution is enabled".into(),
            );
        }
        if matches!(
            (side, transition.kind),
            (TransitionSide::Intro, VisualTransitionKind::Diffusion)
                | (TransitionSide::Outro, VisualTransitionKind::ReverseDiffusion)
        ) {
            return Err(
                "Diffusion is only supported for outros and Reverse Diffusion is only supported for intros"
                    .into(),
            );
        }
        if matches!(transition.kind, VisualTransitionKind::Morph)
            && !matches!(item.content, VisualSource::Text(_))
        {
            return Err("Morph transitions are only supported for text".into());
        }
        if transition.kind == VisualTransitionKind::Drawing
            && !matches!(item.content, VisualSource::Paint(_))
        {
            return Err("Drawing transitions are only supported for paint items".into());
        }
        if matches!(
            transition.kind,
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
        ) && !item.supports_vector_transitions()
        {
            return Err("Vector transitions are only supported for SVGs, text, and shapes".into());
        }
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
    if intro.unwrap_or(Time::ZERO).saturating_add(outro.unwrap_or(Time::ZERO)) > item_duration {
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
                item_index + 1,
            ));
        }
        if previous_end.is_some_and(|prev| prev > start) {
            return Err(format!(
                "{kind} track {}, item {} overlaps the preceding item",
                track_index + 1,
                item_index + 1,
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
    validate_tracks_frame_alignment(project.comment_tracks.iter(), step)?;
    validate_tracks_frame_alignment(project.caption_tracks.iter(), step)?;
    validate_tracks_frame_alignment(project.all_tracks::<VisualTrack>(), step)?;
    validate_tracks_frame_alignment(project.all_tracks::<AudioTrack>(), step)
}

fn validate_visual_clip_transition_config(transition: &VisualClipTransition) -> Result<(), String> {
    if matches!(
        transition.kind,
        VisualClipTransitionKind::Wipe
            | VisualClipTransitionKind::ClockWipe
            | VisualClipTransitionKind::Slide
            | VisualClipTransitionKind::Push
    ) && !transition.direction_degrees.is_finite()
    {
        return Err("visual clip transition direction must be finite".into());
    }
    let maximum_softness = match transition.kind {
        VisualClipTransitionKind::ClockWipe => Some(MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS),
        VisualClipTransitionKind::Wipe | VisualClipTransitionKind::Iris => {
            Some(MAX_VISUAL_CLIP_TRANSITION_SOFTNESS)
        }
        _ => None,
    };
    if maximum_softness.is_some_and(|max| {
        !transition.softness.is_finite() || !(0.0..=max).contains(&transition.softness)
    }) {
        return Err("visual clip transition softness is out of range".into());
    }
    if matches!(
        transition.kind,
        VisualClipTransitionKind::Iris
            | VisualClipTransitionKind::ClockWipe
            | VisualClipTransitionKind::Zoom
    ) && (!transition.center.is_finite()
        || !(0.0..=1.0).contains(&transition.center.x)
        || !(0.0..=1.0).contains(&transition.center.y))
    {
        return Err("visual clip transition center must be between 0 and 1".into());
    }
    if transition.kind == VisualClipTransitionKind::FadeThroughColor
        && transition.fade_color.a != u8::MAX
    {
        return Err("fade-through color must be opaque".into());
    }
    if transition.kind == VisualClipTransitionKind::Dissolve
        && !(1..=MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE)
            .contains(&transition.dissolve_grain_size)
    {
        return Err("visual clip transition grain size is out of range".into());
    }
    if transition.kind == VisualClipTransitionKind::Zoom
        && (!transition.zoom_start_scale.is_finite()
            || !(0.0..=MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE)
                .contains(&transition.zoom_start_scale))
    {
        return Err("visual clip transition zoom scale is out of range".into());
    }
    Ok(())
}

fn normalize_clip_transitions<T: SequenceTrack>(items: &mut [T::Item]) {
    for index in 0..items.len() {
        let out_info = T::clip_transition_info(&items[index]);
        let maximum = out_info
            .to_next
            .zip(items.get(index + 1))
            .filter(|((target_id, _), incoming)| {
                let in_info = T::clip_transition_info(incoming);
                *target_id == incoming.id()
                    && items[index].end() == incoming.start()
                    && out_info.outro.is_none()
                    && in_info.intro.is_none()
            })
            .map(|(_, incoming)| {
                let in_info = T::clip_transition_info(incoming);
                panko_media::maximum_clip_transition_duration(
                    items[index].end().saturating_sub(items[index].start()),
                    incoming.end().saturating_sub(incoming.start()),
                    out_info.intro,
                    in_info.outro,
                )
            });
        match maximum {
            Some(maximum) => T::clamp_to_next(&mut items[index], maximum),
            None => T::clear_to_next(&mut items[index]),
        }
    }
}

fn validate_clip_transitions<T: SequenceTrack>(
    track_index: usize,
    items: &[T::Item],
    validate_extra: impl Fn(&T::Item) -> Result<(), String>,
) -> Result<(), String> {
    let two = Fraction::from(2_u8);
    for (item_index, pair) in items.windows(2).enumerate() {
        let (outgoing, incoming) = (&pair[0], &pair[1]);
        let out_info = T::clip_transition_info(outgoing);
        let Some((target_item_id, duration)) = out_info.to_next else {
            continue;
        };
        let in_info = T::clip_transition_info(incoming);
        let label = format!("{} track {}, item {}", T::KIND_NAME, track_index + 1, item_index + 1);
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
        if out_info.intro.is_some_and(|i| i.seconds * two + duration.seconds > out_dur.seconds * two)
            || in_info.outro.is_some_and(|o| o.seconds * two + duration.seconds > in_dur.seconds * two)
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
        if mask.enabled && item.modifier_output_kind()? != shrimply_visual_modifiers::VisualKind::Raster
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
    let mut visiting = Vec::new();
    let mut visited = HashSet::new();
    for sequence in &project.folded_sequences {
        visit(project, sequence.id, &mut visiting, &mut visited)?;
    }
    Ok(())
}

pub(super) fn sequence_references<'a>(
    video_tracks: &'a [VisualTrack],
    audio_tracks: &'a [AudioTrack],
) -> impl Iterator<Item = SequenceReference> + 'a {
    sequence_reference_items(video_tracks, audio_tracks).map(|(_, reference)| reference)
}

fn sequence_reference_items<'a>(
    video_tracks: &'a [VisualTrack],
    audio_tracks: &'a [AudioTrack],
) -> impl Iterator<Item = (Uuid, SequenceReference)> + 'a {
    video_tracks
        .iter()
        .flat_map(|track| &track.items)
        .filter_map(|item| VisualTrack::sequence_reference(item).map(|r| (item.id, r)))
        .chain(
            audio_tracks
                .iter()
                .flat_map(|track| &track.items)
                .filter_map(|item| AudioTrack::sequence_reference(item).map(|r| (item.id, r))),
        )
}
