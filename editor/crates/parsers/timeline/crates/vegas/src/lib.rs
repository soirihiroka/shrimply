//! Native Sony and MAGIX VEGAS Pro timelines.
mod math;
mod riff;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use panko_core::Time;
use riff::{
    Tag::{Leaf, List},
    bytes, children, payload, required, string, word,
};
use shrimply_media_import::interchange::{
    MediaClip, MediaTrackKind, document, math::frame_rate, pack_tracks, project_base, project_name,
    push_tracks, resolve_media_path, warn_if_offline,
};
use shrimply_project_document::project::{
    Asset, CanvasSize, CommentItem, CommentTrack, InterchangeDocument, Project, unscaled_time_delta,
};
use uuid::{Uuid, uuid};

const SETTINGS: Uuid = uuid!("b28f2d5a-230f-11d2-86af-00c04f8edb8a");
const POOL: Uuid = uuid!("b28f2d5b-230f-11d2-86af-00c04f8edb8a");
const MEDIA: Uuid = uuid!("b28f2d5d-230f-11d2-86af-00c04f8edb8a");
const TIMELINE: Uuid = uuid!("4d6c0747-2316-11d2-86b0-00c04f8edb8a");
const TRACK: Uuid = uuid!("4d6c0748-2316-11d2-86b0-00c04f8edb8a");
const EVENTS: Uuid = uuid!("4d6c0749-2316-11d2-86b0-00c04f8edb8a");
const EVENT: Uuid = uuid!("4d6c074a-2316-11d2-86b0-00c04f8edb8a");
const TIMING: Uuid = uuid!("168d206a-2321-11d2-86b0-00c04f8edb8a");
const TAKE: Uuid = uuid!("168d206d-2321-11d2-86b0-00c04f8edb8a");
const GROUPS: Uuid = uuid!("b8e73e18-7f4c-456b-93cd-6866b95e5f2b");
const GROUP: Uuid = uuid!("e901e132-c677-4604-ac9d-db0b87b4eebd");
const MARKERS: Uuid = uuid!("90020ef4-392d-11d2-86c7-00c04f8edb8a");
const MARKER: Uuid = uuid!("abf76256-392d-11d2-86c7-00c04f8edb8a");
const MAX_PROJECT_BYTES: usize = 128 * 1024 * 1024;

pub fn from_file(path: &Path) -> Result<InterchangeDocument, String> {
    let data = Asset::new(path)
        .snapshot_current()?
        .read_bounded(MAX_PROJECT_BYTES)?;
    let root = riff::project(&data)?;
    let settings = required(root, Leaf(SETTINGS), "settings")?;
    let mut project = Project {
        name: project_name(None, path, "Imported VEGAS project"),
        ..Project::default()
    };
    // The video block follows three variable-length UTF-16 paths and a final NUL.
    let mut video = payload(settings)?;
    for field in [60, 64, 68] {
        video = video
            .get(word(settings, field)? as usize..)
            .ok_or("Invalid VEGAS path length")?;
    }
    let canvas = CanvasSize {
        width: word(video, 6)?,
        height: word(video, 10)?,
    };
    let fps =
        frame_rate(f64::from_le_bytes(bytes(settings, 16)?)).ok_or("Invalid VEGAS frame rate")?;
    project.set_video_settings(canvas, fps)?;
    let step = project.frame_step();

    let mut importer = Importer {
        media: media_pool(root, path, &string(settings, 60)?.replace('\\', "/"))?,
        groups: event_groups(root)?,
        channels: HashSet::new(),
        warnings: BTreeSet::new(),
        step,
    };
    let timeline = required(root, List(TIMELINE), "timeline")?;
    for track in children(timeline, List(TRACK))? {
        let header = required(track, Leaf(EVENTS), "track header")?;
        let kind = match word(header, 12)? {
            3 => MediaTrackKind::Video,
            2 => MediaTrackKind::Audio,
            _ => {
                importer
                    .warnings
                    .insert("Unsupported VEGAS track types were skipped.".into());
                continue;
            }
        };
        let enabled = word(header, 4)? & 2 == 0;
        let mut clips = Vec::new();
        for list in children(track, List(EVENTS))? {
            for event in children(list, List(EVENT))? {
                if let Some(clip) = importer.clip(event, kind)? {
                    clips.push(clip);
                }
            }
        }
        push_tracks(
            &mut project,
            kind,
            enabled,
            clips,
            &[],
            &mut importer.warnings,
        );
    }
    if !project.has_timeline_items() {
        return Err(
            "No supported file-backed video, image or audio events in this VEGAS project.".into(),
        );
    }
    // VEGAS serializes the topmost picture first. Shrimply composites from the bottom up.
    project.video_tracks.reverse();
    project.comment_tracks = comments(root, step)?;
    importer.warnings.insert("VEGAS effects, pan/crop, track motion, mixer settings, loops and envelopes were omitted. Fades use Shrimply curves.".into());
    document(project, importer.warnings)
}

