use std::collections::HashSet;

use panko_core::{Fraction, Time, fraction_new, time_from_frame};
use shrimply_project_document::project::{
    AudioTransition, CaptionItem, CommentItem, ItemAddress, ItemKind, ItemMut, Project,
    ProjectItem, SequenceScopeId, Time as ProjectTime, TrackAddress as ModelTrackAddress, TrackRef,
    Transform, TransitionSide, VideoItem, VideoItemContent, VisualModifier, VisualTransition,
    VisualTransitionKind, caption_languages,
};
use shrimply_property_model::timeline_value::{TimelineBase, TimelineValue};
use shrimply_timeline_edit::edit;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, VisualKind,
    crop::{CropEdges as ModelCropEdges, CropModifier},
};
use uuid::Uuid;

use crate::protocol::{
    ClipAddress, ClipKind, ClipSummary, ClipTransitionInput, CollisionBehavior, CropEdges,
    CropMode, EditOperation, ExactFraction, InsertCaptionsRequest, InsertTextRequest,
    ReplaceClipSourceRequest, ScopeRef, SetClipPropertiesRequest, SetClipTransitionsRequest,
    SetVideoTransformRequest, TrackAddress, VideoFitMode,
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

pub fn source_replacement_target(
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
    if !std::path::Path::new(&request.source).is_file() {
        return Err(format!("source file does not exist: {}", request.source));
    }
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

#[derive(Clone)]
pub(crate) struct ResolvedScope {
    pub(crate) logical: SequenceScopeId,
    #[cfg(feature = "local")]
    pub(crate) concrete_path: Option<Vec<Uuid>>,
}

#[cfg(feature = "local")]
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

pub(crate) fn resolve_scope(project: &Project, scope: &ScopeRef) -> Result<ResolvedScope, String> {
    let path = &scope.sequence_path;
    if path.is_empty() {
        return Ok(ResolvedScope {
            logical: SequenceScopeId::root(),
            #[cfg(feature = "local")]
            concrete_path: Some(path.clone()),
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
        #[cfg(feature = "local")]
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
    }
    .map(|s| resolve_scope(project, s))
    .transpose()?;
    let scope = requested_scope.as_ref().map_or(scope, |r| &r.logical);
    match operation {
        EditOperation::SetProjectSettings(req) => crate::extra::settings(project, req),
        EditOperation::SetInspector(req) => crate::inspector::set(project, req),
        EditOperation::SplitClip(req) => crate::extra::split(project, req),
        EditOperation::DuplicateClip(req) => crate::extra::duplicate(project, req),
        EditOperation::ReorderTrack(req) => crate::extra::reorder(project, req),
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
            insert_text(project, req, req.frame.unwrap_or(anchor), scope)
        }
        EditOperation::InsertCaptions(req) => insert_captions(project, req),
        EditOperation::CreateTrack(req) => {
            let id = edit::create_track(project, scope, req.kind, req.enabled.unwrap_or(true))?;
            Ok(MutationResult {
                changed_tracks: crate::query::addresses_for_tracks(project, &HashSet::from([id]))?,
                ..Default::default()
            })
        }
        EditOperation::MoveClip(req) => {
            let address = &req.address;
            let projected = frame(
                project,
                resolve_frame(req.start_frame, req.offset_frames, anchor, "move start")?,
            )?;
            let path = req
                .destination
                .as_ref()
                .map_or_else(|| address.sequence_path(), |t| t.sequence_path());
            let local = snap_to_sequence_path(
                project,
                address.kind(),
                path,
                projected,
                "destination scope does not resolve in the project",
            )?;
            let destination = req.destination.clone().unwrap_or_else(|| address.track());
            let (s, e) = project.item(address).ok_or("clip was not found")?.times();
            let deleted = overwritten_presentations(
                project,
                &destination,
                local,
                local.saturating_add(e.saturating_sub(s)),
                address.item_id(),
                req.collision,
            )?;
            let result =
                edit::move_item(project, address, Some(&destination), local, req.collision)?;
            changed_after_insert(project, &result, &destination, deleted)
        }
        EditOperation::TrimClip(req) => {
            let address = &req.address;
            let resolve_trim = |abs, off, name| {
                optional_frame(project, abs, off, anchor, name)?
                    .map(|t| {
                        snap_to_sequence_path(
                            project,
                            address.kind(),
                            address.sequence_path(),
                            t,
                            "clip scope does not resolve in the project",
                        )
                    })
                    .transpose()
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
                address.item_id(),
                req.collision,
            )?;
            let result = edit::trim_item(project, address, start, end, req.collision)?;
            changed_after_insert(project, &result, &address.track(), deleted)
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
            let item_ids = addresses.iter().map(|a| a.item_id()).collect();
            let deleted = crate::query::presentations_affected_by_items(project, &item_ids)?;
            edit::delete_items(project, &addresses)?;
            Ok(MutationResult::with_deleted(
                Vec::new(),
                deleted,
                Vec::new(),
            ))
        }
        EditOperation::SetClipProperties(req) => set_properties(project, req),
        EditOperation::SetVideoTransform(req) => set_video_transform(project, req),
        EditOperation::UpsertKeyframes(req) => {
            Ok(changed(crate::property::upsert_keyframes(project, req)?))
        }
        EditOperation::DeleteKeyframes(req) => {
            Ok(changed(crate::property::delete_keyframes(project, req)?))
        }
        EditOperation::UpsertPropertyExpression(req) => {
            Ok(changed(crate::property::upsert_expression(project, req)?))
        }
        EditOperation::DeletePropertyExpression(req) => {
            Ok(changed(crate::property::delete_expression(project, req)?))
        }
        EditOperation::SetClipTransitions(req) => set_clip_transitions(project, req),
        EditOperation::SetTrackEnabled(req) => {
            edit::set_track_enabled(project, &req.address, req.enabled)
                .ok_or("track was not found")?;
            changed_track(project, req.address.track_id())
        }
        EditOperation::SetCaptionTrackLanguage(req) => {
            edit::set_caption_track_language(project, &req.address, req.language.as_deref())?;
            changed_track(project, req.address.track_id())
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
        Some(track) if track.kind() != ItemKind::Caption => {
            return Err("insert_captions requires a caption track".into());
        }
        Some(track) => {
            if project.track(track).is_none() {
                return Err("caption track was not found".into());
            }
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
    collisions.sort_by_key(|a| a.item_id());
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
        CollisionBehavior::Overwrite => delete_collision_items(project, &collisions)?,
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
        crate::query::addresses_for_tracks(project, &HashSet::from([target.track_id()]))?,
    ))
}

fn insert_text(
    project: &mut Project,
    request: &InsertTextRequest,
    anchor: u64,
    scope: &SequenceScopeId,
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
        if track.kind() != ItemKind::Video {
            return Err("insert_text requires a video track".into());
        }
        if project.track(track).is_none() {
            return Err("video track was not found".into());
        }
    }
    let path = request
        .track
        .as_ref()
        .map(|t| t.sequence_path().to_vec())
        .or_else(|| project.sequence_path_for_scope(ItemKind::Video, scope))
        .ok_or("text insertion scope does not have one concrete video path")?;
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
    let item_id = item.id;

    let target = match &request.track {
        Some(track) => Some(track.clone()),
        None => project
            .video_tracks_for_scope(scope)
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
                        deleted = delete_collision_items(project, &collisions)?;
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
    let changed_tracks = if request
        .track
        .as_ref()
        .is_none_or(|t| t.track_id() != inserted.track_id())
    {
        crate::query::addresses_for_tracks(project, &HashSet::from([inserted.track_id()]))?
    } else {
        Vec::new()
    };
    Ok(MutationResult::with_deleted(
        vec![item_id],
        deleted,
        changed_tracks,
    ))
}

fn delete_collision_items(
    project: &mut Project,
    collisions: &[ItemAddress],
) -> Result<Vec<ClipSummary>, String> {
    let ids = collisions.iter().map(ItemAddress::item_id).collect();
    let presentations = crate::query::presentations_affected_by_items(project, &ids)?;
    edit::delete_items(project, collisions)?;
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
    if request.text.is_none()
        && request.enabled.is_none()
        && request.gain_db.is_none()
        && request.playback_speed.is_none()
        && request.repeat_strategy.is_none()
    {
        return Err("set_clip_properties requires at least one property".into());
    }
    let speed = request
        .playback_speed
        .as_ref()
        .map(positive_fraction)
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
                let gain = &mut item.gain.decibels;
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
        *playback_speed = speed;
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
    if request.fit_mode.is_none()
        && request.position.is_none()
        && request.scale.is_none()
        && request.rotation_degrees.is_none()
        && request.anchor.is_none()
        && request.shear.is_none()
        && request.crop.is_none()
    {
        return Err("set_video_transform requires at least one property".into());
    }
    for (name, value) in [
        ("position", request.position),
        ("scale", request.scale),
        ("anchor", request.anchor),
        ("shear", request.shear),
    ] {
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
    if item.modifier_output_state()?.kind != VisualKind::Raster {
        return Err("crop requires a raster clip or an existing Rasterize modifier".into());
    }
    item.modifiers
        .push(VisualModifier::new(ModifierEffect::raster(
            RasterModifierEffect::Crop(crop),
        )));
    Ok(())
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
        ItemMut::Comment(_) => {
            return Err("comment clips do not support intro/outro transitions".into());
        }
        ItemMut::Caption(_) => {
            return Err("caption clips do not support intro/outro transitions".into());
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

pub fn positive_fraction(value: &ExactFraction) -> Result<Fraction, String> {
    if value.numerator <= 0 || value.denominator <= 0 {
        return Err("playback_speed must be a positive exact fraction".into());
    }
    Ok(fraction_new(value.numerator, value.denominator))
}

fn frame(project: &Project, value: u64) -> Result<Time, String> {
    time_from_frame(value, project.fps)
        .ok_or_else(|| "frame exceeds the supported exact fraction range".into())
}

fn optional_frame(
    project: &Project,
    absolute: Option<u64>,
    offset: Option<i64>,
    anchor: u64,
    name: &str,
) -> Result<Option<Time>, String> {
    if absolute.is_none() && offset.is_none() {
        return Ok(None);
    }
    resolve_frame(absolute, offset, anchor, name)
        .and_then(|v| frame(project, v))
        .map(Some)
}

fn resolve_frame(
    absolute: Option<u64>,
    offset: Option<i64>,
    anchor: u64,
    name: &str,
) -> Result<u64, String> {
    match (absolute, offset) {
        (Some(f), None) => Ok(f),
        (None, Some(off)) => frame_with_offset(anchor, off).map_err(|e| format!("{name}: {e}")),
        (Some(_), Some(_)) => Err(format!(
            "provide exactly one of {name}_frame and {name}_offset_frames"
        )),
        (None, None) => Err(format!("{name} frame is required")),
    }
}

pub fn frame_with_offset(anchor: u64, offset: i64) -> Result<u64, String> {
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

pub(crate) fn changed_track(project: &Project, id: Uuid) -> Result<MutationResult, String> {
    let ids = HashSet::from([id]);
    Ok(MutationResult {
        changed_item_ids: crate::query::presentations_for_tracks(project, &ids)?
            .iter()
            .map(|c| c.address.item_id())
            .collect(),
        changed_tracks: crate::query::addresses_for_tracks(project, &ids)?,
        ..Default::default()
    })
}

pub(crate) fn changed(item_id: Uuid) -> MutationResult {
    MutationResult {
        changed_item_ids: vec![item_id],
        ..Default::default()
    }
}

fn changed_after_insert(
    project: &Project,
    result: &ItemAddress,
    requested_track: &ModelTrackAddress,
    deleted: Vec<ClipSummary>,
) -> Result<MutationResult, String> {
    let changed_tracks = if result.track_id() != requested_track.track_id() {
        crate::query::addresses_for_tracks(project, &HashSet::from([result.track_id()]))?
    } else {
        Vec::new()
    };
    Ok(MutationResult::with_deleted(
        vec![result.item_id()],
        deleted,
        changed_tracks,
    ))
}

fn overwritten_presentations(
    project: &Project,
    track: &ModelTrackAddress,
    start: ProjectTime,
    end: ProjectTime,
    source: Uuid,
    collision: CollisionBehavior,
) -> Result<Vec<ClipSummary>, String> {
    if collision != CollisionBehavior::Overwrite {
        return Ok(Vec::new());
    }
    let item_ids = edit::collision_addresses(project, track, start, end)?
        .into_iter()
        .map(|a| a.item_id())
        .filter(|id| *id != source)
        .collect();
    crate::query::presentations_affected_by_items(project, &item_ids)
}
