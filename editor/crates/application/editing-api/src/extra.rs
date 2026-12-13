use crate::{edit::MutationResult, protocol::*, query};
use shrimply_project_document::project::{self, ItemRef, Project, ProjectItem};
use shrimply_timeline_edit::edit;
use uuid::Uuid;

pub fn settings(
    project: &mut Project,
    request: &ProjectSettingsRequest,
) -> Result<MutationResult, String> {
    if let Some(name) = &request.name {
        if name.trim().is_empty() {
            return Err("project name must not be empty".into());
        }
        project.name = name.clone();
    }
    let mut canvas_size = project.canvas_size;
    if let Some(w) = request.width {
        canvas_size.width = w;
    }
    if let Some(h) = request.height {
        canvas_size.height = h;
    }
    let frame_rate = match &request.fps {
        Some(fps) => {
            if fps.numerator <= 0 || fps.denominator <= 0 {
                return Err("frame rate must be positive".into());
            }
            let fps = project::fraction_new(fps.numerator, fps.denominator);
            if !project::COMMON_FRAME_RATES.iter().any(|r| r.value == fps) {
                return Err("unsupported project frame rate".into());
            }
            if fps != project.fps && project.has_timeline_items() {
                return Err("frame rate can only be changed on an empty timeline".into());
            }
            fps
        }
        None => project.fps,
    };
    project.set_video_settings(canvas_size, frame_rate)?;
    project.validate()?;
    Ok(MutationResult::default())
}

pub fn split(project: &mut Project, request: &SplitClipRequest) -> Result<MutationResult, String> {
    let time =
        panko_core::time_from_frame(request.frame, project.fps).ok_or("frame is out of range")?;
    let (left, right) = edit::split_item_address(project, &request.address, time)
        .ok_or("split frame must be inside the clip")?;
    Ok(MutationResult {
        changed_item_ids: vec![left.item_id(), right.item_id()],
        ..Default::default()
    })
}

pub fn duplicate(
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
    let item = match project.item(address).ok_or("clip was not found")? {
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
    let start = panko_core::time_from_frame(request.start_frame, project.fps)
        .ok_or("frame is out of range")?;
    let start = project
        .timeline_time_to_sequence(&destination, start)
        .ok_or("destination scope was not found")?;
    let original = project.clone();
    let before = query::all_clips_in_project(&original);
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
    let after = query::all_clips_in_project(project);
    let remaining: std::collections::HashSet<_> = after.iter().map(|c| &c.address).collect();
    let deleted: Vec<_> = before
        .into_iter()
        .filter(|c| !remaining.contains(&c.address))
        .collect();
    Ok(MutationResult::with_deleted(vec![id], deleted, Vec::new()))
}

pub fn reorder(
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