struct Source {
    path: PathBuf,
    start: Time,
    duration: Option<Time>,
    reverse: bool,
}

fn media_pool(root: &[u8], path: &Path, saved: &str) -> Result<HashMap<u32, Source>, String> {
    let pool = required(root, List(POOL), "media pool")?;
    let mut media = HashMap::new();
    for entry in children(pool, Leaf(MEDIA))? {
        let id = word(entry, 60)?;
        let reference = string(entry, 36)?.replace('\\', "/");
        let (file, start, duration, reverse) =
            if let Some(subclip) = reference.strip_prefix("META:/SubClip/{") {
                // VEGAS writes {file} (name)[start][length][reverse] in 100 ns units.
                let Some((file, suffix)) = subclip.rsplit_once("} (") else {
                    continue;
                };
                let Some((_, fields)) = suffix.rsplit_once(")[") else {
                    continue;
                };
                let mut values = fields.trim_end_matches(']').split("][");
                let mut time = || {
                    let ticks = values
                        .next()
                        .and_then(|value| value.parse().ok())
                        .ok_or("Invalid VEGAS subclip time")?;
                    math::time(ticks)
                };
                let start = time()?;
                let duration = time()?;
                let reverse = match values.next() {
                    Some("0") => false,
                    Some("1") => true,
                    _ => continue,
                };
                (file, start, Some(duration), reverse)
            } else {
                (reference.as_str(), Time::ZERO, None, false)
            };
        if file.is_empty()
            || file.starts_with("META:")
            || Path::new(file)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("veg"))
        {
            continue;
        }
        let mut source = resolve_media_path(path, file)?;
        // Preserve relative locations when a project moves with its media directory.
        if !source.is_file()
            && let Some(folder) = Path::new(saved).parent()
            && let Ok(relative) = Path::new(file).strip_prefix(folder)
        {
            let moved = project_base(path).join(relative);
            if moved.is_file() {
                source = moved;
            }
        }
        let source = Source {
            path: source,
            start,
            duration,
            reverse,
        };
        if media.insert(id, source).is_some() {
            return Err(format!("Duplicate VEGAS media ID {id}"));
        }
    }
    Ok(media)
}

fn event_groups(root: &[u8]) -> Result<HashMap<u64, u64>, String> {
    let mut groups = HashMap::new();
    for list in children(root, List(GROUPS))? {
        for (index, group) in children(list, Leaf(GROUP))?.into_iter().enumerate() {
            let count = word(group, 8)? as usize;
            let (members, _) = payload(group)?.as_chunks::<8>();
            for &id in members.get(..count).ok_or("Truncated VEGAS group")? {
                groups.insert(u64::from_le_bytes(id), index as u64 + 1);
            }
        }
    }
    Ok(groups)
}

