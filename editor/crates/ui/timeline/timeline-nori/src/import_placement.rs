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
    duration: Time,
    video_streams: usize,
    audio_streams: usize,
    start: Time,
    target: items::NewItemTarget,
    collision_mode: items::DragCollisionMode,
) -> ImportPreview {
    let (start, end) = import_range(project, start, duration);
    let collision_mode = match target {
        items::NewItemTarget::Automatic => items::DragCollisionMode::NewTrack,
        items::NewItemTarget::AtY(_) => collision_mode,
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

fn insert_imported<T: items::TimelineItem>(
    items_vec: &mut Vec<T>,
    item: T,
    start: Time,
    end: Time,
    overwrite: bool,
) -> usize {
    if overwrite {
        items::overwrite_items(items_vec, start, end);
    }
    items::insert_sorted(items_vec, item)
}

pub fn apply(project: &mut Project, info: &MediaInfo, preview: &ImportPreview) -> ImportResult {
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

    let overwrite = preview.collision_mode == items::DragCollisionMode::Overwrite;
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
        let Some(track) = project.video_tracks.get_mut(track_index) else {
            continue;
        };
        let item_index = insert_imported(
            &mut track.items,
            item,
            preview.start,
            preview.end,
            overwrite,
        );
        selection.push(ItemKey {
            kind: TrackKind::Video,
            track_index,
            item_index,
        });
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
        let Some(track) = project.audio_tracks.get_mut(track_index) else {
            continue;
        };
        let item_index = insert_imported(
            &mut track.items,
            item,
            preview.start,
            preview.end,
            overwrite,
        );
        selection.push(ItemKey {
            kind: TrackKind::Audio,
            track_index,
            item_index,
        });
    }

    ImportResult {
        selection,
        video: preview.video_streams > 0,
        audio: preview.audio_streams > 0,
        captions: false,
    }
}
