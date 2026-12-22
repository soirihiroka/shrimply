mod replace_source;
pub use replace_source::replace_synced_asset;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::edit::{
    MutationResult, ResolvedScope, active_resolved_scope, frame, resolve_scope_or,
    validate_media_bin_sources,
};
use crate::protocol::{
    ClipKind, CollisionBehavior, EditOperation, EditOperationResult, EditRequest,
    GenerateTtsRequest, ImportEntry, InitialClipProperties, InsertTtsRequest,
    SetClipPropertiesRequest,
};
use panko_core::Time;
use shrimply_asset::{Asset, AssetSnapshot, FileReference};
use shrimply_project_document::project::{
    AudioItem, AudioSource, ItemAddress, ItemKind, Project, ProjectChanges, ProjectItem,
    SequenceScopeId, TrackAddress as ModelTrackAddress, VideoItemContent,
};
use shrimply_timeline_edit::{TrackKind, edit as timeline_edit};
use uuid::Uuid;

use shrimply_media_import as native;
pub use shrimply_media_import::{inspect_project_ebi, remux_to_mp4};

pub struct PreparedEdit {
    pub project: Project,
    mutations: Vec<MutationResult>,
    operations: Vec<&'static str>,
    staged: Vec<StagedDirectory>,
    linked_sources: Vec<AssetSnapshot>,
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

    /// Merge a staged import with edits made since inspection started. Runtime
    /// bindings are omitted from the serialized changes.
    pub fn rebase_import(
        &mut self,
        project: &Project,
        changes: ProjectChanges,
    ) -> Result<(), String> {
        let mut candidate = changes.apply(project).map_err(|e| e.to_string())?;
        candidate
            .project_http_assets
            .clone_from(&project.project_http_assets);
        candidate.asset_source_revision = project.asset_source_revision;
        candidate
            .asset_import_sources
            .clone_from(&project.asset_import_sources);
        candidate
            .asset_import_sources
            .append(&mut self.project.asset_import_sources);
        self.project = candidate;
        Ok(())
    }

