use std::collections::HashSet;
use std::path::Path;

use panko_core::{Fraction, Time, fraction_denominator, fraction_numerator, time_from_frame};
use serde_json::json;
use shrimply_asset::Asset;
use shrimply_project_document::project::{
    AudioSource, ItemRef, Project, VideoItemContent, supported_caption_language,
};
use uuid::Uuid;

use crate::protocol::*;

const DEFAULT_QUERY_LIMIT: usize = 100;
const MAX_QUERY_LIMIT: usize = 500;

struct Presentation<'a> {
    summary: ClipSummary,
    projected_start: Time,
    projected_end: Time,
    item: ItemRef<'a>,
}

pub fn frame_time(frame: u64, fps: Fraction) -> Result<FrameTime, String> {
    let time = time_from_frame(frame, fps)
        .ok_or("frame time exceeds the supported exact fraction range")?;
    Ok(FrameTime {
        frame,
        seconds: exact(time.seconds),
    })
}

pub fn frame_time_from_time(time: Time, fps: Fraction, ceil: bool) -> FrameTime {
    FrameTime {
        frame: if ceil {
            time.as_frame_ceil(fps)
        } else {
            time.as_frame(fps)
        },
        seconds: exact(time.seconds),
    }
}

pub fn editor_state(snapshot: &LiveSnapshot) -> Result<EditorState, String> {
    let project = &snapshot.project;
    let active = &snapshot.active_scope;
    let mut tracks = Vec::new();
    for scope in active.video_paths.iter().chain(&active.audio_paths) {
        tracks.extend(scope_tracks(project, scope)?);
    }
    tracks.sort_by_key(|t| track_sort_key(&t.address));
    tracks.dedup_by(|a, b| a.address == b.address);
    Ok(EditorState {
        project_path: snapshot.project_path.clone(),
        project_name: project.name.clone(),
        fps: exact(project.fps),
        canvas: CanvasSummary {
            width: project.canvas_size.width,
            height: project.canvas_size.height,
        },
        duration: frame_time_from_time(snapshot.player.duration, project.fps, true),
        playhead: frame_time(snapshot.player.position.as_frame(project.fps), project.fps)?,
        playing: snapshot.player.playing,
        revision: snapshot.player.revision,
        active_scope: ActiveScopeSummary {
            instance_path: active.instance_path.clone(),
            video_presentations: active.video_paths.clone(),
            audio_presentations: active.audio_paths.clone(),
        },
        focused_item: snapshot.focused_item.clone(),
        selected_items: snapshot.selected_items.clone(),
        focused_track: snapshot.focused_track.clone(),
        selected_tracks: snapshot.selected_tracks.clone(),
        tracks,
    })
}

