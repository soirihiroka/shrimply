use std::collections::HashSet;

use panko_core::{Fraction, Time, fraction_new, time_from_frame};
use shrimply_asset::FileReference;
use shrimply_project_document::project::{
    AudioTransition, CaptionItem, CommentItem, ItemAddress, ItemKind, ItemMut, ItemRef, Project,
    ProjectItem, SequenceScopeId, Time as ProjectTime, TrackAddress as ModelTrackAddress, TrackRef,
    Transform, TransitionSide, VideoItem, VideoItemContent, VisualModifier, VisualTransition,
    VisualTransitionKind, caption_languages,
};
use shrimply_property_model::timeline_value::{TimelineBase, TimelineValue};
use shrimply_timeline_edit::edit;
use shrimply_visual_modifiers::{
    ModifierEffect, ModifierModel, RasterModifierEffect, VisualKind,
    crop::{CropEdges as ModelCropEdges, CropModifier},
};
use uuid::Uuid;

use crate::protocol::{
    AddClipModifierRequest, ClipAddress, ClipKind, ClipSummary, ClipTransitionInput,
    CollisionBehavior, CropEdges, CropMode, DuplicateClipRequest, EditOperation, ExactFraction,
    InsertCaptionsRequest, InsertTextRequest, RemoveClipModifierRequest, ReorderTrackRequest,
    ReplaceClipSourceRequest, ScopeRef, SetClipPropertiesRequest, SetClipTransitionsRequest,
    SetVideoTransformRequest, SplitClipRequest, TrackAddress, VideoFitMode,
};

#[derive(Default)]
pub struct MutationResult {
    pub details: Option<serde_json::Value>,
    pub changed_item_ids: Vec<Uuid>,
    pub deleted_addresses: Vec<ClipAddress>,
    pub deleted_presentations: Vec<ClipSummary>,
    pub changed_tracks: Vec<TrackAddress>,
}

impl MutationResult {
    pub(crate) fn with_deleted(
        changed_item_ids: Vec<Uuid>,
        deleted_presentations: Vec<ClipSummary>,
        changed_tracks: Vec<TrackAddress>,
    ) -> Self {
        Self {
            details: None,
            changed_item_ids,
            deleted_addresses: deleted_presentations
                .iter()
                .map(|c| c.address.clone())
                .collect(),
            deleted_presentations,
            changed_tracks,
        }
    }

    pub fn to_operation_result(
        &self,
        project: &Project,
        index: usize,
        operation: &str,
    ) -> Result<crate::protocol::EditOperationResult, String> {
        let mut presentations = crate::query::presentations_affected_by_items(
            project,
            &self.changed_item_ids.iter().copied().collect(),
        )?;
        let mut changed_addresses: Vec<_> =
            presentations.iter().map(|c| c.address.clone()).collect();
        changed_addresses.sort_by_key(crate::query::clip_sort_key);
        changed_addresses.dedup();
        presentations.extend(self.deleted_presentations.clone());
        Ok(crate::protocol::EditOperationResult {
            details: self.details.clone(),
            index,
            operation: operation.to_owned(),
            changed_addresses,
            deleted_addresses: self.deleted_addresses.clone(),
            changed_tracks: self.changed_tracks.clone(),
            presentations,
        })
    }
}

pub(crate) fn snap_to_sequence_path(
    project: &Project,
    kind: ItemKind,
    path: &[Uuid],
    projected: Time,
    err: &str,
) -> Result<Time, String> {
    project
        .timeline_time_to_sequence_path(kind, path, projected)
        .map(|t| t.snapped(project.frame_step()))
        .ok_or_else(|| err.to_string())
}

fn validate_source(project: &Project, source: &str) -> Result<(), String> {
    match FileReference::parse(source) {
        FileReference::Local(path) if path.is_file() => Ok(()),
        FileReference::Project(path)
            if project.asset_files.contains_key(path) || project.text_files.get(path).is_some() =>
        {
            Ok(())
        }
        _ => Err(format!("source file does not exist: {source}")),
    }
}

pub(crate) fn source_replacement_target(
    project: &Project,
    request: &ReplaceClipSourceRequest,
) -> Result<ItemAddress, String> {
    if request.address.kind() != ClipKind::Video {
        return Err("replace_clip_source requires a video clip address".into());
    }
    if project.video_item(&request.address).is_none() {
        return Err("replacement target video clip was not found".into());
    }
    if request.link && request.copy_root.is_some() {
        return Err("link mode forbids copy_root".into());
    }
    validate_source(project, &request.source)?;
    Ok(request.address.clone())
}

pub(crate) fn validate_media_bin_sources(
    sources: &[impl AsRef<std::path::Path>],
) -> Result<(), String> {
    if sources.is_empty() {
        return Err("Provide at least one source file".into());
    }
    for source in sources {
        let source = source.as_ref();
        if !source.is_file() {
            return Err(format!("Choose a regular file: {}", source.display()));
        }
    }
    Ok(())
}

