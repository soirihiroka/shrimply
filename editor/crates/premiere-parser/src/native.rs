use std::collections::HashMap;

use super::*;
use math::{tick_frame_rate, tick_time};

pub(super) fn parse(path: &Path, root: Node<'_, '_>) -> Result<ImportResult, String> {
    if !root.has_tag_name("PremiereData") {
        return Err("Expected a PremiereData project file".into());
    }
    let mut sequences =
        children(root, "Sequence").filter(|node| child(*node, "TrackGroups").is_some());
    let sequence = sequences
        .next()
        .ok_or("The Premiere project contains no timeline sequence")?;
    let mut warnings = BTreeSet::new();
    if sequences.next().is_some() {
        warnings.insert("The Premiere project contains multiple sequences. Only the first sequence was imported.".into());
    }

    let graph = Graph::new(root);
    let groups: Vec<_> = at(sequence, &["TrackGroups"])
        .into_iter()
        .flat_map(|node| children(node, "TrackGroup"))
        .filter_map(|node| graph.follow(node, &["Second"]))
        .collect();
    let video = groups
        .iter()
        .copied()
        .find(|node| node.has_tag_name("VideoTrackGroup"))
        .ok_or("The Premiere sequence has no video settings")?;
    let fps = at(video, &["TrackGroup"])
        .and_then(|node| number::<i64>(node, "FrameRate"))
        .and_then(tick_frame_rate)
        .ok_or("The Premiere sequence has no usable frame rate")?;
    let canvas = text(video, "FrameRect").and_then(frame_size);
    let mut project = project(path, text(sequence, "Name"), fps, canvas, &mut warnings)?;

    for group in groups {
        let kind = match group.tag_name().name() {
            "VideoTrackGroup" => TrackKind::Video,
            "AudioTrackGroup" => TrackKind::Audio,
            "DataTrackGroup" => {
                if tracks(group).next().is_some() {
                    warnings
                        .insert("Premiere data tracks, including captions, were omitted.".into());
                }
                continue;
            }
            _ => {
                warnings.insert(format!(
                    "Premiere track group {} was omitted.",
                    group.tag_name().name()
                ));
                continue;
            }
        };
        let mut tracks: Vec<_> = tracks(group).collect();
        tracks.sort_by_key(|track| {
            track
                .attribute("Index")
                .and_then(|index| index.parse::<u32>().ok())
        });
        for reference in tracks {
            let Some(track) = graph
                .resolve(reference)
                .and_then(|track| child(track, "ClipTrack"))
            else {
                warnings.insert("A Premiere track reference could not be resolved.".into());
                continue;
            };
            let metadata = child(track, "Track");
            let enabled = !metadata
                .and_then(|node| text(node, "IsMuted"))
                .is_some_and(is_true);
            if at(track, &["TransitionItems", "TrackItems"])
                .is_some_and(|items| items.children().any(|node| node.is_element()))
            {
                warnings.insert("Premiere transitions were imported as cuts.".into());
            }
            let clips = at(track, &["ClipItems", "TrackItems"])
                .into_iter()
                .flat_map(|node| children(node, "TrackItem"))
                .filter_map(|reference| {
                    let Some(item) = graph.resolve(reference) else {
                        warnings.insert("A Premiere clip reference could not be resolved.".into());
                        return None;
                    };
                    graph.clip(path, item, kind, &mut warnings)
                })
                .collect();
            push_tracks(&mut project, kind, enabled, clips, &mut warnings);
        }
    }
    if project.video_tracks.is_empty() && project.audio_tracks.is_empty() {
        return Err("The Premiere sequence has no readable video or audio tracks".into());
    }
    warnings.insert("Premiere effects, graphics, mixer settings, and markers are outside the native importer’s scope.".into());
    finish(project, warnings)
}

struct Graph<'a, 'input> {
    ids: HashMap<&'a str, Node<'a, 'input>>,
    uids: HashMap<&'a str, Node<'a, 'input>>,
}

impl<'a, 'input> Graph<'a, 'input> {
    fn new(root: Node<'a, 'input>) -> Self {
        let mut graph = Self {
            ids: HashMap::new(),
            uids: HashMap::new(),
        };
        for node in root.children().filter(Node::is_element) {
            if let Some(id) = node.attribute("ObjectID") {
                graph.ids.insert(id, node);
            }
            if let Some(id) = node.attribute("ObjectUID") {
                graph.uids.insert(id, node);
            }
        }
        graph
    }

    fn resolve(&self, node: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
        if let Some(id) = node.attribute("ObjectRef") {
            self.ids.get(id).copied()
        } else if let Some(id) = node.attribute("ObjectURef") {
            self.uids.get(id).copied()
        } else {
            Some(node)
        }
    }

