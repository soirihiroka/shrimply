mod math;

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::Path;

use math::{duration, frame_time, number, range_field, rational_rate, rational_time};
use panko_core::{Fraction, fraction_ratio_i128, time_from_frame};
use serde_json::Value;
use shrimply_media_import::interchange::{MediaClip, document, interchange_path};
use shrimply_project_document::{
    AudioClipTransition, AudioClipTransitionCurve, AudioItem, AudioSource, AudioTrack,
    AudioTransition, Background, BackgroundGenerator, CanvasSize, Color, FoldedSequence, Project,
    SequenceReference, SolidColor, Time, TransitionSide, VideoItem, VisualClipTransition,
    VisualSource, VisualTrack, VisualTransition, default_playback_speed, scaled_time_delta,
};
use shrimply_property_model::timeline_value::TimelineValue;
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
        base: source_path.parent().unwrap_or_else(|| Path::new(".")),
        canvas_size,
        fps,
        frame_step: time_from_frame(1, fps).ok_or_else(|| "invalid project FPS".to_owned())?,
        warnings: BTreeSet::new(),
        folded_sequences: Vec::new(),
    };
    let tracks = importer.composition(stack, Kind::Video, &item_range(stack)?)?;
    let name = timeline["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            source_path
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "Imported OTIO".into());
    let mut project = Project {
        name,
        canvas_size,
        fps,
        video_tracks: tracks.video_tracks,
        audio_tracks: tracks.audio_tracks,
        folded_sequences: importer.folded_sequences,
        ..Default::default()
    };
    project.normalize_clip_transitions();
    project.prune_folded_sequences();
    document(project, importer.warnings.into_iter().collect())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Video,
    Audio,
}

enum Item {
    Video(Box<VideoItem>),
    Audio(Box<AudioItem>),
}

struct Importer<'a> {
    base: &'a Path,
    canvas_size: CanvasSize,
    fps: Fraction,
    frame_step: Time,
    warnings: BTreeSet<String>,
    folded_sequences: Vec<FoldedSequence>,
}