pub fn list_scopes(snapshot: &LiveSnapshot) -> Result<ListScopesResponse, String> {
    let project = &snapshot.project;
    let mut paths = concrete_scope_paths(project);
    paths.sort();
    paths.dedup();
    let scopes = paths
        .into_iter()
        .map(|sequence_path| {
            let scope = ScopeRef { sequence_path };
            Ok(ScopeSummary {
                tracks: scope_tracks(project, &scope)?,
                scope,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(ListScopesResponse { scopes })
}

fn paginate<T>(
    items: Vec<T>,
    offset: Option<usize>,
    limit: Option<usize>,
    default_limit: usize,
    all: bool,
) -> Result<(Vec<T>, usize, usize, usize), String> {
    if all && (offset.is_some() || limit.is_some()) {
        return Err("all conflicts with pagination offset/limit".into());
    }
    let offset = offset.unwrap_or(0);
    let total = items.len();
    let limit = if all {
        total
    } else {
        limit.unwrap_or(default_limit).min(MAX_QUERY_LIMIT)
    };
    Ok((items.into_iter().skip(offset).take(limit).collect(), offset, limit, total))
}

pub fn query_clips(
    snapshot: &LiveSnapshot,
    request: &QueryClipsRequest,
) -> Result<QueryClipsResponse, String> {
    query_clips_in_project(&snapshot.project, request)
}

pub(crate) fn query_clips_in_project(
    project: &Project,
    request: &QueryClipsRequest,
) -> Result<QueryClipsResponse, String> {
    if let Some(range) = &request.range
        && range.end_frame <= range.start_frame
    {
        return Err("range must be half-open with end_frame > start_frame".into());
    }
    if let Some(scope) = &request.scope {
        scope_tracks(project, scope)?;
    }
    let scope_path = request.scope.as_ref().map_or(&[][..], |s| &s.sequence_path);
    let mut clips: Vec<_> = collect_presentations(project, |address, _, enabled| {
        let in_scope = if request.recursive {
            address.sequence_path().starts_with(scope_path)
        } else {
            address.sequence_path() == scope_path
        };
        in_scope
            && request.kind.is_none_or(|k| address.kind() == k)
            && request.track_id.is_none_or(|id| address.track_id() == id)
            && request.item_id.is_none_or(|id| address.item_id() == id)
            && request.enabled.is_none_or(|e| enabled == e)
    })
    .into_iter()
    .filter(|clip| {
        request
            .source_kind
            .as_ref()
            .is_none_or(|k| &clip.summary.source_kind == k)
            && request.caption_text.as_ref().is_none_or(|needle| {
                clip.summary.address.kind() == ClipKind::Caption
                    && clip.summary.label.contains(needle)
            })
            && request.source_filename.as_ref().is_none_or(|needle| {
                clip.summary.asset_path.as_ref().is_some_and(|p| {
                    Path::new(p)
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().contains(needle))
                })
            })
            && request.range.as_ref().is_none_or(|range| {
                let start = clip.projected_start.as_frame(project.fps);
                let end = clip.projected_end.as_frame_ceil(project.fps);
                match request.range_match {
                    RangeMatch::Overlaps => start < range.end_frame && end > range.start_frame,
                    RangeMatch::Contained => start >= range.start_frame && end <= range.end_frame,
                    RangeMatch::StartsIn => start >= range.start_frame && start < range.end_frame,
                }
            })
    })
    .collect();
    clips.sort_by_key(|c| {
        (
            c.projected_start.as_frame(project.fps),
            kind_order(c.summary.address.kind()),
            c.summary.address.track_id(),
            c.summary.address.item_id(),
        )
    });
    let (clips, offset, limit, total) = paginate(
        clips.into_iter().map(|c| c.summary).collect(),
        request.offset,
        request.limit,
        DEFAULT_QUERY_LIMIT,
        request.all,
    )?;
    Ok(QueryClipsResponse {
        clips,
        offset,
        limit,
        total,
    })
}

pub fn query_expressions(
    snapshot: &LiveSnapshot,
    request: &QueryExpressionsRequest,
) -> Result<QueryExpressionsResponse, String> {
    if let Some(address) = &request.address
        && snapshot.project.item(address).is_none()
    {
        return Err("clip was not found in the live project".into());
    }
    let mut seen = HashSet::new();
    let mut expressions = Vec::new();
    for clip in collect_presentations(&snapshot.project, |addr, _, _| {
        request.address.as_ref().is_none_or(|t| t == addr)
    }) {
        let metadata = crate::to_json(clip.item)?;
        expressions.extend(
            crate::expression::summaries(&metadata, &clip.summary.address)
                .into_iter()
                .filter(|e| seen.insert(e.expression_id))
                .filter(|e| {
                    request
                        .source_contains
                        .as_ref()
                        .is_none_or(|needle| e.source.contains(needle))
                }),
        );
    }
    expressions.sort_by_key(|e| (clip_sort_key(&e.address), e.property_path.clone()));
    let (expressions, offset, limit, total) = paginate(
        expressions,
        request.offset,
        request.limit,
        DEFAULT_QUERY_LIMIT,
        false,
    )?;
    Ok(QueryExpressionsResponse {
        expressions,
        offset,
        limit,
        total,
    })
}

pub(crate) fn all_clips_in_project(project: &Project) -> Vec<ClipSummary> {
    let mut clips: Vec<_> = collect_presentations(project, |_, _, _| true)
        .into_iter()
        .map(|c| c.summary)
        .collect();
    clips.sort_by_key(|c| {
        (
            c.projected.start.frame,
            kind_order(c.address.kind()),
            c.address.track_id(),
            c.address.item_id(),
        )
    });
    clips
}

pub fn all_clips(snapshot: &LiveSnapshot) -> Result<ProjectClipsResource, String> {
    let clips = all_clips_in_project(&snapshot.project);
    let total = clips.len();
    Ok(ProjectClipsResource { clips, total })
}

pub fn get_clip(
    snapshot: &LiveSnapshot,
    address: Option<&ClipAddress>,
    item_id: Option<Uuid>,
) -> Result<ClipMetadata, String> {
    let item_id = match (address, item_id) {
        (Some(address), None) => address.item_id(),
        (None, Some(id)) => id,
        _ => return Err("provide exactly one of address or item_id".into()),
    };
    let project = &snapshot.project;
    let mut matches = collect_presentations(project, |addr, _, _| addr.item_id() == item_id);
    if let Some(address) = address {
        let pos = matches
            .iter()
            .position(|c| c.summary.address == *address)
            .ok_or("clip was not found in the live project")?;
        matches.swap(0, pos);
    }
    let first = matches.first().ok_or("clip was not found in the live project")?;
    let owning_track = track_summary(project, &first.summary.address.track())?;
    Ok(ClipMetadata {
        metadata: crate::to_json(first.item)?,
        owning_track,
        asset: asset_metadata(
            first.item.asset(),
            first
                .summary
                .asset_path
                .as_ref()
                .and_then(|p| snapshot.asset_revisions.get(p))
                .copied(),
            Path::new(&snapshot.project_path),
        ),
        presentations: matches.into_iter().map(|c| c.summary).collect(),
    })
}

pub fn get_clip_info(
    snapshot: &LiveSnapshot,
    address: Option<&ClipAddress>,
    item_id: Option<Uuid>,
) -> Result<ClipInfo, String> {
    let clip = get_clip(snapshot, address, item_id)?;
    let asset = clip
        .presentations
        .first()
        .and_then(|s| snapshot.project.item(&s.address))
        .and_then(|i| i.asset());
    let Some(asset) = asset else {
        return Ok(ClipInfo {
            clip,
            source: None,
            selected_stream_index: None,
            source_error: None,
        });
    };
    match shrimply_media_info::inspect(asset) {
        Ok(source) => {
            let selected_stream_index = (|| {
                let kind = match clip.presentations.first()?.address.kind() {
                    ClipKind::Video => "video",
                    ClipKind::Audio => "audio",
                    ClipKind::Comment | ClipKind::Caption => return None,
                };
                let ordinal = clip.metadata.get("track_id")?.as_u64()? as usize;
                source
                    .streams
                    .iter()
                    .filter(|s| s.kind == kind)
                    .nth(ordinal)
                    .map(|s| s.index)
            })();
            Ok(ClipInfo {
                clip,
                source: Some((*source).clone()),
                selected_stream_index,
                source_error: None,
            })
        }
        Err(error) => Ok(ClipInfo {
            clip,
            source: None,
            selected_stream_index: None,
            source_error: Some(error),
        }),
    }
}

pub fn get_track(
    snapshot: &LiveSnapshot,
    request: &GetTrackRequest,
) -> Result<TrackMetadata, String> {
    let track = track_summary(&snapshot.project, &request.address)?;
    let mut clips = collect_presentations(&snapshot.project, |addr, _, _| {
        addr.kind() == request.address.kind()
            && addr.track_id() == request.address.track_id()
            && addr.sequence_path() == request.address.sequence_path()
    });
    clips.sort_by_key(|c| (c.projected_start.as_frame(snapshot.project.fps), c.summary.address.item_id()));
    let (clips, offset, limit, total) = paginate(
        clips.into_iter().map(|c| c.summary).collect(),
        request.offset,
        request.limit,
        MAX_QUERY_LIMIT,
        false,
    )?;
    Ok(TrackMetadata {
        track,
        clips,
        offset,
        limit,
        total,
    })
}

pub fn presentations_affected_by_items(
    project: &Project,
    item_ids: &HashSet<Uuid>,
) -> Result<Vec<ClipSummary>, String> {
    Ok(collect_presentations(project, |addr, _, _| {
        item_ids.contains(&addr.item_id())
            || addr.sequence_path().iter().any(|id| item_ids.contains(id))
    })
    .into_iter()
    .map(|c| c.summary)
    .collect())
}

pub fn presentations_for_tracks(
    project: &Project,
    track_ids: &HashSet<Uuid>,
) -> Result<Vec<ClipSummary>, String> {
    Ok(collect_presentations(project, |addr, _, _| track_ids.contains(&addr.track_id()))
        .into_iter()
        .map(|c| c.summary)
        .collect())
}

pub fn addresses_for_tracks(
    project: &Project,
    track_ids: &HashSet<Uuid>,
) -> Result<Vec<TrackAddress>, String> {
    let mut addresses = Vec::new();
    for sequence_path in concrete_scope_paths(project) {
        addresses.extend(
            scope_tracks(project, &ScopeRef { sequence_path })?
                .into_iter()
                .map(|t| t.address)
                .filter(|a| track_ids.contains(&a.track_id())),
        );
    }
    addresses.sort_by_key(track_sort_key);
    addresses.dedup();
    Ok(addresses)
}

pub(crate) fn kind_order(kind: ClipKind) -> u8 {
    match kind {
        ClipKind::Comment => 0,
        ClipKind::Caption => 1,
        ClipKind::Video => 2,
        ClipKind::Audio => 3,
    }
}

pub(crate) fn track_sort_key(address: &TrackAddress) -> (u8, Vec<Uuid>, Uuid) {
    (
        kind_order(address.kind()),
        address.sequence_path().to_vec(),
        address.track_id(),
    )
}

pub(crate) fn clip_sort_key(address: &ClipAddress) -> (u8, Vec<Uuid>, Uuid, Uuid) {
    (
        kind_order(address.kind()),
        address.sequence_path().to_vec(),
        address.track_id(),
        address.item_id(),
    )
}

fn exact(value: Fraction) -> ExactFraction {
    ExactFraction {
        numerator: fraction_numerator(value),
        denominator: fraction_denominator(value),
    }
}

fn time_span(project: &Project, start: Time, end: Time) -> TimeSpan {
    TimeSpan {
        start: frame_time_from_time(start, project.fps, false),
        end: frame_time_from_time(end, project.fps, true),
    }
}

fn asset_metadata(
    asset: Option<&Asset>,
    revision: Option<u64>,
    project_path: &Path,
) -> Option<AssetMetadata> {
    let asset = asset?;
    let path = asset.path();
    let (canonical, metadata, size) = if asset.has_bound_reader() {
        (None, None, asset.snapshot().ok().map(|s| s.len()))
    } else {
        let meta = path.metadata().ok();
        let size = meta.as_ref().map(std::fs::Metadata::len);
        (path.canonicalize().ok(), meta, size)
    };
    let project_media = project_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("media");
    let canonical_media = project_media.canonicalize().unwrap_or(project_media);
    Some(AssetMetadata {
        path: path.to_string_lossy().into_owned(),
        canonical_path: canonical.as_ref().map(|p| p.to_string_lossy().into_owned()),
        exists: size.is_some(),
        size,
        modified_unix_seconds: metadata
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs()),
        asset_revision: revision,
        inside_project_media: canonical.as_ref().is_some_and(|p| p.starts_with(canonical_media)),
    })
}

pub(crate) fn scope_tracks(project: &Project, scope: &ScopeRef) -> Result<Vec<TrackSummary>, String> {
    let path = &scope.sequence_path;
    let mut tracks = Vec::new();
    let push = |out: &mut Vec<TrackSummary>, address, enabled, language, clip_count| {
        out.push(TrackSummary {
            address,
            enabled,
            language,
            clip_count,
        });
    };
    if path.is_empty() {
        for t in &project.comment_tracks {
            push(&mut tracks, TrackAddress::Comment { track_id: t.id }, t.enabled, None, t.items.len());
        }
        for t in &project.caption_tracks {
            push(
                &mut tracks,
                TrackAddress::Caption { track_id: t.id },
                t.enabled,
                supported_caption_language(&t.language),
                t.items.len(),
            );
        }
    }
    let video_tracks = project.video_tracks_for_path(path);
    if let Some(ts) = video_tracks {
        for t in ts {
            push(
                &mut tracks,
                TrackAddress::Video {
                    sequence_path: path.clone(),
                    track_id: t.id,
                },
                t.enabled,
                None,
                t.items.len(),
            );
        }
    }
    let audio_tracks = project.audio_tracks_for_path(path);
    if let Some(ts) = audio_tracks {
        for t in ts {
            push(
                &mut tracks,
                TrackAddress::Audio {
                    sequence_path: path.clone(),
                    track_id: t.id,
                },
                t.enabled,
                None,
                t.items.len(),
            );
        }
    }
    if !path.is_empty() && video_tracks.is_none() && audio_tracks.is_none() {
        return Err("scope does not resolve to a concrete sequence presentation".into());
    }
    Ok(tracks)
}

fn track_summary(project: &Project, address: &TrackAddress) -> Result<TrackSummary, String> {
    let track = project.track(address).ok_or("track was not found")?;
    Ok(TrackSummary {
        address: address.clone(),
        enabled: track.enabled(),
        language: track.caption_language(),
        clip_count: track.items().count(),
    })
}

pub(crate) fn concrete_scope_paths(project: &Project) -> Vec<Vec<Uuid>> {
    fn walk(project: &Project, kind: ClipKind, path: &[Uuid], paths: &mut Vec<Vec<Uuid>>) {
        let children: Vec<_> = match kind {
            ClipKind::Video => project
                .video_tracks_for_path(path)
                .into_iter()
                .flatten()
                .flat_map(|t| &t.items)
                .filter_map(|i| match i.content {
                    VideoItemContent::FoldedSequence(r) => Some((i.id, r.sequence_id)),
                    _ => None,
                })
                .collect(),
            ClipKind::Audio => project
                .audio_tracks_for_path(path)
                .into_iter()
                .flatten()
                .flat_map(|t| &t.items)
                .filter_map(|i| match &i.source {
                    AudioSource::FoldedSequence(r) => Some((i.id, r.sequence_id)),
                    _ => None,
                })
                .collect(),
            _ => return,
        };
        for (item_id, sequence_id) in children {
            let mut child = path.to_vec();
            child.push(item_id);
            paths.push(child.clone());
            if project.folded_sequence(sequence_id).is_some() {
                walk(project, kind, &child, paths);
            }
        }
    }

    let mut paths = vec![Vec::new()];
    walk(project, ClipKind::Video, &[], &mut paths);
    walk(project, ClipKind::Audio, &[], &mut paths);
    paths
}

fn collect_presentations<'a>(
    project: &'a Project,
    mut include: impl FnMut(&ClipAddress, ItemRef<'a>, bool) -> bool,
) -> Vec<Presentation<'a>> {
    fn walk_sequence<'a>(
        project: &'a Project,
        kind: ClipKind,
        path: &[Uuid],
        parent_enabled: bool,
        include: &mut impl FnMut(&ClipAddress, ItemRef<'a>, bool) -> bool,
        output: &mut Vec<Presentation<'a>>,
    ) {
        let mut emit = |address: ClipAddress, item_ref: ItemRef<'a>, enabled: bool, child_seq: Option<(Uuid, Uuid)>| {
            if include(&address, item_ref, enabled) {
                push_presentation(project, address, item_ref, enabled, output);
            }
            if let Some((item_id, seq_id)) = child_seq
                && project.folded_sequence(seq_id).is_some()
            {
                let mut child = path.to_vec();
                child.push(item_id);
                walk_sequence(project, kind, &child, enabled, include, output);
            }
        };
        match kind {
            ClipKind::Video => {
                for track in project.video_tracks_for_path(path).into_iter().flatten() {
                    let enabled = parent_enabled && track.enabled;
                    for item in &track.items {
                        let addr = TrackAddress::Video {
                            sequence_path: path.to_vec(),
                            track_id: track.id,
                        }
                        .item(item.id);
                        let child = match item.content {
                            VideoItemContent::FoldedSequence(r) => Some((item.id, r.sequence_id)),
                            _ => None,
                        };
                        emit(addr, ItemRef::Video(item), enabled, child);
                    }
                }
            }
            ClipKind::Audio => {
                for track in project.audio_tracks_for_path(path).into_iter().flatten() {
                    let track_enabled = parent_enabled && track.enabled;
                    for item in &track.items {
                        let enabled = track_enabled && item.enabled;
                        let addr = TrackAddress::Audio {
                            sequence_path: path.to_vec(),
                            track_id: track.id,
                        }
                        .item(item.id);
                        let child = match &item.source {
                            AudioSource::FoldedSequence(r) => Some((item.id, r.sequence_id)),
                            _ => None,
                        };
                        emit(addr, ItemRef::Audio(item), enabled, child);
                    }
                }
            }
            _ => {}
        }
    }

    let mut output = Vec::new();
    for track in &project.comment_tracks {
        for item in &track.items {
            let addr = TrackAddress::Comment { track_id: track.id }.item(item.id);
            if include(&addr, ItemRef::Comment(item), track.enabled) {
                push_presentation(project, addr, ItemRef::Comment(item), track.enabled, &mut output);
            }
        }
    }
    for track in &project.caption_tracks {
        for item in &track.items {
            let addr = TrackAddress::Caption { track_id: track.id }.item(item.id);
            if include(&addr, ItemRef::Caption(item), track.enabled) {
                push_presentation(project, addr, ItemRef::Caption(item), track.enabled, &mut output);
            }
        }
    }
    walk_sequence(project, ClipKind::Video, &[], true, &mut include, &mut output);
    walk_sequence(project, ClipKind::Audio, &[], true, &mut include, &mut output);
    output
}