    pub fn promote(&mut self) -> Result<(), String> {
        for index in 0..self.staged.len() {
            if let Err(error) = self.staged[index].promote() {
                self.discard_promoted();
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn discard_promoted(&mut self) {
        for staged in self.staged.iter_mut().rev().filter(|s| s.promoted) {
            staged.rollback();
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
        self.linked_sources
            .iter()
            .try_for_each(AssetSnapshot::verify_current)
    }

    pub fn results(&self) -> Result<Vec<EditOperationResult>, String> {
        self.mutations
            .iter()
            .zip(&self.operations)
            .enumerate()
            .map(|(index, (mutation, operation))| {
                mutation.to_operation_result(&self.project, index, operation)
            })
            .collect()
    }
}

pub fn is_ebi(path: &Path) -> bool {
    native::file_kind(path) == Some(native::FileKind::Visual(native::VisualMediaKind::Ebi))
}

pub fn is_local_only_source(path: &Path) -> bool {
    matches!(
        native::file_kind(path),
        Some(native::FileKind::Visual(
            native::VisualMediaKind::Manim | native::VisualMediaKind::Blender
        ))
    )
}

pub fn validate_shared_source(path: &Path, project_path: &Path) -> Result<(), String> {
    validate_shared_source_as(path, path, project_path)
}

pub fn validate_shared_source_as(
    source: &Path,
    display: &Path,
    project_path: &Path,
) -> Result<(), String> {
    if is_local_only_source(source) && shrimply_path_core::is_remote_session_path(project_path) {
        return Err(format!(
            "Shared projects do not support Blender or Manim scenes. Render {} to a media file before importing it.",
            display.display()
        ));
    }
    Ok(())
}

fn canonicalize(path: &Path, label: &str) -> Result<PathBuf, String> {
    path.canonicalize().map_err(|e| format!("{label}: {e}"))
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
        return Err("edit request requires at least one operation".into());
    }
    let anchor = request.frame.unwrap_or(playhead_frame);
    let script_scope = resolve_scope_or(&project, request.scope.as_ref(), || {
        active_resolved_scope(active_scope)
    })?;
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
                project_path,
            ),
            EditOperation::AddMediaBinFiles(req) => import_bin_files(
                &mut prepared,
                &req.sources,
                project_path,
                default_visual_duration,
            )
            .map(|paths| MutationResult {
                details: Some(serde_json::json!({ "paths": paths })),
                ..Default::default()
            }),
            EditOperation::ReplaceClipSource(req) => {
                replace_source::apply(&mut prepared, req, default_visual_duration, project_path)
            }
            EditOperation::InsertProjectEbi(req) => {
                if req
                    .track
                    .as_ref()
                    .is_some_and(|t| t.kind() != ClipKind::Video)
                {
                    return Err("Ebi insertion requires a video track".into());
                }
                let entry = ImportEntry {
                    source: req.path.clone(),
                    targets: req.track.iter().cloned().collect(),
                    ..Default::default()
                };
                let info = inspect_bin_file(&prepared.project, &req.path, default_visual_duration)?;
                let scope = resolve_scope_or(&prepared.project, req.scope.as_ref(), || {
                    script_scope.clone()
                })?;
                insert_resolved_entries(
                    &mut prepared,
                    &[entry],
                    vec![ImportSource::Registered(Box::new(info))],
                    req.frame.unwrap_or(anchor),
                    &scope,
                    false,
                    req.collision,
                    default_visual_duration,
                )
            }
            EditOperation::ReplaceProjectEbi(req) => {
                replace_source::project_ebi(&mut prepared.project, req, default_visual_duration)
            }
            EditOperation::InsertTts(req) => apply_tts(
                &mut prepared.project,
                req,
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
            .push(result.map_err(|e| format!("operation {index} ({name}) failed: {e}"))?);
        prepared.operations.push(name);
    }
    prepared.project.index_assets()?;
    prepared
        .project
        .validate()
        .map_err(|e| format!("edited project is invalid: {e}"))?;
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
                return Err("duration_frames must be positive".into());
            }
            frame(project, frames)
        })
        .transpose()?
        .unwrap_or(default_duration)
        .snapped(project.frame_step());
    if duration <= Time::ZERO {
        return Err("TTS duration must span at least one project frame".into());
    }
    let scope = resolve_scope_or(project, request.scope.as_ref(), || script_scope.clone())?;
    insert_tts_item(
        project,
        request.track.as_ref(),
        &scope,
        request.frame.unwrap_or(script_anchor),
        duration,
        Time::ZERO,
        shrimply_tts::TtsSettings::default(),
        PathBuf::new(),
        request.collision,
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
        return Err("generated speech has no valid duration".into());
    }
    let scope = resolve_scope_or(project, request.scope.as_ref(), || {
        active_resolved_scope(active_scope)
    })?;
    insert_tts_item(
        project,
        request.track.as_ref(),
        &scope,
        request.frame.unwrap_or(playhead_frame),
        duration,
        duration,
        settings,
        path,
        request.collision,
    )
}

#[allow(clippy::too_many_arguments)]
fn insert_tts_item(
    project: &mut Project,
    track: Option<&crate::protocol::TrackAddress>,
    scope: &ResolvedScope,
    anchor_frame: u64,
    duration: Time,
    source_duration: Time,
    settings: shrimply_tts::TtsSettings,
    path: PathBuf,
    collision: CollisionBehavior,
) -> Result<MutationResult, String> {
    if let Some(target) = track {
        crate::edit::validate_target_track(project, target, ItemKind::Audio, "TTS insertion")?;
        if project.track_scope(target).as_ref() != Some(&scope.logical) {
            return Err("TTS target track is outside the requested scope".into());
        }
    }
    let projected = frame(project, anchor_frame)?;
    let path_for_time = scope.concrete_path_for(
        project,
        ItemKind::Audio,
        track.map(ModelTrackAddress::sequence_path),
        "TTS scope has no unique concrete presentation; provide an audio track",
    )?;
    let start = crate::edit::snap_to_sequence_path(
        project,
        ItemKind::Audio,
        &path_for_time,
        projected,
        "TTS scope cannot map the projected frame",
    )?;
    let end = start.saturating_add(duration).snapped(project.frame_step());
    if end <= start {
        return Err("TTS item must span at least one project frame".into());
    }
    let target_id = track.map(ModelTrackAddress::track_id);
    run_scoped_mutation(
        project,
        &scope.logical,
        collision == CollisionBehavior::Overwrite,
        |project, _| {
            let explicit = target_id
                .map(|id| {
                    project
                        .root_track_index(ClipKind::Audio, id)
                        .ok_or_else(|| "TTS target track was not found in its scope".to_string())
                })
                .transpose()?
                .into_iter()
                .collect();
            let mut overwritten = HashSet::new();
            let indices = select_tracks(
                project,
                ClipKind::Audio,
                explicit,
                1,
                &[(start, end)],
                collision,
                "overwrite TTS insertion requires an explicit audio track",
                Some("TTS insertion collides with an existing clip"),
                &mut overwritten,
            )?;
            let track = root_track(project, ClipKind::Audio, indices[0]);
            let item = AudioItem::builder(start, end)
                .source_duration(source_duration)
                .source(AudioSource::Tts(Box::new(settings)))
                .file(path)
                .build();
            let item_id = item.id;
            project
                .insert_item(&track, ProjectItem::Audio(Box::new(item)))
                .expect("validated audio track must accept a TTS item");
            Ok((vec![item_id], overwritten))
        },
    )
}

