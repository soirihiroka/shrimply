use crate::edit::{ResolvedScope, resolve_scope, validate_media_bin_sources};
mod replace_source;
pub use replace_source::{
    bin_file_accepts_source, replace_bin_local_file, replace_bin_with_blob, replace_synced_asset,
};

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::edit::MutationResult;
use crate::protocol::{
    ClipKind, CollisionBehavior, EditOperation, EditOperationResult, EditRequest,
    GenerateTtsRequest, ImportEntry, InitialClipProperties, InsertTtsRequest,
    SetClipPropertiesRequest,
};
use panko_core::{Time, time_from_frame};
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_project_document::project::{
    AudioItem, AudioSource, ItemKind, Project, ProjectItem, SequenceScopeId,
    TrackAddress as ModelTrackAddress, VideoItemContent,
};
use shrimply_timeline_edit::TrackKind;
use shrimply_timeline_edit::edit as timeline_edit;
use uuid::Uuid;

use shrimply_media_import as native;
pub use shrimply_media_import::{inspect_project_ebi, remux_to_mp4};

/// Run blocking media preparation independently of the editor event loop.
pub struct ImportPreparation<T>(std::sync::mpsc::Receiver<Result<T, String>>);

impl<T: Send + 'static> ImportPreparation<T> {
    pub fn start(
        prepare: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<Self, String> {
        Self::start_notifying(prepare, || {})
    }

    pub fn start_notifying(
        prepare: impl FnOnce() -> Result<T, String> + Send + 'static,
        notify: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("project-media-import".into())
            .spawn(move || {
                if sender.send(prepare()).is_ok() {
                    notify();
                }
            })
            .map_err(|error| format!("Could not start media import: {error}"))?;
        Ok(Self(receiver))
    }

    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Some(Err("Media import worker stopped unexpectedly".into()))
            }
        }
    }
}

pub struct PreparedEdit {
    pub project: Project,
    mutations: Vec<MutationResult>,
    operations: Vec<&'static str>,
    staged: Vec<StagedDirectory>,
    linked_sources: Vec<AssetSnapshot>,
}

#[derive(Clone, Copy)]
struct ImportStarts {
    video: Option<Time>,
    audio: Option<Time>,
}

