use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use panko::Vec2;
use panko_core::{Fraction, Time, time_from_signed_frame};
use shrimply_audio_modifiers::{AudioModifierEffect, PanModifier};
use shrimply_media_import::interchange::{
    MediaClip, MediaTrackKind, NestedClip, apply_audio_cut_transition, apply_audio_fade,
    apply_video_cut_transition, apply_video_fade, background_item, comment_tracks,
    join_marker_text, math as ic_math, pack_lanes, push_audio_modifier, push_raster_modifier,
    solid_color_item,
};
use shrimply_project_document::{
    AudioItem, AudioTrack, BackgroundGenerator, ClipMarker, Color, CommentItem, FoldedSequence,
    FontFamily, Interpolation, ResolvedTransform, TextItem, Transform, TransitionSide, VideoItem,
    VisualSource, VisualTrack,
};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_visual_modifiers::{
    RasterModifierEffect, VisitTimelines,
    crop::{CropEdges, CropModifier},
};
use uuid::Uuid;

use super::math::{tick_time, timebase_frame_rate};
use super::*;

pub(super) fn parse(path: &Path, root: Node<'_, '_>) -> Result<ImportResult, String> {
    if !root.has_tag_name("xmeml") {
        return Err("Expected a legacy Final Cut Pro XML (xmeml) document".into());
    }

    let mut sequences = root.descendants().filter(|node| {
        node.has_tag_name("sequence")
            && child(*node, "media").is_some()
            && !node.ancestors().skip(1).any(|ancestor| {
                ancestor.has_tag_name("sequence") || ancestor.has_tag_name("clipitem")
            })
    });
    let sequence = sequences
        .next()
        .ok_or("The XML contains no timeline sequence")?;
    let mut warnings = BTreeSet::new();
    if sequences.next().is_some() {
        warnings.insert(
            "The XML contains multiple sequences. Only the first sequence was imported.".into(),
        );
    }

    let settings = at(
        sequence,
        &["media", "video", "format", "samplecharacteristics"],
    );
    let fps = rate(sequence)
        .or_else(|| settings.and_then(rate))
        .ok_or("The XML sequence has no usable frame rate")?;
    let canvas = settings.and_then(|settings| {
        Some(CanvasSize {
            width: number(settings, "width")?,
            height: number(settings, "height")?,
        })
    });
    let mut project = project(path, text(sequence, "name"), fps, canvas, &mut warnings)?;

    let files = root
        .descendants()
        .filter(|node| node.has_tag_name("file") && text(*node, "pathurl").is_some())
        .filter_map(|node| Some((node.attribute("id")?, node)))
        .collect();
    let mut context = Context {
        path,
        canvas: project.canvas_size,
        files,
        links: collect_link_groups(sequence),
        folded_sequences: Vec::new(),
        warnings: &mut warnings,
    };
    let main = context.import_sequence(sequence, fps)?;
    project.video_tracks = main.video_tracks;
    project.audio_tracks = main.audio_tracks;
    project.comment_tracks = main.comment_tracks;
    project.folded_sequences = context.folded_sequences;
    if project.video_tracks.is_empty() && project.audio_tracks.is_empty() {
        return Err("The XML sequence has no video or audio tracks".into());
    }
    project.normalize_clip_transitions();
    project.prune_folded_sequences();
    document(project, warnings)
}

enum ParsedItem {
    Video(Box<VideoItem>),
    Audio(Box<AudioItem>),
}

impl ParsedItem {
    fn range(&self) -> Range<Time> {
        match self {
            Self::Video(v) => v.start..v.end,
            Self::Audio(a) => a.start..a.end,
        }
    }
}

struct TrackTransition {
    cut_at: Time,
    duration: Time,
    name: String,
    edge: Option<TransitionSide>,
}

struct Context<'a, 'input, 'w> {
    path: &'a Path,
    canvas: CanvasSize,
    files: HashMap<&'a str, Node<'a, 'input>>,
    links: HashMap<&'a str, u64>,
    folded_sequences: Vec<FoldedSequence>,
    warnings: &'w mut BTreeSet<String>,
}