fn run_scoped_mutation(
    project: &mut Project,
    scope: &SequenceScopeId,
    snapshot: bool,
    apply: impl FnOnce(&mut Project, Option<&Project>) -> Result<(Vec<Uuid>, HashSet<Uuid>), String>,
) -> Result<MutationResult, String> {
    let original = snapshot.then(|| project.clone());
    let original_tracks = track_ids(project);
    let sequence_id = project
        .sequence_id_for_scope(scope)
        .ok_or("scope does not resolve to a sequence definition")?;
    let result = if let Some(sequence_id) = sequence_id {
        let (mut video, mut audio) = {
            let seq = project
                .folded_sequence_mut(sequence_id)
                .expect("resolved sequence must exist");
            (
                std::mem::take(&mut seq.video_tracks),
                std::mem::take(&mut seq.audio_tracks),
            )
        };
        std::mem::swap(&mut project.video_tracks, &mut video);
        std::mem::swap(&mut project.audio_tracks, &mut audio);
        let result = apply(project, original.as_ref());
        std::mem::swap(&mut project.video_tracks, &mut video);
        std::mem::swap(&mut project.audio_tracks, &mut audio);
        let seq = project
            .folded_sequence_mut(sequence_id)
            .expect("resolved sequence must still exist");
        (seq.video_tracks, seq.audio_tracks) = (video, audio);
        result
    } else {
        apply(project, original.as_ref())
    };
    let (changed_ids, overwritten) = result?;
    let deleted = match &original {
        Some(original) if !overwritten.is_empty() => {
            crate::query::presentations_affected_by_items(original, &overwritten)?
        }
        _ => Vec::new(),
    };
    let created: HashSet<_> = track_ids(project)
        .difference(&original_tracks)
        .copied()
        .collect();
    Ok(MutationResult::with_deleted(
        changed_ids,
        deleted,
        crate::query::addresses_for_tracks(project, &created),
    ))
}

enum ImportSource {
    File(SourcePaths),
    Registered(Box<native::MediaInfo>),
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
    let entries: Vec<_> = sources
        .iter()
        .map(|s| {
            Ok(ImportEntry {
                source: s
                    .as_ref()
                    .to_str()
                    .ok_or("source path must be UTF-8")?
                    .to_owned(),
                ..Default::default()
            })
        })
        .collect::<Result<_, String>>()?;
    let imported = prepare_import_sources(
        prepared,
        &entries,
        false,
        None,
        project_path,
        default_duration,
    )?;
    imported
        .into_iter()
        .map(|source| match source {
            ImportSource::Registered(info) => info
                .project_file
                .ok_or_else(|| "Ebi import has no project path".into()),
            ImportSource::File(source) => {
                let path = prepared.project.register_asset(Asset::new(source.stored))?;
                if !cfg!(target_os = "android") {
                    prepared
                        .project
                        .set_asset_import_source(&path, source.original, None);
                }
                Ok(path)
            }
        })
        .collect()
}

fn prepare_import_sources(
    prepared: &mut PreparedEdit,
    entries: &[ImportEntry],
    link: bool,
    copy_root: Option<&str>,
    project_path: &Path,
    default_duration: Time,
) -> Result<Vec<ImportSource>, String> {
    // Ebi inspection can defer on remote inputs. Resolve it before copying regular files.
    let mut regular = Vec::new();
    let mut imported = Vec::with_capacity(entries.len());
    for entry in entries {
        let info = match FileReference::parse(&entry.source) {
            FileReference::Project(path) => {
                if let Some(asset) = prepared.project.asset_files.get(path) {
                    validate_shared_source_as(asset.path(), Path::new(path), project_path)?;
                }
                inspect_bin_file(&prepared.project, path, default_duration)?
            }
            FileReference::Local(path) => {
                validate_shared_source(path, project_path)?;
                if link || !is_ebi(path) {
                    regular.push(path);
                    imported.push(None);
                    continue;
                }
                import_ebi(prepared, path, copy_root, project_path, default_duration)?
            }
        };
        imported.push(Some(Box::new(info)));
    }
    let mut staged = if regular.is_empty() {
        Vec::new()
    } else {
        let (sources, stage) = stage_sources(&regular, link, copy_root, project_path)?;
        prepared.staged.extend(stage);
        sources
    }
    .into_iter();
    Ok(imported
        .into_iter()
        .map(|info| match info {
            Some(info) => ImportSource::Registered(info),
            None => ImportSource::File(staged.next().expect("file was staged")),
        })
        .collect())
}