impl PreparedEdit {
    fn new(project: Project) -> Self {
        Self {
            project,
            mutations: Vec::new(),
            operations: Vec::new(),
            staged: Vec::new(),
            linked_sources: Vec::new(),
        }
    }
    pub fn promote(&mut self) -> Result<(), String> {
        for index in 0..self.staged.len() {
            if let Err(error) = self.staged[index].promote() {
                for staged in self.staged[..index].iter_mut().rev() {
                    staged.rollback();
                }
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn discard_promoted(&mut self) {
        for staged in self.staged.iter_mut().rev() {
            if staged.promoted {
                staged.rollback();
            }
        }
    }

    pub fn commit(mut self, label: &str) -> Result<Project, String> {
        self.promote()?;
        if let Err(error) =
            shrimply_project_document::project::commit_edit_checked(&self.project, label)
        {
            self.discard_promoted();
            return Err(error);
        }
        Ok(self.project)
    }

    pub fn ensure_linked_sources_current(&self) -> Result<(), String> {
        for source in &self.linked_sources {
            source.verify_current()?;
        }
        Ok(())
    }

    pub fn results(&self) -> Result<Vec<EditOperationResult>, String> {
        self.mutations
            .iter()
            .zip(&self.operations)
            .enumerate()
            .map(|(index, (mutation, operation))| {
                let changed_presentations = crate::query::presentations_affected_by_items(
                    &self.project,
                    &mutation.changed_item_ids.iter().copied().collect(),
                )?;
                let mut changed_addresses = changed_presentations
                    .iter()
                    .map(|clip| clip.address.clone())
                    .collect::<Vec<_>>();
                changed_addresses.sort_by_key(|address| {
                    (
                        crate::query::kind_order(address.kind()),
                        address.sequence_path().to_vec(),
                        address.track_id(),
                        address.item_id(),
                    )
                });
                changed_addresses.dedup();
                let mut presentations = changed_presentations;
                presentations.extend(mutation.deleted_presentations.clone());
                Ok(EditOperationResult {
                    details: mutation.details.clone(),
                    index,
                    operation: (*operation).to_string(),
                    changed_addresses,
                    deleted_addresses: mutation.deleted_addresses.clone(),
                    changed_tracks: mutation.changed_tracks.clone(),
                    presentations,
                })
            })
            .collect()
    }
}

pub fn prepare(
    project: Project,
    request: &EditRequest,
    playhead_frame: u64,
    active_scope: SequenceScopeId,
    default_visual_duration: Time,
    project_path: &Path,
) -> Result<PreparedEdit, String> {
    if request.operations.is_empty() {
        return Err("edit request requires at least one operation".to_string());
    }
    let anchor = request.frame.unwrap_or(playhead_frame);
    let script_scope = request
        .scope
        .as_ref()
        .map(|scope| resolve_scope(&project, scope))
        .transpose()?
        .unwrap_or_else(|| ResolvedScope {
            concrete_path: active_scope.is_root().then(Vec::new),
            logical: active_scope,
        });
    let mut prepared = PreparedEdit::new(project);
    for (index, operation) in request.operations.iter().enumerate() {
        let name: &str = operation.into();
        let result = match operation {
            EditOperation::InsertFiles(import) => apply_import(
                &mut prepared,
                import,
                anchor,
                &script_scope,
                default_visual_duration,
                Some(project_path),
            ),
            EditOperation::AddMediaBinFiles(request) => import_bin_files(
                &mut prepared,
                &request.sources,
                project_path,
                default_visual_duration,
            )
            .map(|paths| MutationResult {
                details: Some(serde_json::json!({ "paths": paths })),
                ..Default::default()
            }),
            EditOperation::ReplaceClipSource(request) => replace_source::apply(
                &mut prepared,
                request,
                default_visual_duration,
                project_path,
            ),
            EditOperation::InsertProjectEbi(request) => {
                if request
                    .track
                    .as_ref()
                    .is_some_and(|track| track.kind() != ClipKind::Video)
                {
                    return Err("Ebi insertion requires a video track".into());
                }
                apply_import(
                    &mut prepared,
                    &crate::protocol::InsertFilesRequest {
                        files: vec![ImportEntry {
                            source: request.path.clone(),
                            offset_frames: 0,
                            targets: request.track.iter().cloned().collect(),
                            properties: InitialClipProperties::default(),
                        }],
                        frame: request.frame,
                        scope: request.scope.clone(),
                        link: false,
                        copy_root: None,
                        collision: request.collision,
                    },
                    anchor,
                    &script_scope,
                    default_visual_duration,
                    None,
                )
            }
            EditOperation::ReplaceProjectEbi(request) => {
                replace_source::project_ebi(&mut prepared.project, request, default_visual_duration)
            }
            EditOperation::InsertTts(request) => apply_tts(
                &mut prepared.project,
                request,
                anchor,
                &script_scope,
                default_visual_duration,
            ),
            _ => crate::edit::apply_non_import(
                &mut prepared.project,
                operation,
                anchor,
                &script_scope.logical,
            ),
        };
        prepared
            .mutations
            .push(result.map_err(|error| format!("operation {index} ({name}) failed: {error}"))?);
        prepared.operations.push(name);
    }
    prepared.project.index_assets()?;
    prepared
        .project
        .validate()
        .map_err(|error| format!("edited project is invalid: {error}"))?;
    prepared.ensure_linked_sources_current()?;
    Ok(prepared)
}

fn apply_tts(
    project: &mut Project,
    request: &InsertTtsRequest,
    script_anchor: u64,
    script_scope: &ResolvedScope,
    default_duration: Time,
) -> Result<MutationResult, String> {
    let duration = request
        .duration_frames
        .map(|frames| {
            if frames == 0 {
                return Err("duration_frames must be positive".to_string());
            }
            time_from_frame(frames, project.fps)
                .ok_or_else(|| "TTS duration exceeds the supported exact range".to_string())
        })
        .transpose()?
        .unwrap_or(default_duration)
        .snapped(project.frame_step());
    if duration <= Time::ZERO {
        return Err("TTS duration must span at least one project frame".to_string());
    }
    let scope = request
        .scope
        .as_ref()
        .map(|scope| resolve_scope(project, scope))
        .transpose()?
        .unwrap_or_else(|| script_scope.clone());
    insert_tts_item(
        project,
        TtsInsertion {
            track: request.track.as_ref(),
            scope: &scope,
            frame: request.frame.unwrap_or(script_anchor),
            duration,
            source_duration: Time::ZERO,
            settings: shrimply_tts::TtsSettings::default(),
            path: PathBuf::new(),
            collision: request.collision,
        },
    )
}

pub fn insert_generated_tts(
    project: &mut Project,
    request: &GenerateTtsRequest,
    playhead_frame: u64,
    active_scope: SequenceScopeId,
    duration: Time,
    settings: shrimply_tts::TtsSettings,
    path: PathBuf,
) -> Result<MutationResult, String> {
    if duration <= Time::ZERO {
        return Err("generated speech has no valid duration".to_string());
    }
    let scope = request
        .scope
        .as_ref()
        .map(|scope| resolve_scope(project, scope))
        .transpose()?
        .unwrap_or_else(|| ResolvedScope {
            concrete_path: active_scope.is_root().then(Vec::new),
            logical: active_scope,
        });
    insert_tts_item(
        project,
        TtsInsertion {
            track: request.track.as_ref(),
            scope: &scope,
            frame: request.frame.unwrap_or(playhead_frame),
            duration,
            source_duration: duration,
            settings,
            path,
            collision: request.collision,
        },
    )
}

struct TtsInsertion<'a> {
    track: Option<&'a crate::protocol::TrackAddress>,
    scope: &'a ResolvedScope,
    frame: u64,
    duration: Time,
    source_duration: Time,
    settings: shrimply_tts::TtsSettings,
    path: PathBuf,
    collision: CollisionBehavior,
}

fn insert_tts_item(
    project: &mut Project,
    insertion: TtsInsertion<'_>,
) -> Result<MutationResult, String> {
    let TtsInsertion {
        track,
        scope,
        frame,
        duration,
        source_duration,
        settings,
        path,
        collision,
    } = insertion;
    let target = track.cloned();
    if target
        .as_ref()
        .is_some_and(|target| target.kind() != ItemKind::Audio)
    {
        return Err("TTS insertion requires an audio track".to_string());
    }
    if let Some(target) = &target {
        if project.track(target).is_none() {
            return Err("TTS target track was not found".to_string());
        }
        if project.track_scope(target).as_ref() != Some(&scope.logical) {
            return Err("TTS target track is outside the requested scope".to_string());
        }
    }
    if target.is_none() && collision == CollisionBehavior::Overwrite {
        return Err("overwrite TTS insertion requires an explicit audio track".to_string());
    }
    let projected = time_from_frame(frame, project.fps)
        .ok_or_else(|| "TTS frame exceeds the supported exact range".to_string())?;
    let path_for_time = if let Some(target) = &target {
        target.sequence_path().to_vec()
    } else if let Some(path) = &scope.concrete_path
        && project
            .sequence_scope_for_path(ItemKind::Audio, path)
            .as_ref()
            == Some(&scope.logical)
    {
        path.clone()
    } else {
        project
            .sequence_path_for_scope(ItemKind::Audio, &scope.logical)
            .ok_or_else(|| {
                "TTS scope has no unique concrete presentation; provide an audio track".to_string()
            })?
    };
    let start = project
        .timeline_time_to_sequence_path(ItemKind::Audio, &path_for_time, projected)
        .ok_or_else(|| "TTS scope cannot map the projected frame".to_string())?
        .snapped(project.frame_step());
    let end = start.saturating_add(duration).snapped(project.frame_step());
    if end <= start {
        return Err("TTS item must span at least one project frame".to_string());
    }

    let original = project.clone();
    let original_tracks = track_ids(project);
    let target_id = target.as_ref().map(ModelTrackAddress::track_id);
    let (item_id, overwritten) = with_scope_tracks(project, &scope.logical, |project| {
        let mut index = target_id
            .map(|id| {
                project
                    .audio_tracks
                    .iter()
                    .position(|track| track.id == id)
                    .ok_or_else(|| "TTS target track was not found in its scope".to_string())
            })
            .transpose()?;
        if let Some(current) = index
            && collision == CollisionBehavior::NewTrack
            && timeline_edit::track_collides(
                project,
                &root_track(project, ClipKind::Audio, current),
                start,
                end,
            )?
        {
            index = Some(tracks_with_room(project, ClipKind::Audio, 1, start, end, true)?[0]);
        }
        let index = match index {
            Some(index) => index,
            None => tracks_with_room(
                project,
                ClipKind::Audio,
                1,
                start,
                end,
                collision == CollisionBehavior::NewTrack,
            )?[0],
        };
        let track = root_track(project, ClipKind::Audio, index);
        let collisions = timeline_edit::collision_addresses(project, &track, start, end)?;
        if collision == CollisionBehavior::Reject && !collisions.is_empty() {
            return Err("TTS insertion collides with an existing clip".to_string());
        }
        let overwritten = collisions
            .iter()
            .map(shrimply_project_document::project::ItemAddress::item_id)
            .collect::<HashSet<_>>();
        if collision == CollisionBehavior::Overwrite {
            timeline_edit::overwrite_interval(project, &track, start, end)?;
        }
        let item = AudioItem::builder(start, end)
            .source_duration(source_duration)
            .source(AudioSource::Tts(Box::new(settings)))
            .file(path)
            .build();
        let item_id = item.id;
        project
            .insert_item(&track, ProjectItem::Audio(Box::new(item)))
            .expect("validated audio track must accept a TTS item");
        Ok((item_id, overwritten))
    })?;
    let deleted_presentations =
        crate::query::presentations_affected_by_items(&original, &overwritten)?;
    let created_track_ids = track_ids(project)
        .difference(&original_tracks)
        .copied()
        .collect();
    Ok(MutationResult {
        details: None,
        changed_item_ids: vec![item_id],
        deleted_addresses: deleted_presentations
            .iter()
            .map(|clip| clip.address.clone())
            .collect(),
        deleted_presentations,
        changed_tracks: crate::query::addresses_for_tracks(project, &created_track_ids)?,
    })
}

enum ImportSource {
    File(SourcePaths),
    Registered(Box<native::MediaInfo>),
}

fn require_ebi_directory(project: &Project) -> Result<(), String> {
    if project.text_files.get("ebi").is_some() || project.asset_files.contains_key("ebi") {
        return Err("The project path ebi is already a file".into());
    }
    Ok(())
}

pub fn new_bin_ebi(project: Project) -> Result<PreparedEdit, String> {
    let mut edit = PreparedEdit::new(project);
    let project = &mut edit.project;
    require_ebi_directory(project)?;
    let path = (1..)
        .map(|index| {
            if index == 1 {
                "ebi/untitled.ebi".to_owned()
            } else {
                format!("ebi/untitled-{index}.ebi")
            }
        })
        .find(|path| !project.project_path_conflicts(path))
        .expect("an unused Ebi path is available");
    project.text_files.write(path, "wait(1s)\n".into(), None)?;
    Ok(edit)
}

pub fn rename_bin_file(mut project: Project, from: &str, to: &str) -> Result<PreparedEdit, String> {
    project.rename_project_file(from, to)?;
    Ok(PreparedEdit::new(project))
}

pub fn add_bin_files(
    project: Project,
    sources: &[impl AsRef<Path>],
    project_path: &Path,
    default_duration: Time,
) -> Result<PreparedEdit, String> {
    let mut prepared = PreparedEdit::new(project);
    import_bin_files(&mut prepared, sources, project_path, default_duration)?;
    prepared.project.validate()?;
    Ok(prepared)
}

fn import_bin_files(
    prepared: &mut PreparedEdit,
    sources: &[impl AsRef<Path>],
    project_path: &Path,
    default_duration: Time,
) -> Result<Vec<String>, String> {
    validate_media_bin_sources(sources)?;
    let mut paths = Vec::with_capacity(sources.len());
    let mut regular = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let source = source.as_ref();
        if native::file_kind(source) == Some(native::FileKind::Visual(native::VisualMediaKind::Ebi))
        {
            let info = import_ebi(prepared, source, None, project_path, default_duration)?;
            paths.push((
                index,
                info.project_file.ok_or("Ebi import has no project path")?,
            ));
        } else {
            regular.push((
                index,
                bin_entry(source.to_str().ok_or("source path must be UTF-8")?),
            ));
        }
    }
    if !regular.is_empty() {
        let (indices, entries): (Vec<_>, Vec<_>) = regular.into_iter().unzip();
        let (sources, stages) = stage_sources(&entries, false, None, project_path)?;
        prepared.staged.extend(stages);
        for (index, source) in indices.into_iter().zip(sources) {
            let path = prepared.project.register_asset(Asset::new(source.stored))?;
            let id = prepared.project.asset_id(&path);
            prepared
                .project
                .asset_import_sources
                .insert(id, source.original);
            paths.push((index, path));
        }
    }
    paths.sort_unstable_by_key(|(index, _)| *index);
    Ok(paths.into_iter().map(|(_, path)| path).collect())
}

pub struct BinFilePlacement {
    pub frame: u64,
    pub scope: SequenceScopeId,
    pub target: Option<ModelTrackAddress>,
    pub collision: CollisionBehavior,
}

pub const PROJECT_FILE_DRAG_MIME: &str = "application/x-shrimply-project-file";

pub fn bin_drag_payload(path: &str) -> String {
    let project = shrimply_project_document::project::active_project_path();
    serde_json::to_string(&(project, path)).unwrap_or_default()
}

/// Accept a native single row or an ordered group of the same scoped row payloads.
pub fn dragged_bin_files(payload: &str) -> Option<(PathBuf, Vec<String>)> {
    let active = shrimply_project_document::project::active_project_path();
    let decode = |payload| {
        let (project, path): (PathBuf, String) = serde_json::from_str(payload).ok()?;
        (project == active).then_some(path)
    };
    if let Some(path) = decode(payload) {
        return Some((active, vec![path]));
    }
    let rows = serde_json::from_str::<Vec<String>>(payload).ok()?;
    let mut seen = HashSet::new();
    let mut paths = Vec::with_capacity(rows.len());
    for row in &rows {
        let path = decode(row)?;
        if seen.insert(path.clone()) {
            paths.push(path);
        }
    }
    (!paths.is_empty()).then_some((active, paths))
}

pub fn insert_bin_file(
    project: Project,
    source: &str,
    placement: BinFilePlacement,
    default_duration: Time,
) -> Result<PreparedEdit, String> {
    let BinFilePlacement {
        frame,
        scope,
        target,
        collision,
    } = placement;
    let mut prepared = PreparedEdit::new(project);
    prepared.project.index_assets()?;
    let mut entry = bin_entry(source);
    entry.targets.extend(target);
    apply_import(
        &mut prepared,
        &crate::protocol::InsertFilesRequest {
            files: vec![entry],
            frame: Some(frame),
            scope: None,
            link: false,
            copy_root: None,
            collision,
        },
        frame,
        &ResolvedScope {
            concrete_path: scope.is_root().then(Vec::new),
            logical: scope,
        },
        default_duration,
        None,
    )?;
    prepared.project.index_assets()?;
    prepared.project.validate()?;
    Ok(prepared)
}

/// Resource state used by an inspection. Editing unrelated timeline clips
/// does not invalidate the result.
pub struct BinFileStamp {
    path: String,
    canvas_size: shrimply_project_document::project::CanvasSize,
    frame_rate: panko_core::Fraction,
    sources: shrimply_project_document::project::ProjectSources,
    clip_bindings: Option<HashSet<ClipBinding>>,
}

type ClipBinding = (Uuid, u32, Option<u32>);

impl BinFileStamp {
    pub fn new(project: &Project, path: String) -> Self {
        Self {
            path,
            canvas_size: project.canvas_size,
            frame_rate: project.fps,
            sources: project.project_sources(),
            clip_bindings: None,
        }
    }