impl<'a, 'input> Context<'a, 'input, '_> {
    fn import_sequence(
        &mut self,
        sequence: Node<'a, 'input>,
        fallback_fps: Fraction,
    ) -> Result<FoldedSequence, String> {
        let fps = rate(sequence).unwrap_or(fallback_fps);
        let step = time_from_signed_frame(1, fps).ok_or("Invalid XML frame rate")?;
        let mut video_tracks = Vec::new();
        let mut audio_tracks = Vec::new();

        for (tag, kind) in [
            ("video", MediaTrackKind::Video),
            ("audio", MediaTrackKind::Audio),
        ] {
            let tracks = at(sequence, &["media", tag])
                .into_iter()
                .flat_map(|media| children(media, "track"));
            for track in tracks {
                if matches!(kind, MediaTrackKind::Audio)
                    && track.attribute("premiereTrackType") == Some("Stereo")
                    && track.attribute("totalExplodedTrackCount") == Some("2")
                    && track.attribute("currentExplodedTrackIndex") == Some("1")
                {
                    continue;
                }
                let enabled = !text(track, "enabled").is_some_and(is_false);
                let entries: Vec<_> = track
                    .children()
                    .filter(|node| {
                        matches!(
                            node.tag_name().name(),
                            "clipitem" | "transitionitem" | "generatoritem" | "title"
                        )
                    })
                    .collect();
                let mut items = Vec::new();
                let mut transitions = Vec::new();
                for (index, &entry) in entries.iter().enumerate() {
                    let previous = index.checked_sub(1).and_then(|i| entries.get(i)).copied();
                    let next = entries.get(index + 1).copied();
                    match entry.tag_name().name() {
                        "clipitem" => {
                            if let Some(item) = self.clip(entry, kind, fps, previous, next)? {
                                items.push(item);
                            }
                        }
                        "generatoritem" | "title" if kind == MediaTrackKind::Video => {
                            if let Some(item) = self.generator(entry, fps, previous, next) {
                                items.push(ParsedItem::Video(Box::new(item)));
                            }
                        }
                        "transitionitem" => {
                            if let Some(tr) = parse_transition(entry, fps, previous, next) {
                                transitions.push(tr);
                            }
                        }
                        _ => {
                            self.warnings
                                .insert("Unsupported XML generators were omitted.".into());
                        }
                    }
                }
                let (lanes, overflowed) =
                    pack_lanes(items.into_iter().map(|i| (i.range(), i)).collect());
                if overflowed {
                    self.warnings
                        .insert("Overlapping clips were placed on adjacent tracks.".into());
                }
                match kind {
                    MediaTrackKind::Video => {
                        for lane in lanes {
                            let mut track_items: Vec<VideoItem> = lane
                                .into_iter()
                                .map(|i| match i {
                                    ParsedItem::Video(v) => *v,
                                    ParsedItem::Audio(_) => unreachable!(),
                                })
                                .collect();
                            apply_video_transitions(
                                &mut track_items,
                                &transitions,
                                self.canvas,
                                step,
                            );
                            video_tracks.push(VisualTrack {
                                enabled,
                                items: track_items.into(),
                                ..VisualTrack::default()
                            });
                        }
                    }
                    MediaTrackKind::Audio => {
                        for lane in lanes {
                            let mut track_items: Vec<AudioItem> = lane
                                .into_iter()
                                .map(|i| match i {
                                    ParsedItem::Audio(a) => *a,
                                    ParsedItem::Video(_) => unreachable!(),
                                })
                                .collect();
                            apply_audio_transitions(&mut track_items, &transitions, step);
                            audio_tracks.push(AudioTrack {
                                enabled,
                                items: track_items.into(),
                                ..AudioTrack::default()
                            });
                        }
                    }
                }
            }
        }

        let seq_comments = parse_sequence_markers(sequence, fps);
        let comment_tracks = comment_tracks(seq_comments, step);
        Ok(FoldedSequence {
            name: text(sequence, "name").unwrap_or_default().into(),
            id: Uuid::new_v4(),
            comment_tracks,
            video_tracks,
            audio_tracks,
        })
    }

    fn clip(
        &mut self,
        node: Node<'a, 'input>,
        kind: MediaTrackKind,
        fps: Fraction,
        previous: Option<Node<'a, 'input>>,
        next: Option<Node<'a, 'input>>,
    ) -> Result<Option<ParsedItem>, String> {
        let name = text(node, "name").unwrap_or("Unnamed clip");
        if child(node, "multiclip").is_some() {
            self.warnings
                .insert("XML multicam clips were omitted.".into());
            return Ok(None);
        }
        let Some((start, end, head_trim)) = placement(node, fps, previous, next) else {
            self.warnings
                .insert(format!("Skipped {name}: invalid timeline range."));
            return Ok(None);
        };
        let enabled = !text(node, "enabled").is_some_and(is_false);
        let group_id = node
            .attribute("id")
            .and_then(|id| self.links.get(id).copied());
        let source_rate = rate(node).unwrap_or(fps);

        if let Some(nested_seq) = child(node, "sequence") {
            let folded = self.import_sequence(nested_seq, source_rate)?;
            let duration = folded.duration();
            if duration <= Time::ZERO {
                return Ok(None);
            }
            let seq_id = folded.id;
            self.folded_sequences.push(folded);
            let source_offset =
                time_from_signed_frame(number(node, "in").unwrap_or(0), source_rate)
                    .unwrap_or(Time::ZERO)
                    .saturating_add(head_trim)
                    .max(Time::ZERO);
            let nested = NestedClip {
                sequence_id: seq_id,
                range: start..end,
                source_offset,
                source_duration: duration,
            };
            return Ok(Some(match kind {
                MediaTrackKind::Video => {
                    let mut item = nested.video(self.canvas);
                    item.group_id = group_id;
                    item.visibility = TimelineValue::new_const(enabled.into());
                    apply_xmeml_video_properties(
                        node,
                        source_rate,
                        self.canvas,
                        &mut item,
                        self.warnings,
                    );
                    ParsedItem::Video(Box::new(item))
                }
                MediaTrackKind::Audio => {
                    let mut item = nested.audio();
                    item.group_id = group_id;
                    item.enabled = enabled;
                    apply_xmeml_audio_properties(node, source_rate, &mut item, self.warnings);
                    ParsedItem::Audio(Box::new(item))
                }
            }));
        }

        let Some(file) = child(node, "file") else {
            self.warnings
                .insert(format!("Skipped {name}: no file reference."));
            return Ok(None);
        };
        let file = if text(file, "pathurl").is_some() {
            file
        } else {
            file.attribute("id")
                .and_then(|id| self.files.get(id).copied())
                .unwrap_or(file)
        };
        let Some(reference) = text(file, "pathurl") else {
            self.warnings
                .insert(format!("Skipped {name}: no media path."));
            return Ok(None);
        };
        let path = match resolve_media_path(self.path, reference) {
            Ok(path) => path,
            Err(error) => {
                self.warnings.insert(error);
                return Ok(None);
            }
        };
        warn_if_offline(&path, self.warnings);
        let source_rate = rate(node).or_else(|| rate(file)).unwrap_or(fps);
        let source_offset = number(node, "pproTicksIn")
            .map(tick_time)
            .or_else(|| time_from_signed_frame(number(node, "in").unwrap_or_default(), source_rate))
            .unwrap_or_default()
            .saturating_add(head_trim)
            .max(Time::ZERO);
        let source_duration = number(file, "duration")
            .and_then(|frames| time_from_signed_frame(frames, rate(file).unwrap_or(source_rate)))
            .filter(|duration| *duration > Time::ZERO);
        let stream = at(node, &["sourcetrack", "trackindex"])
            .and_then(|n| n.text()?.trim().parse::<u32>().ok())
            .unwrap_or(1)
            .saturating_sub(1);
        let markers = parse_clip_markers(node, source_rate);
        let speed = extract_speed(node).unwrap_or_else(|| Fraction::from(1_u64));
        let media = MediaClip {
            enabled,
            speed,
            stream,
            group_id,
            source_offset,
            source_duration,
            markers,
            ..MediaClip::new(path, start..end)
        };
        Ok(Some(match kind {
            MediaTrackKind::Video => {
                let mut item = media.video(self.canvas);
                apply_xmeml_video_properties(
                    node,
                    source_rate,
                    self.canvas,
                    &mut item,
                    self.warnings,
                );
                ParsedItem::Video(Box::new(item))
            }
            MediaTrackKind::Audio => {
                let mut item = media.audio();
                apply_xmeml_audio_properties(node, source_rate, &mut item, self.warnings);
                ParsedItem::Audio(Box::new(item))
            }
        }))
    }

    fn generator(
        &mut self,
        node: Node<'a, 'input>,
        fps: Fraction,
        previous: Option<Node<'a, 'input>>,
        next: Option<Node<'a, 'input>>,
    ) -> Option<VideoItem> {
        let (start, end, _) = placement(node, fps, previous, next)?;
        let enabled = !text(node, "enabled").is_some_and(is_false);
        let effect = child(node, "effect");
        let effect_id = effect
            .and_then(|e| text(e, "effectid"))
            .unwrap_or("")
            .to_ascii_lowercase();
        let effect_name = effect
            .and_then(|e| text(e, "name"))
            .or_else(|| text(node, "name"))
            .unwrap_or("")
            .to_ascii_lowercase();

        let mut item = if effect_id.contains("text")
            || effect_name.contains("text")
            || effect_name.contains("title")
            || node.has_tag_name("title")
        {
            let content = effect
                .and_then(|e| param_value_text(e, "str").or_else(|| param_value_text(e, "text")))
                .filter(|s| !s.trim().is_empty())?;
            let mut item = VideoItem::text_item(self.canvas, start, end);
            if let VisualSource::Text(ref mut t) = item.content {
                t.text = TimelineValue::new_const(content.to_owned());
                if let Some(effect) = effect {
                    apply_xmeml_text_style(effect, t);
                }
            }
            item
        } else if effect_id.contains("bars") || effect_name.contains("bars") {
            background_item(self.canvas, start..end, BackgroundGenerator::TestPattern)
        } else if effect_id.contains("matte")
            || effect_id.contains("slug")
            || effect_name.contains("matte")
            || effect_name.contains("color")
            || effect_name.contains("slug")
        {
            let color = effect
                .and_then(|e| param_color(e, "fillcolor").or_else(|| param_color(e, "color")))
                .unwrap_or(Color::<u8>::BLACK);
            solid_color_item(self.canvas, start..end, color)
        } else {
            self.warnings
                .insert("Unsupported XML generators were omitted.".into());
            return None;
        };
        item.visibility = TimelineValue::new_const(enabled.into());
        apply_xmeml_video_properties(node, fps, self.canvas, &mut item, self.warnings);
        Some(item)
    }
}