fn push_presentation<'a>(
    project: &'a Project,
    address: ClipAddress,
    item: ItemRef<'a>,
    enabled: bool,
    output: &mut Vec<Presentation<'a>>,
) {
    let (local_start, local_end) = item.times();
    let (projected_start, projected_end) = if address.sequence_path().is_empty() {
        (local_start, local_end)
    } else {
        let Some(times) = project.projected_item_times(&address) else {
            return;
        };
        times
    };
    let file_label = |path: &Path, fallback: &str| {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| fallback.to_owned())
    };
    let (source_kind, label, state) = match item {
        ItemRef::Comment(i) => ("comment", i.text.clone(), json!({ "text": i.text, "color": i.color })),
        ItemRef::Caption(i) => ("caption", i.text.clone(), json!({ "text": i.text })),
        ItemRef::Video(i) => {
            let kind = video_source_kind(&i.content);
            (
                kind,
                file_label(i.source_path(), kind),
                json!({
                    "playback_speed": exact(i.playback_speed),
                    "repeat_strategy": i.repeat_strategy,
                    "content": kind,
                }),
            )
        }
        ItemRef::Audio(i) => {
            let kind = audio_source_kind(&i.source);
            (
                kind,
                file_label(i.file.path(), kind),
                json!({
                    "enabled": i.enabled,
                    "gain": i.gain,
                    "playback_speed": exact(i.playback_speed),
                    "repeat_strategy": i.repeat_strategy,
                }),
            )
        }
    };
    output.push(Presentation {
        summary: ClipSummary {
            address,
            label,
            source_kind: source_kind.to_string(),
            asset_path: item.asset().map(|a| a.path().to_string_lossy().into_owned()),
            project_file: match item {
                ItemRef::Video(i) => i.project_text_path().map(str::to_owned),
                _ => None,
            },
            enabled,
            local: time_span(project, local_start, local_end),
            projected: time_span(project, projected_start, projected_end),
            state,
        },
        projected_start,
        projected_end,
        item,
    });
}