impl Importer<'_> {
    fn composition(
        &mut self,
        node: &Value,
        inherited_kind: Kind,
        trim: &Range<Time>,
    ) -> Result<FoldedSequence, String> {
        self.warn_annotations(node, false);
        let mut result = FoldedSequence {
            id: Uuid::new_v4(),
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

    fn add_track(
        &mut self,
        result: &mut FoldedSequence,
        node: &Value,
        inherited_kind: Kind,
        trim: &Range<Time>,
    ) -> Result<(), String> {
        let is_track = schema(node) == Some("Track.1");
        let kind = match node["kind"].as_str().filter(|_| is_track) {
            Some("Video") => Kind::Video,
            Some("Audio") => Kind::Audio,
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
        match kind {
            Kind::Video => result.video_tracks.push(VisualTrack {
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
            Kind::Audio => result.audio_tracks.push(AudioTrack {
                id: Uuid::new_v4(),
                enabled: !disabled(node),
                gain_db: 0.0,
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
        kind: Kind,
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
            let end = cursor.saturating_add(duration(&source));
            let visible = cursor.max(trim.start)..end.min(trim.end);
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
        kind: Kind,
        range: Range<Time>,
        source: &Range<Time>,
        trim_head: Time,
    ) -> Result<Option<Item>, String> {
        if matches!(schema(node), Some("Gap.1" | "Filler.1")) {
            return Ok(None);
        }
        if disabled(node) {
            self.warnings.insert(format!(
                "Disabled item {} was preserved as a gap",
                item_name(node)
            ));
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
        kind: Kind,
        range: Range<Time>,
        source: &Range<Time>,
        trim_head: Time,
    ) -> Result<Option<Item>, String> {
        let reference = active_reference(clip)?;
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
                if !path.is_file() {
                    self.warnings
                        .insert(format!("Media {} does not exist", path.display()));
                }
                let available = range_field(reference, "available_range")?;
                let speed = self.playback_speed(clip)?;
                let reference_start = available.as_ref().map_or(Time::ZERO, |range| range.start);
                let source_start = source.start.signed_sub(reference_start);
                let offset = source_start.saturating_add(scaled_time_delta(trim_head, speed));
                let source_duration = available.as_ref().map(duration).unwrap_or_else(|| {
                    source_start.saturating_add(
                        scaled_time_delta(duration(source), speed).max(self.frame_step),
                    )
                });
                let media = MediaClip {
                    path,
                    range,
                    source_offset: offset,
                    source_duration: Some(source_duration),
                    stream: 0,
                };
                Ok(Some(match kind {
                    Kind::Video => {
                        let mut item = media.video(self.canvas_size);
                        item.playback_speed = speed;
                        if available.is_some() {
                            item.playback_fps =
                                rational_rate(&reference["available_range"]["duration"]["rate"])?;
                        }
                        Item::Video(Box::new(item))
                    }
                    Kind::Audio => {
                        let mut item = media.audio();
                        item.playback_speed = speed;
                        Item::Audio(Box::new(item))
                    }
                }))
            }
            Some("GeneratorReference.1") if kind == Kind::Video => {
                let color = (reference["generator_kind"].as_str() == Some("kdenlive:SolidColor"))
                    .then(|| {
                        reference
                            .pointer("/parameters/kdenlive/color")?
                            .as_str()
                            .and_then(parse_kdenlive_color)
                    })
                    .flatten();
                if let Some(color) = color {
                    let mut item =
                        VideoItem::background_item(self.canvas_size, range.start, range.end);
                    item.source_duration = duration(&range);
                    item.content = VisualSource::Background(Box::new(Background {
                        generator: BackgroundGenerator::SolidColor(Box::new(SolidColor {
                            color: TimelineValue::new_const(color),
                        })),
                    }));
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
        kind: Kind,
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
            Kind::Video => (has_video, has_audio),
            Kind::Audio => (has_audio, has_video),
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
        let reference = SequenceReference {
            sequence_id: sequence.id,
            instance_id: Uuid::new_v4(),
        };
        self.folded_sequences.push(sequence);
        let source_duration = duration(source);
        Ok(Some(match kind {
            Kind::Video => {
                let mut item = VideoItem::background_item(self.canvas_size, range.start, range.end);
                item.source_duration = source_duration;
                item.time_offset = trim_head;
                item.content = VisualSource::FoldedSequence(reference);
                Item::Video(Box::new(item))
            }
            Kind::Audio => Item::Audio(Box::new(
                AudioItem::builder(range.start, range.end)
                    .source_duration(source_duration)
                    .time_offset(trim_head)
                    .source(AudioSource::FoldedSequence(reference))
                    .build(),
            )),
        }))
    }

    fn warn_annotations(&mut self, node: &Value, external: bool) {
        let effects_omitted = node["effects"].as_array().is_some_and(|effects| {
            effects.iter().any(|effect| {
                !disabled(effect) && !(external && schema(effect) == Some("LinearTimeWarp.1"))
            })
        });
        if effects_omitted {
            self.warnings.insert(format!(
                "{} contains unsupported OTIO effects",
                item_name(node)
            ));
        }
        if node["markers"]
            .as_array()
            .is_some_and(|marks| !marks.is_empty())
        {
            self.warnings.insert(format!(
                "{} contains OTIO markers that were omitted",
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
            if schema(effect) != Some("LinearTimeWarp.1") {
                continue;
            }
            let value = number(&effect["time_scalar"])?;
            if value == Fraction::from(0_u8) {
                self.warnings.insert(format!(
                    "{} has a zero-speed effect that was omitted",
                    item_name(clip)
                ));
                continue;
            }
            if speed.replace(value).is_some() {
                self.warnings.insert(format!(
                    "{} has multiple retiming effects; only the last was applied",
                    item_name(clip)
                ));
            }
        }
        Ok(speed.unwrap_or_else(default_playback_speed))
    }

    fn transition(&mut self, node: &Value) -> Result<Option<Range<Time>>, String> {
        if disabled(node) {
            return Ok(None);
        }
        let kind = node["transition_type"].as_str().unwrap_or("SMPTE_Dissolve");
        if kind != "SMPTE_Dissolve" {
            self.warnings
                .insert(format!("Unsupported OTIO transition {kind} was skipped"));
            return Ok(None);
        }
        let before = rational_time(&node["in_offset"])?;
        let after = rational_time(&node["out_offset"])?;
        if before < Time::ZERO || after < Time::ZERO {
            return Err("OTIO transition offsets must be nonnegative".into());
        }
        Ok(Some(Time::ZERO.signed_sub(before)..after))
    }

    fn apply_transition(
        &mut self,
        transition: Range<Time>,
        outgoing: Option<&mut Item>,
        incoming: Option<&mut Item>,
    ) {
        match (outgoing, incoming) {
            (Some(Item::Video(left)), Some(Item::Video(right))) => {
                left.transitions.to_next =
                    Some(VisualClipTransition::new(right.id, duration(&transition)));
            }
            (Some(Item::Audio(left)), Some(Item::Audio(right))) => {
                left.transitions.to_next = Some(Box::new(AudioClipTransition {
                    target_item_id: right.id,
                    duration: duration(&transition),
                    curve: AudioClipTransitionCurve::EqualPower,
                }));
            }
            (Some(item), None) => self.apply_fade(
                item,
                TransitionSide::Outro,
                Time::ZERO.signed_sub(transition.start),
            ),
            (None, Some(item)) => self.apply_fade(item, TransitionSide::Intro, transition.end),
            _ => return,
        }
        if transition.start.saturating_add(transition.end) != Time::ZERO {
            self.warnings.insert("Asymmetric OTIO dissolves were approximated with centered crossfades or one-sided fades".into());
        }
    }

    fn apply_fade(&self, item: &mut Item, side: TransitionSide, length: Time) {
        match item {
            Item::Video(item) => {
                let (slot, opposite) = match side {
                    TransitionSide::Intro => (&mut item.transitions.intro, &item.transitions.outro),
                    TransitionSide::Outro => (&mut item.transitions.outro, &item.transitions.intro),
                };
                let room = item
                    .end
                    .saturating_sub(item.start)
                    .saturating_sub(opposite.as_ref().map_or(Time::ZERO, |fade| fade.duration));
                let length = length.min(room);
                if length > Time::ZERO {
                    *slot = Some(VisualTransition::new(side, length, self.canvas_size));
                }
            }
            Item::Audio(item) => {
                let (slot, opposite) = match side {
                    TransitionSide::Intro => (&mut item.transitions.intro, &item.transitions.outro),
                    TransitionSide::Outro => (&mut item.transitions.outro, &item.transitions.intro),
                };
                let room = item
                    .end
                    .saturating_sub(item.start)
                    .saturating_sub(opposite.as_ref().map_or(Time::ZERO, |fade| fade.duration));
                let length = length.min(room);
                if length > Time::ZERO {
                    *slot = Some(AudioTransition::new(side, length));
                }
            }
        }
    }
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
                let child_length = duration(&item_range(child)?);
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
    let raw = u32::from_str_radix(value.trim_start_matches("0x"), 16).ok()?;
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