fn collect_link_groups<'a>(sequence: Node<'a, '_>) -> HashMap<&'a str, u64> {
    let mut groups = HashMap::new();
    let mut next_group = 1_u64;
    for clip in sequence
        .descendants()
        .filter(|n| n.has_tag_name("clipitem"))
    {
        let Some(id) = clip.attribute("id") else {
            continue;
        };
        let refs: Vec<&'a str> = children(clip, "link")
            .filter_map(|l| text(l, "linkclipref"))
            .collect();
        if refs.len() < 2 {
            continue;
        }
        let group = refs
            .iter()
            .find_map(|r| groups.get(r).copied())
            .or_else(|| groups.get(id).copied())
            .unwrap_or_else(|| {
                let g = next_group;
                next_group += 1;
                g
            });
        groups.insert(id, group);
        for r in refs {
            groups.insert(r, group);
        }
    }
    groups
}

fn parse_transition(
    node: Node<'_, '_>,
    fps: Fraction,
    previous: Option<Node<'_, '_>>,
    next: Option<Node<'_, '_>>,
) -> Option<TrackTransition> {
    let start: i64 = number(node, "start")?;
    let end: i64 = number(node, "end")?;
    if start < 0 || end <= start {
        return None;
    }
    let (_, cut_frame) = transition_cut(node)?;
    let cut_at = time_from_signed_frame(cut_frame, fps)?;
    let duration = time_from_signed_frame(end - start, fps)?;
    let name = child(node, "effect")
        .and_then(|e| text(e, "name").or_else(|| text(e, "effectid")))
        .unwrap_or("Cross Dissolve")
        .to_owned();
    let has_prev = previous
        .is_some_and(|n| matches!(n.tag_name().name(), "clipitem" | "generatoritem" | "title"));
    let has_next =
        next.is_some_and(|n| matches!(n.tag_name().name(), "clipitem" | "generatoritem" | "title"));
    let edge = match (has_prev, has_next) {
        (true, true) => None,
        (true, false) => Some(TransitionSide::Outro),
        (false, true) => Some(TransitionSide::Intro),
        (false, false) => return None,
    };
    Some(TrackTransition {
        cut_at,
        duration,
        name,
        edge,
    })
}

