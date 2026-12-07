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
use shrimply_media_import::interchange::{MediaClip, document, interchange_path, pack_tracks};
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

fn children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children()
        .filter(move |child| child.has_tag_name(name))
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &'static str) -> Option<Node<'a, 'input>> {
    children(node, name).next()
}

fn at<'a, 'input>(node: Node<'a, 'input>, path: &[&'static str]) -> Option<Node<'a, 'input>> {
    path.iter().try_fold(node, |node, name| child(node, name))
}

fn text<'a>(node: Node<'a, '_>, name: &'static str) -> Option<&'a str> {
    child(node, name)?
        .text()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn number<T: std::str::FromStr>(node: Node<'_, '_>, name: &'static str) -> Option<T> {
    text(node, name)?.parse().ok()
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
        name: name
            .map(str::to_owned)
            .or_else(|| {
                source
                    .file_stem()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "Imported sequence".into()),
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

#[derive(Clone, Copy)]
enum TrackKind {
    Video,
    Audio,
}

struct Clip {
    media: MediaClip,
    enabled: bool,
    speed: Fraction,
}

fn push_tracks(
    project: &mut Project,
    kind: TrackKind,
    enabled: bool,
    clips: Vec<Clip>,
    warnings: &mut BTreeSet<String>,
) {
    // An interchange track can contain overlapping source intervals even without
    // transition records. Put those clips on adjacent tracks so both cuts survive.
    let mut lanes = pack_tracks(
        clips
            .into_iter()
            .map(|clip| (clip.media.range.clone(), clip))
            .collect(),
    );
    if lanes.is_empty() {
        lanes.push(Vec::new());
    }
    if lanes.len() > 1 {
        warnings.insert("Overlapping clips were placed on adjacent tracks.".into());
    }
    match kind {
        TrackKind::Video => project.video_tracks.extend(lanes.into_iter().map(|clips| {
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
        TrackKind::Audio => project.audio_tracks.extend(lanes.into_iter().map(|clips| {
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

fn media_path(project: &Path, reference: &str) -> Result<PathBuf, String> {
    let base = project.parent().unwrap_or_else(|| Path::new("."));
    let path = interchange_path(base, &reference.replace('\\', "/"))?;
    std::path::absolute(path).map_err(|error| error.to_string())
}

fn referenced_media(
    project: &Path,
    reference: &str,
    warnings: &mut BTreeSet<String>,
) -> Result<PathBuf, String> {
    let path = media_path(project, reference)?;
    if !path.is_file() {
        warnings.insert(format!("Media is offline: {}", path.display()));
    }
    Ok(path)
}

fn finish(project: Project, warnings: BTreeSet<String>) -> Result<ImportResult, String> {
    document(project, warnings.into_iter().collect())
}