fn comments(root: &[u8], step: Time) -> Result<Vec<CommentTrack>, String> {
    let mut items = Vec::new();
    for list in children(root, List(MARKERS))? {
        for marker in children(list, Leaf(MARKER))? {
            let mut range = math::range(marker, 8, step)?;
            range.end = range.end.max(range.start.saturating_add(step));
            let mut label = string(marker, 32)?;
            if label.is_empty() {
                label = format!("Marker {}", word(marker, 24)?);
            }
            let item = CommentItem::new(range.start, range.end, label);
            items.push((range, item));
        }
    }
    Ok(pack_tracks(items)
        .into_iter()
        .map(|items| CommentTrack {
            items: items.into(),
            ..CommentTrack::default()
        })
        .collect())
}

struct Importer {
    media: HashMap<u32, Source>,
    groups: HashMap<u64, u64>,
    channels: HashSet<(u64, u32, Time, Time, Time)>,
    warnings: BTreeSet<String>,
    step: Time,
}

impl Importer {
    fn clip(&mut self, event: &[u8], kind: MediaTrackKind) -> Result<Option<MediaClip>, String> {
        let timing = required(event, Leaf(TIMING), "event timing")?;
        let mut range = math::range(timing, 16, self.step)?;
        if range.is_empty() {
            self.warnings
                .insert("VEGAS events shorter than one frame were skipped.".into());
            return Ok(None);
        }
        let takes = children(event, Leaf(TAKE))?;
        if takes.is_empty() {
            self.warnings
                .insert("Empty VEGAS events were skipped.".into());
            return Ok(None);
        }
        let take = takes
            .get(word(timing, 32)? as usize)
            .ok_or("Invalid VEGAS active take index")?;
        let id = word(take, 36)?;
        let Some(source) = self.media.get(&id) else {
            self.warnings.insert("Events without a direct media file, including generators, titles and nested projects, were skipped.".into());
            return Ok(None);
        };
        let group_id = self
            .groups
            .get(&u64::from_le_bytes(bytes(timing, 64)?))
            .copied();
        let speed = math::speed(timing)?;
        let trim = math::ticks(take, 16)?.scaled(speed);
        let mut source_offset = source.start.saturating_add(trim);
        let mut source_duration = None;
        if let Some(duration) = source.duration {
            let remaining = duration.saturating_sub(trim);
            let end = range
                .start
                .saturating_add(unscaled_time_delta(remaining, speed).snapped(self.step));
            if end < range.end {
                self.warnings.insert(
                    "Events extending beyond a VEGAS subclip were trimmed to its bounds.".into(),
                );
                range.end = end;
                if range.is_empty() {
                    return Ok(None);
                }
            }
            if source.reverse {
                source_offset = source.start.saturating_add(remaining);
            }
            source_duration = Some(source.start.saturating_add(duration));
        }
        // VEGAS can split a surround stream into grouped mono/stereo channel events.
        // Shrimply decodes the complete stream, so play it only once.
        if kind == MediaTrackKind::Audio
            && word(take, 12)? != 0
            && let Some(group) = group_id
            && !self
                .channels
                .insert((group, id, range.start, range.end, source_offset))
        {
            self.warnings
                .insert("Grouped VEGAS audio channels were combined into one stream.".into());
            return Ok(None);
        }
        warn_if_offline(&source.path, &mut self.warnings);
        let mix = payload(timing)?;
        let level = f32::from_le_bytes(bytes(mix, 12)?);
        if !level.is_finite() || level < 0.0 {
            return Err("Invalid VEGAS event level".into());
        }
        Ok(Some(MediaClip {
            speed: if source.reverse { -speed } else { speed },
            source_duration,
            source_offset,
            group_id,
            level,
            fades: [
                math::ticks(mix, 40)?.snapped(self.step),
                math::ticks(mix, 48)?.snapped(self.step),
            ],
            ..MediaClip::new(source.path.clone(), range)
        }))
    }
}