fn apply_video_transitions(
    items: &mut [VideoItem],
    transitions: &[TrackTransition],
    canvas: CanvasSize,
    tolerance: Time,
) {
    let near = |a: Time, b: Time| a.abs_diff(b) <= tolerance;
    for tr in transitions {
        match tr.edge {
            None => {
                if let Some(i) = items
                    .windows(2)
                    .position(|w| near(w[0].end, tr.cut_at) && near(w[1].start, tr.cut_at))
                {
                    let right_id = items[i + 1].id;
                    apply_video_cut_transition(&mut items[i], right_id, tr.duration, &tr.name);
                }
            }
            Some(TransitionSide::Outro) => {
                if let Some(item) = items.iter_mut().find(|c| near(c.end, tr.cut_at)) {
                    apply_video_fade(item, TransitionSide::Outro, tr.duration, canvas);
                }
            }
            Some(TransitionSide::Intro) => {
                if let Some(item) = items.iter_mut().find(|c| near(c.start, tr.cut_at)) {
                    apply_video_fade(item, TransitionSide::Intro, tr.duration, canvas);
                }
            }
        }
    }
}

fn apply_audio_transitions(
    items: &mut [AudioItem],
    transitions: &[TrackTransition],
    tolerance: Time,
) {
    let near = |a: Time, b: Time| a.abs_diff(b) <= tolerance;
    for tr in transitions {
        match tr.edge {
            None => {
                if let Some(i) = items
                    .windows(2)
                    .position(|w| near(w[0].end, tr.cut_at) && near(w[1].start, tr.cut_at))
                {
                    let right_id = items[i + 1].id;
                    apply_audio_cut_transition(&mut items[i], right_id, tr.duration, &tr.name);
                }
            }
            Some(TransitionSide::Outro) => {
                if let Some(item) = items.iter_mut().find(|c| near(c.end, tr.cut_at)) {
                    apply_audio_fade(item, TransitionSide::Outro, tr.duration);
                }
            }
            Some(TransitionSide::Intro) => {
                if let Some(item) = items.iter_mut().find(|c| near(c.start, tr.cut_at)) {
                    apply_audio_fade(item, TransitionSide::Intro, tr.duration);
                }
            }
        }
    }
}

