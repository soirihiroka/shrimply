mod math;

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::Path;

use math::{frame_time, number, range_field, rational_rate, rational_time};
use panko_core::{FRACTION_ZERO, Fraction, fraction_ratio_i128, time_from_frame};
use serde_json::Value;
use shrimply_audio_modifiers::{AudioModifierEffect, PanModifier};
use shrimply_media_import::interchange::{
    MediaClip, MediaTrackKind, NestedClip, apply_audio_cut_transition, apply_audio_fade,
    apply_video_cut_transition, apply_video_fade, background_item, comment_tracks, document,
    interchange_path, intersect_range, join_marker_text, math as ic_math, project_base,
    project_name, push_audio_modifier, range_duration, solid_color_item, warn_if_offline,
};
use shrimply_project_document::{
    AudioItem, AudioTrack, BackgroundGenerator, CanvasSize, ClipMarker, Color, CommentItem,
    FoldedSequence, Project, Time, TransitionSide, VideoItem, VisualSource, VisualTrack,
    WhiteNoise, default_playback_speed, scaled_time_delta,
};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};
use uuid::Uuid;

pub use shrimply_project_document::InterchangeDocument as ImportResult;

pub fn from_file(
    path: &Path,
    canvas_size: CanvasSize,
    fps: Fraction,
) -> Result<ImportResult, String> {
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let document = serde_json::from_str(&contents)
        .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
    from_value(&document, path, canvas_size, fps)
}

pub fn from_value(
    timeline: &Value,
    source_path: &Path,
    canvas_size: CanvasSize,
    fps: Fraction,
) -> Result<ImportResult, String> {
    require_schema(timeline, "Timeline.1")?;
    let stack = &timeline["tracks"];
    require_schema(stack, "Stack.1")?;
    let mut importer = Importer {
        base: project_base(source_path),
        canvas_size,
        fps,
        frame_step: time_from_frame(1, fps).ok_or_else(|| "invalid project FPS".to_owned())?,
        warnings: BTreeSet::new(),
        folded_sequences: Vec::new(),
        comments: Vec::new(),
    };
    let tracks = importer.composition(stack, MediaTrackKind::Video, &item_range(stack)?)?;
    let mut project = Project {
        name: project_name(timeline["name"].as_str(), source_path, "Imported OTIO"),
        canvas_size,
        fps,
        video_tracks: tracks.video_tracks,
        audio_tracks: tracks.audio_tracks,
        comment_tracks: comment_tracks(importer.comments, importer.frame_step),
        folded_sequences: importer.folded_sequences,
        ..Default::default()
    };
    project.normalize_clip_transitions();
    project.prune_folded_sequences();
    document(project, importer.warnings)
}

enum Item {
    Video(Box<VideoItem>),
    Audio(Box<AudioItem>),
}

struct ParsedTransition {
    range: Range<Time>,
    name: String,
}

struct Importer<'a> {
    base: &'a Path,
    canvas_size: CanvasSize,
    fps: Fraction,
    frame_step: Time,
    warnings: BTreeSet<String>,
    folded_sequences: Vec<FoldedSequence>,
    comments: Vec<CommentItem>,
}

