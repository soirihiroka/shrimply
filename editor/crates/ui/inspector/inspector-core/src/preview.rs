use crate::{InspectorTarget, transition::Selected};
use shrimply_audio_engine::waveform;
use shrimply_project_document::project::{
    AudioItem, AudioSource, AudioTrack, CanvasSize, Color, ItemKind, ItemRef, Project, Time,
    TransitionSide, VideoItem, VideoItemContent, VideoTrack, VisualTransitionKind,
};
use shrimply_property_model::timeline_value::TimelineValue;

pub const CATEGORY: &str = "preview";

pub fn media_kind(target: &InspectorTarget) -> Option<ItemKind> {
    match target {
        InspectorTarget::Item(item) | InspectorTarget::Transition { item, .. } => Some(item.kind()),
        InspectorTarget::Track(track) => Some(track.kind()),
        _ => None,
    }
}

pub const CARDS: [(&str, Color<u8>); 2] = [
    ("A", Color::new(41, 78, 166, 255)),
    ("B", Color::new(175, 57, 88, 255)),
];

pub fn transition_duration(project: &Project, target: &InspectorTarget) -> Option<Time> {
    let InspectorTarget::Transition { item, side } = target else {
        return None;
    };
    Some(Selected::resolve(project.item(item)?, *side)?.duration())
}

pub fn audio_levels(project: &Project, target: &InspectorTarget, time: Time) -> Option<[f32; 2]> {
    let InspectorTarget::Transition { item, side } = target else {
        return None;
    };
    let selected = Selected::resolve(project.item(item)?, *side)?;
    let duration = selected.duration();
    let time = time.min(duration);
    Some(match selected {
        Selected::Audio(t) => {
            let gain = panko_media::audio_transition_gain(
                Time::ZERO,
                duration,
                [(*side, duration, t.interpolation)],
                time,
            );
            match side {
                TransitionSide::Intro => [1., gain],
                TransitionSide::Outro => [gain, 1.],
            }
        }
        Selected::AudioCut(t) => {
            let progress = panko_core::time_ratio_f64(time, duration) as f32;
            panko_media::audio_clip_transition_gains(t.curve, progress).into()
        }
        _ => return None,
    })
}

fn drawing_card(
    canvas: CanvasSize,
    end: Time,
    center: panko::Vec2,
    side: TransitionSide,
) -> VideoItem {
    use shrimply_project_document::project::{PaintDrawing, PaintPoint, PaintStroke};
    let mut item = VideoItem::paint_item(canvas, Time::ZERO, end);
    let VideoItemContent::Paint(paint) = &mut item.content else {
        unreachable!()
    };
    let unit = canvas.width.min(canvas.height) as f32 / 24.;
    let stroke = |path: &[(f32, f32)]| {
        PaintStroke::new(
            path.iter()
                .map(|&(x, y)| PaintPoint {
                    position: center + panko::vec2(x, y) * unit,
                    pressure: None,
                })
                .collect(),
            1.,
            1,
        )
    };
    let strokes = match side {
        TransitionSide::Outro => vec![
            stroke(&[(-3., 4.), (0., -4.), (3., 4.)]),
            stroke(&[(-2., 1.), (2., 1.)]),
        ],
        TransitionSide::Intro => vec![
            stroke(&[(-2., -4.), (-2., 4.)]),
            stroke(&[(-2., -4.), (1., -4.), (3., -2.), (1., 0.), (-2., 0.)]),
            stroke(&[(-2., 0.), (1., 0.), (3., 2.), (1., 4.), (-2., 4.)]),
        ],
    };
    paint.stroke.width = TimelineValue::new_const(unit);
    paint.drawing = TimelineValue::new_const(PaintDrawing {
        strokes,
        ..Default::default()
    });
    item
}