fn extract_speed(node: Node<'_, '_>) -> Option<Fraction> {
    for filter in children(node, "filter") {
        if text(filter, "enabled").is_some_and(is_false) {
            continue;
        }
        let Some(effect) = child(filter, "effect") else {
            continue;
        };
        let id = text(effect, "effectid").unwrap_or("").to_ascii_lowercase();
        if id != "timeremap" {
            continue;
        }
        let raw = param_value_text(effect, "speed")
            .and_then(|s| s.parse::<Fraction>().ok())
            .filter(|f| panko_core::fraction_is_finite(*f))
            .unwrap_or_else(|| Fraction::from(100_u64));
        let reverse = param_value_text(effect, "reverse").is_some_and(is_true);
        let speed = raw / Fraction::from(100_u64);
        return Some(if reverse && speed > panko_core::FRACTION_ZERO {
            -speed
        } else {
            speed
        });
    }
    None
}

fn apply_xmeml_video_properties(
    node: Node<'_, '_>,
    fps: Fraction,
    canvas: CanvasSize,
    item: &mut VideoItem,
    warnings: &mut BTreeSet<String>,
) {
    if let Some(mode_str) = text(node, "compositeMode").or_else(|| text(node, "compositemode")) {
        if let Some(mode) = ic_math::blend_mode_by_name(mode_str) {
            item.compositing.blend_mode = TimelineValue::new_const(mode);
        } else {
            warnings.insert(format!(
                "XML blend mode '{mode_str}' is unsupported and was imported as Normal."
            ));
        }
    }
    let clip_in = number::<i64>(node, "in").unwrap_or(0);
    let base = item
        .default_transform
        .as_ref()
        .map(Transform::fallback)
        .unwrap_or_else(|| {
            if item.source_width > 0 && item.source_height > 0 {
                ResolvedTransform::contain(canvas, item.source_width, item.source_height)
            } else {
                item.transform.fallback()
            }
        });
    let mut transform = Transform::from_resolved(base);
    let mut has_transform = false;

    for filter in children(node, "filter") {
        if text(filter, "enabled").is_some_and(is_false) {
            continue;
        }
        let Some(effect) = child(filter, "effect") else {
            continue;
        };
        let id = text(effect, "effectid").unwrap_or("").to_ascii_lowercase();
        let name = text(effect, "name").unwrap_or("").to_ascii_lowercase();
        match id.as_str() {
            "timeremap" => {}
            "basic" => {
                if let Some(scale) =
                    param_scalar_tl(effect, "scale", clip_in, fps, |v| base.scale * (v / 100.0))
                {
                    transform.scale = scale;
                    has_transform = true;
                }
                if let Some(rot) = param_scalar_tl(effect, "rotation", clip_in, fps, |v| v) {
                    transform.rotation_degrees = rot;
                    has_transform = true;
                }
                if let Some(center) = param_point_tl(effect, "center", clip_in, fps, |p| {
                    base.position + Vec2::new(p.x * canvas.width as f32, p.y * canvas.height as f32)
                }) {
                    transform.position = center;
                    has_transform = true;
                }
                if let Some(anchor) = param_point_tl(effect, "anchorpoint", clip_in, fps, |p| {
                    base.anchor
                        + Vec2::new(
                            p.x * item.source_width.max(1) as f32,
                            p.y * item.source_height.max(1) as f32,
                        )
                }) {
                    transform.anchor = anchor;
                    has_transform = true;
                }
            }
            "opacity" => {
                if let Some(op) = param_scalar_tl(effect, "opacity", clip_in, fps, |v| {
                    (v / 100.0).clamp(0.0, 1.0)
                }) {
                    item.compositing.opacity = op;
                }
            }
            "crop" => {
                let edge = |pid: &str| {
                    param_scalar_tl(effect, pid, clip_in, fps, |v| v.clamp(0.0, 99.9))
                        .unwrap_or_else(|| TimelineValue::new_const(0.0))
                };
                let edges = CropEdges {
                    top: edge("top"),
                    right: edge("right"),
                    bottom: edge("bottom"),
                    left: edge("left"),
                };
                if [&edges.top, &edges.right, &edges.bottom, &edges.left]
                    .iter()
                    .any(|v| v.has_keyframes() || v.fallback() > 0.0)
                {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Crop(CropModifier::Percentage(edges)),
                    );
                }
            }
            _ => {
                let radius =
                    param_scalar(effect, "radius").or_else(|| param_scalar(effect, "blurriness"));
                let mapped = ic_math::classify_video_filter_by_name(&name, radius, None, None);
                if let Some(mapped) = mapped {
                    push_raster_modifier(item, mapped);
                    warnings.insert(
                        "Supported XML video filters were approximated with Shrimply modifiers."
                            .into(),
                    );
                } else {
                    warnings.insert("Unsupported XML filters were omitted.".into());
                }
            }
        }
    }
    if has_transform {
        item.transform = transform;
    }
}

