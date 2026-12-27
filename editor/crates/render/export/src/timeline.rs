//! Editable cuts referencing the original media. No decoding or rendering.
mod math;
mod xml;

use crate::project::{
    ItemRef, Project, TrackRef, VisualSource, playback_speed_is_default, project_directory,
};
use math::Cut;
use panko_core::{Time, fraction_as_f64};
use serde_json::json;
use std::{
    collections::{HashMap, hash_map::Entry},
    fmt::Write,
    path::Path,
};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xmeml,
    Fcpxml,
    Otio,
    Edl,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Xmeml, Self::Fcpxml, Self::Otio, Self::Edl];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Xmeml => "xml",
            Self::Fcpxml => "fcpxml",
            Self::Otio => "otio",
            Self::Edl => "edl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Xmeml => "Final Cut Pro 7 XML (.xml)",
            Self::Fcpxml => "Final Cut Pro XML (.fcpxml)",
            Self::Otio => "OpenTimelineIO (.otio)",
            Self::Edl => "CMX 3600 EDL (.edl)",
        }
    }

    pub fn export(self, project: &Project) -> Result<String, String> {
        let timeline = Timeline::collect(project, self)?;
        match self {
            Self::Xmeml => xml::xmeml(&timeline),
            Self::Fcpxml => xml::fcpxml(&timeline),
            Self::Otio => Ok(timeline.otio()),
            Self::Edl => timeline.edl(),
        }
    }
}

struct Timeline<'a> {
    project: &'a Project,
    sources: Vec<Source<'a>>,
    tracks: Vec<Track>,
}

struct Source<'a> {
    name: &'a str,
    url: Url,
    duration: i64,
    video: bool,
    audio: bool,
}

struct Track {
    video: bool,
    enabled: bool,
    clips: Vec<Clip>,
}

struct Clip {
    source: usize,
    enabled: bool,
    stream: u32,
    cut: Cut,
}