impl Importer<'_> {
    fn composition(
        &mut self,
        node: &Value,
        inherited_kind: MediaTrackKind,
        trim: &Range<Time>,
    ) -> Result<FoldedSequence, String> {
        self.warn_annotations(node, false);
        self.collect_comments(node, Time::ZERO, trim)?;
        let mut result = FoldedSequence {
            name: node
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .into(),
            id: Uuid::new_v4(),
            comment_tracks: Vec::new(),
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
        };
        match schema(node) {
            Some("Stack.1") => {
                for child in children(node)? {
                    if schema(child) == Some("Track.1") {
                        self.warn_annotations(child, false);
                        let range = item_range(child)?;
                        let visible = range.start.saturating_add(trim.start)
                            ..range.end.min(range.start.saturating_add(trim.end));
                        self.collect_comments(child, Time::ZERO, &visible)?;
                        self.add_track(&mut result, child, inherited_kind, &visible)?;
                    } else {
                        self.add_track(&mut result, child, inherited_kind, trim)?;
                    }
                }
            }
            Some("Track.1") => self.add_track(&mut result, node, inherited_kind, trim)?,
            _ => unreachable!("only OTIO Stack and Track are compositions"),
        }
        if disabled(node) {
            for track in &mut result.video_tracks {
                track.enabled = false;
            }
            for track in &mut result.audio_tracks {
                track.enabled = false;
            }
        }
        Ok(result)
    }

    fn collect_comments(
        &mut self,
        node: &Value,
        origin: Time,
        trim: &Range<Time>,
    ) -> Result<(), String> {
        let Some(list) = node["markers"].as_array() else {
            return Ok(());
        };
        for entry in list {
            let Some(range) = range_field(entry, "marked_range")? else {
                continue;
            };
            let abs_start = origin.saturating_add(range.start);
            let abs_end = abs_start.saturating_add(range_duration(&range).max(self.frame_step));
            let visible = intersect_range(&(abs_start..abs_end), trim);
            if visible.start >= visible.end {
                continue;
            }
            let start = frame_time(visible.start.saturating_sub(trim.start), self.fps)?;
            let end = frame_time(visible.end.saturating_sub(trim.start), self.fps)?
                .max(start.saturating_add(self.frame_step));
            let mut item = CommentItem::new(start, end, marker_text(entry));
            item.color = ic_math::named_comment_color(entry["color"].as_str().unwrap_or(""));
            self.comments.push(item);
        }
        Ok(())
    }

    fn add_track(
        &mut self,
        result: &mut FoldedSequence,
        node: &Value,
        inherited_kind: MediaTrackKind,
        trim: &Range<Time>,
    ) -> Result<(), String> {
        let is_track = schema(node) == Some("Track.1");
        let kind = match node["kind"].as_str().filter(|_| is_track) {
            Some("Video") => MediaTrackKind::Video,
            Some("Audio") => MediaTrackKind::Audio,
            Some(kind) => {
                self.warnings.insert(format!(
                    "{} has unsupported track kind {kind} and was skipped",
                    item_name(node)
                ));
                return Ok(());
            }
            None => inherited_kind,
        };
        let children = if is_track {
            children(node)?
        } else {
            std::slice::from_ref(node)
        };
        let items = self.track_items(children, kind, trim)?;
        let gain_db = node
            .pointer("/metadata/shrimply/gain_db")
            .and_then(Value::as_f64)
            .map(|v| (v as f32).clamp(-60.0, 36.0))
            .unwrap_or(0.0);
        match kind {
            MediaTrackKind::Video => result.video_tracks.push(VisualTrack {
                id: Uuid::new_v4(),
                enabled: !disabled(node),
                items: items
                    .into_iter()
                    .map(|item| match item {
                        Item::Video(item) => *item,
                        Item::Audio(_) => unreachable!("visual track only receives visual items"),
                    })
                    .collect(),
            }),
            MediaTrackKind::Audio => result.audio_tracks.push(AudioTrack {
                id: Uuid::new_v4(),
                enabled: !disabled(node),
                gain_db,
                items: items
                    .into_iter()
                    .map(|item| match item {
                        Item::Audio(item) => *item,
                        Item::Video(_) => unreachable!("audio track only receives audio items"),
                    })
                    .collect(),
            }),
        }
        Ok(())
    }

    fn track_items(
        &mut self,
        children: &[Value],
        kind: MediaTrackKind,
        trim: &Range<Time>,
    ) -> Result<Vec<Item>, String> {
        let mut items = Vec::new();
        let mut cursor = Time::ZERO;
        let mut transition = None;
        let mut previous = false;
        for child in children {
            if schema(child) == Some("Transition.1") {
                transition = if cursor >= trim.start && cursor <= trim.end {
                    self.transition(child)?
                } else {
                    None
                };
                continue;
            }
            let source = item_range(child)?;
            let end = cursor.saturating_add(range_duration(&source));
            if matches!(schema(child), Some("Gap.1" | "Filler.1")) {
                self.collect_comments(child, cursor, trim)?;
            }
            let visible = intersect_range(&(cursor..end), trim);
            let mut item = if visible.start < visible.end {
                let start = frame_time(visible.start.saturating_sub(trim.start), self.fps)?;
                let visible_end = frame_time(visible.end.saturating_sub(trim.start), self.fps)?;
                if start < visible_end {
                    self.item(
                        child,
                        kind,
                        start..visible_end,
                        &source,
                        visible.start.saturating_sub(cursor),
                    )?
                } else {
                    if !matches!(schema(child), Some("Gap.1" | "Filler.1")) {
                        self.warnings.insert(format!(
                            "{} is shorter than an output frame and was skipped",
                            item_name(child)
                        ));
                    }
                    None
                }
            } else {
                None
            };
            if let Some(transition) = transition.take() {
                let outgoing = if previous { items.last_mut() } else { None };
                self.apply_transition(transition, outgoing, item.as_mut());
            }
            previous = item.is_some();
            items.extend(item);
            cursor = end;
        }
        if let Some(transition) = transition.filter(|_| previous) {
            self.apply_transition(transition, items.last_mut(), None);
        }
        Ok(items)
    }

    fn item(
        &mut self,
        node: &Value,
        kind: MediaTrackKind,
        range: Range<Time>,
        source: &Range<Time>,
        trim_head: Time,
    ) -> Result<Option<Item>, String> {
        if matches!(schema(node), Some("Gap.1" | "Filler.1")) {
            return Ok(None);
        }
        match schema(node) {
            Some("Clip.1" | "Clip.2") => self.clip(node, kind, range, source, trim_head),
            Some("Track.1" | "Stack.1") => self.nested(node, kind, range, source, trim_head),
            other => {
                self.warnings.insert(format!(
                    "Unsupported OTIO item {} ({}) was preserved as a gap",
                    item_name(node),
                    other.unwrap_or("unknown schema")
                ));
                Ok(None)
            }
        }
    }

    fn clip(
        &mut self,
        clip: &Value,
        kind: MediaTrackKind,
        range: Range<Time>,
        source: &Range<Time>,
        trim_head: Time,
    ) -> Result<Option<Item>, String> {
        let reference = active_reference(clip)?;
        let enabled = !disabled(clip);
        self.warn_annotations(clip, schema(reference) == Some("ExternalReference.1"));
        match schema(reference) {
            Some("ExternalReference.1") => {
                let target = reference["target_url"]
                    .as_str()
                    .filter(|target| !target.is_empty())
                    .ok_or_else(|| format!("{} is missing its media path", item_name(clip)))?;
                if target.contains("://") && !target.to_ascii_lowercase().starts_with("file:") {
                    self.warnings.insert(format!(
                        "{} uses a non-local media URL and was preserved as a gap",
                        item_name(clip)
                    ));
                    return Ok(None);
                }
                let path = interchange_path(self.base, target)?;
                warn_if_offline(&path, &mut self.warnings);
                let available = range_field(reference, "available_range")?;
                let speed = self.playback_speed(clip)?;
                let reference_start = available.as_ref().map_or(Time::ZERO, |range| range.start);
                let source_start = source.start.signed_sub(reference_start);
                let offset = source_start
                    .saturating_add(scaled_time_delta(trim_head, speed))
                    .max(Time::ZERO);
                let source_duration = available.as_ref().map(range_duration).unwrap_or_else(|| {
                    source_start.saturating_add(
                        scaled_time_delta(range_duration(source), speed.abs()).max(self.frame_step),
                    )
                });
                let markers = parse_otio_markers(clip, reference_start)?;
                let stream = clip
                    .pointer("/metadata/shrimply/stream")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32;
                let media = MediaClip {
                    enabled,
                    speed,
                    stream,
                    source_offset: offset,
                    source_duration: Some(source_duration),
                    markers,
                    ..MediaClip::new(path, range)
                };
                Ok(Some(match kind {
                    MediaTrackKind::Video => {
                        let mut item = media.video(self.canvas_size);
                        if available.is_some() {
                            item.playback_fps =
                                rational_rate(&reference["available_range"]["duration"]["rate"])?;
                        }
                        apply_shrimply_video_metadata(clip, &mut item);
                        Item::Video(Box::new(item))
                    }
                    MediaTrackKind::Audio => {
                        let mut item = media.audio();
                        apply_shrimply_audio_metadata(clip, &mut item);
                        Item::Audio(Box::new(item))
                    }
                }))
            }
            Some("GeneratorReference.1") if kind == MediaTrackKind::Video => {
                let gen_kind = reference["generator_kind"].as_str().unwrap_or("");
                let lower = gen_kind.to_ascii_lowercase();
                if let Some(color) = parse_generator_color(reference, &lower) {
                    let mut item = solid_color_item(self.canvas_size, range, color);
                    if !enabled {
                        item.visibility = TimelineValue::new_const(TimelineBool::False);
                    }
                    apply_shrimply_video_metadata(clip, &mut item);
                    return Ok(Some(Item::Video(Box::new(item))));
                }
                if lower.contains("bars") || lower.contains("smpte") {
                    let mut item =
                        background_item(self.canvas_size, range, BackgroundGenerator::TestPattern);
                    if !enabled {
                        item.visibility = TimelineValue::new_const(TimelineBool::False);
                    }
                    apply_shrimply_video_metadata(clip, &mut item);
                    return Ok(Some(Item::Video(Box::new(item))));
                }
                if lower.contains("noise") {
                    let mut item = background_item(
                        self.canvas_size,
                        range,
                        BackgroundGenerator::WhiteNoise(Box::<WhiteNoise>::default()),
                    );
                    if !enabled {
                        item.visibility = TimelineValue::new_const(TimelineBool::False);
                    }
                    apply_shrimply_video_metadata(clip, &mut item);
                    return Ok(Some(Item::Video(Box::new(item))));
                }
                if lower == "shrimply:text"
                    && let Some(text) = reference
                        .pointer("/parameters/text")
                        .and_then(Value::as_str)
                {
                    let mut item = VideoItem::text_item(self.canvas_size, range.start, range.end);
                    if let VisualSource::Text(ref mut t) = item.content {
                        t.text = TimelineValue::new_const(text.to_owned());
                    }
                    if !enabled {
                        item.visibility = TimelineValue::new_const(TimelineBool::False);
                    }
                    apply_shrimply_video_metadata(clip, &mut item);
                    return Ok(Some(Item::Video(Box::new(item))));
                }
                self.warnings.insert(format!(
                    "{} uses an unsupported generator and was preserved as a gap",
                    item_name(clip)
                ));
                Ok(None)
            }
            None | Some("MissingReference.1") => {
                self.warnings.insert(format!(
                    "{} has no linked media and was preserved as a gap",
                    item_name(clip)
                ));
                Ok(None)
            }
            Some(schema) => {
                self.warnings.insert(format!(
                    "{} uses unsupported media reference {schema} and was preserved as a gap",
                    item_name(clip)
                ));
                Ok(None)
            }
        }
    }

    fn nested(
        &mut self,
        node: &Value,
        kind: MediaTrackKind,
        range: Range<Time>,
        source: &Range<Time>,
        trim_head: Time,
    ) -> Result<Option<Item>, String> {
        let sequence = self.composition(node, kind, source)?;
        let (has_video, has_audio) = (
            sequence
                .video_tracks
                .iter()
                .any(|track| !track.items.is_empty()),
            sequence
                .audio_tracks
                .iter()
                .any(|track| !track.items.is_empty()),
        );
        let (has_requested_media, has_other_media) = match kind {
            MediaTrackKind::Video => (has_video, has_audio),
            MediaTrackKind::Audio => (has_audio, has_video),
        };
        if has_other_media {
            self.warnings.insert(format!(
                "{} contains nested tracks of a different media kind than its parent track",
                item_name(node)
            ));
        }
        if !has_requested_media {
            return Ok(None);
        }
        let nested = NestedClip {
            sequence_id: sequence.id,
            range,
            source_offset: trim_head,
            source_duration: range_duration(source),
        };
        self.folded_sequences.push(sequence);
        let enabled = !disabled(node);
        Ok(Some(match kind {
            MediaTrackKind::Video => {
                let mut item = nested.video(self.canvas_size);
                if !enabled {
                    item.visibility = TimelineValue::new_const(TimelineBool::False);
                }
                Item::Video(Box::new(item))
            }
            MediaTrackKind::Audio => {
                let mut item = nested.audio();
                item.enabled = enabled;
                Item::Audio(Box::new(item))
            }
        }))
    }

    fn warn_annotations(&mut self, node: &Value, external: bool) {
        let effects_omitted = node["effects"].as_array().is_some_and(|effects| {
            effects.iter().any(|effect| {
                !disabled(effect)
                    && !(external
                        && matches!(schema(effect), Some("LinearTimeWarp.1" | "FreezeFrame.1")))
            })
        });
        if effects_omitted {
            self.warnings.insert(format!(
                "{} contains unsupported OTIO effects",
                item_name(node)
            ));
        }
    }

    fn playback_speed(&mut self, clip: &Value) -> Result<Fraction, String> {
        let mut speed = None;
        for effect in clip["effects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|effect| !disabled(effect))
        {
            let value = match schema(effect) {
                Some("FreezeFrame.1") => FRACTION_ZERO,
                Some("LinearTimeWarp.1") => number(&effect["time_scalar"])?,
                _ => continue,
            };
            if speed.replace(value).is_some() {
                self.warnings.insert(format!(
                    "{} has multiple retiming effects; only the last was applied",
                    item_name(clip)
                ));
            }
        }
        Ok(speed.unwrap_or_else(default_playback_speed))
    }

    fn transition(&mut self, node: &Value) -> Result<Option<ParsedTransition>, String> {
        if disabled(node) {
            return Ok(None);
        }
        let kind = node["transition_type"].as_str().unwrap_or("SMPTE_Dissolve");
        let name = node["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(kind);
        let before = rational_time(&node["in_offset"])?;
        let after = rational_time(&node["out_offset"])?;
        if before < Time::ZERO || after < Time::ZERO {
            return Err("OTIO transition offsets must be nonnegative".into());
        }
        Ok(Some(ParsedTransition {
            range: Time::ZERO.signed_sub(before)..after,
            name: if kind == "Custom_Transition" {
                name.to_owned()
            } else {
                format!("{kind} {name}")
            },
        }))
    }

    fn apply_transition(
        &mut self,
        transition: ParsedTransition,
        outgoing: Option<&mut Item>,
        incoming: Option<&mut Item>,
    ) {
        let range = transition.range;
        let is_cut = outgoing.is_some() && incoming.is_some();
        match (outgoing, incoming) {
            (Some(Item::Video(left)), Some(Item::Video(right))) => {
                apply_video_cut_transition(
                    left,
                    right.id,
                    range_duration(&range),
                    &transition.name,
                );
            }
            (Some(Item::Audio(left)), Some(Item::Audio(right))) => {
                apply_audio_cut_transition(
                    left,
                    right.id,
                    range_duration(&range),
                    &transition.name,
                );
            }
            (Some(Item::Video(item)), None) => {
                apply_video_fade(
                    item,
                    TransitionSide::Outro,
                    Time::ZERO.signed_sub(range.start),
                    self.canvas_size,
                );
            }
            (Some(Item::Audio(item)), None) => {
                apply_audio_fade(
                    item,
                    TransitionSide::Outro,
                    Time::ZERO.signed_sub(range.start),
                );
            }
            (None, Some(Item::Video(item))) => {
                apply_video_fade(item, TransitionSide::Intro, range.end, self.canvas_size);
            }
            (None, Some(Item::Audio(item))) => {
                apply_audio_fade(item, TransitionSide::Intro, range.end);
            }
            _ => return,
        }
        if is_cut && range.start.saturating_add(range.end) != Time::ZERO {
            self.warnings.insert(
                "Asymmetric OTIO cut transitions were approximated with centered transitions"
                    .into(),
            );
        }
    }
}

fn apply_shrimply_video_metadata(clip: &Value, item: &mut VideoItem) {
    let Some(meta) = clip.pointer("/metadata/shrimply") else {
        return;
    };
    if let Some(opacity) = meta["opacity"].as_f64() {
        item.compositing.opacity = TimelineValue::new_const((opacity as f32).clamp(0.0, 1.0));
    }
    if let Some(mode) = meta["blend_mode"]
        .as_str()
        .and_then(ic_math::blend_mode_by_name)
    {
        item.compositing.blend_mode = TimelineValue::new_const(mode);
    }
}

fn apply_shrimply_audio_metadata(clip: &Value, item: &mut AudioItem) {
    let Some(meta) = clip.pointer("/metadata/shrimply") else {
        return;
    };
    if let Some(gain_db) = meta["gain_db"].as_f64() {
        item.gain_mut_or_insert().decibels =
            TimelineValue::new_const((gain_db as f32).clamp(-60.0, 36.0));
    }
    if let Some(pan) = meta["pan"].as_f64() {
        push_audio_modifier(
            item,
            AudioModifierEffect::Pan(PanModifier {
                position: TimelineValue::new_const((pan as f32).clamp(-1.0, 1.0)),
            }),
        );
    }
}

fn parse_generator_color(reference: &Value, lower_kind: &str) -> Option<Color<u8>> {
    if lower_kind == "kdenlive:solidcolor" {
        return reference
            .pointer("/parameters/kdenlive/color")?
            .as_str()
            .and_then(parse_kdenlive_color);
    }
    if lower_kind.contains("solid") || lower_kind == "black" || lower_kind == "slug" {
        if let Some(hex) = reference
            .pointer("/parameters/color")
            .and_then(Value::as_str)
        {
            return parse_kdenlive_color(hex);
        }
        return Some(Color::<u8>::BLACK);
    }
    None
}

fn item_range(node: &Value) -> Result<Range<Time>, String> {
    if let Some(range) = range_field(node, "source_range")? {
        return Ok(range);
    }
    let length = match schema(node) {
        Some("Clip.1" | "Clip.2") => {
            return range_field(active_reference(node)?, "available_range")?.ok_or_else(|| {
                format!(
                    "{} has neither a source range nor an available media range",
                    item_name(node)
                )
            });
        }
        Some("Track.1" | "Stack.1") => {
            let stack = schema(node) == Some("Stack.1");
            let mut length = Time::ZERO;
            for child in children(node)? {
                if schema(child) == Some("Transition.1") {
                    continue;
                }
                let child_length = range_duration(&item_range(child)?);
                length = if stack {
                    length.max(child_length)
                } else {
                    length.saturating_add(child_length)
                };
            }
            length
        }
        Some("Gap.1" | "Filler.1") => {
            return Err(format!("{} has no gap duration", item_name(node)));
        }
        _ => Time::ZERO,
    };
    if fraction_ratio_i128(length.seconds).is_none() {
        return Err(format!("{} has an out-of-range duration", item_name(node)));
    }
    Ok(Time::ZERO..length)
}

fn active_reference(clip: &Value) -> Result<&Value, String> {
    if schema(clip) == Some("Clip.1") {
        return Ok(&clip["media_reference"]);
    }
    let key = clip["active_media_reference_key"]
        .as_str()
        .unwrap_or("DEFAULT_MEDIA");
    clip["media_references"].get(key).ok_or_else(|| {
        format!(
            "{} is missing active media reference {key}",
            item_name(clip)
        )
    })
}

fn parse_kdenlive_color(value: &str) -> Option<Color<u8>> {
    let hex = value
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches('#');
    if hex.len() == 6 {
        let rgb = u32::from_str_radix(hex, 16).ok()?;
        return Some(Color::<u8>::from_rgb_u32(rgb));
    }
    if hex.len() != 8 {
        return None;
    }
    let raw = u32::from_str_radix(hex, 16).ok()?;
    let [alpha, red, green, blue] = raw.to_be_bytes();
    Some(Color::<u8>::from_rgba(red, green, blue, alpha))
}

fn disabled(node: &Value) -> bool {
    node["enabled"].as_bool() == Some(false)
}

fn item_name(node: &Value) -> &str {
    node["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or_else(|| schema(node))
        .unwrap_or("Unnamed OTIO item")
}

fn schema(node: &Value) -> Option<&str> {
    node["OTIO_SCHEMA"].as_str()
}

fn require_schema(node: &Value, expected: &str) -> Result<(), String> {
    let actual = schema(node).unwrap_or("missing");
    if actual != expected {
        return Err(format!("expected OTIO schema {expected}, found {actual}"));
    }
    Ok(())
}

fn children(node: &Value) -> Result<&[Value], String> {
    node["children"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{} is missing its children", item_name(node)))
}

fn marker_text(entry: &Value) -> String {
    join_marker_text(
        entry["name"].as_str().unwrap_or(""),
        entry["comment"].as_str().unwrap_or(""),
    )
    .unwrap_or_default()
}

fn parse_otio_markers(clip: &Value, reference_start: Time) -> Result<Vec<ClipMarker>, String> {
    let Some(list) = clip["markers"].as_array() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let Some(range) = range_field(entry, "marked_range")? else {
            continue;
        };
        let at = range.start.signed_sub(reference_start).max(Time::ZERO);
        let duration = range_duration(&range);
        let mut marker = ClipMarker::new(at, marker_text(entry));
        marker.duration = duration;
        marker.color = ic_math::named_comment_color(entry["color"].as_str().unwrap_or(""));
        out.push(marker);
    }
    Ok(out)
}