fn apply_xmeml_audio_properties(
    node: Node<'_, '_>,
    fps: Fraction,
    item: &mut AudioItem,
    warnings: &mut BTreeSet<String>,
) {
    let clip_in = number::<i64>(node, "in").unwrap_or(0);
    for filter in children(node, "filter") {
        if text(filter, "enabled").is_some_and(is_false) {
            continue;
        }
        let Some(effect) = child(filter, "effect") else {
            continue;
        };
        let id = text(effect, "effectid").unwrap_or("").to_ascii_lowercase();
        let name = text(effect, "name").unwrap_or("").to_ascii_lowercase();
        match id.as_str() {
            "timeremap" => {}
            "audiolevels" => {
                if let Some(level) =
                    param_scalar_tl(effect, "level", clip_in, fps, ic_math::gain_db)
                {
                    item.gain_mut_or_insert().decibels = level;
                }
            }
            "audiopan" => {
                if let Some(pan) =
                    param_scalar_tl(effect, "pan", clip_in, fps, |v| v.clamp(-1.0, 1.0))
                {
                    push_audio_modifier(
                        item,
                        AudioModifierEffect::Pan(PanModifier { position: pan }),
                    );
                }
            }
            _ => {
                let mapped = ic_math::classify_audio_filter_by_name(&name);
                if let Some(mapped) = mapped {
                    push_audio_modifier(item, mapped);
                    warnings.insert(
                        "Supported XML audio filters were approximated with Shrimply modifiers."
                            .into(),
                    );
                } else {
                    warnings.insert("Unsupported XML filters were omitted.".into());
                }
            }
        }
    }
}

