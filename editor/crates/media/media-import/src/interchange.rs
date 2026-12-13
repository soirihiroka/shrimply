//! File references and media clips shared by timeline importers.
use super::av::{check_cancellation, remux_to};
use super::*;
use percent_encoding::percent_decode_str;
use shrimply_project_document::project::{
    AudioSource, InterchangeDocument, SequenceReference, VisualSource,
};
use shrimply_resource_pipeline::CancelToken;
use std::collections::BTreeSet;
use std::io::{ErrorKind, Read};
use std::ops::Range;
use uuid::Uuid;

pub mod xml {
    use std::fs;
    use std::path::Path;

    use roxmltree::{Document, Node, ParsingOptions};

    pub type Element<'a> = Node<'a, 'a>;

    pub fn read_file(path: &Path) -> Result<String, String> {
        fs::read_to_string(path)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))
    }

    pub fn parse_str(xml: &str) -> Result<Document<'_>, roxmltree::Error> {
        Document::parse_with_options(
            xml,
            ParsingOptions {
                allow_dtd: true,
                ..ParsingOptions::default()
            },
        )
    }

    pub fn children<'a, 'input>(
        node: Node<'a, 'input>,
        name: &'static str,
    ) -> impl Iterator<Item = Node<'a, 'input>> {
        node.children()
            .filter(move |child| child.has_tag_name(name))
    }

    pub fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
        node.children().find(|child| child.has_tag_name(name))
    }

    pub fn at<'a, 'input>(node: Node<'a, 'input>, path: &[&str]) -> Option<Node<'a, 'input>> {
        path.iter().try_fold(node, |node, name| child(node, name))
    }

    pub fn text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
        child(node, name)?
            .text()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }

    pub fn number<T: std::str::FromStr>(node: Node<'_, '_>, name: &str) -> Option<T> {
        text(node, name)?.parse().ok()
    }

    pub fn attr<T: std::str::FromStr>(node: Node<'_, '_>, name: &str) -> Option<T> {
        node.attribute(name)?.parse().ok()
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum MediaTrackKind {
    Video,
    Audio,
}

pub fn sequence_reference(sequence_id: Uuid) -> SequenceReference {
    SequenceReference {
        sequence_id,
        instance_id: Uuid::new_v4(),
    }
}

pub struct NestedClip {
    pub sequence_id: Uuid,
    pub range: Range<Time>,
    pub source_offset: Time,
    pub source_duration: Time,
}

impl NestedClip {
    pub fn video(&self, canvas_size: CanvasSize) -> VideoItem {
        let mut item = VideoItem::background_item(canvas_size, self.range.start, self.range.end);
        item.content = VisualSource::FoldedSequence(sequence_reference(self.sequence_id));
        item.time_offset = self.source_offset;
        item.source_duration = self.source_duration;
        item
    }

    pub fn audio(&self) -> AudioItem {
        AudioItem::builder(self.range.start, self.range.end)
            .source(AudioSource::FoldedSequence(sequence_reference(
                self.sequence_id,
            )))
            .time_offset(self.source_offset)
            .source_duration(self.source_duration)
            .build()
    }
}

pub struct MediaClip {
    pub path: PathBuf,
    pub range: Range<Time>,
    pub source_offset: Time,
    pub source_duration: Option<Time>,
    /// Zero-based index among streams of the requested media kind.
    pub stream: u32,
}

impl MediaClip {
    fn source_duration(&self) -> Time {
        self.source_duration.unwrap_or_else(|| {
            self.source_offset
                .saturating_add(range_duration(&self.range))
        })
    }

    pub fn video(&self, canvas_size: CanvasSize) -> VideoItem {
        let duration = range_duration(&self.range);
        let (content, dimensions) = match image_reference(&self.path, canvas_size, duration) {
            Some((content, size)) => (content, size.ok()),
            None => (
                VisualSource::Media,
                video_dimensions(&self.path, self.stream),
            ),
        };
        let transform = dimensions
            .filter(|size| size.x > 0 && size.y > 0)
            .map(|size| Transform::natural_size(canvas_size, size.x, size.y))
            .unwrap_or_else(|| Transform::fill(canvas_size));
        let mut item = VideoItem::background_item(canvas_size, self.range.start, self.range.end);
        item.time_offset = self.source_offset;
        item.source_duration = self.source_duration();
        item.transform = transform.clone();
        item.default_transform = Some(transform);
        let size = dimensions.unwrap_or_default();
        item.source_width = size.x;
        item.source_height = size.y;
        if matches!(&content, VisualSource::LayeredImage(_)) {
            item.sample_method =
                TimelineValue::new_const(shrimply_property_model::VideoSampleMethod::Nearest);
        }
        item.content = content;
        item.track_id = self.stream;
        item.file = Asset::new(&self.path);
        item
    }

    pub fn audio(&self) -> AudioItem {
        AudioItem::builder(self.range.start, self.range.end)
            .time_offset(self.source_offset)
            .source_duration(self.source_duration())
            .track_id(self.stream)
            .file(Asset::new(&self.path))
            .build()
    }
}

pub fn document(
    project: Project,
    warnings: impl IntoIterator<Item = String>,
) -> Result<InterchangeDocument, String> {
    Ok(InterchangeDocument {
        project: serde_json::to_value(project)
            .map_err(|error| format!("Could not encode imported project: {error}"))?,
        warnings: warnings.into_iter().collect(),
    })
}

pub fn project_name(explicit: Option<&str>, source: &Path, fallback: &str) -> String {
    explicit
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            source
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| fallback.to_owned())
}