impl<'a> Timeline<'a> {
    fn collect(project: &'a Project, format: Format) -> Result<Self, String> {
        let mut sources = Vec::new();
        let mut ids = HashMap::new();
        let mut tracks = Vec::new();
        let picture_only = format == Format::Edl;
        let directory = project_directory();
        for track in project
            .video_tracks
            .iter()
            .map(TrackRef::Video)
            .chain(project.audio_tracks.iter().map(TrackRef::Audio))
        {
            let video = matches!(track, TrackRef::Video(_));
            let enabled = track.enabled();
            if picture_only && !(video && enabled) {
                continue;
            }
            let mut clips = Vec::new();
            for item in track.items() {
                let Some(asset) = item.asset() else { continue };
                let (visible, offset, duration, speed, stream) = match item {
                    ItemRef::Video(v) => {
                        let (offset, duration) = match v.content {
                            VisualSource::Image => (Time::ZERO, Time::ZERO),
                            _ if v.is_video_media()
                                || matches!(
                                    v.content,
                                    VisualSource::Gif | VisualSource::AnimatedImage
                                ) =>
                            {
                                (v.time_offset, v.source_duration)
                            }
                            _ => continue,
                        };
                        (
                            v.visibility.value_at(Time::ZERO).get(),
                            offset,
                            duration,
                            &v.playback_speed,
                            v.track_id,
                        )
                    }
                    ItemRef::Audio(a) if a.uses_file_asset() => (
                        a.enabled,
                        a.time_offset,
                        a.source_duration,
                        &a.playback_speed,
                        a.track_id,
                    ),
                    _ => continue,
                };
                if picture_only && !visible {
                    continue;
                }
                let path = asset.path();
                if asset.is_bound() {
                    return Err(format!(
                        "Timeline export requires local media. Relink {} to a file first.",
                        path.display()
                    ));
                }
                if !playback_speed_is_default(speed) {
                    return Err(format!(
                        "Timeline export requires normal playback speed for {}.",
                        path.display()
                    ));
                }
                if stream != 0 && format != Format::Xmeml {
                    return Err(format!(
                        "Use Final Cut Pro 7 XML to export alternate streams of {}.",
                        path.display()
                    ));
                }
                let cut = Cut::new(project.fps, item.times(), offset, duration)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                let source = match ids.entry(path) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => {
                        let id = sources.len();
                        sources.push(Source::new(path, &directory)?);
                        entry.insert(id);
                        id
                    }
                };
                let media = &mut sources[source];
                media.duration = media.duration.max(cut.source_duration);
                media.video |= video;
                media.audio |= !video;
                clips.push(Clip {
                    source,
                    enabled: visible,
                    stream,
                    cut,
                });
            }
            if !clips.is_empty() {
                tracks.push(Track {
                    video,
                    enabled,
                    clips,
                });
            }
        }
        if tracks.is_empty() {
            return Err(if picture_only {
                "EDL requires an enabled video track with local media."
            } else {
                "There are no file-backed video, image or audio clips on the main timeline."
            }
            .into());
        }
        Ok(Self {
            project,
            sources,
            tracks,
        })
    }

    fn otio(&self) -> String {
        // OTIO stores the rate as a JSON number. Keep all edit points in integer frames.
        let rate = fraction_as_f64(self.project.fps);
        let time = |value: i64| json!({"OTIO_SCHEMA":"RationalTime.1", "value":value, "rate":rate});
        let range = |start, duration| {
            json!({
                "OTIO_SCHEMA":"TimeRange.1", "start_time":time(start), "duration":time(duration)
            })
        };
        let tracks: Vec<_> = self.tracks.iter().map(|track| {
            let mut children = Vec::new();
            let mut cursor = 0;
            for clip in &track.clips {
                let cut = &clip.cut;
                if cursor < cut.start {
                    children.push(json!({"OTIO_SCHEMA":"Gap.1", "source_range":range(0, cut.start - cursor)}));
                }
                let source = &self.sources[clip.source];
                children.push(json!({
                    "OTIO_SCHEMA":"Clip.2", "name":source.name, "enabled":clip.enabled,
                    "source_range":range(cut.source_in, cut.end - cut.start),
                    "active_media_reference_key":"DEFAULT_MEDIA",
                    "media_references":{"DEFAULT_MEDIA":{
                        "OTIO_SCHEMA":"ExternalReference.1", "target_url":source.url.as_str(),
                        "available_range":range(0, source.duration)
                    }}
                }));
                cursor = cut.end;
            }
            json!({"OTIO_SCHEMA":"Track.1", "kind":if track.video {"Video"} else {"Audio"},
                "enabled":track.enabled, "children":children})
        }).collect();
        json!({"OTIO_SCHEMA":"Timeline.1", "name":self.project.name,
            "tracks":{"OTIO_SCHEMA":"Stack.1", "children":tracks}})
        .to_string()
    }

    fn edl(&self) -> Result<String, String> {
        let [track] = self.tracks.as_slice() else {
            return Err(
                "EDL supports one enabled video track. Use XML or OTIO for multiple tracks.".into(),
            );
        };
        if track.clips.len() > 999 {
            return Err(
                "CMX 3600 supports up to 999 events. Use XML or OTIO for longer edits.".into(),
            );
        }
        let fps = self.project.fps;
        if !matches!(math::timebase(fps)?, (24 | 30, _) | (25, false)) {
            return Err("CMX 3600 export supports 23.976, 24, 25, 29.97 or 30 fps.".into());
        }
        let tc = |frame| math::timecode(frame, fps);
        let title = self.project.name.replace(['\r', '\n'], " ");
        let mut output = format!("TITLE: {title}\r\nFCM: NON-DROP FRAME\r\n");
        for (index, clip) in track.clips.iter().enumerate() {
            let cut = &clip.cut;
            let source = &self.sources[clip.source];
            let name = source.name.replace(['\r', '\n'], " ");
            write!(
                output,
                "\r\n{:03}  AX       V     C        {} {} {} {}\r\n* FROM CLIP NAME: {name}\r\n* FROM CLIP: {}\r\n",
                index + 1,
                tc(cut.source_in)?,
                tc(cut.source_out)?,
                tc(cut.start)?,
                tc(cut.end)?,
                source.url
            )
            .unwrap();
        }
        Ok(output)
    }
}

impl<'a> Source<'a> {
    fn new(path: &'a Path, directory: &Path) -> Result<Self, String> {
        let path_error = || format!("Invalid media path: {}", path.display());
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(path_error)?;
        let absolute = std::path::absolute(directory.join(path)).map_err(|_| path_error())?;
        let url = Url::from_file_path(absolute).map_err(|_| path_error())?;
        Ok(Self {
            name,
            url,
            duration: 0,
            video: false,
            audio: false,
        })
    }
}