    pub fn for_replacement(project: &Project, path: String) -> Self {
        let clip_bindings = Some(bin_clip_bindings(project, &path));
        Self {
            clip_bindings,
            ..Self::new(project, path)
        }
    }

    pub fn verify(&self, project: &Project) -> Result<(), String> {
        let mut indexed;
        let project = if self.sources.assets.contains_key(&self.path)
            && !project.asset_files.contains_key(&self.path)
        {
            indexed = project.clone();
            indexed.index_assets()?;
            &indexed
        } else {
            project
        };
        let current = project.project_sources();
        if self.canvas_size != project.canvas_size
            || self.frame_rate != project.fps
            || self.sources.asset_revision != current.asset_revision
            || (self.sources.text.contains_key(&self.path) && self.sources != current)
            || self.sources.assets.get(&self.path) != current.assets.get(&self.path)
            || self
                .clip_bindings
                .as_ref()
                .is_some_and(|bindings| *bindings != bin_clip_bindings(project, &self.path))
        {
            return Err("Project media changed during inspection. Try again.".into());
        }
        Ok(())
    }
}

fn bin_clip_bindings(project: &Project, path: &str) -> HashSet<ClipBinding> {
    project
        .video_items()
        .filter(|clip| clip.file.project_path() == Some(path))
        .map(|clip| {
            let page = match &clip.content {
                VideoItemContent::Pdf(pdf) => Some(pdf.page),
                _ => None,
            };
            (clip.id, clip.track_id, page)
        })
        .chain(
            project
                .audio_items()
                .filter(|clip| clip.file.project_path() == Some(path))
                .map(|clip| (clip.id, clip.track_id, None)),
        )
        .collect()
}

pub fn approve_bin_inspection(project: &Project, path: &str) -> Result<(), String> {
    if let Some(asset) = project.asset_files.get(path) {
        native::approve_inspection(asset.path())?;
    }
    Ok(())
}

pub fn insert_bin_captions(
    project: &mut Project,
    info: &native::MediaInfo,
    start: Time,
    target: Option<ModelTrackAddress>,
    collision: CollisionBehavior,
) -> Result<native::ImportResult, String> {
    let start = time_from_frame(start.as_frame(project.fps), project.fps)
        .ok_or("Import frame exceeds the supported exact range")?;
    let mut entry = bin_entry("");
    entry.targets.extend(target);
    apply_vtt(project, &info.caption_cues, &entry, start, collision).map(|(_, imported)| imported)
}

pub fn inspect_bin_file(
    project: &Project,
    path: &str,
    default_duration: Time,
) -> Result<native::MediaInfo, String> {
    if let Some(asset) = project.asset_files.get(path) {
        native::inspect_asset(
            asset.clone().with_project_path(path),
            project.canvas_size,
            default_duration,
        )
    } else {
        native::inspect_project_ebi(project, path, default_duration)
    }
}

fn bin_entry(source: &str) -> ImportEntry {
    ImportEntry {
        source: source.to_owned(),
        offset_frames: 0,
        targets: Vec::new(),
        properties: Default::default(),
    }
}

pub fn prepare_ebi_asset(
    project: Project,
    source: &Path,
    project_path: &Path,
    default_duration: Time,
) -> Result<(PreparedEdit, native::MediaInfo), String> {
    let mut prepared = PreparedEdit::new(project);
    let info = import_ebi(&mut prepared, source, None, project_path, default_duration)?;
    Ok((prepared, info))
}

fn import_ebi(
    prepared: &mut PreparedEdit,
    source: &Path,
    copy_root: Option<&str>,
    project_path: &Path,
    default_duration: Time,
) -> Result<native::MediaInfo, String> {
    use shrimply_project_document::project::validate_text_path;

    let source = source
        .canonicalize()
        .map_err(|error| format!("{}: {error}", source.display()))?;
    let root = copy_root
        .map(|root| Path::new(root).canonicalize())
        .transpose()
        .map_err(|error| format!("could not resolve Ebi import root: {error}"))?
        .unwrap_or_else(|| {
            source
                .parent()
                .expect("canonical source has a parent")
                .to_owned()
        });
    let project = &mut prepared.project;
    require_ebi_directory(project)?;
    let (mut info, dependencies) =
        native::inspect_ebi_bundle(&source, &root, project, default_duration)?;
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("scene");
    let stem = sanitized_name(stem);
    let prefix = (1..)
        .map(|index| {
            if index == 1 {
                "ebi".into()
            } else {
                format!("ebi/{stem}-{index}")
            }
        })
        .find(|prefix: &String| {
            dependencies.iter().all(|dependency| {
                let path = format!("{prefix}/{dependency}");
                !project.project_path_conflicts(&path)
            })
        })
        .expect("an Ebi import directory can be allocated");
    let mut stage = None;
    for dependency in dependencies {
        let path = format!("{prefix}/{dependency}");
        validate_text_path(&path)?;
        let input = root.join(&dependency);
        let resolved = input
            .canonicalize()
            .map_err(|error| format!("{}: {error}", input.display()))?;
        if !resolved.starts_with(&root) || !resolved.is_file() {
            return Err(format!(
                "Ebi dependency {dependency:?} is outside the import root or is not a regular file"
            ));
        }
        if native::file_kind(&input) == Some(native::FileKind::Visual(native::VisualMediaKind::Ebi))
        {
            let text = fs::read_to_string(&resolved)
                .map_err(|error| format!("{}: {error}", input.display()))?;
            project.text_files.write(path, text.into(), None)?;
        } else {
            if stage.is_none() {
                let directory =
                    shrimply_path_core::project_directory_for(project_path).join("media/imported");
                stage = Some(stage_directory(&directory)?);
            }
            let stage = stage.as_ref().expect("Ebi dependency storage is staged");
            let output = stage.staging.join(&dependency);
            fs::create_dir_all(output.parent().expect("dependency output has a parent"))
                .and_then(|()| fs::copy(&resolved, &output).map(|_| ()))
                .map_err(|error| {
                    format!("could not store Ebi dependency {dependency:?}: {error}")
                })?;
            project.insert_asset(path, Asset::new(stage.final_path.join(dependency)))?;
        }
    }
    prepared.staged.extend(stage);
    info.project_file = info.project_file.map(|entry| format!("{prefix}/{entry}"));
    Ok(info)
}

fn apply_import(
    prepared: &mut PreparedEdit,
    request: &crate::protocol::InsertFilesRequest,
    script_anchor: u64,
    script_scope: &ResolvedScope,
    default_visual_duration: Time,
    project_path: Option<&Path>,
) -> Result<MutationResult, String> {
    if request.files.is_empty() {
        return Err("insert_files requires at least one source file".to_string());
    }
    if request.link && request.copy_root.is_some() {
        return Err("link mode forbids copy_root".to_string());
    }
    let scope = request
        .scope
        .as_ref()
        .map(|scope| resolve_scope(&prepared.project, scope))
        .transpose()?
        .unwrap_or_else(|| script_scope.clone());
    validate_targets(&prepared.project, &request.files, &scope.logical)?;
    let anchor = request.frame.unwrap_or(script_anchor);
    let sources = if let Some(project_path) = project_path {
        let is_project_ebi = |entry: &ImportEntry| {
            !request.link
                && native::file_kind(Path::new(&entry.source))
                    == Some(native::FileKind::Visual(native::VisualMediaKind::Ebi))
        };
        let regular = request
            .files
            .iter()
            .filter(|entry| !is_project_ebi(entry))
            .cloned()
            .collect::<Vec<_>>();
        let mut ordinary = if regular.is_empty() {
            Vec::new()
        } else {
            let (sources, stage) = stage_sources(
                &regular,
                request.link,
                request.copy_root.as_deref(),
                project_path,
            )?;
            prepared.staged.extend(stage);
            sources
        }
        .into_iter();
        request
            .files
            .iter()
            .map(|entry| {
                if is_project_ebi(entry) {
                    import_ebi(
                        prepared,
                        Path::new(&entry.source),
                        request.copy_root.as_deref(),
                        project_path,
                        default_visual_duration,
                    )
                    .map(|info| ImportSource::Registered(Box::new(info)))
                } else {
                    Ok(ImportSource::File(
                        ordinary.next().expect("file was staged"),
                    ))
                }
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        request
            .files
            .iter()
            .map(|entry| {
                let info =
                    inspect_bin_file(&prepared.project, &entry.source, default_visual_duration)?;
                Ok(ImportSource::Registered(Box::new(info)))
            })
            .collect::<Result<Vec<_>, String>>()?
    };
    let PreparedEdit {
        project,
        linked_sources,
        ..
    } = prepared;
    let original_project = project.clone();
    let original_track_ids = track_ids(project);
    let mut changed_item_ids = Vec::new();
    let mut overwritten_item_ids = HashSet::new();
    with_scope_tracks(project, &scope.logical, |project| {
        for (entry, source) in request.files.iter().zip(sources) {
            let frame = crate::edit::frame_with_offset(anchor, entry.offset_frames)
                .map_err(|error| format!("import {error}"))?;
            let projected_start = time_from_frame(frame, project.fps)
                .ok_or_else(|| "import frame exceeds the supported exact range".to_string())?;
            let before = item_ids(project);
            let info = match source {
                ImportSource::File(mut source) => {
                    if request.link {
                        linked_sources.push(Asset::new(source.inspect.clone()).snapshot()?);
                    }
                    prepare_import_source(&mut source, request.link)?;
                    let mut info = native::inspect(
                        source.inspect,
                        project.canvas_size,
                        default_visual_duration,
                    )?;
                    let backing = Asset::new(source.stored);
                    if !info.caption_cues.is_empty() {
                        info.source = backing;
                    } else {
                        let path = project.register_asset(backing.clone())?;
                        let id = project.asset_id(&path);
                        project.asset_import_sources.insert(id, source.original);
                        if let Some(original) = source.original_backing {
                            project.set_asset_original(&path, Asset::new(original));
                        }
                        info.source = backing.with_project_path(path);
                    }
                    info
                }
                ImportSource::Registered(info) => *info,
            };
            if native::file_kind(info.source.path()) == Some(native::FileKind::Vtt) {
                if !scope.logical.is_root() {
                    return Err("VTT imports are only supported in the root scope".into());
                }
                let (overwritten, _) = apply_vtt(
                    project,
                    &info.caption_cues,
                    entry,
                    projected_start,
                    request.collision,
                )?;
                overwritten_item_ids.extend(overwritten);
            } else {
                let starts = ImportStarts {
                    video: import_start(
                        &original_project,
                        &scope,
                        entry,
                        ClipKind::Video,
                        projected_start,
                        info.video_streams > 0,
                    )?,
                    audio: import_start(
                        &original_project,
                        &scope,
                        entry,
                        ClipKind::Audio,
                        projected_start,
                        info.audio_streams > 0,
                    )?,
                };
                overwritten_item_ids.extend(apply_media(
                    project,
                    &info,
                    entry,
                    starts,
                    request.collision,
                )?);
            }
            let new_ids = item_ids(project)
                .difference(&before)
                .copied()
                .collect::<HashSet<_>>();
            apply_initial_properties(project, &new_ids, &entry.properties)?;
            changed_item_ids.extend(new_ids);
        }
        Ok(())
    })?;
    let deleted_presentations =
        crate::query::presentations_affected_by_items(&original_project, &overwritten_item_ids)?;
    let created_track_ids = track_ids(project)
        .difference(&original_track_ids)
        .copied()
        .collect();
    Ok(MutationResult {
        details: None,
        changed_item_ids,
        deleted_addresses: deleted_presentations
            .iter()
            .map(|clip| clip.address.clone())
            .collect(),
        deleted_presentations,
        changed_tracks: crate::query::addresses_for_tracks(project, &created_track_ids)?,
    })
}

fn prepare_import_source(source: &mut SourcePaths, link: bool) -> Result<native::FileKind, String> {
    let kind = native::file_kind(&source.inspect)
        .ok_or_else(|| format!("unsupported file type: {}", source.inspect.display()))?;
    if kind == native::FileKind::RemuxToMp4 {
        if link {
            return Err("MKV/WebM requires an MP4 derivative and cannot be linked".into());
        }
        let file = native::remux_to_mp4(&source.inspect, Default::default())?;
        source.inspect = file.path().to_path_buf();
        let name = source
            .inspect
            .file_name()
            .ok_or("remux output has no file name")?;
        source.original_backing = Some(source.stored.clone());
        source.stored.set_file_name(name);
        file.keep();
    }
    Ok(kind)
}

fn apply_media(
    project: &mut Project,
    info: &native::MediaInfo,
    entry: &ImportEntry,
    starts: ImportStarts,
    collision: CollisionBehavior,
) -> Result<HashSet<Uuid>, String> {
    if entry
        .targets
        .iter()
        .any(|target| matches!(target.kind(), ClipKind::Comment | ClipKind::Caption))
    {
        return Err("only VTT files can target caption tracks".to_string());
    }
    if entry.targets.is_empty() {
        match collision {
            CollisionBehavior::Reject => apply_media_automatically(project, info, starts, false)?,
            CollisionBehavior::NewTrack => apply_media_automatically(project, info, starts, true)?,
            CollisionBehavior::Overwrite => {
                return Err("overwrite imports require explicit target tracks".to_string());
            }
        }
        return Ok(HashSet::new());
    }
    let mut overwritten = HashSet::new();
    for kind in [ClipKind::Video, ClipKind::Audio] {
        let mut indices = target_indices(project, entry, kind)?;
        if indices.is_empty() {
            continue;
        }
        let track_kind = track_kind(kind)?;
        let start = match kind {
            ClipKind::Video => starts.video,
            ClipKind::Audio => starts.audio,
            ClipKind::Comment => None,
            ClipKind::Caption => None,
        }
        .ok_or_else(|| "import has no concrete presentation path for its target".to_string())?;
        let end = start.saturating_add(info.duration.max(Time::from_nanos(1)));
        let collides = indices
            .iter()
            .copied()
            .map(|index| root_track(project, kind, index))
            .map(|track| timeline_edit::track_collides(project, &track, start, end))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .any(|value| value);
        match collision {
            CollisionBehavior::Reject => {}
            CollisionBehavior::NewTrack if collides => {
                indices = tracks_with_room(project, kind, indices.len(), start, end, true)?;
            }
            CollisionBehavior::Overwrite => {
                for index in &indices {
                    let track = root_track(project, kind, *index);
                    overwritten.extend(
                        timeline_edit::collision_addresses(project, &track, start, end)?
                            .into_iter()
                            .map(|address| address.item_id()),
                    );
                    timeline_edit::overwrite_interval(project, &track, start, end)?;
                }
            }
            CollisionBehavior::NewTrack => {}
        }
        native::apply_media_to_tracks(project, info, track_kind, &indices, start)?;
    }
    Ok(overwritten)
}

fn apply_media_automatically(
    project: &mut Project,
    info: &native::MediaInfo,
    starts: ImportStarts,
    create: bool,
) -> Result<(), String> {
    if info.video_streams > 0 {
        let start = starts.video.expect("video import start was resolved");
        let end = start.saturating_add(info.duration.max(Time::from_nanos(1)));
        let indices = tracks_with_room(
            project,
            ClipKind::Video,
            info.video_streams,
            start,
            end,
            create,
        )?;
        native::apply_media_to_tracks(project, info, TrackKind::Video, &indices, start)?;
    }
    if info.audio_streams > 0 {
        let start = starts.audio.expect("audio import start was resolved");
        let end = start.saturating_add(info.duration.max(Time::from_nanos(1)));
        let indices = tracks_with_room(
            project,
            ClipKind::Audio,
            info.audio_streams,
            start,
            end,
            create,
        )?;
        native::apply_media_to_tracks(project, info, TrackKind::Audio, &indices, start)?;
    }
    Ok(())
}

fn apply_vtt(
    project: &mut Project,
    cues: &[native::VttCue],
    entry: &ImportEntry,
    start: Time,
    collision: CollisionBehavior,
) -> Result<(HashSet<Uuid>, native::ImportResult), String> {
    if entry
        .targets
        .iter()
        .any(|target| target.kind() != ClipKind::Caption)
    {
        return Err("VTT files can target only caption tracks".to_string());
    }
    let ranges = native::vtt_ranges(cues);
    let mut indices = if entry.targets.is_empty() {
        match collision {
            CollisionBehavior::Reject => {
                caption_tracks_with_room(project, &ranges, start, 1, false)?
            }
            CollisionBehavior::NewTrack => {
                caption_tracks_with_room(project, &ranges, start, 1, true)?
            }
            CollisionBehavior::Overwrite => {
                return Err("overwrite imports require explicit target tracks".to_string());
            }
        }
    } else {
        target_indices(project, entry, ClipKind::Caption)?
    };
    let mut collides = false;
    for index in &indices {
        for (cue_start, cue_end) in &ranges {
            collides |= timeline_edit::track_collides(
                project,
                &root_track(project, ClipKind::Caption, *index),
                start.saturating_add(*cue_start),
                start.saturating_add(*cue_end),
            )?;
        }
    }
    let mut overwritten = HashSet::new();
    match collision {
        CollisionBehavior::Reject => {}
        CollisionBehavior::NewTrack if collides => {
            indices = caption_tracks_with_room(project, &ranges, start, indices.len(), true)?;
        }
        CollisionBehavior::Overwrite => {
            for index in &indices {
                for (cue_start, cue_end) in &ranges {
                    let track = root_track(project, ClipKind::Caption, *index);
                    let start = start.saturating_add(*cue_start);
                    let end = start.saturating_add(cue_end.saturating_sub(*cue_start));
                    overwritten.extend(
                        timeline_edit::collision_addresses(project, &track, start, end)?
                            .into_iter()
                            .map(|address| address.item_id()),
                    );
                    timeline_edit::overwrite_interval(project, &track, start, end)?;
                }
            }
        }
        CollisionBehavior::NewTrack => {}
    }
    let imported = native::apply_vtt_cues_to_tracks(project, cues, &indices, start)?;
    Ok((overwritten, imported))
}

fn target_indices(
    project: &Project,
    entry: &ImportEntry,
    kind: ClipKind,
) -> Result<Vec<usize>, String> {
    entry
        .targets
        .iter()
        .filter(|target| target.kind() == kind)
        .map(|target| {
            let id = target.track_id();
            let index = match kind {
                ClipKind::Comment => project
                    .comment_tracks
                    .iter()
                    .position(|track| track.id == id),
                ClipKind::Caption => project
                    .caption_tracks
                    .iter()
                    .position(|track| track.id == id),
                ClipKind::Video => project.video_tracks.iter().position(|track| track.id == id),
                ClipKind::Audio => project.audio_tracks.iter().position(|track| track.id == id),
            };
            index.ok_or_else(|| format!("target track {} was not found", target.track_id()))
        })
        .collect()
}

fn append_tracks(project: &mut Project, kind: ClipKind, count: usize) -> Vec<usize> {
    let start = match kind {
        ClipKind::Comment => {
            let start = project.comment_tracks.len();
            project
                .comment_tracks
                .resize_with(start + count, Default::default);
            start
        }
        ClipKind::Caption => {
            let start = project.caption_tracks.len();
            project
                .caption_tracks
                .resize_with(start + count, Default::default);
            start
        }
        ClipKind::Video => {
            let start = project.video_tracks.len();
            project
                .video_tracks
                .resize_with(start + count, Default::default);
            start
        }
        ClipKind::Audio => {
            let start = project.audio_tracks.len();
            project
                .audio_tracks
                .resize_with(start + count, Default::default);
            start
        }
    };
    (start..start + count).collect()
}

fn tracks_with_room(
    project: &mut Project,
    kind: ClipKind,
    count: usize,
    start: Time,
    end: Time,
    create: bool,
) -> Result<Vec<usize>, String> {
    let track_count = match kind {
        ClipKind::Comment => project.comment_tracks.len(),
        ClipKind::Caption => project.caption_tracks.len(),
        ClipKind::Video => project.video_tracks.len(),
        ClipKind::Audio => project.audio_tracks.len(),
    };
    let mut tracks = Vec::new();
    for index in 0..track_count {
        if !timeline_edit::track_collides(project, &root_track(project, kind, index), start, end)? {
            tracks.push(index);
            if tracks.len() == count {
                return Ok(tracks);
            }
        }
    }
    if create {
        tracks.extend(append_tracks(project, kind, count - tracks.len()));
        Ok(tracks)
    } else {
        Err(format!(
            "no {kind:?} track has room for this insertion; choose a target, create a track, or use collision=new_track"
        ))
    }
}

fn caption_tracks_with_room(
    project: &mut Project,
    ranges: &[(Time, Time)],
    start: Time,
    count: usize,
    create: bool,
) -> Result<Vec<usize>, String> {
    let mut tracks = Vec::new();
    for index in 0..project.caption_tracks.len() {
        let track = root_track(project, ClipKind::Caption, index);
        let mut collides = false;
        for (cue_start, cue_end) in ranges {
            collides |= timeline_edit::track_collides(
                project,
                &track,
                start.saturating_add(*cue_start),
                start.saturating_add(*cue_end),
            )?;
        }
        if !collides {
            tracks.push(index);
            if tracks.len() == count {
                return Ok(tracks);
            }
        }
    }
    if create {
        tracks.extend(append_tracks(
            project,
            ClipKind::Caption,
            count - tracks.len(),
        ));
        Ok(tracks)
    } else {
        Err("no Caption track has room for this import; choose a target, create a track, or use collision=new_track".to_string())
    }
}

fn root_track(project: &Project, kind: ClipKind, index: usize) -> ModelTrackAddress {
    match kind {
        ClipKind::Comment => ModelTrackAddress::Comment {
            track_id: project.comment_tracks[index].id,
        },
        ClipKind::Caption => ModelTrackAddress::Caption {
            track_id: project.caption_tracks[index].id,
        },
        ClipKind::Video => ModelTrackAddress::Video {
            sequence_path: Vec::new(),
            track_id: project.video_tracks[index].id,
        },
        ClipKind::Audio => ModelTrackAddress::Audio {
            sequence_path: Vec::new(),
            track_id: project.audio_tracks[index].id,
        },
    }
}

fn track_kind(kind: ClipKind) -> Result<TrackKind, String> {
    match kind {
        ClipKind::Comment => Err("files cannot target comment tracks".to_string()),
        ClipKind::Caption => Err("only VTT files can target caption tracks".to_string()),
        ClipKind::Video => Ok(TrackKind::Video),
        ClipKind::Audio => Ok(TrackKind::Audio),
    }
}

fn apply_initial_properties(
    project: &mut Project,
    item_ids: &HashSet<Uuid>,
    properties: &InitialClipProperties,
) -> Result<(), String> {
    let addresses = root_item_addresses(project, item_ids);
    let has_caption = addresses
        .iter()
        .any(|address| address.kind() == ItemKind::Caption);
    let has_audio = addresses
        .iter()
        .any(|address| address.kind() == ItemKind::Audio);
    let has_playback = addresses
        .iter()
        .any(|address| address.kind() != ItemKind::Caption);
    if properties.text.is_some() && !has_caption {
        return Err("initial text requires an imported caption clip".to_string());
    }
    if (properties.enabled.is_some() || properties.gain_db.is_some()) && !has_audio {
        return Err("initial audio properties require an imported audio clip".to_string());
    }
    if (properties.playback_speed.is_some() || properties.repeat_strategy.is_some())
        && !has_playback
    {
        return Err("initial playback properties require visual or audio clips".to_string());
    }
    for address in addresses {
        let kind = address.kind();
        let request = SetClipPropertiesRequest {
            address: address.clone(),
            text: (kind == ItemKind::Caption)
                .then(|| properties.text.clone())
                .flatten(),
            enabled: (kind == ItemKind::Audio)
                .then_some(properties.enabled)
                .flatten(),
            gain_db: (kind == ItemKind::Audio)
                .then_some(properties.gain_db)
                .flatten(),
            playback_speed: (kind != ItemKind::Caption)
                .then(|| properties.playback_speed.clone())
                .flatten(),
            repeat_strategy: (kind != ItemKind::Caption)
                .then_some(properties.repeat_strategy)
                .flatten(),
        };
        if request.text.is_none()
            && request.enabled.is_none()
            && request.gain_db.is_none()
            && request.playback_speed.is_none()
            && request.repeat_strategy.is_none()
        {
            continue;
        }
        let operation = EditOperation::SetClipProperties(request);
        crate::edit::apply_non_import(project, &operation, 0, &SequenceScopeId::root())?;
    }
    Ok(())
}

fn root_item_addresses(
    project: &Project,
    item_ids: &HashSet<Uuid>,
) -> Vec<shrimply_project_document::project::ItemAddress> {
    project
        .caption_tracks
        .iter()
        .flat_map(|track| {
            track
                .items
                .iter()
                .filter(|item| item_ids.contains(&item.id))
                .map(|item| ModelTrackAddress::Caption { track_id: track.id }.item(item.id))
        })
        .chain(project.video_tracks.iter().flat_map(|track| {
            track
                .items
                .iter()
                .filter(|item| item_ids.contains(&item.id))
                .map(|item| {
                    ModelTrackAddress::Video {
                        sequence_path: Vec::new(),
                        track_id: track.id,
                    }
                    .item(item.id)
                })
        }))
        .chain(project.audio_tracks.iter().flat_map(|track| {
            track
                .items
                .iter()
                .filter(|item| item_ids.contains(&item.id))
                .map(|item| {
                    ModelTrackAddress::Audio {
                        sequence_path: Vec::new(),
                        track_id: track.id,
                    }
                    .item(item.id)
                })
        }))
        .collect()
}

fn item_ids(project: &Project) -> HashSet<Uuid> {
    project
        .caption_tracks
        .iter()
        .flat_map(|track| &track.items)
        .map(|item| item.id)
        .chain(
            project
                .video_tracks
                .iter()
                .chain(
                    project
                        .folded_sequences
                        .iter()
                        .flat_map(|sequence| &sequence.video_tracks),
                )
                .flat_map(|track| &track.items)
                .map(|item| item.id),
        )
        .chain(
            project
                .audio_tracks
                .iter()
                .chain(
                    project
                        .folded_sequences
                        .iter()
                        .flat_map(|sequence| &sequence.audio_tracks),
                )
                .flat_map(|track| &track.items)
                .map(|item| item.id),
        )
        .collect()
}

fn track_ids(project: &Project) -> HashSet<Uuid> {
    project
        .caption_tracks
        .iter()
        .map(|track| track.id)
        .chain(
            project
                .video_tracks
                .iter()
                .chain(
                    project
                        .folded_sequences
                        .iter()
                        .flat_map(|sequence| &sequence.video_tracks),
                )
                .map(|track| track.id),
        )
        .chain(
            project
                .audio_tracks
                .iter()
                .chain(
                    project
                        .folded_sequences
                        .iter()
                        .flat_map(|sequence| &sequence.audio_tracks),
                )
                .map(|track| track.id),
        )
        .collect()
}

fn validate_targets(
    project: &Project,
    entries: &[ImportEntry],
    scope: &SequenceScopeId,
) -> Result<(), String> {
    for target in entries.iter().flat_map(|entry| &entry.targets) {
        if project.track(target).is_none() {
            return Err(format!("target track {} was not found", target.track_id()));
        }
        if project.track_scope(target).as_ref() != Some(scope) {
            return Err(format!(
                "target track {} is outside the import scope",
                target.track_id()
            ));
        }
    }
    Ok(())
}

fn import_start(
    project: &Project,
    scope: &ResolvedScope,
    entry: &ImportEntry,
    kind: ClipKind,
    projected: Time,
    source_has_kind: bool,
) -> Result<Option<Time>, String> {
    if !source_has_kind
        || (!entry.targets.is_empty() && !entry.targets.iter().any(|target| target.kind() == kind))
    {
        return Ok(None);
    }
    let target_paths = entry
        .targets
        .iter()
        .filter(|target| target.kind() == kind)
        .map(|target| target.sequence_path())
        .collect::<HashSet<_>>();
    if target_paths.len() > 1 {
        return Err(format!(
            "{kind:?} import targets must use one concrete sequence presentation"
        ));
    }
    let path = if let Some(path) = target_paths.into_iter().next() {
        path.to_vec()
    } else if let Some(path) = &scope.concrete_path
        && project.sequence_scope_for_path(kind, path).as_ref() == Some(&scope.logical)
    {
        path.clone()
    } else {
        project
            .sequence_path_for_scope(kind, &scope.logical)
            .ok_or_else(|| {
                format!(
                    "{kind:?} import scope has no unique concrete presentation; provide a concrete target track"
                )
            })?
    };
    project
        .timeline_time_to_sequence_path(kind, &path, projected)
        .map(|time| time.snapped(project.frame_step()))
        .map(Some)
        .ok_or_else(|| format!("{kind:?} import scope cannot map the projected anchor frame"))
}

fn with_scope_tracks<T>(
    project: &mut Project,
    scope: &SequenceScopeId,
    apply: impl FnOnce(&mut Project) -> Result<T, String>,
) -> Result<T, String> {
    let Some(sequence_id) = project
        .sequence_id_for_scope(scope)
        .ok_or_else(|| "scope does not resolve to a sequence definition".to_string())?
    else {
        return apply(project);
    };
    let (video_tracks, audio_tracks) = {
        let sequence = project
            .folded_sequence_mut(sequence_id)
            .expect("resolved sequence must exist");
        (
            std::mem::take(&mut sequence.video_tracks),
            std::mem::take(&mut sequence.audio_tracks),
        )
    };
    let root_video = std::mem::replace(&mut project.video_tracks, video_tracks);
    let root_audio = std::mem::replace(&mut project.audio_tracks, audio_tracks);
    let result = apply(project);
    let video_tracks = std::mem::replace(&mut project.video_tracks, root_video);
    let audio_tracks = std::mem::replace(&mut project.audio_tracks, root_audio);
    let sequence = project
        .folded_sequence_mut(sequence_id)
        .expect("resolved sequence must still exist");
    sequence.video_tracks = video_tracks;
    sequence.audio_tracks = audio_tracks;
    result
}

struct SourcePaths {
    inspect: PathBuf,
    stored: PathBuf,
    original: PathBuf,
    original_backing: Option<PathBuf>,
}

struct StagedDirectory {
    staging: PathBuf,
    final_path: PathBuf,
    promoted: bool,
}

impl StagedDirectory {
    fn promote(&mut self) -> Result<(), String> {
        fs::rename(&self.staging, &self.final_path).map_err(|error| {
            format!(
                "could not promote imported media {}: {error}",
                self.final_path.display()
            )
        })?;
        self.promoted = true;
        Ok(())
    }

    fn rollback(&mut self) {
        fs::rename(&self.final_path, &self.staging).unwrap_or_else(|error| {
            panic!(
                "could not roll back imported media {}: {error}",
                self.final_path.display()
            )
        });
        self.promoted = false;
    }
}

impl Drop for StagedDirectory {
    fn drop(&mut self) {
        if !self.promoted && self.staging.exists() {
            fs::remove_dir_all(&self.staging).unwrap_or_else(|error| {
                panic!(
                    "could not clean staged editing API import {}: {error}",
                    self.staging.display()
                )
            });
        }
    }
}

fn stage_sources(
    entries: &[ImportEntry],
    link: bool,
    copy_root: Option<&str>,
    project_path: &Path,
) -> Result<(Vec<SourcePaths>, Option<StagedDirectory>), String> {
    let sources = entries
        .iter()
        .map(|entry| {
            Path::new(&entry.source)
                .canonicalize()
                .map_err(|error| format!("could not resolve {}: {error}", entry.source))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if link {
        return Ok((
            sources
                .into_iter()
                .map(|source| SourcePaths {
                    inspect: source.clone(),
                    original: source.clone(),
                    stored: source,
                    original_backing: None,
                })
                .collect(),
            None,
        ));
    }
    let imported = shrimply_path_core::project_directory_for(project_path).join("media/imported");
    let guard = stage_directory(&imported)?;
    let final_path = &guard.final_path;
    let staging = &guard.staging;
    if let Some(root) = copy_root {
        let root = Path::new(root)
            .canonicalize()
            .map_err(|error| format!("could not resolve copy_root: {error}"))?;
        if final_path.starts_with(&root) {
            return Err(format!(
                "copy_root {} contains the project import destination",
                root.display()
            ));
        }
        for source in &sources {
            if !source.starts_with(&root) {
                return Err(format!(
                    "{} escapes copy_root {}",
                    source.display(),
                    root.display()
                ));
            }
        }
        copy_tree(&root, staging)?;
        let mapped = sources
            .into_iter()
            .map(|source| {
                let relative = source
                    .strip_prefix(&root)
                    .expect("source was checked under copy_root");
                SourcePaths {
                    inspect: staging.join(relative),
                    stored: final_path.join(relative),
                    original: source,
                    original_backing: None,
                }
            })
            .collect();
        return Ok((mapped, Some(guard)));
    }
    let mapped = sources
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            let name = sanitized_name(
                source
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("import"),
            );
            let name = if staging.join(&name).exists() {
                (index..)
                    .map(|index| format!("{index}-{name}"))
                    .find(|candidate| !staging.join(candidate).exists())
                    .expect("staging has an unused file name")
            } else {
                name
            };
            let inspect = staging.join(&name);
            Asset::new(&source)
                .snapshot()?
                .copy_verified(fs::File::create(&inspect).map_err(|error| error.to_string())?)?;
            Ok(SourcePaths {
                inspect,
                stored: final_path.join(name),
                original: source,
                original_backing: None,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((mapped, Some(guard)))
}

fn stage_directory(parent: &Path) -> Result<StagedDirectory, String> {
    fs::create_dir_all(parent)
        .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    let parent = parent
        .canonicalize()
        .map_err(|error| format!("could not resolve {}: {error}", parent.display()))?;
    let id = Uuid::new_v4();
    let final_path = parent.join(id.to_string());
    let staging = parent.join(format!(".{id}.staging"));
    if final_path.exists() {
        return Err("generated import directory already exists".into());
    }
    fs::create_dir(&staging)
        .map_err(|error| format!("could not create {}: {error}", staging.display()))?;
    Ok(StagedDirectory {
        staging,
        final_path,
        promoted: false,
    })
}

fn copy_tree(root: &Path, destination: &Path) -> Result<(), String> {
    for entry in
        fs::read_dir(root).map_err(|error| format!("could not read {}: {error}", root.display()))?
    {
        let entry = entry.map_err(|error| format!("could not read directory entry: {error}"))?;
        let source = entry.path();
        let metadata = fs::symlink_metadata(&source)
            .map_err(|error| format!("could not inspect {}: {error}", source.display()))?;
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "symlinks are not accepted in copy_root: {}",
                source.display()
            ));
        }
        let target = destination.join(entry.file_name());
        if metadata.is_dir() {
            fs::create_dir(&target)
                .map_err(|error| format!("could not create {}: {error}", target.display()))?;
            copy_tree(&source, &target)?;
        } else if metadata.is_file() {
            fs::copy(&source, &target)
                .map_err(|error| format!("could not copy {}: {error}", source.display()))?;
        } else {
            return Err(format!(
                "only regular files and directories are accepted in copy_root: {}",
                source.display()
            ));
        }
    }
    Ok(())
}

fn sanitized_name(name: &str) -> String {
    let sanitized = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if sanitized.is_empty() {
        "import".to_string()
    } else {
        sanitized
    }
}