fn apply_xmeml_text_style(effect: Node<'_, '_>, text_item: &mut TextItem) {
    if let Some(font) = param_value_text(effect, "fontname").filter(|s| !s.is_empty()) {
        text_item.font_families = vec![FontFamily::Local {
            name: font.to_owned(),
        }];
    }
    if let Some(size) = param_scalar(effect, "fontsize").filter(|s| *s > 0.0) {
        text_item.font_size = TimelineValue::new_const(size);
    }
    if let Some(color) = param_color(effect, "fontcolor") {
        text_item.color = TimelineValue::new_const(color);
    }
}

fn find_param<'a, 'input>(effect: Node<'a, 'input>, id: &str) -> Option<Node<'a, 'input>> {
    children(effect, "parameter").find(|p| {
        text(*p, "parameterid").is_some_and(|pid| pid.eq_ignore_ascii_case(id))
            || text(*p, "name").is_some_and(|n| n.eq_ignore_ascii_case(id))
    })
}

fn param_value_text<'a>(effect: Node<'a, '_>, id: &str) -> Option<&'a str> {
    text(find_param(effect, id)?, "value")
}

fn param_scalar(effect: Node<'_, '_>, id: &str) -> Option<f32> {
    param_value_text(effect, id)?
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

fn param_color(effect: Node<'_, '_>, id: &str) -> Option<Color<u8>> {
    let val = child(find_param(effect, id)?, "value")?;
    let chan = |name: &str, default: u8| {
        number::<f32>(val, name)
            .map(|v| v.clamp(0.0, 255.0).round() as u8)
            .unwrap_or(default)
    };
    Some(Color::<u8>::from_rgba(
        chan("red", 0),
        chan("green", 0),
        chan("blue", 0),
        chan("alpha", 255),
    ))
}

fn param_scalar_tl<U>(
    effect: Node<'_, '_>,
    id: &str,
    clip_in: i64,
    fps: Fraction,
    map: impl Fn(f32) -> U,
) -> Option<TimelineValue<U>>
where
    U: shrimply_property_model::timeline_value::TimelineValueType<
            Keyframe = shrimply_property_model::timeline_value::TimelineCurveKeyframe<U>,
        >,
{
    let param = find_param(effect, id)?;
    let mut kfs = Vec::new();
    for kf in children(param, "keyframe") {
        let Some(when) = number::<i64>(kf, "when") else {
            continue;
        };
        let Some(val) = number::<f32>(kf, "value").filter(|v| v.is_finite()) else {
            continue;
        };
        if let Some(time) = time_from_signed_frame((when - clip_in).max(0), fps) {
            kfs.push((time, map(val), Interpolation::Linear));
        }
    }
    if !kfs.is_empty() {
        return Some(ic_math::timeline_value(kfs));
    }
    let val = text(param, "value")?
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())?;
    Some(TimelineValue::new_const(map(val)))
}

fn param_point_tl(
    effect: Node<'_, '_>,
    id: &str,
    clip_in: i64,
    fps: Fraction,
    map: impl Fn(Vec2) -> Vec2,
) -> Option<TimelineValue<Vec2>> {
    let param = find_param(effect, id)?;
    let read_pt = |container: Node<'_, '_>| -> Option<Vec2> {
        let v = child(container, "value")?;
        let x = number::<f32>(v, "horiz")?;
        let y = number::<f32>(v, "vert")?;
        (x.is_finite() && y.is_finite())
            .then_some(Vec2::new(x.clamp(-10.0, 10.0), y.clamp(-10.0, 10.0)))
    };
    let mut kfs = Vec::new();
    for kf in children(param, "keyframe") {
        if let (Some(when), Some(pt)) = (number::<i64>(kf, "when"), read_pt(kf))
            && let Some(time) = time_from_signed_frame((when - clip_in).max(0), fps)
        {
            kfs.push((time, map(pt), Interpolation::Linear));
        }
    }
    if !kfs.is_empty() {
        return Some(ic_math::timeline_value(kfs));
    }
    Some(TimelineValue::new_const(map(read_pt(param)?)))
}