    fn follow(
        &self,
        node: Node<'a, 'input>,
        elements: &[&'static str],
    ) -> Option<Node<'a, 'input>> {
        self.resolve(at(node, elements)?)
    }

    fn clip(
        &self,
        path: &Path,
        item: Node<'a, 'input>,
        kind: TrackKind,
        warnings: &mut BTreeSet<String>,
    ) -> Option<Clip> {
        let Some((binding, timing, subclip)) = self.clip_binding(item) else {
            warnings.insert("A Premiere clip could not be resolved.".into());
            return None;
        };
        let name = text(subclip, "Name").unwrap_or("Unnamed clip");
        let start = number(timing, "Start").unwrap_or(0);
        let Some(end) = number(timing, "End").filter(|end| *end > start && start >= 0) else {
            warnings.insert(format!("Skipped {name}: invalid timeline range."));
            return None;
        };
        let Some(source) = self.follow(binding, &["Source"]) else {
            warnings.insert(format!("Skipped {name}: unresolved media source."));
            return None;
        };
        let Some(media) = self.follow(source, &["MediaSource", "Media"]) else {
            warnings.insert(format!(
                "Skipped {name}: unsupported Premiere source {}.",
                source.tag_name().name()
            ));
            return None;
        };
        let Some(path) = native_path(path, media, warnings) else {
            warnings.insert(format!("Skipped {name}: no file-backed media."));
            return None;
        };
        let stream_tag = match kind {
            TrackKind::Video => "VideoStream",
            TrackKind::Audio => "AudioStream",
        };
        let duration = self
            .follow(media, &[stream_tag])
            .and_then(|stream| number(stream, "Duration"))
            .or_else(|| number(source, "OriginalDuration"))
            .filter(|duration| *duration > 0);
        let mut offset: i64 = number(binding, "InPoint").unwrap_or_default();
        if text(media, "Infinite").is_some_and(is_true)
            && shrimply_media_import::image_kind(&path).is_some()
        {
            // Premiere can set synthetic timecode on a still frame.
            offset = 0;
        } else if let Some(media_start) = number::<i64>(media, "Start")
            && media_start > 0
            && offset >= media_start
            && duration
                .is_some_and(|duration| offset >= duration && offset - media_start < duration)
        {
            offset -= media_start;
        }
        let speed = text(binding, "PlaybackSpeed").and_then(|speed| speed.parse::<Fraction>().ok());
        let speed = match speed {
            Some(speed)
                if speed > panko_core::FRACTION_ZERO && panko_core::fraction_is_finite(speed) =>
            {
                speed
            }
            Some(_) => {
                warnings.insert(format!(
                    "Premiere reverse or freeze speed on {name} was omitted."
                ));
                Fraction::from(1u64)
            }
            None => Fraction::from(1u64),
        };
        if child(binding, "TimeRemapping").is_some() {
            warnings.insert("Premiere variable-speed remapping was omitted.".into());
        }
        Some(Clip {
            media: MediaClip {
                path,
                range: tick_time(start)..tick_time(end),
                source_offset: tick_time(offset.max(0)),
                source_duration: duration.map(tick_time),
                stream: 0,
            },
            enabled: !at(item, &["ClipTrackItem"])
                .and_then(|item| text(item, "IsMuted"))
                .is_some_and(is_true),
            speed,
        })
    }

    fn clip_binding(
        &self,
        item: Node<'a, 'input>,
    ) -> Option<(Node<'a, 'input>, Node<'a, 'input>, Node<'a, 'input>)> {
        let item = child(item, "ClipTrackItem")?;
        let timing = child(item, "TrackItem")?;
        let subclip = self.follow(item, &["SubClip"])?;
        let binding = child(self.follow(subclip, &["Clip"])?, "Clip")?;
        Some((binding, timing, subclip))
    }
}

fn tracks<'a, 'input>(group: Node<'a, 'input>) -> impl Iterator<Item = Node<'a, 'input>> {
    at(group, &["TrackGroup", "Tracks"])
        .into_iter()
        .flat_map(|node| children(node, "Track"))
}

fn frame_size(rectangle: &str) -> Option<CanvasSize> {
    let mut fields = rectangle
        .split(',')
        .map(|value| value.trim().parse::<u32>().ok());
    let left = fields.next()??;
    let top = fields.next()??;
    let width = fields.next()??.checked_sub(left)?;
    let height = fields.next()??.checked_sub(top)?;
    Some(CanvasSize { width, height })
}

fn native_path(
    project: &Path,
    media: Node<'_, '_>,
    warnings: &mut BTreeSet<String>,
) -> Option<PathBuf> {
    let mut offline = None;
    for key in ["ActualMediaFilePath", "FilePath", "RelativePath"] {
        let Some(reference) =
            text(media, key).filter(|reference| reference.parse::<i64>().is_err())
        else {
            continue;
        };
        match media_path(project, reference) {
            Ok(path) if path.is_file() => return Some(path),
            Ok(path) => {
                offline.get_or_insert(path);
            }
            Err(error) => {
                warnings.insert(error);
            }
        }
    }
    if let Some(path) = &offline {
        warnings.insert(format!("Media is offline: {}", path.display()));
    }
    offline
}