fn video_source_kind(content: &VideoItemContent) -> &'static str {
    match content {
        VideoItemContent::Media => "media",
        VideoItemContent::Image => "image",
        VideoItemContent::Gif => "gif",
        VideoItemContent::AnimatedImage => "animated_image",
        VideoItemContent::Svg => "svg",
        VideoItemContent::Pdf(_) => "pdf",
        VideoItemContent::Manim(_) => "manim",
        VideoItemContent::Ebi(_) => "ebi",
        VideoItemContent::Blender(_) => "blender",
        VideoItemContent::LayeredImage(_) => "layered_image",
        VideoItemContent::Text(_) => "text",
        VideoItemContent::Shape(_) => "shape",
        VideoItemContent::Paint(_) => "paint",
        VideoItemContent::Background(_) => "background",
        VideoItemContent::Obj(_) => "obj",
        VideoItemContent::Gaussian(_) => "ply",
        VideoItemContent::FoldedSequence(_) => "folded_sequence",
        VideoItemContent::Live(_) => "live",
    }
}

fn audio_source_kind(source: &AudioSource) -> &'static str {
    match source {
        AudioSource::Media => "media",
        AudioSource::FoldedSequence(_) => "folded_sequence",
        AudioSource::Tts(_) => "tts",
        AudioSource::Generator(_) => "generator",
        AudioSource::Live(_) => "live",
    }
}
