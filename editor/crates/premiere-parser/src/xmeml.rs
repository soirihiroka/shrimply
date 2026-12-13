use std::collections::HashMap;

use super::math::{tick_time, timebase_frame_rate};
use panko_core::time_from_signed_frame;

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

    // Full file definitions may be in a different track, bin, or nested sequence.
    let files = root
        .descendants()
        .filter(|node| node.has_tag_name("file") && text(*node, "pathurl").is_some())
        .filter_map(|node| Some((node.attribute("id")?, node)))
        .collect();
    let context = Context { path, fps, files };
    for (tag, kind) in [
        ("video", MediaTrackKind::Video),
        ("audio", MediaTrackKind::Audio),
    ] {
        let tracks = at(sequence, &["media", tag])
            .into_iter()
            .flat_map(|media| children(media, "track"));
        for track in tracks {
            // Premiere's XML exports stereo tracks as two mono views of the same clips.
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
            let mut clips = Vec::new();
            for (index, &entry) in entries.iter().enumerate() {
                match entry.tag_name().name() {
                    "clipitem" => {
                        let previous = index
                            .checked_sub(1)
                            .and_then(|index| entries.get(index))
                            .copied();
                        let next = entries.get(index + 1).copied();
                        if let Some(clip) = context.clip(entry, previous, next, &mut warnings) {
                            clips.push(clip);
                        }
                    }
                    "transitionitem" => {
                        warnings.insert("XML transitions were imported as cuts.".into());
                    }
                    _ => {
                        warnings.insert("XML generators and titles were omitted.".into());
                    }
                }
            }
            push_tracks(&mut project, kind, enabled, clips, &mut warnings);
        }
    }
    if project.video_tracks.is_empty() && project.audio_tracks.is_empty() {
        return Err("The XML sequence has no video or audio tracks".into());
    }
    if sequence
        .descendants()
        .any(|node| node.has_tag_name("marker"))
    {
        warnings.insert("XML markers were omitted.".into());
    }
    document(project, warnings)
}

struct Context<'a, 'input> {
    path: &'a Path,
    fps: Fraction,
    files: HashMap<&'a str, Node<'a, 'input>>,
}

impl Context<'_, '_> {
    fn clip(
        &self,
        node: Node<'_, '_>,
        previous: Option<Node<'_, '_>>,
        next: Option<Node<'_, '_>>,
        warnings: &mut BTreeSet<String>,
    ) -> Option<Clip> {
        let name = text(node, "name").unwrap_or("Unnamed clip");
        if child(node, "sequence").is_some() || child(node, "multiclip").is_some() {
            warnings.insert("XML nested sequences and multicam clips were omitted.".into());
            return None;
        }
        let Some((start, end, head_trim)) = self.placement(node, previous, next) else {
            warnings.insert(format!("Skipped {name}: invalid timeline range."));
            return None;
        };
        let Some(file) = child(node, "file") else {
            warnings.insert(format!("Skipped {name}: no file reference."));
            return None;
        };
        let file = if text(file, "pathurl").is_some() {
            file
        } else {
            file.attribute("id")
                .and_then(|id| self.files.get(id).copied())
                .unwrap_or(file)
        };
        let Some(reference) = text(file, "pathurl") else {
            warnings.insert(format!("Skipped {name}: no media path."));
            return None;
        };
        let path = resolve_media_path(self.path, reference)
            .map_err(|error| warnings.insert(error))
            .ok()?;
        warn_if_offline(&path, warnings);
        let source_rate = rate(node).or_else(|| rate(file)).unwrap_or(self.fps);
        let source_offset = number(node, "pproTicksIn")
            .map(tick_time)
            .or_else(|| time_from_signed_frame(number(node, "in").unwrap_or_default(), source_rate))
            .unwrap_or_default()
            .saturating_add(head_trim)
            .max(Time::ZERO);
        let source_duration = number(file, "duration")
            .and_then(|frames| time_from_signed_frame(frames, rate(file).unwrap_or(source_rate)))
            .filter(|duration| *duration > Time::ZERO);
        if child(node, "filter").is_some() {
            warnings.insert("XML effects and retiming filters were omitted.".into());
        }
        Some(Clip {
            media: MediaClip {
                path,
                range: start..end,
                source_offset,
                source_duration,
                stream: 0,
            },
            enabled: !text(node, "enabled").is_some_and(is_false),
            speed: Fraction::from(1u64),
        })
    }

    fn placement(
        &self,
        node: Node<'_, '_>,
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
            time_from_signed_frame(start, self.fps)?,
            time_from_signed_frame(end, self.fps)?,
            time_from_signed_frame(head_trim, self.fps)?,
        ))
    }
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
