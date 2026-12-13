mod math;
mod native;
mod xmeml;

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use flate2::bufread::GzDecoder;
use panko_core::{Fraction, Time};
use roxmltree::{Document, Node};
use shrimply_media_import::interchange::{
    MediaClip, MediaTrackKind, document, pack_lanes, project_name, resolve_media_path,
    warn_if_offline,
    xml::{at, attr, child, children, number, text},
};
use shrimply_project_document::project::{AudioTrack, CanvasSize, Project, VisualTrack};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};

pub use shrimply_project_document::project::InterchangeDocument as ImportResult;

const MAX_XML_BYTES: u64 = 128 * 1024 * 1024;

pub fn from_file(path: &Path) -> Result<ImportResult, String> {
    let contents = read_xml(path)?;
    let xml = Document::parse(&contents)
        .map_err(|error| format!("Invalid Premiere project XML: {error}"))?;
    native::parse(path, xml.root_element())
}

pub fn from_xmeml_document(path: &Path, xml: &Document<'_>) -> Result<ImportResult, String> {
    xmeml::parse(path, xml.root_element())
}

fn read_xml(path: &Path) -> Result<String, String> {
    let read_error = |error| format!("Could not read {}: {error}", path.display());
    let mut file = BufReader::new(File::open(path).map_err(read_error)?);
    let mut contents = String::new();
    if file
        .fill_buf()
        .map_err(read_error)?
        .starts_with(&[0x1f, 0x8b])
    {
        GzDecoder::new(file)
            .take(MAX_XML_BYTES + 1)
            .read_to_string(&mut contents)
    } else {
        file.take(MAX_XML_BYTES + 1).read_to_string(&mut contents)
    }
    .map_err(read_error)?;
    if contents.len() as u64 > MAX_XML_BYTES {
        return Err("Project XML exceeds 128 MiB".into());
    }
    Ok(contents)
}

fn is_true(value: &str) -> bool {
    value.eq_ignore_ascii_case("true") || value == "1"
}

fn is_false(value: &str) -> bool {
    value.eq_ignore_ascii_case("false") || value == "0"
}

fn project(
    source: &Path,
    name: Option<&str>,
    fps: Fraction,
    canvas: Option<CanvasSize>,
    warnings: &mut BTreeSet<String>,
) -> Result<Project, String> {
    let mut project = Project {
        name: project_name(name, source, "Imported sequence"),
        ..Project::default()
    };
    let canvas = canvas.unwrap_or_else(|| {
        warnings.insert(format!(
            "The sequence has no frame dimensions. Using {} × {}.",
            project.canvas_size.width, project.canvas_size.height
        ));
        project.canvas_size
    });
    project.set_video_settings(canvas, fps)?;
    Ok(project)
}

struct Clip {
    media: MediaClip,
    enabled: bool,
    speed: Fraction,
}

fn push_tracks(
    project: &mut Project,
    kind: MediaTrackKind,
    enabled: bool,
    clips: Vec<Clip>,
    warnings: &mut BTreeSet<String>,
) {
    // An interchange track can contain overlapping source intervals even without
    // transition records. Put those clips on adjacent tracks so both cuts survive.
    let (lanes, overflowed) = pack_lanes(
        clips
            .into_iter()
            .map(|clip| (clip.media.range.clone(), clip))
            .collect(),
    );
    if overflowed {
        warnings.insert("Overlapping clips were placed on adjacent tracks.".into());
    }
    match kind {
        MediaTrackKind::Video => project.video_tracks.extend(lanes.into_iter().map(|clips| {
            VisualTrack {
                enabled,
                items: clips
                    .into_iter()
                    .map(|clip| {
                        let mut item = clip.media.video(project.canvas_size);
                        item.playback_speed = clip.speed;
                        if !clip.enabled {
                            item.visibility = TimelineValue::new_const(TimelineBool::False);
                        }
                        item
                    })
                    .collect(),
                ..VisualTrack::default()
            }
        })),
        MediaTrackKind::Audio => project.audio_tracks.extend(lanes.into_iter().map(|clips| {
            AudioTrack {
                enabled,
                items: clips
                    .into_iter()
                    .map(|clip| {
                        let mut item = clip.media.audio();
                        item.playback_speed = clip.speed;
                        item.enabled = clip.enabled;
                        item
                    })
                    .collect(),
                ..AudioTrack::default()
            }
        })),
    }
}