fn inspect_staged_file(
    project: &mut Project,
    linked_sources: &mut Vec<AssetSnapshot>,
    mut source: SourcePaths,
    link: bool,
    register_asset: bool,
    default_duration: Time,
) -> Result<native::MediaInfo, String> {
    prepare_import_source(&mut source, link)?;
    let linked = source.inspect == source.stored;
    let mut info = native::inspect(source.inspect, project.canvas_size, default_duration)?;
    if linked {
        linked_sources.push(info.snapshot.clone());
    }
    let backing = Asset::new(source.stored);
    info.source = if register_asset && info.caption_cues.is_empty() {
        let path = project.register_asset(backing.clone())?;
        project.set_asset_import_source(
            &path,
            source.original,
            source.original_backing.map(Asset::new),
        );
        backing.with_project_path(path)
    } else {
        backing
    };
    Ok(info)
}

/// Resource state used by an inspection. Editing unrelated timeline clips
/// does not invalidate the result.
pub struct BinFileStamp {
    path: String,
    canvas_size: shrimply_project_document::project::CanvasSize,
    frame_rate: panko_core::Fraction,
    sources: shrimply_project_document::project::ProjectSources,
}

impl BinFileStamp {
    pub fn new(project: &Project, path: String) -> Self {
        Self {
            path,
            canvas_size: project.canvas_size,
            frame_rate: project.fps,
            sources: project.project_sources(),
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
        {
            return Err("Project media changed during inspection. Try again.".into());
        }
        Ok(())
    }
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
    let start = frame(project, start.as_frame(project.fps))?;
    let targets: Vec<_> = target.into_iter().collect();
    apply_vtt(project, &info.caption_cues, &targets, start, collision).map(|(_, imported)| imported)
}

pub fn inspect_bin_file(
    project: &Project,
    path: &str,
    default_duration: Time,
) -> Result<native::MediaInfo, String> {
    if let Some(asset) = Asset::from_project(&project.asset_files, path) {
        native::inspect_asset(asset, project.canvas_size, default_duration)
    } else if project.text_files.get(path).is_some() {
        native::inspect_project_ebi(project, path, default_duration)
    } else {
        Err(format!("unknown project file {path:?}"))
    }
}

pub fn prepare_ebi_assets(
    project: &Project,
    sources: &[PathBuf],
    project_path: &Path,
    default_duration: Time,
) -> Result<(PreparedEdit, ProjectChanges, Vec<native::MediaInfo>), String> {
    let mut prepared = PreparedEdit::new(project.clone());
    prepared.project.asset_import_sources.clear();
    let files = sources
        .iter()
        .map(|source| import_ebi(&mut prepared, source, None, project_path, default_duration))
        .collect::<Result<_, _>>()?;
    let changes = ProjectChanges::between(project, &prepared.project).map_err(|e| e.to_string())?;
    Ok((prepared, changes, files))
}

fn import_ebi(
    prepared: &mut PreparedEdit,
    source: &Path,
    copy_root: Option<&str>,
    project_path: &Path,
    default_duration: Time,
) -> Result<native::MediaInfo, String> {
    let source = canonicalize(source, &source.display().to_string())?;
    let root = copy_root
        .map(|r| canonicalize(Path::new(r), "could not resolve Ebi import root"))
        .transpose()?
        .unwrap_or_else(|| {
            source
                .parent()
                .expect("canonical source has a parent")
                .to_owned()
        });
    let project = &mut prepared.project;
    let (mut info, dependencies) =
        native::inspect_ebi_bundle(&source, &root, project, default_duration)?;
    let prefix = crate::ebi_files::prefix(project, &source, &dependencies)?;
    let mut stage = None;
    for dependency in dependencies {
        let path = format!("{prefix}/{dependency}");
        shrimply_project_document::project::validate_text_path(&path)?;
        let input = root.join(&dependency);
        let resolved = canonicalize(&input, &input.display().to_string())?;
        if !resolved.starts_with(&root) || !resolved.is_file() {
            return Err(format!(
                "Ebi dependency {dependency:?} is outside the import root or is not a regular file"
            ));
        }
        if is_ebi(&input) {
            let text =
                fs::read_to_string(&resolved).map_err(|e| format!("{}: {e}", input.display()))?;
            project.text_files.write(path, text.into(), None)?;
        } else {
            let stage = match &mut stage {
                Some(stage) => stage,
                None => stage.insert(stage_imported(project_path)?),
            };
            let output = stage.staging.join(&dependency);
            fs::create_dir_all(output.parent().expect("dependency output has a parent"))
                .and_then(|()| fs::copy(&resolved, &output).map(|_| ()))
                .map_err(|e| format!("could not store Ebi dependency {dependency:?}: {e}"))?;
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
    project_path: &Path,
) -> Result<MutationResult, String> {
    if request.files.is_empty() {
        return Err("insert_files requires at least one source file".into());
    }
    if request.link && request.copy_root.is_some() {
        return Err("link mode forbids copy_root".into());
    }
    let scope = resolve_scope_or(&prepared.project, request.scope.as_ref(), || {
        script_scope.clone()
    })?;
    let sources = prepare_import_sources(
        prepared,
        &request.files,
        request.link,
        request.copy_root.as_deref(),
        project_path,
        default_visual_duration,
    )?;
    insert_resolved_entries(
        prepared,
        &request.files,
        sources,
        request.frame.unwrap_or(script_anchor),
        &scope,
        request.link,
        request.collision,
        default_visual_duration,
    )
}

#[allow(clippy::too_many_arguments)]
fn insert_resolved_entries(
    prepared: &mut PreparedEdit,
    entries: &[ImportEntry],
    sources: Vec<ImportSource>,
    anchor: u64,
    scope: &ResolvedScope,
    link: bool,
    collision: CollisionBehavior,
    default_visual_duration: Time,
) -> Result<MutationResult, String> {
    for target in entries.iter().flat_map(|e| &e.targets) {
        if prepared.project.track(target).is_none() {
            return Err(format!("target track {} was not found", target.track_id()));
        }
        if prepared.project.track_scope(target).as_ref() != Some(&scope.logical) {
            return Err(format!(
                "target track {} is outside the import scope",
                target.track_id()
            ));
        }
    }
    let PreparedEdit {
        project,
        linked_sources,
        ..
    } = prepared;
    run_scoped_mutation(
        project,
        &scope.logical,
        !scope.logical.is_root() || collision == CollisionBehavior::Overwrite,
        |project, original| {
            let mut changed = Vec::new();
            let mut overwritten = HashSet::new();
            for (entry, source) in entries.iter().zip(sources) {
                let target_frame = crate::edit::frame_with_offset(anchor, entry.offset_frames)
                    .map_err(|e| format!("import {e}"))?;
                let projected = frame(project, target_frame)?;
                let before = item_ids(project);
                let info = match source {
                    ImportSource::File(source) => inspect_staged_file(
                        project,
                        linked_sources,
                        source,
                        link,
                        true,
                        default_visual_duration,
                    )?,
                    ImportSource::Registered(info) => *info,
                };
                if native::file_kind(info.source.path()) == Some(native::FileKind::Vtt) {
                    if !scope.logical.is_root() {
                        return Err("VTT imports are only supported in the root scope".into());
                    }
                    let (deleted, _) = apply_vtt(
                        project,
                        &info.caption_cues,
                        &entry.targets,
                        projected,
                        collision,
                    )?;
                    overwritten.extend(deleted);
                } else {
                    overwritten.extend(apply_media(
                        project, original, scope, &info, entry, projected, collision,
                    )?);
                }
                let new_ids: HashSet<_> = item_ids(project).difference(&before).copied().collect();
                apply_initial_properties(project, &new_ids, &entry.properties)?;
                changed.extend(new_ids);
            }
            Ok((changed, overwritten))
        },
    )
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
    original: Option<&Project>,
    scope: &ResolvedScope,
    info: &native::MediaInfo,
    entry: &ImportEntry,
    projected: Time,
    collision: CollisionBehavior,
) -> Result<HashSet<Uuid>, String> {
    if entry
        .targets
        .iter()
        .any(|t| matches!(t.kind(), ClipKind::Comment | ClipKind::Caption))
    {
        return Err("only VTT files can target caption tracks".into());
    }
    if entry.targets.is_empty() && collision == CollisionBehavior::Overwrite {
        return Err("overwrite imports require explicit target tracks".into());
    }
    let mut overwritten = HashSet::new();
    for (kind, tk, streams) in [
        (ClipKind::Video, TrackKind::Video, info.video_streams),
        (ClipKind::Audio, TrackKind::Audio, info.audio_streams),
    ] {
        let explicit = target_indices(project, &entry.targets, kind)?;
        if (entry.targets.is_empty() && streams == 0)
            || (!entry.targets.is_empty() && explicit.is_empty())
        {
            continue;
        }
        let start = import_start(original.unwrap_or(project), scope, entry, kind, projected)?;
        let end = start.saturating_add(info.duration.max(Time::from_nanos(1)));
        let indices = select_tracks(
            project,
            kind,
            explicit,
            streams,
            &[(start, end)],
            collision,
            "overwrite imports require explicit target tracks",
            None,
            &mut overwritten,
        )?;
        native::apply_media_to_tracks(project, info, tk, &indices, start)?;
    }
    Ok(overwritten)
}

fn apply_vtt(
    project: &mut Project,
    cues: &[native::VttCue],
    targets: &[ModelTrackAddress],
    start: Time,
    collision: CollisionBehavior,
) -> Result<(HashSet<Uuid>, native::ImportResult), String> {
    if targets.iter().any(|t| t.kind() != ClipKind::Caption) {
        return Err("VTT files can target only caption tracks".into());
    }
    let ranges: Vec<_> = native::vtt_ranges(cues)
        .into_iter()
        .map(|(s, e)| (start.saturating_add(s), start.saturating_add(e)))
        .collect();
    let explicit = target_indices(project, targets, ClipKind::Caption)?;
    let mut overwritten = HashSet::new();
    let indices = select_tracks(
        project,
        ClipKind::Caption,
        explicit,
        1,
        &ranges,
        collision,
        "overwrite imports require explicit target tracks",
        None,
        &mut overwritten,
    )?;
    let imported = native::apply_vtt_cues_to_tracks(project, cues, &indices, start)?;
    Ok((overwritten, imported))
}

fn ranges_collide(
    project: &Project,
    track: &ModelTrackAddress,
    ranges: &[(Time, Time)],
) -> Result<bool, String> {
    for &(s, e) in ranges {
        if timeline_edit::track_collides(project, track, s, e)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[allow(clippy::too_many_arguments)]
fn select_tracks(
    project: &mut Project,
    kind: ClipKind,
    explicit: Vec<usize>,
    count: usize,
    ranges: &[(Time, Time)],
    collision: CollisionBehavior,
    overwrite_err: &str,
    reject_err: Option<&str>,
    overwritten: &mut HashSet<Uuid>,
) -> Result<Vec<usize>, String> {
    if explicit.is_empty() {
        return match collision {
            CollisionBehavior::Overwrite => Err(overwrite_err.into()),
            CollisionBehavior::Reject | CollisionBehavior::NewTrack => tracks_with_room_for_ranges(
                project,
                kind,
                count,
                ranges,
                collision == CollisionBehavior::NewTrack,
            ),
        };
    }
    let mut collides = false;
    for &index in &explicit {
        let track = root_track(project, kind, index);
        collides |= ranges_collide(project, &track, ranges)?;
    }
    match collision {
        CollisionBehavior::NewTrack if collides => {
            tracks_with_room_for_ranges(project, kind, explicit.len(), ranges, true)
        }
        CollisionBehavior::Reject if collides && reject_err.is_some() => {
            Err(reject_err.unwrap().into())
        }
        CollisionBehavior::Overwrite => {
            for &index in &explicit {
                let track = root_track(project, kind, index);
                for &(s, e) in ranges {
                    overwritten.extend(
                        timeline_edit::collision_addresses(project, &track, s, e)?
                            .iter()
                            .map(ItemAddress::item_id),
                    );
                    timeline_edit::overwrite_interval(project, &track, s, e)?;
                }
            }
            Ok(explicit)
        }
        CollisionBehavior::Reject | CollisionBehavior::NewTrack => Ok(explicit),
    }
}

fn target_indices(
    project: &Project,
    targets: &[ModelTrackAddress],
    kind: ClipKind,
) -> Result<Vec<usize>, String> {
    targets
        .iter()
        .filter(|t| t.kind() == kind)
        .map(|t| {
            project
                .root_track_index(kind, t.track_id())
                .ok_or_else(|| format!("target track {} was not found", t.track_id()))
        })
        .collect()
}

fn tracks_with_room_for_ranges(
    project: &mut Project,
    kind: ClipKind,
    count: usize,
    ranges: &[(Time, Time)],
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
        let track = root_track(project, kind, index);
        if !ranges_collide(project, &track, ranges)? {
            tracks.push(index);
            if tracks.len() == count {
                return Ok(tracks);
            }
        }
    }
    if !create {
        return Err(format!(
            "no {kind:?} track has room for this insertion; choose a target, create a track, or use collision=new_track"
        ));
    }
    let add = count - tracks.len();
    macro_rules! extend {
        ($vec:expr) => {{
            let start = $vec.len();
            $vec.resize_with(start + add, Default::default);
            start..start + add
        }};
    }
    tracks.extend(match kind {
        ClipKind::Comment => extend!(project.comment_tracks),
        ClipKind::Caption => extend!(project.caption_tracks),
        ClipKind::Video => extend!(project.video_tracks),
        ClipKind::Audio => extend!(project.audio_tracks),
    });
    Ok(tracks)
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

fn apply_initial_properties(
    project: &mut Project,
    item_ids: &HashSet<Uuid>,
    properties: &InitialClipProperties,
) -> Result<(), String> {
    let addresses: Vec<_> = crate::query::scope_track_addresses(project, &[])
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.kind() != ClipKind::Comment)
        .flat_map(|addr| {
            project
                .track(&addr)
                .into_iter()
                .flat_map(|t| t.items())
                .filter(|i| item_ids.contains(&i.id()))
                .map(move |i| addr.clone().item(i.id()))
                .collect::<Vec<_>>()
        })
        .collect();
    let any = |pred: fn(ItemKind) -> bool| addresses.iter().any(|a| pred(a.kind()));
    if properties.text.is_some() && !any(|k| k == ItemKind::Caption) {
        return Err("initial text requires an imported caption clip".into());
    }
    if (properties.enabled.is_some() || properties.gain_db.is_some())
        && !any(|k| k == ItemKind::Audio)
    {
        return Err("initial audio properties require an imported audio clip".into());
    }
    if (properties.playback_speed.is_some() || properties.repeat_strategy.is_some())
        && !any(|k| k != ItemKind::Caption)
    {
        return Err("initial playback properties require visual or audio clips".into());
    }
    for address in addresses {
        let kind = address.kind();
        let request = SetClipPropertiesRequest {
            address,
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
        if request.has_any() {
            crate::edit::set_properties(project, &request)?;
        }
    }
    Ok(())
}

fn item_ids(project: &Project) -> HashSet<Uuid> {
    project
        .caption_tracks
        .iter()
        .flat_map(|t| &t.items)
        .map(|i| i.id)
        .chain(project.video_items().map(|i| i.id))
        .chain(project.audio_items().map(|i| i.id))
        .collect()
}

fn track_ids(project: &Project) -> HashSet<Uuid> {
    crate::query::all_track_addresses(project)
        .into_iter()
        .map(|a| a.track_id())
        .collect()
}

fn import_start(
    project: &Project,
    scope: &ResolvedScope,
    entry: &ImportEntry,
    kind: ClipKind,
    projected: Time,
) -> Result<Time, String> {
    let target_paths: HashSet<_> = entry
        .targets
        .iter()
        .filter(|t| t.kind() == kind)
        .map(ModelTrackAddress::sequence_path)
        .collect();
    if target_paths.len() > 1 {
        return Err(format!(
            "{kind:?} import targets must use one concrete sequence presentation"
        ));
    }
    let path = scope.concrete_path_for(
        project,
        kind,
        target_paths.into_iter().next(),
        &format!(
            "{kind:?} import scope has no unique concrete presentation; provide a concrete target track"
        ),
    )?;
    crate::edit::snap_to_sequence_path(
        project,
        kind,
        &path,
        projected,
        &format!("{kind:?} import scope cannot map the projected anchor frame"),
    )
}

struct SourcePaths {
    inspect: PathBuf,
    stored: PathBuf,
    original: PathBuf,
    original_backing: Option<PathBuf>,
}

impl SourcePaths {
    fn linked(source: PathBuf) -> Self {
        Self {
            inspect: source.clone(),
            original: source.clone(),
            stored: source,
            original_backing: None,
        }
    }
}

struct StagedDirectory {
    staging: PathBuf,
    final_path: PathBuf,
    promoted: bool,
}

impl StagedDirectory {
    fn promote(&mut self) -> Result<(), String> {
        fs::rename(&self.staging, &self.final_path).map_err(|e| {
            format!(
                "could not promote imported media {}: {e}",
                self.final_path.display()
            )
        })?;
        self.promoted = true;
        Ok(())
    }

    fn rollback(&mut self) {
        fs::rename(&self.final_path, &self.staging).unwrap_or_else(|e| {
            panic!(
                "could not roll back imported media {}: {e}",
                self.final_path.display()
            )
        });
        self.promoted = false;
    }
}

impl Drop for StagedDirectory {
    fn drop(&mut self) {
        if !self.promoted && self.staging.exists() {
            fs::remove_dir_all(&self.staging).unwrap_or_else(|e| {
                panic!(
                    "could not clean staged editing API import {}: {e}",
                    self.staging.display()
                )
            });
        }
    }
}

fn stage_sources(
    paths: &[&Path],
    link: bool,
    copy_root: Option<&str>,
    project_path: &Path,
) -> Result<(Vec<SourcePaths>, Option<StagedDirectory>), String> {
    let sources: Vec<_> = paths
        .iter()
        .map(|path| canonicalize(path, &format!("could not resolve {}", path.display())))
        .collect::<Result<_, _>>()?;
    if link {
        return Ok((sources.into_iter().map(SourcePaths::linked).collect(), None));
    }
    if let Some(root) = copy_root {
        let guard = stage_imported(project_path)?;
        let (final_path, staging) = (&guard.final_path, &guard.staging);
        let root = canonicalize(Path::new(root), "could not resolve copy_root")?;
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
                let rel = source
                    .strip_prefix(&root)
                    .expect("source was checked under copy_root");
                SourcePaths {
                    inspect: staging.join(rel),
                    stored: final_path.join(rel),
                    original: source,
                    original_backing: None,
                }
            })
            .collect();
        return Ok((mapped, Some(guard)));
    }
    let mut guard: Option<StagedDirectory> = None;
    let mapped = sources
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            // Blender and Manim execute directly against local paths and external
            // sibling imports/assets, so keep them linked in place instead of copying.
            if is_local_only_source(&source) {
                return Ok(SourcePaths::linked(source));
            }
            let dir = match &mut guard {
                Some(dir) => dir,
                None => guard.insert(stage_imported(project_path)?),
            };
            let (final_path, staging) = (&dir.final_path, &dir.staging);
            let base = crate::ebi_files::sanitized_name(
                source
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("import"),
            );
            let name = if staging.join(&base).exists() {
                (index..)
                    .map(|i| format!("{i}-{base}"))
                    .find(|c| !staging.join(c).exists())
                    .expect("staging has an unused file name")
            } else {
                base
            };
            let inspect = staging.join(&name);
            Asset::new(&source)
                .snapshot()?
                .copy_verified(fs::File::create(&inspect).map_err(crate::text)?)?;
            Ok(SourcePaths {
                inspect,
                stored: final_path.join(name),
                original: source,
                original_backing: None,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((mapped, guard))
}

fn stage_imported(project_path: &Path) -> Result<StagedDirectory, String> {
    let parent = shrimply_path_core::project_directory_for(project_path).join("media/imported");
    fs::create_dir_all(&parent)
        .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    let parent = canonicalize(&parent, &format!("could not resolve {}", parent.display()))?;
    let id = Uuid::new_v4();
    let final_path = parent.join(id.to_string());
    let staging = parent.join(format!(".{id}.staging"));
    if final_path.exists() {
        return Err("generated import directory already exists".into());
    }
    fs::create_dir(&staging).map_err(|e| format!("could not create {}: {e}", staging.display()))?;
    Ok(StagedDirectory {
        staging,
        final_path,
        promoted: false,
    })
}

fn copy_tree(root: &Path, destination: &Path) -> Result<(), String> {
    for entry in
        fs::read_dir(root).map_err(|e| format!("could not read {}: {e}", root.display()))?
    {
        let entry = entry.map_err(|e| format!("could not read directory entry: {e}"))?;
        let source = entry.path();
        let metadata = fs::symlink_metadata(&source)
            .map_err(|e| format!("could not inspect {}: {e}", source.display()))?;
        let target = destination.join(entry.file_name());
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "symlinks are not accepted in copy_root: {}",
                source.display()
            ));
        } else if metadata.is_dir() {
            fs::create_dir(&target)
                .map_err(|e| format!("could not create {}: {e}", target.display()))?;
            copy_tree(&source, &target)?;
        } else if metadata.is_file() {
            fs::copy(&source, &target)
                .map_err(|e| format!("could not copy {}: {e}", source.display()))?;
        } else {
            return Err(format!(
                "only regular files and directories are accepted in copy_root: {}",
                source.display()
            ));
        }
    }
    Ok(())
}