fn showcase(project: &Project, selected: Selected<'_>, side: TransitionSide) -> Option<Project> {
    let canvas = project.canvas_size;
    let duration = selected.duration();
    let mut demo = Project {
        canvas_size: canvas,
        fps: project.fps,
        ..Default::default()
    };
    // Hold B through the exclusive end when the transport is parked there.
    let end = duration.saturating_add(project.frame_step());
    let size = panko::vec2(canvas.width as f32, canvas.height as f32);
    let [mut a, mut b] = CARDS.map(|(letter, color)| {
        let mut item = VideoItem::text_item(canvas, Time::ZERO, end);
        let VideoItemContent::Text(text) = &mut item.content else {
            unreachable!()
        };
        text.text = TimelineValue::new_const(letter.to_owned());
        text.font_size = TimelineValue::new_const(size.min_element() * 0.46);
        text.font_weight = TimelineValue::new_const(800.);
        text.background_color = TimelineValue::new_const(color);
        text.background_padding = TimelineValue::new_const(size * 0.75);
        item
    });
    let track = |items: Vec<VideoItem>| VideoTrack {
        items: items.into(),
        ..Default::default()
    };
    demo.video_tracks = match selected {
        Selected::VideoCut(t) => {
            let cut = panko_media::clip_transition_half_duration(duration);
            a.end = cut;
            b.start = cut;
            a.transitions.to_next = Some(shrimply_project_document::VisualClipTransition {
                target_item_id: b.id,
                ..*t
            });
            vec![track(vec![a, b])]
        }
        Selected::Video(t) => {
            let (mut base, mut active, x) = match side {
                TransitionSide::Intro => {
                    b.transitions.intro = Some(t.clone());
                    (a, b, 0.75)
                }
                TransitionSide::Outro => {
                    a.end = duration;
                    a.transitions.outro = Some(t.clone());
                    (b, a, 0.25)
                }
            };
            // Vector effects animate the paths alone. Keep the letters apart
            // so an opaque text background cannot hide the reveal.
            if shrimply_visual_core::generated::transition(&active, Time::ZERO, false).is_some() {
                let center = size * panko::vec2(x, 0.5);
                base.transform.position = TimelineValue::new_const(size - center);
                if t.kind == VisualTransitionKind::Drawing {
                    active = VideoItem {
                        transitions: active.transitions,
                        ..drawing_card(canvas, active.end, center, side)
                    };
                } else if let VideoItemContent::Text(text) = &mut active.content {
                    active.transform.position = TimelineValue::new_const(center);
                    text.background_color = TimelineValue::new_const(Color::<u8>::TRANSPARENT);
                    if t.kind == VisualTransitionKind::Morph {
                        let name = if side == TransitionSide::Intro {
                            "Clip B"
                        } else {
                            "Clip A"
                        };
                        text.text = TimelineValue::new_const(name.to_owned());
                        text.font_size = TimelineValue::new_const(size.min_element() * 0.13);
                    }
                }
            }
            vec![track(vec![base]), track(vec![active])]
        }
        _ => return None,
    };
    Some(demo)
}