pub fn project_base(path: &Path) -> &Path {
    path.parent()
        .filter(|base| !base.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn resolve_media_path(project: &Path, reference: &str) -> Result<PathBuf, String> {
    let path = interchange_path(project_base(project), &reference.replace('\\', "/"))?;
    std::path::absolute(path).map_err(|error| error.to_string())
}

pub fn warn_if_offline(path: &Path, warnings: &mut BTreeSet<String>) {
    if !path.is_file() {
        warnings.insert(format!("Media is offline: {}", path.display()));
    }
}

pub fn range_duration(range: &Range<Time>) -> Time {
    range.end.saturating_sub(range.start)
}

pub fn intersect_range(first: &Range<Time>, second: &Range<Time>) -> Range<Time> {
    first.start.max(second.start)..first.end.min(second.end)
}

pub fn snapped_range(range: &Range<Time>, step: Time) -> Range<Time> {
    range.start.snapped(step)..range.end.snapped(step)
}

pub fn pack_tracks<T>(mut clips: Vec<(Range<Time>, T)>) -> Vec<Vec<T>> {
    clips.sort_by_key(|(range, _)| range.start);
    let mut tracks = Vec::<(Time, Vec<T>)>::new();
    for (range, clip) in clips {
        if let Some((end, items)) = tracks.iter_mut().find(|(end, _)| *end <= range.start) {
            *end = range.end;
            items.push(clip);
        } else {
            tracks.push((range.end, vec![clip]));
        }
    }
    tracks.into_iter().map(|(_, items)| items).collect()
}

pub fn pack_lanes<T>(clips: Vec<(Range<Time>, T)>) -> (Vec<Vec<T>>, bool) {
    let mut lanes = pack_tracks(clips);
    if lanes.is_empty() {
        lanes.push(Vec::new());
    }
    let overflowed = lanes.len() > 1;
    (lanes, overflowed)
}

/// File-backed pictures that an interchange document can reference without running a generator.
pub fn image_kind(path: &Path) -> Option<VisualMediaKind> {
    use VisualMediaKind::*;
    match file_kind(path)? {
        FileKind::Visual(kind @ (Image | Gif | Svg | Pdf | LayeredImage)) => Some(kind),
        _ => None,
    }
}

/// Interchange projects can refer to local media by path or by an escaped file URL.
pub fn interchange_path(base: &Path, reference: &str) -> Result<PathBuf, String> {
    if reference
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
    {
        return url::Url::parse(reference)
            .ok()
            .and_then(|url| local_file_path(&url))
            .ok_or_else(|| format!("Invalid local media URL: {reference}"));
    }
    Ok(base.join(reference))
}

/// Resolve an escaped URI reference, including relative file URLs.
pub fn interchange_url(base: &Path, reference: &str) -> Option<PathBuf> {
    if reference.is_empty() {
        return None;
    }
    let base = url::Url::from_directory_path(std::path::absolute(base).ok()?).ok()?;
    local_file_path(&base.join(reference).ok()?)
}

fn local_file_path(url: &url::Url) -> Option<PathBuf> {
    url.to_file_path().ok().or_else(|| {
        if url.scheme() != "file" || url.host_str().is_some_and(|host| host != "localhost") {
            return None;
        }
        // Preserve drive-less paths from macOS and Linux as offline assets on Windows.
        let path = percent_decode_str(url.path()).decode_utf8().ok()?;
        Some(PathBuf::from(path.as_ref()))
    })
}

/// Keep the source type when an interchange document references an offline image.
pub fn image_reference(
    path: &Path,
    canvas_size: CanvasSize,
    duration: Time,
) -> Option<(VideoItemContent, Result<UVec2, String>)> {
    let kind = image_kind(path)?;
    Some(match inspect(path.to_owned(), canvas_size, duration) {
        Ok(info) => (video_content_for_import(&info), Ok(info.video_sizes[0])),
        Err(error) => (kind.content(&[]), Err(error)),
    })
}

fn requires_remux(path: &Path) -> Result<bool, String> {
    let kind = file_kind(path);
    if !path.is_file() {
        return if kind == Some(FileKind::RemuxToMp4) {
            Err(format!(
                "{} must be remuxed to MP4. Relink the missing media before importing the project.",
                path.display()
            ))
        } else {
            Ok(false) // Preserve ordinary offline media for relinking.
        };
    }
    if kind == Some(FileKind::RemuxToMp4) {
        return Ok(true);
    }

    // FFmpeg's Matroska demuxer requires the EBML header. Sniff only the
    // signature so unrelated images and audio never need a second probe.
    const EBML_HEADER: [u8; 4] = [0x1a, 0x45, 0xdf, 0xa3];
    let mut header = [0; EBML_HEADER.len()];
    match fs::File::open(path).and_then(|mut file| file.read_exact(&mut header)) {
        Ok(()) if header == EBML_HEADER => {}
        Ok(()) => return Ok(false),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => return Ok(false),
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    }
    match kind {
        None | Some(FileKind::Visual(VisualMediaKind::Video) | FileKind::Audio) => Ok(true),
        _ => Err(format!(
            "{} is an EBML container. Relink it as MKV/WebM before importing the project.",
            path.display()
        )),
    }
}

/// Interchange parsers preserve source paths, including offline assets. Normalize
/// those references together after the user chooses where to save the project.
pub fn save_interchange_project(
    destination: &Path,
    mut project: Project,
    cancellation: CancelToken,
) -> Result<(), String> {
    let mut outputs = HashMap::new();
    let sources: BTreeSet<_> = project.assets().into_iter().map(Asset::path).collect();
    for path in sources {
        check_cancellation(&cancellation)?;
        if !requires_remux(path)? {
            continue;
        }
        let snapshot = Asset::new(path).snapshot()?;
        let name = path.file_name().ok_or("Missing media filename")?;
        let target = std::path::absolute(destination.with_file_name(name).with_extension("mp4"))
            .map_err(|error| error.to_string())?;
        let output = remux_to(path, target, cancellation.clone())?;
        snapshot.verify_current()?;
        outputs.insert(path.to_owned(), output);
    }
    project.visit_assets_mut(|asset| {
        if let Some(output) = outputs.get(asset.path()) {
            *asset = Asset::new(output.path());
        }
    });
    check_cancellation(&cancellation)?;
    shrimply_project_document::project::create_project_file(destination, &project)?;
    for output in outputs.into_values() {
        output.keep();
    }
    Ok(())
}