/// Validate deferred/import operations for dry-run preview. Returns `Ok(true)` if deferred.
pub(crate) fn validate_deferred(
    project: &Project,
    operation: &EditOperation,
) -> Result<bool, String> {
    match operation {
        EditOperation::InsertFiles(req) => {
            if let Some(s) = &req.scope {
                resolve_scope(project, s)?;
            }
            if req.files.is_empty() {
                return Err("insert_files requires at least one source file".into());
            }
            if req.link && req.copy_root.is_some() {
                return Err("link mode forbids copy_root".into());
            }
            for file in &req.files {
                validate_source(project, &file.source)?;
                for track in &file.targets {
                    if project.track(track).is_none() {
                        return Err("import target track was not found".into());
                    }
                }
            }
        }
        EditOperation::AddMediaBinFiles(req) => validate_media_bin_sources(&req.sources)?,
        EditOperation::ReplaceClipSource(req) => {
            source_replacement_target(project, req)?;
        }
        EditOperation::InsertTts(req) => {
            if let Some(s) = &req.scope {
                resolve_scope(project, s)?;
            }
        }
        EditOperation::InsertProjectEbi(req) => {
            if let Some(s) = &req.scope {
                resolve_scope(project, s)?;
            }
            if req.track.as_ref().is_some_and(|t| {
                !matches!(t.kind(), ClipKind::Video | ClipKind::Audio) || project.track(t).is_none()
            }) {
                return Err(
                    "Ebi insertion requires an existing audio or video target track".into(),
                );
            }
            crate::text_files::require_exists(project, &req.path)?;
        }
        EditOperation::ReplaceProjectEbi(req) => {
            if project.video_item(&req.address).is_none() {
                return Err("Ebi replacement target video clip was not found".into());
            }
            crate::text_files::require_exists(project, &req.path)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

#[derive(Clone)]
pub(crate) struct ResolvedScope {
    pub(crate) logical: SequenceScopeId,
    pub(crate) concrete_path: Option<Vec<Uuid>>,
}

impl ResolvedScope {
    pub(crate) fn concrete_path_for(
        &self,
        project: &Project,
        kind: ItemKind,
        explicit: Option<&[Uuid]>,
        err: &str,
    ) -> Result<Vec<Uuid>, String> {
        if let Some(path) = explicit {
            return Ok(path.to_vec());
        }
        if let Some(path) = &self.concrete_path
            && project.sequence_scope_for_path(kind, path).as_ref() == Some(&self.logical)
        {
            return Ok(path.clone());
        }
        project
            .sequence_path_for_scope(kind, &self.logical)
            .ok_or_else(|| err.to_string())
    }
}

pub(crate) fn active_resolved_scope(active: SequenceScopeId) -> ResolvedScope {
    ResolvedScope {
        concrete_path: active.is_root().then(Vec::new),
        logical: active,
    }
}

pub(crate) fn resolve_scope_or(
    project: &Project,
    requested: Option<&ScopeRef>,
    fallback: impl FnOnce() -> ResolvedScope,
) -> Result<ResolvedScope, String> {
    Ok(requested
        .map(|scope| resolve_scope(project, scope))
        .transpose()?
        .unwrap_or_else(fallback))
}

pub(crate) fn resolve_scope(project: &Project, scope: &ScopeRef) -> Result<ResolvedScope, String> {
    let path = &scope.sequence_path;
    if path.is_empty() {
        return Ok(ResolvedScope {
            logical: SequenceScopeId::root(),
            concrete_path: Some(Vec::new()),
        });
    }
    let logical = match (
        project.sequence_scope_for_path(ItemKind::Video, path),
        project.sequence_scope_for_path(ItemKind::Audio, path),
    ) {
        (Some(v), Some(a)) if v != a => {
            return Err("scope path ambiguously names different video and audio sequences".into());
        }
        (Some(s), _) | (_, Some(s)) => s,
        (None, None) => {
            return Err("scope does not resolve to a folded-sequence presentation".into());
        }
    };
    Ok(ResolvedScope {
        logical,
        concrete_path: Some(path.clone()),
    })
}

pub fn apply_non_import(
    project: &mut Project,
    operation: &EditOperation,
    anchor: u64,
    scope: &SequenceScopeId,
) -> Result<MutationResult, String> {
    let requested_scope = match operation {
        EditOperation::InsertText(req) => req.scope.as_ref(),
        EditOperation::CreateTrack(req) => req.scope.as_ref(),
        _ => None,
    };
    let resolved = resolve_scope_or(project, requested_scope, || {
        active_resolved_scope(scope.clone())
    })?;
    match operation {
        EditOperation::SetProjectSettings(req) => crate::extra::settings(project, req),
        EditOperation::SetInspector(req) => crate::inspector::set(project, req),
        EditOperation::SplitClip(req) => split_clip(project, req),
        EditOperation::DuplicateClip(req) => duplicate_clip(project, req),
        EditOperation::ReorderTrack(req) => reorder_track(project, req),
        EditOperation::ReplaceText(req) => crate::text::apply(project, req),
        EditOperation::InsertFiles(_)
        | EditOperation::AddMediaBinFiles(_)
        | EditOperation::ReplaceClipSource(_)
        | EditOperation::InsertProjectEbi(_)
        | EditOperation::ReplaceProjectEbi(_)
        | EditOperation::InsertTts(_) => {
            let name: &str = operation.into();
            Err(format!("{name} must be handled by the native importer"))
        }
        EditOperation::WriteProjectFile(_)
        | EditOperation::MoveProjectFile(_)
        | EditOperation::RemoveProjectFile(_) => crate::text_files::edit(project, operation),
        EditOperation::InsertText(req) => {
            insert_text(project, req, req.frame.unwrap_or(anchor), &resolved)
        }
        EditOperation::InsertCaptions(req) => insert_captions(project, req),
        EditOperation::CreateTrack(req) => {
            let id = edit::create_track(
                project,
                &resolved.logical,
                req.kind,
                req.enabled.unwrap_or(true),
            )?;
            Ok(MutationResult {
                changed_tracks: crate::query::addresses_for_tracks(project, &HashSet::from([id])),
                ..Default::default()
            })
        }
        EditOperation::MoveClip(req) => {
            let address = &req.address;
            let destination = req.destination.clone().unwrap_or_else(|| address.track());
            let local = resolve_local_frame(
                project,
                address.kind(),
                destination.sequence_path(),
                req.start_frame,
                req.offset_frames,
                anchor,
                "move start",
                "destination scope does not resolve in the project",
            )?;
            let (s, e) = project.item(address).ok_or("clip was not found")?.times();
            let deleted = overwritten_presentations(
                project,
                &destination,
                local,
                local.saturating_add(e.saturating_sub(s)),
                Some(address.item_id()),
                req.collision,
            )?;
            let result =
                edit::move_item(project, address, Some(&destination), local, req.collision)?;
            Ok(changed_after_optional_track(
                project,
                &result,
                Some(&destination),
                deleted,
            ))
        }
        EditOperation::TrimClip(req) => {
            let address = &req.address;
            let resolve_trim = |abs: Option<u64>, off: Option<i64>, name| {
                if abs.is_none() && off.is_none() {
                    return Ok(None);
                }
                resolve_local_frame(
                    project,
                    address.kind(),
                    address.sequence_path(),
                    abs,
                    off,
                    anchor,
                    name,
                    "clip scope does not resolve in the project",
                )
                .map(Some)
            };
            let start = resolve_trim(req.start_frame, req.start_offset_frames, "trim start")?;
            let end = resolve_trim(req.end_frame, req.end_offset_frames, "trim end")?;
            if start.is_none() && end.is_none() {
                return Err("trim_clip requires a start or end frame".into());
            }
            let (old_start, old_end) = project.item(address).ok_or("clip was not found")?.times();
            let deleted = overwritten_presentations(
                project,
                &address.track(),
                start.unwrap_or(old_start),
                end.unwrap_or(old_end),
                Some(address.item_id()),
                req.collision,
            )?;
            let result = edit::trim_item(project, address, start, end, req.collision)?;
            Ok(changed_after_optional_track(
                project,
                &result,
                Some(&address.track()),
                deleted,
            ))
        }
        EditOperation::DeleteClips(req) => {
            if req.addresses.is_empty() {
                return Err("delete_clips requires at least one address".into());
            }
            let mut addresses = req.addresses.clone();
            for addr in &addresses {
                if project.item(addr).is_none() {
                    return Err(format!("clip {} was not found", addr.item_id()));
                }
            }
            addresses.sort_by_key(|a| std::cmp::Reverse(a.sequence_path().len()));
            let mut seen = HashSet::new();
            addresses.retain(|a| seen.insert((a.kind(), a.track_id(), a.item_id())));
            let deleted = delete_items_returning_presentations(project, &addresses)?;
            Ok(MutationResult::with_deleted(
                Vec::new(),
                deleted,
                Vec::new(),
            ))
        }
        EditOperation::SetClipProperties(req) => set_properties(project, req),
        EditOperation::SetVideoTransform(req) => set_video_transform(project, req),
        EditOperation::UpsertKeyframes(_)
        | EditOperation::DeleteKeyframes(_)
        | EditOperation::UpsertPropertyExpression(_)
        | EditOperation::DeletePropertyExpression(_) => crate::property::apply(project, operation),
        EditOperation::SetClipTransitions(req) => set_clip_transitions(project, req),
        EditOperation::AddClipModifier(req) => add_clip_modifier(project, req),
        EditOperation::RemoveClipModifier(req) => remove_clip_modifier(project, req),
        EditOperation::SetTrackEnabled(req) => {
            edit::set_track_enabled(project, &req.address, req.enabled)
                .ok_or("track was not found")?;
            Ok(changed_track(project, req.address.track_id()))
        }
        EditOperation::SetCaptionTrackLanguage(req) => {
            edit::set_caption_track_language(project, &req.address, req.language.as_deref())?;
            Ok(changed_track(project, req.address.track_id()))
        }
        EditOperation::DeleteTrack(req) => {
            let item_ids = project
                .track(&req.address)
                .ok_or("track was not found")?
                .items()
                .map(|i| i.id())
                .collect();
            let deleted = crate::query::presentations_affected_by_items(project, &item_ids)?;
            edit::delete_track(project, &req.address)?;
            Ok(MutationResult::with_deleted(
                Vec::new(),
                deleted,
                vec![req.address.clone()],
            ))
        }
    }
}

fn split_clip(project: &mut Project, request: &SplitClipRequest) -> Result<MutationResult, String> {
    let time = frame(project, request.frame)?;
    let (left, right) = edit::split_item_address(project, &request.address, time)
        .ok_or("split frame must be inside the clip")?;
    Ok(MutationResult {
        changed_item_ids: vec![left.item_id(), right.item_id()],
        ..Default::default()
    })
}

fn duplicate_clip(
    project: &mut Project,
    request: &DuplicateClipRequest,
) -> Result<MutationResult, String> {
    let address = &request.address;
    let id = Uuid::new_v4();
    macro_rules! clone_item {
        ($src:expr, $wrap:expr $(, $regen:path)?) => {{
            let mut item = $src.clone();
            item.id = id;
            item.group_id = None;
            $( $regen(&mut item); )?
            $wrap(item)
        }};
    }
    let src = project.item(address).ok_or("clip was not found")?;
    let (src_start, src_end) = src.times();
    let item = match src {
        ItemRef::Comment(i) => clone_item!(i, ProjectItem::Comment),
        ItemRef::Caption(i) => clone_item!(i, ProjectItem::Caption),
        ItemRef::Video(i) => clone_item!(
            i,
            |v| ProjectItem::Video(Box::new(v)),
            Project::regenerate_video_property_ids
        ),
        ItemRef::Audio(i) => clone_item!(
            i,
            |a| ProjectItem::Audio(Box::new(a)),
            Project::regenerate_audio_property_ids
        ),
    };
    let destination = request
        .destination
        .clone()
        .unwrap_or_else(|| address.track());
    if destination.kind() != address.kind()
        || !project.can_move_item_to_sequence_path(address, destination.sequence_path())
    {
        return Err(
            "duplicate destination is incompatible or would create a recursive sequence".into(),
        );
    }
    let start = project
        .timeline_time_to_sequence(&destination, frame(project, request.start_frame)?)
        .ok_or("destination scope was not found")?;
    let deleted = overwritten_presentations(
        project,
        &destination,
        start,
        start.saturating_add(src_end.saturating_sub(src_start)),
        None,
        request.collision,
    )?;
    let original = project.clone();
    let inserted = project
        .insert_item(&address.track(), item)
        .ok_or("could not insert duplicate")?;
    if let Err(error) = edit::move_item(
        project,
        &inserted,
        Some(&destination),
        start,
        request.collision,
    ) {
        *project = original;
        return Err(error);
    }
    Ok(MutationResult::with_deleted(vec![id], deleted, Vec::new()))
}

fn reorder_track(
    project: &mut Project,
    request: &ReorderTrackRequest,
) -> Result<MutationResult, String> {
    let address = &request.address;
    let scope = project.track_scope(address).ok_or("track was not found")?;
    let sequence = project
        .sequence_id_for_scope(&scope)
        .ok_or("scope was not found")?;
    macro_rules! move_track {
        ($tracks:expr) => {{
            let tracks = $tracks;
            if request.index >= tracks.len() {
                return Err("destination track index is out of range".into());
            }
            let current = tracks
                .iter()
                .position(|t| t.id == address.track_id())
                .ok_or("track was not found")?;
            let track = tracks.remove(current);
            tracks.insert(request.index, track);
        }};
    }
    match (address.kind(), sequence) {
        (ClipKind::Comment, None) => move_track!(&mut project.comment_tracks),
        (ClipKind::Caption, None) => move_track!(&mut project.caption_tracks),
        (ClipKind::Video, None) => move_track!(&mut project.video_tracks),
        (ClipKind::Audio, None) => move_track!(&mut project.audio_tracks),
        (ClipKind::Video, Some(id)) => move_track!(
            &mut project
                .folded_sequence_mut(id)
                .ok_or("sequence was not found")?
                .video_tracks
        ),
        (ClipKind::Audio, Some(id)) => move_track!(
            &mut project
                .folded_sequence_mut(id)
                .ok_or("sequence was not found")?
                .audio_tracks
        ),
        _ => return Err("track kind is not supported in this scope".into()),
    }
    Ok(MutationResult {
        changed_tracks: vec![address.clone()],
        ..Default::default()
    })
}

fn insert_captions(
    project: &mut Project,
    request: &InsertCaptionsRequest,
) -> Result<MutationResult, String> {
    if request.captions.is_empty() {
        return Err("insert_captions requires at least one caption".into());
    }
    if let Some(language) = &request.language
        && !caption_languages().contains(language)
    {
        return Err(format!("{language} is not a supported caption language"));
    }
    let mut captions = request
        .captions
        .iter()
        .map(|cue| {
            let (start, end) = (
                frame(project, cue.start_frame)?,
                frame(project, cue.end_frame)?,
            );
            if end <= start {
                return Err(format!(
                    "caption end_frame {} must be after start_frame {}",
                    cue.end_frame, cue.start_frame
                ));
            }
            let mut caption = match &cue.copy_style_from {
                Some(source) => project
                    .caption_item(source)
                    .cloned()
                    .ok_or("copy_style_from must address a caption clip")?,
                None => CaptionItem::new(start, end, cue.text.clone()),
            };
            caption.id = Uuid::new_v4();
            caption.start = start;
            caption.end = end;
            caption.text = cue.text.clone();
            caption.group_id = None;
            Ok(caption)
        })
        .collect::<Result<Vec<_>, String>>()?;
    captions.sort_by_key(|c| (c.start, c.end));
    if captions.windows(2).any(|pair| pair[0].end > pair[1].start) {
        return Err("inserted captions cannot overlap each other".into());
    }
    let mut target = match &request.track {
        Some(track) => {
            validate_target_track(project, track, ItemKind::Caption, "insert_captions")?;
            track.clone()
        }
        None => create_caption_track(project, request.enabled.unwrap_or(true))?,
    };
    let mut collisions = Vec::new();
    for caption in &captions {
        collisions.extend(edit::collision_addresses(
            project,
            &target,
            caption.start,
            caption.end,
        )?);
    }
    collisions.sort_by_key(ItemAddress::item_id);
    collisions.dedup_by_key(|a| a.item_id());
    let deleted_presentations = match request.collision {
        CollisionBehavior::Reject if !collisions.is_empty() => {
            return Err("caption insertion collides with an existing clip".into());
        }
        CollisionBehavior::NewTrack if !collisions.is_empty() => {
            let (enabled, language) = match project.track(&target).expect("validated caption track")
            {
                track @ TrackRef::Caption(_) => (track.enabled(), track.caption_language()),
                _ => unreachable!("validated caption track"),
            };
            target = create_caption_track(project, request.enabled.unwrap_or(enabled))?;
            edit::set_caption_track_language(
                project,
                &target,
                request.language.as_deref().or(language.as_deref()),
            )?;
            Vec::new()
        }
        CollisionBehavior::Overwrite => delete_items_returning_presentations(project, &collisions)?,
        _ => Vec::new(),
    };
    if let Some(enabled) = request.enabled {
        edit::set_track_enabled(project, &target, enabled).ok_or("track was not found")?;
    }
    if let Some(language) = &request.language {
        edit::set_caption_track_language(project, &target, Some(language))?;
    }
    let changed_item_ids: Vec<_> = captions
        .into_iter()
        .map(|caption| {
            let id = caption.id;
            project
                .insert_item(&target, ProjectItem::Caption(caption))
                .expect("validated caption track");
            id
        })
        .collect();
    Ok(MutationResult::with_deleted(
        changed_item_ids,
        deleted_presentations,
        crate::query::addresses_for_tracks(project, &HashSet::from([target.track_id()])),
    ))
}

fn insert_text(
    project: &mut Project,
    request: &InsertTextRequest,
    anchor: u64,
    scope: &ResolvedScope,
) -> Result<MutationResult, String> {
    if request.text.is_empty() {
        return Err("insert_text requires nonempty text".into());
    }
    if request.duration_frames == 0 {
        return Err("insert_text duration_frames must be positive".into());
    }
    let end_frame = anchor
        .checked_add(request.duration_frames)
        .ok_or("insert_text end frame overflow")?;
    let (projected_start, projected_end) = (frame(project, anchor)?, frame(project, end_frame)?);
    if let Some(track) = &request.track {
        validate_target_track(project, track, ItemKind::Video, "insert_text")?;
    }
    let path = scope.concrete_path_for(
        project,
        ItemKind::Video,
        request.track.as_ref().map(ModelTrackAddress::sequence_path),
        "text insertion scope does not have one concrete video path",
    )?;
    let err = "text insertion scope does not resolve in the project";
    let start = snap_to_sequence_path(project, ItemKind::Video, &path, projected_start, err)?;
    let end = snap_to_sequence_path(project, ItemKind::Video, &path, projected_end, err)?;
    if end <= start {
        return Err("insert_text must have a positive duration in its destination scope".into());
    }
    let mut item = VideoItem::text_item(project.canvas_size, start, end);
    let VideoItemContent::Text(text) = &mut item.content else {
        unreachable!("text item constructor");
    };
    text.text = TimelineValue::new_const(request.text.clone());

    let target = match &request.track {
        Some(track) => Some(track.clone()),
        None => project
            .video_tracks_for_scope(&scope.logical)
            .ok_or("text insertion scope was not found")?
            .iter()
            .map(|t| ModelTrackAddress::Video {
                sequence_path: path.clone(),
                track_id: t.id,
            })
            .find(|t| {
                edit::collision_addresses(project, t, start, end).is_ok_and(|c| c.is_empty())
            }),
    };
    let mut deleted = Vec::new();
    let inserted = match target {
        Some(target) => {
            let collisions = edit::collision_addresses(project, &target, start, end)?;
            match request.collision {
                CollisionBehavior::Reject if !collisions.is_empty() => {
                    return Err("text insertion collides with an existing clip".into());
                }
                CollisionBehavior::NewTrack if !collisions.is_empty() => project
                    .insert_item_on_new_track(&path, ProjectItem::Video(Box::new(item)))
                    .ok_or("could not create a video track for the text clip")?,
                _ => {
                    if request.collision == CollisionBehavior::Overwrite && !collisions.is_empty() {
                        deleted = delete_items_returning_presentations(project, &collisions)?;
                    }
                    project
                        .insert_item(&target, ProjectItem::Video(Box::new(item)))
                        .expect("validated video track")
                }
            }
        }
        None => project
            .insert_item_on_new_track(&path, ProjectItem::Video(Box::new(item)))
            .ok_or("could not create a video track for the text clip")?,
    };
    Ok(changed_after_optional_track(
        project,
        &inserted,
        request.track.as_ref(),
        deleted,
    ))
}

pub(crate) fn validate_target_track(
    project: &Project,
    track: &ModelTrackAddress,
    expected: ItemKind,
    op: &str,
) -> Result<(), String> {
    let label = match expected {
        ItemKind::Caption => "caption",
        ItemKind::Video => "video",
        ItemKind::Audio => "audio",
        ItemKind::Comment => "comment",
    };
    if track.kind() != expected {
        return Err(format!("{op} requires a {label} track"));
    }
    if project.track(track).is_none() {
        return Err(format!("{label} track was not found"));
    }
    Ok(())
}

fn delete_items_returning_presentations(
    project: &mut Project,
    addresses: &[ItemAddress],
) -> Result<Vec<ClipSummary>, String> {
    let ids = addresses.iter().map(ItemAddress::item_id).collect();
    let presentations = crate::query::presentations_affected_by_items(project, &ids)?;
    edit::delete_items(project, addresses)?;
    Ok(presentations)
}

fn create_caption_track(project: &mut Project, enabled: bool) -> Result<ModelTrackAddress, String> {
    Ok(ModelTrackAddress::Caption {
        track_id: edit::create_track(
            project,
            &SequenceScopeId::root(),
            ItemKind::Caption,
            enabled,
        )?,
    })
}

pub(crate) fn set_properties(
    project: &mut Project,
    request: &SetClipPropertiesRequest,
) -> Result<MutationResult, String> {
    if !request.has_any() {
        return Err("set_clip_properties requires at least one property".into());
    }
    let speed = request
        .playback_speed
        .as_ref()
        .map(|s| finite_fraction(s, "playback_speed"))
        .transpose()?;
    let audio_only = request.enabled.is_some() || request.gain_db.is_some();
    let playback = speed.is_some() || request.repeat_strategy.is_some();
    let item = project
        .item_mut(&request.address)
        .ok_or("clip was not found")?;
    let (playback_speed, repeat_strategy) = match item {
        ItemMut::Comment(CommentItem { text, .. }) | ItemMut::Caption(CaptionItem { text, .. })
            if !audio_only && !playback =>
        {
            text.clone_from(
                request
                    .text
                    .as_ref()
                    .expect("text is the only requested property"),
            );
            return Ok(changed(request.address.item_id()));
        }
        ItemMut::Video(item) if request.text.is_none() && !audio_only => {
            if request.repeat_strategy.is_some() && matches!(item.content, VideoItemContent::Ebi(_))
            {
                return Err("Ebi repetition is defined in the source animation".into());
            }
            (&mut item.playback_speed, &mut item.repeat_strategy)
        }
        ItemMut::Audio(item) if request.text.is_none() => {
            if let Some(gain_db) = request.gain_db {
                if !gain_db.is_finite() {
                    return Err("gain_db must be finite".into());
                }
                let gain = &mut item.gain_mut_or_insert().decibels;
                if gain.expression.as_ref().is_some_and(|e| e.enabled)
                    || !matches!(gain.base, TimelineBase::Const(_))
                {
                    return Err("gain_db cannot replace keyframed or expression-driven gain".into());
                }
                gain.base = TimelineBase::Const(gain_db);
            }
            if let Some(enabled) = request.enabled {
                item.enabled = enabled;
            }
            (&mut item.playback_speed, &mut item.repeat_strategy)
        }
        _ => return Err("one or more properties do not apply to this clip kind".into()),
    };
    if let Some(speed) = speed {
        playback_speed.set_const(shrimply_property_model::timeline_value::TimelineFraction(
            speed,
        ));
    }
    if let Some(repeat) = request.repeat_strategy {
        *repeat_strategy = repeat;
    }
    Ok(changed(request.address.item_id()))
}

fn set_video_transform(
    project: &mut Project,
    request: &SetVideoTransformRequest,
) -> Result<MutationResult, String> {
    if request.address.kind() != ClipKind::Video {
        return Err("set_video_transform requires a video clip address".into());
    }
    let vec_fields = [
        ("position", request.position),
        ("scale", request.scale),
        ("anchor", request.anchor),
        ("shear", request.shear),
    ];
    if request.fit_mode.is_none()
        && request.rotation_degrees.is_none()
        && request.crop.is_none()
        && vec_fields.iter().all(|(_, v)| v.is_none())
    {
        return Err("set_video_transform requires at least one property".into());
    }
    for (name, value) in vec_fields {
        if value.is_some_and(|v| !v.x.is_finite() || !v.y.is_finite()) {
            return Err(format!("{name} values must be finite"));
        }
    }
    if request.scale.is_some_and(|s| s.x < 0.0 || s.y < 0.0) {
        return Err("scale values must be nonnegative".into());
    }
    if request.rotation_degrees.is_some_and(|r| !r.is_finite()) {
        return Err("rotation_degrees must be finite".into());
    }
    if let Some(crop) = request.crop {
        let values = [crop.top, crop.right, crop.bottom, crop.left];
        if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err("crop edges must be finite and nonnegative".into());
        }
        if matches!(crop.mode, CropMode::Percentage)
            && (values.iter().any(|v| *v > 100.0)
                || crop.top + crop.bottom >= 100.0
                || crop.left + crop.right >= 100.0)
        {
            return Err("percentage crop edges must leave a nonempty image".into());
        }
    }

    let canvas = project.canvas_size;
    let item = project
        .video_item_mut(&request.address)
        .ok_or("video clip was not found")?;
    if let Some(mode) = request.fit_mode {
        if !matches!(mode, VideoFitMode::Natural)
            && (item.source_width == 0 || item.source_height == 0)
        {
            return Err("fit_mode requires known nonzero source dimensions".into());
        }
        item.transform = match mode {
            VideoFitMode::Natural => item.natural_transform(canvas),
            VideoFitMode::Contain => {
                Transform::contain(canvas, item.source_width, item.source_height)
            }
            VideoFitMode::Cover => Transform::cover(canvas, item.source_width, item.source_height),
            VideoFitMode::Stretch => {
                Transform::stretch(canvas, item.source_width, item.source_height)
            }
        };
    }
    for (field, value) in [
        (&mut item.transform.position, request.position),
        (&mut item.transform.scale, request.scale),
        (&mut item.transform.anchor, request.anchor),
        (&mut item.transform.shear, request.shear),
    ] {
        if let Some(v) = value {
            field.base = TimelineBase::Const([v.x, v.y].into());
        }
    }
    if let Some(rotation) = request.rotation_degrees {
        item.transform.rotation_degrees.base = TimelineBase::Const(rotation);
    }
    if let Some(crop) = request.crop {
        set_crop(item, crop)?;
    }
    Ok(changed(request.address.item_id()))
}

fn set_crop(item: &mut VideoItem, crop: CropEdges) -> Result<(), String> {
    let edges = ModelCropEdges {
        top: TimelineValue::new_const(crop.top),
        right: TimelineValue::new_const(crop.right),
        bottom: TimelineValue::new_const(crop.bottom),
        left: TimelineValue::new_const(crop.left),
    };
    let crop = match crop.mode {
        CropMode::Percentage => CropModifier::Percentage(edges),
        CropMode::Pixels => CropModifier::Pixels(edges),
    };
    if let Some(existing) = item.modifiers.iter_mut().find_map(|m| match &mut m.effect {
        ModifierEffect::Raster(effect) => match &mut **effect {
            RasterModifierEffect::Crop(crop) => Some(crop),
            _ => None,
        },
        _ => None,
    }) {
        *existing = crop;
        return Ok(());
    }
    let effect = ModifierEffect::raster(RasterModifierEffect::Crop(crop));
    if !effect.contract().accepts(item.modifier_output_state()?) {
        return Err("Crop needs a vector or raster input".into());
    }
    item.modifiers.push(VisualModifier::new(effect));
    Ok(())
}

fn normalize_modifier_key(input: &str) -> String {
    input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn modifier_serde_key(effect: &ModifierEffect) -> Option<String> {
    let value = serde_json::to_value(effect).ok()?;
    let key = value
        .pointer("/effect/kind")
        .or_else(|| value.get("stage"))
        .and_then(serde_json::Value::as_str)?;
    Some(normalize_modifier_key(key))
}

fn validate_modifier_chain(item: &VideoItem, modifiers: &[VisualModifier]) -> Result<(), String> {
    let state = item.modifier_output_state_for(modifiers)?;
    if item
        .compositing
        .alpha_mask
        .as_ref()
        .is_some_and(|mask| mask.enabled)
        && state.kind != VisualKind::Raster
    {
        return Err("enabled alpha mask requires a raster modifier output".into());
    }
    Ok(())
}

fn resolve_catalog_modifier(query: &str) -> Result<ModifierEffect, String> {
    let target = normalize_modifier_key(query);
    if target.is_empty() {
        return Err("modifier name must not be empty".into());
    }
    let catalog: Vec<ModifierEffect> = ModifierEffect::catalog().collect();
    if let Some(effect) = catalog.iter().find(|e| {
        normalize_modifier_key(e.display_name()) == target
            || modifier_serde_key(e).as_deref() == Some(target.as_str())
    }) {
        return Ok(effect.clone());
    }
    let names: Vec<&str> = catalog.iter().map(ModifierModel::display_name).collect();
    Err(format!(
        "unknown visual modifier '{query}'; available modifiers: {}",
        names.join(", ")
    ))
}

fn add_clip_modifier(
    project: &mut Project,
    request: &AddClipModifierRequest,
) -> Result<MutationResult, String> {
    let mut effect = resolve_catalog_modifier(&request.modifier)?;
    if let Some(source) = &request.model {
        let ModifierEffect::Inochi2D(model) = &mut effect else {
            return Err("The model option requires the Inochi2D modifier".into());
        };
        let asset = FileReference::parse(source).resolve(&project.asset_files)?;
        model.file =
            Some(shrimply_visual_modifiers::inochi::Inochi2DModifier::checked_model(asset)?);
    }
    let item = project
        .video_item_mut(&request.address)
        .ok_or("video clip was not found")?;
    let index = request.index.unwrap_or(item.modifiers.len());
    if index > item.modifiers.len() {
        return Err(format!(
            "modifier index {index} is out of bounds for {} modifiers",
            item.modifiers.len()
        ));
    }
    let input_state = item.modifier_output_state_for(&item.modifiers[..index])?;
    let adapted = effect.adapted_for(input_state).ok_or_else(|| {
        format!(
            "modifier '{}' cannot be applied to {:?} input",
            effect.display_name(),
            input_state.kind
        )
    })?;
    let name = adapted.display_name();
    let modifier = VisualModifier::new(adapted);
    let modifier_id = modifier.id;
    let mut candidate = item.modifiers.clone();
    candidate.insert(index, modifier);
    validate_modifier_chain(item, &candidate)?;
    item.modifiers = candidate;
    Ok(MutationResult {
        details: Some(serde_json::json!({
            "modifier_id": modifier_id,
            "modifier": name,
            "index": index,
        })),
        changed_item_ids: vec![item.id],
        ..Default::default()
    })
}

fn remove_clip_modifier(
    project: &mut Project,
    request: &RemoveClipModifierRequest,
) -> Result<MutationResult, String> {
    let item = project
        .video_item_mut(&request.address)
        .ok_or("video clip was not found")?;
    let index = item
        .modifiers
        .iter()
        .position(|m| m.id == request.modifier_id)
        .ok_or_else(|| format!("modifier {} was not found", request.modifier_id))?;
    let mut candidate = item.modifiers.clone();
    candidate.remove(index);
    validate_modifier_chain(item, &candidate)?;
    item.modifiers = candidate;
    Ok(changed(item.id))
}

fn set_clip_transitions(
    project: &mut Project,
    request: &SetClipTransitionsRequest,
) -> Result<MutationResult, String> {
    if request.updates.is_empty() {
        return Err("set_clip_transitions requires at least one update".into());
    }
    let mut sides = HashSet::new();
    let updates = request
        .updates
        .iter()
        .map(|u| {
            if !sides.insert(u.side) {
                return Err(format!(
                    "set_clip_transitions contains more than one {:?} update",
                    u.side
                ));
            }
            let input = u
                .transition
                .map(|t| {
                    if t.duration_frames == 0 {
                        return Err("transition duration_frames must be positive".to_string());
                    }
                    Ok((frame(project, t.duration_frames)?, t))
                })
                .transpose()?;
            Ok((u.side, input))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let canvas = project.canvas_size;
    match project
        .item_mut(&request.address)
        .ok_or("clip was not found")?
    {
        ItemMut::Comment(_) | ItemMut::Caption(_) => {
            let label = if request.address.kind() == ClipKind::Comment {
                "comment"
            } else {
                "caption"
            };
            return Err(format!(
                "{label} clips do not support intro/outro transitions"
            ));
        }
        ItemMut::Video(item) => {
            if matches!(
                item.content,
                VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
            ) {
                return Err(
                    "2D intro/outro transitions are not supported for 3D scene clips".into(),
                );
            }
            apply_transitions(
                &mut item.transitions.intro,
                &mut item.transitions.outro,
                updates,
                |side, d| VisualTransition::new(side, d, canvas),
                |t, side, d, input| {
                    t.duration = d;
                    if let Some(kind) = input.kind {
                        t.set_kind(side, kind);
                    }
                    if let Some(interp) = input.interpolation {
                        t.interpolation = interp;
                    }
                    Ok(())
                },
            )?;
        }
        ItemMut::Audio(item) => {
            apply_transitions(
                &mut item.transitions.intro,
                &mut item.transitions.outro,
                updates,
                AudioTransition::new,
                |t, _, d, input| {
                    if input.kind.is_some_and(|k| k != VisualTransitionKind::Fade) {
                        return Err("audio clips only support fade intro/outro transitions".into());
                    }
                    t.duration = d;
                    if let Some(interp) = input.interpolation {
                        t.interpolation = interp;
                    }
                    Ok(())
                },
            )?;
        }
    }
    Ok(changed(request.address.item_id()))
}

fn apply_transitions<T>(
    intro: &mut Option<T>,
    outro: &mut Option<T>,
    updates: Vec<(TransitionSide, Option<(Time, ClipTransitionInput)>)>,
    create: impl Fn(TransitionSide, Time) -> T,
    update: impl Fn(&mut T, TransitionSide, Time, ClipTransitionInput) -> Result<(), String>,
) -> Result<(), String> {
    for (side, input) in updates {
        let slot = match side {
            TransitionSide::Intro => &mut *intro,
            TransitionSide::Outro => &mut *outro,
        };
        let Some((duration, input)) = input else {
            *slot = None;
            continue;
        };
        update(
            slot.get_or_insert_with(|| create(side, duration)),
            side,
            duration,
            input,
        )?;
    }
    Ok(())
}

pub(crate) fn positive_fraction(value: &ExactFraction, label: &str) -> Result<Fraction, String> {
    if value.numerator <= 0 || value.denominator <= 0 {
        return Err(format!("{label} must be a positive exact fraction"));
    }
    Ok(fraction_new(value.numerator, value.denominator))
}

fn finite_fraction(value: &ExactFraction, label: &str) -> Result<Fraction, String> {
    if value.denominator <= 0 {
        return Err(format!("{label} must be a finite exact fraction"));
    }
    Ok(fraction_new(value.numerator, value.denominator))
}

pub(crate) fn frame_at_fps(fps: Fraction, value: u64) -> Result<Time, String> {
    time_from_frame(value, fps)
        .ok_or_else(|| "frame exceeds the supported exact fraction range".into())
}

pub(crate) fn frame(project: &Project, value: u64) -> Result<Time, String> {
    frame_at_fps(project.fps, value)
}

#[allow(clippy::too_many_arguments)]
fn resolve_local_frame(
    project: &Project,
    kind: ItemKind,
    path: &[Uuid],
    absolute: Option<u64>,
    offset: Option<i64>,
    anchor: u64,
    name: &str,
    scope_err: &str,
) -> Result<Time, String> {
    let f = match (absolute, offset) {
        (Some(f), None) => f,
        (None, Some(off)) => frame_with_offset(anchor, off).map_err(|e| format!("{name}: {e}"))?,
        (Some(_), Some(_)) => {
            return Err(format!(
                "provide exactly one of {name}_frame and {name}_offset_frames"
            ));
        }
        (None, None) => return Err(format!("{name} frame is required")),
    };
    snap_to_sequence_path(project, kind, path, frame(project, f)?, scope_err)
}

pub(crate) fn frame_with_offset(anchor: u64, offset: i64) -> Result<u64, String> {
    if offset >= 0 {
        anchor
            .checked_add(offset as u64)
            .ok_or_else(|| "frame overflow".into())
    } else {
        anchor
            .checked_sub(offset.unsigned_abs())
            .ok_or_else(|| "offset places the frame before zero".into())
    }
}

pub(crate) fn changed_track(project: &Project, id: Uuid) -> MutationResult {
    let ids = HashSet::from([id]);
    MutationResult {
        changed_item_ids: crate::query::presentations_for_tracks(project, &ids)
            .iter()
            .map(|c| c.address.item_id())
            .collect(),
        changed_tracks: crate::query::addresses_for_tracks(project, &ids),
        ..Default::default()
    }
}

pub(crate) fn changed(item_id: Uuid) -> MutationResult {
    MutationResult {
        changed_item_ids: vec![item_id],
        ..Default::default()
    }
}

fn changed_after_optional_track(
    project: &Project,
    result: &ItemAddress,
    requested_track: Option<&ModelTrackAddress>,
    deleted: Vec<ClipSummary>,
) -> MutationResult {
    let changed_tracks = if requested_track.is_none_or(|t| result.track_id() != t.track_id()) {
        crate::query::addresses_for_tracks(project, &HashSet::from([result.track_id()]))
    } else {
        Vec::new()
    };
    MutationResult::with_deleted(vec![result.item_id()], deleted, changed_tracks)
}

fn overwritten_presentations(
    project: &Project,
    track: &ModelTrackAddress,
    start: ProjectTime,
    end: ProjectTime,
    exclude: Option<Uuid>,
    collision: CollisionBehavior,
) -> Result<Vec<ClipSummary>, String> {
    if collision != CollisionBehavior::Overwrite {
        return Ok(Vec::new());
    }
    let item_ids = edit::collision_addresses(project, track, start, end)?
        .into_iter()
        .map(|a| a.item_id())
        .filter(|id| exclude != Some(*id))
        .collect();
    crate::query::presentations_affected_by_items(project, &item_ids)
}
