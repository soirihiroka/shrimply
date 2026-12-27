mod math;

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

use panko_core::{Fraction, Time, time_from_signed_frame};
use roxmltree::{Document, Node};
use shrimply_media_import::interchange::{
    MediaClip, MediaTrackKind, NestedClip, apply_range_audio_transitions,
    apply_range_video_transitions, document, pack_lanes, range_duration, resolve_media_path,
    warn_if_offline,
    xml::{Element, at, child, children, text},
};
use shrimply_project_document::project::{
    AudioItem, AudioTrack, CanvasSize, CaptionItem, CaptionTrack, FoldedSequence,
    InterchangeDocument, Project, VideoItem, VisualTrack,
};
use uuid::Uuid;
use zip::ZipArchive;

const MAX_ARCHIVE_XML_BYTES: usize = 128 * 1024 * 1024;
const MAX_SEQUENCE_DEPTH: usize = 64;

pub fn from_file(path: &Path) -> Result<InterchangeDocument, String> {
    let file =
        File::open(path).map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|error| format!("Invalid Resolve archive: {error}"))?;
    let mut entries = archive
        .file_names()
        .filter_map(Result::ok)
        .filter(|name| {
            name.as_ref() == "project.xml"
                || (name.starts_with("MediaPool/") && name.ends_with("/MpFolder.xml"))
                || (name.starts_with("SeqContainer/") && name.ends_with(".xml"))
        })
        .map(|name| name.into_owned())
        .collect::<Vec<_>>();
    entries.sort_unstable();
    let mut remaining = MAX_ARCHIVE_XML_BYTES;
    let xml = entries
        .iter()
        .map(|name| {
            let file = archive
                .by_name(name)
                .map_err(|error| format!("Could not read {name}: {error}"))?;
            let mut text = String::new();
            file.take(remaining as u64 + 1)
                .read_to_string(&mut text)
                .map_err(|error| format!("Could not read {name}: {error}"))?;
            remaining = remaining
                .checked_sub(text.len())
                .ok_or("Resolve project XML exceeds 128 MiB")?;
            Ok::<_, String>(normalize_xml(&text))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let documents = entries
        .iter()
        .zip(&xml)
        .map(|(name, text)| {
            Document::parse(text)
                .map(|document| (name.as_str(), document))
                .map_err(|error| format!("Invalid Resolve XML in {name}: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    import(path, &documents)
}

fn normalize_xml(xml: &str) -> String {
    // Resolve uses C++-style class names such as ListMgt::Sm2TiTrack in XML tags.
    // Change the tag names only, leaving media paths and other text untouched.
    let mut chunks = xml.split('<');
    let mut result = String::with_capacity(xml.len());
    result.push_str(chunks.next().unwrap_or_default());
    let mut literal_end = None;
    for chunk in chunks {
        result.push('<');
        if literal_end.is_none() {
            literal_end = if chunk.starts_with("!--") {
                Some("-->")
            } else if chunk.starts_with("![CDATA[") {
                Some("]]>")
            } else {
                None
            };
        }
        if let Some(end) = literal_end {
            result.push_str(chunk);
            if chunk.contains(end) {
                literal_end = None;
            }
            continue;
        }
        let name_end =
            chunk.find(|character: char| character.is_ascii_whitespace() || character == '>');
        let (tag, rest) = chunk.split_at(name_end.unwrap_or(chunk.len()));
        if let Some((prefix, name)) = tag.rsplit_once("::") {
            if prefix.starts_with('/') {
                result.push('/');
            }
            result.push_str(name);
            result.push_str(rest);
        } else {
            result.push_str(chunk);
        }
    }
    result
}

fn import(path: &Path, documents: &[(&str, Document<'_>)]) -> Result<InterchangeDocument, String> {
    let project_xml = documents
        .iter()
        .find(|(name, xml)| *name == "project.xml" && xml.root_element().has_tag_name("SM_Project"))
        .map(|(_, xml)| xml.root_element())
        .ok_or("The archive does not contain a Resolve project.xml")?;
    let handles = child(project_xml, "TimelineHandleVec")
        .into_iter()
        .flat_map(|node| children(node, "Element"))
        .filter_map(|element| element.text())
        .collect::<Vec<_>>();
    let active = number::<usize>(project_xml, "CurrentTimelineIndex")
        .and_then(|index| handles.get(index).copied());
    let mut importer = Importer {
        path,
        sequences: Vec::new(),
        containers: HashMap::new(),
        media_sequences: HashMap::new(),
        folded: HashMap::new(),
        stack: Vec::new(),
        folded_sequences: Vec::new(),
        warnings: BTreeSet::new(),
    };
    for (filename, xml) in documents {
        let root = xml.root_element();
        if filename.starts_with("SeqContainer/") && root.has_tag_name("Sm2SequenceContainer") {
            if let Some(id) = ["VideoTrackVec", "AudioTrackVec", "SubtitleTrackVec"]
                .into_iter()
                .flat_map(|field| records(root, field))
                .find_map(|track| text(track, "Sequence"))
            {
                importer.containers.insert(id, root);
            }
        } else if filename.starts_with("MediaPool/") {
            for record in root.descendants().filter(Node::is_element) {
                let timeline = record.has_tag_name("Sm2MpTimelineClip");
                let holder = if timeline {
                    at(record, &["TimelineSharedHandle", "Sm2Timeline"])
                } else if record.has_tag_name("Sm2MpCompoundClip") {
                    Some(record)
                } else {
                    None
                };
                let Some(holder) = holder else { continue };
                let Some(sequence) = at(holder, &["Sequence", "Sm2Sequence"]) else {
                    continue;
                };
                let Some(id) = sequence.attribute("DbId") else {
                    continue;
                };
                if let Some(media) = record.attribute("DbId") {
                    importer.media_sequences.insert(media, id);
                }
                importer.sequences.push(Sequence {
                    id,
                    name: text(record, "Name"),
                    handle: timeline.then(|| holder.attribute("DbId")).flatten(),
                    node: sequence,
                });
            }
        }
    }
    let mut timelines = importer
        .sequences
        .iter()
        .filter(|entry| entry.handle.is_some());
    let first = timelines
        .next()
        .copied()
        .ok_or("The archive has no Resolve timeline")?;
    let selected = active
        .into_iter()
        .chain(handles)
        .find_map(|handle| {
            importer
                .sequences
                .iter()
                .find(|entry| entry.handle == Some(handle))
        })
        .copied()
        .unwrap_or(first);
    if timelines.next().is_some() {
        importer.warnings.insert("Imported one Resolve timeline. Export other timelines individually as DRT to import them.".into());
    }
    let metadata = selected.metadata()?;
    let mut project = Project {
        name: selected
            .name
            .or_else(|| text(project_xml, "ProjectName"))
            .unwrap_or("Imported Resolve timeline")
            .to_string(),
        ..Project::default()
    };
    project.set_video_settings(metadata.canvas, metadata.fps)?;
    let (timeline, caption_tracks) = importer.import_sequence(selected, metadata, metadata)?;
    project.video_tracks = timeline.video_tracks;
    project.audio_tracks = timeline.audio_tracks;
    project.caption_tracks = caption_tracks;
    project.folded_sequences = importer.folded_sequences;
    project.normalize_clip_transitions();
    project.prune_folded_sequences();
    document(project, importer.warnings)
}

fn records<'a>(node: Element<'a>, field: &'static str) -> impl Iterator<Item = Element<'a>> {
    child(node, field)
        .into_iter()
        .flat_map(|field| children(field, "Element"))
        .filter_map(|element| element.first_element_child())
}

fn number<T: std::str::FromStr>(node: Element<'_>, tag: &str) -> Option<T> {
    text(node, tag)?.split('|').next()?.parse().ok()
}

#[derive(Clone, Copy)]
struct Sequence<'a> {
    id: &'a str,
    handle: Option<&'a str>,
    name: Option<&'a str>,
    node: Element<'a>,
}

#[derive(Clone, Copy)]
struct Metadata {
    fps: Fraction,
    canvas: CanvasSize,
    start: i64,
}

impl Sequence<'_> {
    fn metadata(self) -> Result<Metadata, String> {
        let fps = text(self.node, "FrameRate")
            .and_then(math::frame_rate)
            .ok_or("Resolve timeline frame rate is missing or invalid")?;
        let canvas = text(self.node, "Resolution")
            .and_then(math::canvas_size)
            .ok_or("Resolve timeline resolution is missing or invalid")?;
        let start = text(self.node, "MediaExtents")
            .and_then(|value| math::sequence_start(value, fps))
            .ok_or("Resolve timeline start time is missing or invalid")?;
        Ok(Metadata { fps, canvas, start })
    }
}

fn track_field(kind: MediaTrackKind) -> &'static str {
    match kind {
        MediaTrackKind::Video => "VideoTrackVec",
        MediaTrackKind::Audio => "AudioTrackVec",
    }
}

fn clip_tag(kind: MediaTrackKind) -> &'static str {
    match kind {
        MediaTrackKind::Video => "Sm2TiVideoClip",
        MediaTrackKind::Audio => "Sm2TiAudioClip",
    }
}

struct Clip {
    rate: Option<Fraction>,
    source: Source,
}

enum Source {
    Media(MediaClip),
    Nested(NestedClip),
}

struct Importer<'a> {
    path: &'a Path,
    sequences: Vec<Sequence<'a>>,
    containers: HashMap<&'a str, Element<'a>>,
    media_sequences: HashMap<&'a str, &'a str>,
    folded: HashMap<&'a str, (Uuid, Time)>,
    stack: Vec<&'a str>,
    folded_sequences: Vec<FoldedSequence>,
    warnings: BTreeSet<String>,
}

impl<'a> Importer<'a> {
    fn import_sequence(
        &mut self,
        sequence: Sequence<'a>,
        metadata: Metadata,
        output: Metadata,
    ) -> Result<(FoldedSequence, Vec<CaptionTrack>), String> {
        if self.stack.contains(&sequence.id) || self.stack.len() >= MAX_SEQUENCE_DEPTH {
            return Err("Resolve timeline has a cyclic or deeply nested sequence".into());
        }
        self.stack.push(sequence.id);
        let root = self
            .containers
            .get(sequence.id)
            .copied()
            .or_else(|| {
                [MediaTrackKind::Video, MediaTrackKind::Audio]
                    .into_iter()
                    .any(|kind| records(sequence.node, track_field(kind)).next().is_some())
                    .then_some(sequence.node)
            })
            .ok_or("The Resolve archive is missing the timeline's track data")?;
        let mut result = FoldedSequence {
            name: sequence.name.unwrap_or_default().into(),
            id: Uuid::new_v4(),
            comment_tracks: Vec::new(),
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
        };
        let step = time_from_signed_frame(1, output.fps).ok_or("Invalid Resolve frame rate")?;
        for kind in [MediaTrackKind::Video, MediaTrackKind::Audio] {
            for track in records(root, track_field(kind)) {
                let mut clips = Vec::new();
                let mut transitions = Vec::new();
                for node in records(track, "Items") {
                    if node.has_tag_name("Sm2TiTransition") {
                        if let Some(tr) = self.transition(node, metadata, output) {
                            transitions.push(tr);
                        }
                        continue;
                    }
                    if let Some(clip) = self.clip(node, kind, metadata, output)? {
                        clips.push(clip);
                    }
                }
                if number::<u32>(track, "Flags").is_some_and(|flags| flags != 0) {
                    self.warnings.insert("Resolve track flags were omitted. Check track visibility and audio routing.".into());
                }
                self.push_tracks(&mut result, kind, output.canvas, clips, &transitions, step);
            }
        }
        let mut caption_tracks = Vec::new();
        for track in records(root, "SubtitleTrackVec") {
            let mut items = Vec::new();
            let mut omitted = false;
            for node in records(track, "Items") {
                let range = number(node, "Start")
                    .zip(number(node, "Duration"))
                    .and_then(|(s, d)| math::clip_range(s, d, metadata.start, metadata.fps))
                    .and_then(|r| {
                        if metadata.fps == output.fps {
                            Some(r)
                        } else {
                            math::conform_range(r, output.fps)
                        }
                    });
                let content = text(node, "Text")
                    .or_else(|| text(node, "TitleText"))
                    .or_else(|| text(node, "Name"))
                    .filter(|s| !s.trim().is_empty());
                if let (Some(range), Some(content)) = (range, content) {
                    items.push(CaptionItem::new(range.start, range.end, content.to_owned()));
                } else {
                    omitted = true;
                }
            }
            if !items.is_empty() {
                caption_tracks.push(CaptionTrack {
                    items: items.into(),
                    ..CaptionTrack::default()
                });
            }
            if omitted {
                self.warnings.insert(
                    "Some Resolve subtitle items could not be read and were omitted.".into(),
                );
            }
        }
        self.stack.pop();
        Ok((result, caption_tracks))
    }

    fn clip(
        &mut self,
        node: Element<'a>,
        kind: MediaTrackKind,
        metadata: Metadata,
        output: Metadata,
    ) -> Result<Option<Clip>, String> {
        if !node.has_tag_name(clip_tag(kind)) {
            self.warnings.insert(format!(
                "Resolve item type {} was omitted.",
                node.tag_name().name()
            ));
            return Ok(None);
        }
        let name = text(node, "Name").unwrap_or("unnamed clip");
        let range = number(node, "Start")
            .zip(number(node, "Duration"))
            .and_then(|(start, duration)| {
                math::clip_range(start, duration, metadata.start, metadata.fps)
            })
            .ok_or_else(|| format!("Resolve clip {name} has an invalid timeline range"))?;
        let range = if metadata.fps == output.fps {
            range
        } else {
            let Some(range) = math::conform_range(range, output.fps) else {
                self.warnings.insert(
                    "Resolve nested clips shorter than the project frame grid were omitted.".into(),
                );
                return Ok(None);
            };
            range
        };
        let offset = time_from_signed_frame(number(node, "In").unwrap_or(0), metadata.fps)
            .ok_or_else(|| format!("Resolve clip {name} has an invalid source trim"))?;
        let rate = text(node, "MediaFrameRate").and_then(math::frame_rate);
        let timemap = text(node, "MediaTimemapBA");
        if timemap.is_some_and(|value| !value.starts_with("02")) {
            self.warnings
                .insert("Resolve retimes were approximated at normal speed.".into());
        }
        if text(node, "EffectFiltersBA").is_some() || child(node, "FusionComposition").is_some() {
            self.warnings
                .insert("Resolve clip effects were omitted.".into());
        }
        if text(node, "MarkersBA").is_some() {
            self.warnings
                .insert("Resolve clip markers were omitted.".into());
        }
        let source = if let Some(sequence_id) =
            text(node, "MediaRef").and_then(|media| self.media_sequences.get(media).copied())
        {
            let (id, duration) = self.nested(sequence_id, output)?;
            if duration <= Time::ZERO {
                self.warnings.insert(format!(
                    "Resolve nested clip {name} contains no supported media and was omitted."
                ));
                return Ok(None);
            }
            Source::Nested(NestedClip {
                sequence_id: id,
                range,
                source_offset: offset,
                source_duration: duration,
            })
        } else if let Some(reference) = text(node, "MediaFilePath") {
            let path = resolve_media_path(self.path, reference)?;
            warn_if_offline(&path, &mut self.warnings);
            let trim_end = offset.saturating_add(range_duration(&range));
            let source_duration = timemap
                .and_then(|value| math::source_duration(value, rate.unwrap_or(metadata.fps)))
                .map(|duration| duration.max(trim_end));
            let enabled = !text(node, "IsEnabled")
                .or_else(|| text(node, "ClipEnabled"))
                .is_some_and(|v| v.eq_ignore_ascii_case("false") || v == "0");
            Source::Media(MediaClip {
                enabled,
                source_offset: offset,
                source_duration,
                stream: number(node, "MediaTrackIdx").unwrap_or(0),
                ..MediaClip::new(path, range)
            })
        } else {
            self.warnings.insert(format!(
                "Resolve clip {name} has no file-backed source and was omitted."
            ));
            return Ok(None);
        };
        Ok(Some(Clip { rate, source }))
    }

    fn nested(&mut self, id: &'a str, output: Metadata) -> Result<(Uuid, Time), String> {
        if let Some(value) = self.folded.get(id) {
            return Ok(*value);
        }
        let sequence = self
            .sequences
            .iter()
            .copied()
            .find(|sequence| sequence.id == id)
            .ok_or("The Resolve timeline references a missing nested sequence")?;
        let metadata = sequence.metadata()?;
        if metadata.fps != output.fps || metadata.canvas != output.canvas {
            self.warnings.insert(
                "Resolve nested sequence settings were conformed to the enclosing project.".into(),
            );
        }
        let (folded, _) = self.import_sequence(sequence, metadata, output)?;
        let duration = folded.duration();
        let value = (folded.id, duration);
        self.folded_sequences.push(folded);
        self.folded.insert(id, value);
        Ok(value)
    }

    fn transition(
        &self,
        node: Element<'a>,
        metadata: Metadata,
        output: Metadata,
    ) -> Option<(Range<Time>, String)> {
        let range = number(node, "Start")
            .zip(number(node, "Duration"))
            .and_then(|(s, d)| math::clip_range(s, d, metadata.start, metadata.fps))?;
        let range = if metadata.fps == output.fps {
            range
        } else {
            math::conform_range(range, output.fps)?
        };
        let name = text(node, "Name")
            .or_else(|| text(node, "TransitionType"))
            .unwrap_or("Cross Dissolve")
            .to_owned();
        Some((range, name))
    }

    fn push_tracks(
        &mut self,
        result: &mut FoldedSequence,
        kind: MediaTrackKind,
        canvas: CanvasSize,
        clips: Vec<Clip>,
        transitions: &[(Range<Time>, String)],
        step: Time,
    ) {
        let (lanes, overflowed) =
            pack_lanes(clips.into_iter().map(|clip| (clip.range(), clip)).collect());
        if overflowed {
            self.warnings
                .insert("Overlapping Resolve clips were placed on adjacent tracks.".into());
        }
        match kind {
            MediaTrackKind::Video => {
                for lane in lanes {
                    let mut items: Vec<VideoItem> =
                        lane.into_iter().map(|clip| clip.video(canvas)).collect();
                    apply_range_video_transitions(&mut items, transitions, canvas, step);
                    result.video_tracks.push(VisualTrack {
                        items: items.into(),
                        ..VisualTrack::default()
                    });
                }
            }
            MediaTrackKind::Audio => {
                for lane in lanes {
                    let mut items: Vec<AudioItem> = lane.into_iter().map(Clip::audio).collect();
                    apply_range_audio_transitions(&mut items, transitions, step);
                    result.audio_tracks.push(AudioTrack {
                        items: items.into(),
                        ..AudioTrack::default()
                    });
                }
            }
        }
    }
}

impl Clip {
    fn range(&self) -> Range<Time> {
        match &self.source {
            Source::Media(media) => media.range.clone(),
            Source::Nested(nested) => nested.range.clone(),
        }
    }

    fn video(self, canvas: CanvasSize) -> VideoItem {
        match self.source {
            Source::Media(media) => {
                let mut clip = media.video(canvas);
                if let Some(rate) = self.rate {
                    clip.playback_fps = rate;
                }
                clip
            }
            Source::Nested(nested) => nested.video(canvas),
        }
    }

    fn audio(self) -> AudioItem {
        match self.source {
            Source::Media(media) => media.audio(),
            Source::Nested(nested) => nested.audio(),
        }
    }
}