/// Keep the project assets available to embedded sources, but give the media
/// its own clock and default presentation, independent of the timeline edit.
pub fn source_project(
    project: &Project,
    target: &InspectorTarget,
    ebi_duration: Option<Time>,
) -> Option<Project> {
    if let InspectorTarget::Transition { item, side } = target {
        return showcase(
            project,
            Selected::resolve(project.item(item)?, *side)?,
            *side,
        );
    }
    let InspectorTarget::Item(address) = target else {
        return None;
    };
    let item = project.item(address)?;
    let mut source = Project {
        fps: project.fps,
        canvas_size: project.canvas_size,
        text_files: project.text_files.clone(),
        asset_files: project.asset_files.clone(),
        asset_source_revision: project.asset_source_revision,
        project_http_assets: project.project_http_assets.clone(),
        captured_http_assets: project.captured_http_assets.clone(),
        ..Default::default()
    };
    let mut sequence_duration = |id| {
        let duration = project.folded_sequence(id)?.duration();
        source
            .folded_sequences
            .clone_from(&project.folded_sequences);
        Some(duration)
    };
    let duration = |natural: Time| {
        if natural > Time::ZERO {
            natural
        } else {
            let (start, end) = item.times();
            end.saturating_sub(start)
        }
    };
    match item {
        ItemRef::Video(video) => {
            let natural = match &video.content {
                VideoItemContent::FoldedSequence(reference) => {
                    sequence_duration(reference.sequence_id)?
                }
                VideoItemContent::Ebi(_) => ebi_duration.unwrap_or(video.source_duration),
                _ => video.source_duration,
            };
            if video.is_media() && video.source_width > 0 && video.source_height > 0 {
                source.canvas_size = CanvasSize {
                    width: video.source_width,
                    height: video.source_height,
                };
            }
            let mut media = VideoItem {
                end: duration(natural),
                source_duration: natural,
                content: video.content.clone(),
                source_width: video.source_width,
                source_height: video.source_height,
                file: video.file.clone(),
                track_id: video.track_id,
                ..Default::default()
            };
            let canvas = source.canvas_size;
            media.transform = match &mut media.content {
                VideoItemContent::Obj(_) => {
                    // Objects and lighting are the scene itself.
                    media.modifiers = video
                        .modifiers
                        .iter()
                        .filter(|m| {
                            matches!(
                                m.effect,
                                shrimply_visual_modifiers::ModifierEffect::Scene3d(_)
                            )
                        })
                        .cloned()
                        .collect();
                    VideoItem::obj_scene_item(canvas, Time::ZERO, media.end).transform
                }
                VideoItemContent::Shape(_) => {
                    VideoItem::shape_item(canvas, Time::ZERO, media.end).transform
                }
                VideoItemContent::Text(_) => {
                    VideoItem::text_item(canvas, Time::ZERO, media.end).transform
                }
                VideoItemContent::Ebi(ebi) => {
                    ebi.connections = Default::default();
                    shrimply_project_document::project::Transform::fill(canvas)
                }
                _ => media.natural_transform(canvas),
            };
            source.video_tracks.push(VideoTrack {
                items: vec![media].into(),
                ..Default::default()
            });
        }
        ItemRef::Audio(audio) => {
            let mut media = audio.source_builder().id(audio.id).build();
            if let AudioSource::FoldedSequence(reference) = &audio.source {
                media.source_duration = sequence_duration(reference.sequence_id)?;
            }
            media.end = duration(media.source_duration);
            source.audio_tracks.push(AudioTrack {
                items: vec![media].into(),
                ..Default::default()
            });
        }
        _ => return None,
    }
    Some(source)
}

/// The timeline range is clipped by each parent sequence. The two source
/// offsets preserve playback direction, including reversed sequence hosts.
#[derive(Clone, Copy, PartialEq)]
pub struct WaveformClip {
    pub id: uuid::Uuid,
    pub range: [Time; 2],
    offsets: [Time; 2],
    density: u32,
}

impl WaveformClip {
    pub fn resolve(
        project: &Project,
        target: &InspectorTarget,
        item: &AudioItem,
        range: [Time; 2],
    ) -> Option<Self> {
        if !waveform::supports(item) {
            return None;
        }
        let path = match target {
            InspectorTarget::Item(_) => &[][..],
            InspectorTarget::Track(track) => track.sequence_path(),
            _ => return None,
        };
        let [start, end] = range.map(|time| {
            project
                .timeline_time_to_sequence_path(ItemKind::Audio, path, time)
                .map(|time| time.saturating_sub(item.start))
        });
        Some(Self {
            id: item.id,
            range,
            offsets: [start?, end?],
            density: waveform::chunks_per_second(project.fps),
        })
    }

    pub fn bin_span(self, len: usize) -> [f32; 2] {
        let [a, b] = self.offsets;
        let limit = len.saturating_sub(1) as f64;
        let density = f64::from(self.density);
        let to_bin = |time: Time| (time.as_secs_f64() * density).clamp(0.0, limit) as f32;
        [to_bin(a), to_bin(b)]
    }
}

pub fn track_range(
    project: &Project,
    track: &shrimply_project_document::project::TrackAddress,
) -> Option<[Time; 2]> {
    let (start, end) = project
        .projected_track_items(track)?
        .map(|(_, times)| times)
        .reduce(|(start, end), (next_start, next_end)| {
            (start.min(next_start), end.max(next_end))
        })?;
    Some([start, end])
}

pub fn preview_item<'a>(
    project: &'a Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<(ItemRef<'a>, (Time, Time))> {
    match target {
        InspectorTarget::Item(address) => {
            let item = project.item(address)?;
            Some((item, item.times()))
        }
        InspectorTarget::Track(track) => project
            .projected_track_items(track)?
            .min_by_key(|(_, (start, end))| (!(position >= *start && position < *end), *start)),
        _ => None,
    }
}

pub fn text(item: ItemRef<'_>) -> Option<&str> {
    let text = match item {
        ItemRef::Caption(item) => &item.text,
        ItemRef::Comment(item) => &item.text,
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}