fn marker_color(marker: Node<'_, '_>) -> shrimply_project_document::CommentColor {
    if let Some(color) = child(marker, "color") {
        let ch = |n: &str| number::<f32>(color, n).map(|v| v.clamp(0.0, 255.0).round() as u8);
        if let (Some(r), Some(g), Some(b)) = (ch("red"), ch("green"), ch("blue")) {
            return ic_math::comment_color(Color::<u8>::from_rgb(r, g, b));
        }
    }
    shrimply_project_document::CommentColor::Yellow
}

fn marker_label(marker: Node<'_, '_>) -> String {
    join_marker_text(
        text(marker, "name").unwrap_or(""),
        text(marker, "comment").unwrap_or(""),
    )
    .unwrap_or_else(|| "Marker".to_owned())
}

fn parse_sequence_markers(sequence: Node<'_, '_>, fps: Fraction) -> Vec<CommentItem> {
    let mut out = Vec::new();
    for marker in children(sequence, "marker") {
        let Some(in_frame) = number::<i64>(marker, "in").filter(|f| *f >= 0) else {
            continue;
        };
        let out_frame = number::<i64>(marker, "out")
            .filter(|f| *f > in_frame)
            .unwrap_or(in_frame + 1);
        let (Some(start), Some(end)) = (
            time_from_signed_frame(in_frame, fps),
            time_from_signed_frame(out_frame, fps),
        ) else {
            continue;
        };
        let mut item = CommentItem::new(start, end, marker_label(marker));
        item.color = marker_color(marker);
        out.push(item);
    }
    out
}

fn parse_clip_markers(node: Node<'_, '_>, fps: Fraction) -> Vec<ClipMarker> {
    let mut out = Vec::new();
    for marker in children(node, "marker") {
        let Some(in_frame) = number::<i64>(marker, "in").filter(|f| *f >= 0) else {
            continue;
        };
        let Some(at) = time_from_signed_frame(in_frame, fps) else {
            continue;
        };
        let mut entry = ClipMarker::new(at, marker_label(marker));
        if let Some(out_frame) = number::<i64>(marker, "out").filter(|f| *f > in_frame)
            && let Some(dur) = time_from_signed_frame(out_frame - in_frame, fps)
        {
            entry.duration = dur;
        }
        entry.color = marker_color(marker);
        out.push(entry);
    }
    out
}

fn placement(
    node: Node<'_, '_>,
    fps: Fraction,
    previous: Option<Node<'_, '_>>,
    next: Option<Node<'_, '_>>,
) -> Option<(Time, Time, Time)> {
    let start = number(node, "start")?;
    let (start, head_trim) = if start == -1 {
        let transition = previous.filter(|node| node.has_tag_name("transitionitem"))?;
        let (edge, cut) = transition_cut(transition)?;
        (cut, cut.checked_sub(edge)?)
    } else {
        (start, 0)
    };
    let end = number(node, "end")?;
    let end = if end == -1 {
        let transition = next.filter(|node| node.has_tag_name("transitionitem"))?;
        transition_cut(transition)?.1
    } else {
        end
    };
    if start < 0 || end <= start {
        return None;
    }
    Some((
        time_from_signed_frame(start, fps)?,
        time_from_signed_frame(end, fps)?,
        time_from_signed_frame(head_trim, fps)?,
    ))
}

fn rate(node: Node<'_, '_>) -> Option<Fraction> {
    let node = child(node, "rate")?;
    timebase_frame_rate(
        number(node, "timebase")?,
        text(node, "ntsc").is_some_and(is_true),
    )
}

fn transition_cut(transition: Node<'_, '_>) -> Option<(i64, i64)> {
    let start: i64 = number(transition, "start")?;
    let end: i64 = number(transition, "end")?;
    if start < 0 || end < start {
        return None;
    }
    let cut = match text(transition, "alignment") {
        Some("start" | "start-black") => start,
        Some("end" | "end-black") => end,
        _ => start + (end - start) / 2,
    };
    Some((start, cut))
}
