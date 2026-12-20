use super::import::*;
use super::items::{self, ItemKey, TrackKind};
use crate::project::{
    AudioItem, AudioTrack, Project, ResolvedTransform, Time, Transform, VideoItem, VideoTrack,
};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone)]
pub struct ImportPreview {
    pub start: Time,
    pub end: Time,
    pub video_streams: usize,
    pub audio_streams: usize,
    pub video_base: usize,
    pub audio_base: usize,
    pub virtual_tracks: Vec<(TrackKind, usize)>,
    pub collision_mode: items::DragCollisionMode,
}

pub(crate) fn import_range(project: &Project, start: Time, duration: Time) -> (Time, Time) {
    let step = project.frame_step();
    let start = start.max(Time::ZERO).snapped(step);
    let end = start
        .saturating_add(duration)
        .snapped(step)
        .max(start.saturating_add(step));
    (start, end)
}

pub fn preview(
    project: &Project,
    placement: crate::import_queue::Placement,
    duration: Time,
    video_streams: usize,
    audio_streams: usize,
) -> ImportPreview {
    let crate::import_queue::Placement {
        start,
        target,
        collision,
    } = placement;
    let (start, end) = import_range(project, start, duration);
    let collision_mode = match target {
        items::NewItemTarget::Automatic => items::DragCollisionMode::NewTrack,
        items::NewItemTarget::AtY(_) => collision,
    };
    let group = |kind, stream_count| items::NewItemGroup {
        kind,
        footprint: (0..stream_count)
            .map(|track_offset| items::TrackFootprintItem {
                track_offset,
                start,
                end,
            })
            .collect(),
    };
    let video_items = group(TrackKind::Video, video_streams);
    let audio_items = group(TrackKind::Audio, audio_streams);
    let video = items::place_new_items(project, &video_items, target, collision_mode);
    let audio = if video_streams > 0 && audio_streams > 0 {
        items::place_new_items_at_base(project, &audio_items, video.base, collision_mode)
    } else {
        items::place_new_items(project, &audio_items, target, collision_mode)
    };
    let virtual_tracks = video
        .new_tracks
        .map(|i| (TrackKind::Video, i))
        .chain(audio.new_tracks.map(|i| (TrackKind::Audio, i)))
        .collect();

    ImportPreview {
        start,
        end,
        video_streams,
        audio_streams,
        video_base: video.base,
        audio_base: audio.base,
        virtual_tracks,
        collision_mode,
    }
}

fn insert_imported<T: items::TimelineTrack>(
    tracks: &mut [T],
    track_index: usize,
    item: T::Item,
    preview: &ImportPreview,
) -> ItemKey {
    let items = tracks[track_index].items_mut();
    if preview.collision_mode == items::DragCollisionMode::Overwrite {
        items::overwrite_items(items, preview.start, preview.end);
    }
    ItemKey {
        kind: T::KIND,
        track_index,
        item_index: items::insert_sorted(items, item),
    }
}

fn prepare_tracks(project: &mut Project, preview: &ImportPreview) {
    for &(kind, index) in &preview.virtual_tracks {
        match kind {
            TrackKind::Video if index <= project.video_tracks.len() => {
                project.video_tracks.insert(index, VideoTrack::default());
            }
            TrackKind::Audio if index <= project.audio_tracks.len() => {
                project.audio_tracks.insert(index, AudioTrack::default());
            }
            _ => {}
        }
    }
}

pub(crate) fn place_sequence(
    project: &mut Project,
    sequence_id: uuid::Uuid,
    preview: &ImportPreview,
) -> Vec<ItemKey> {
    let (video, audio) = items::sequence_clips(
        project,
        project
            .folded_sequence(sequence_id)
            .expect("validated sequence"),
        preview.start,
        preview.end,
    );
    prepare_tracks(project, preview);
    let mut selection = Vec::new();
    if let Some(item) = video {
        selection.push(insert_imported(
            &mut project.video_tracks,
            preview.video_base,
            item,
            preview,
        ));
    }
    if let Some(item) = audio {
        selection.push(insert_imported(
            &mut project.audio_tracks,
            preview.audio_base,
            item,
            preview,
        ));
    }
    selection
}

pub fn apply(project: &mut Project, info: &MediaInfo, preview: &ImportPreview) -> ImportResult {
    prepare_tracks(project, preview);
    let mut selection = Vec::with_capacity(preview.video_streams + preview.audio_streams);
    let group_id = Some(items::next_group_id(project));
    let repeat_strategy = repeat_strategy_for_import(info);
    for stream_index in 0..preview.video_streams {
        let track_index = preview.video_base + stream_index;
        let source_size = info
            .video_sizes
            .get(stream_index)
            .copied()
            .filter(|s| s.x > 0 && s.y > 0);
        let transform = if matches!(
            info.visual_kind,
            Some(VisualMediaKind::Obj | VisualMediaKind::Gaussian)
        ) {
            Transform::from_resolved(ResolvedTransform::IDENTITY)
        } else {
            source_size
                .map(|s| Transform::natural_size(project.canvas_size, s.x, s.y))
                .unwrap_or_else(|| Transform::fill(project.canvas_size))
        };
        let source_size = source_size.unwrap_or_default();
        let sample_method = if matches!(info.visual_kind, Some(VisualMediaKind::LayeredImage)) {
            TimelineValue::new_const(shrimply_property_model::VideoSampleMethod::Nearest)
        } else {
            Default::default()
        };
        let item = VideoItem {
            start: preview.start,
            end: preview.end,
            source_duration: info.duration,
            repeat_strategy,
            transform: transform.clone(),
            default_transform: Some(transform),
            modifiers: modifiers_for_import(info),
            sample_method,
            source_width: source_size.x,
            source_height: source_size.y,
            content: video_content_for_import(info),
            group_id,
            track_id: stream_index as u32,
            file: info.source.clone(),
            ..VideoItem::default()
        };
        selection.push(insert_imported(
            &mut project.video_tracks,
            track_index,
            item,
            preview,
        ));
    }

    for stream_index in 0..preview.audio_streams {
        let track_index = preview.audio_base + stream_index;
        let item = AudioItem::builder(preview.start, preview.end)
            .gain_db(0.0)
            .source_duration(info.duration)
            .repeat_strategy(repeat_strategy)
            .group_id(group_id)
            .track_id(stream_index as u32)
            .file(info.source.clone())
            .build();
        selection.push(insert_imported(
            &mut project.audio_tracks,
            track_index,
            item,
            preview,
        ));
    }

    ImportResult {
        selection,
        video: preview.video_streams > 0,
        audio: preview.audio_streams > 0,
        captions: false,
    }
}
