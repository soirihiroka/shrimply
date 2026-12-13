use super::import::*;

use crate::project::{
    self, Asset, AudioItem, AudioTrack, Project, RepeatStrategy, ResolvedTransform, Time,
    Transform, VideoItem, VideoItemContent, VideoTrack, default_playback_speed,
};
use shrimply_property_model::timeline_value::*;

use super::items::{self, ItemKey, TrackKind};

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

pub(crate) fn default_video_item(
    start: Time,
    end: Time,
    source_duration: Time,
    source_width: u32,
    source_height: u32,
    transform: Transform,
    file: Asset,
) -> VideoItem {
    VideoItem {
        id: uuid::Uuid::new_v4(),
        start,
        end,
        time_offset: Time::ZERO,
        source_duration,
        playback_speed: default_playback_speed(),
        playback_fps: project::native_playback_fps(),
        frame_rate_limit: None,
        repeat_strategy: RepeatStrategy::Hold,
        stabilize_video: false,
        stabilization_method: Default::default(),
        stabilization_crop_ratio: project::default_video_stabilization_crop_ratio(),
        stabilization_first_derivative_weight:
            project::default_video_stabilization_first_derivative_weight(),
        stabilization_second_derivative_weight:
            project::default_video_stabilization_second_derivative_weight(),
        stabilization_third_derivative_weight:
            project::default_video_stabilization_third_derivative_weight(),
        mesh_flow_rows: project::default_mesh_flow_rows(),
        mesh_flow_columns: project::default_mesh_flow_columns(),
        mesh_flow_smoothing_radius: project::default_mesh_flow_smoothing_radius(),
        mesh_flow_iterations: project::default_mesh_flow_iterations(),
        mesh_flow_adaptive_weights: Default::default(),
        animation_time_offset: Time::ZERO,
        motion_blur: Default::default(),
        transform: transform.clone(),
        modifiers: Vec::new(),
        sample_method: TimelineValue::new_const(Default::default()),
        compositing: Default::default(),
        visibility: TimelineValue::new_const(TimelineBool::True),
        alpha_mask_video: None,
        transitions: Default::default(),
        svg_color_overrides: Vec::new(),
        source_width,
        source_height,
        default_transform: Some(transform),
        content: VideoItemContent::Media,
        video_generation: None,
        group_id: None,
        render_canvas_size: None,
        track_id: 0,
        file,
    }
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
    let place = |items| items::place_new_items(project, items, target, collision_mode);
    let video_items = group(TrackKind::Video, video_streams);
    let audio_items = group(TrackKind::Audio, audio_streams);
    let video = place(&video_items);
    let audio = if video_streams > 0 && audio_streams > 0 {
        items::place_new_items_at_base(project, &audio_items, video.base, collision_mode)
    } else {
        place(&audio_items)
    };
    let virtual_tracks = video
        .new_tracks
        .map(|index| (TrackKind::Video, index))
        .chain(audio.new_tracks.map(|index| (TrackKind::Audio, index)))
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
    for stream_index in 0..preview.video_streams {
        let track_index = preview.video_base + stream_index;
        let source_size = info
            .video_sizes
            .get(stream_index)
            .copied()
            .filter(|size| size.x > 0 && size.y > 0);
        let transform = if matches!(
            info.visual_kind,
            Some(VisualMediaKind::Obj | VisualMediaKind::Gaussian)
        ) {
            Transform::from_resolved(ResolvedTransform::IDENTITY)
        } else {
            source_size
                .map(|size| Transform::natural_size(project.canvas_size, size.x, size.y))
                .unwrap_or_else(|| Transform::fill(project.canvas_size))
        };
        let source_size = source_size.unwrap_or_default();
        let mut item = default_video_item(
            preview.start,
            preview.end,
            info.duration,
            source_size.x,
            source_size.y,
            transform,
            info.source.clone(),
        );
        item.repeat_strategy = repeat_strategy_for_import(info);
        item.modifiers = modifiers_for_import(info);
        if matches!(info.visual_kind, Some(VisualMediaKind::LayeredImage)) {
            item.sample_method =
                TimelineValue::new_const(shrimply_property_model::VideoSampleMethod::Nearest);
        }
        item.content = video_content_for_import(info);
        item.group_id = group_id;
        item.track_id = stream_index as u32;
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
            .source_duration(info.duration)
            .repeat_strategy(repeat_strategy_for_import(info))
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
