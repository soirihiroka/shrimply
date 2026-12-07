mod adjustments;
mod math;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use panko_core::Time;
use roxmltree::{Document, Node, ParsingOptions};
use shrimply_media_import::interchange::{MediaClip, document, interchange_url, pack_tracks};
use shrimply_media_import::{FileKind, file_kind};
use shrimply_project_document::{
    AudioItem, AudioTrack, CanvasSize, CaptionTrack, CommentItem, CommentTrack, Project, VideoItem,
    VisualSource, VisualTrack, caption::CaptionItem,
};
use shrimply_property_model::timeline_value::TimelineValue;

use math::{frame_rate, intersect, predefined_format, time_attribute};

pub use shrimply_project_document::InterchangeDocument as ImportResult;

const MAX_STORY_DEPTH: usize = 96;

type Element<'a> = Node<'a, 'a>;
type Timed<T> = (Range<Time>, T);

pub fn from_file(path: &Path) -> Result<ImportResult, String> {
    let xml_path = if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("fcpxmld"))
    {
        path.join("Info.fcpxml")
    } else {
        path.to_owned()
    };
    let xml = fs::read_to_string(&xml_path)
        .map_err(|error| format!("Could not read {}: {error}", xml_path.display()))?;
    let xml = Document::parse_with_options(
        &xml,
        ParsingOptions {
            allow_dtd: true,
            ..ParsingOptions::default()
        },
    )
    .map_err(|error| format!("Could not parse {}: {error}", xml_path.display()))?;
    from_document(&xml_path, &xml)
}

pub fn from_document(path: &Path, xml: &Document<'_>) -> Result<ImportResult, String> {
    let root = xml.root_element();
    if !is(root, "fcpxml") {
        return Err("Expected a Final Cut Pro FCPXML document".into());
    }

    let resources = child(root, "resources")
        .into_iter()
        .flat_map(|resources| resources.children().filter(Node::is_element))
        .filter_map(|node| node.attribute("id").map(|id| (id, node)))
        .collect::<HashMap<_, _>>();
    let mut projects = root
        .descendants()
        .filter(|node| is(*node, "project"))
        .filter_map(|project| child(project, "sequence").map(|sequence| (project, sequence)));
    let (source, sequence) = projects
        .next()
        .ok_or("This FCPXML document does not contain a project timeline")?;
    let exported_file = if path.file_name().is_some_and(|name| name == "Info.fcpxml") {
        path.parent()
            .filter(|parent| {
                parent
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("fcpxmld"))
            })
            .unwrap_or(path)
    } else {
        path
    };
    let name = source
        .attribute("name")
        .filter(|name| !name.is_empty())
        .or_else(|| exported_file.file_stem().and_then(|stem| stem.to_str()))
        .unwrap_or("Imported Final Cut Pro project")
        .to_owned();
    let mut project = Project {
        name,
        ..Project::default()
    };
    let mut importer = Importer {
        base: path
            .parent()
            .filter(|base| !base.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(".")),
        resources,
        warnings: BTreeSet::new(),
        canvas: project.canvas_size,
        frame_duration: Time::ZERO,
        video: BTreeMap::new(),
        audio: BTreeMap::new(),
        captions: BTreeMap::new(),
        comments: Vec::new(),
        group_count: 0,
    };
    if projects.next().is_some() {
        importer
            .warn("This FCPXML document contains multiple projects. Only the first was imported.");
    }
    let (size, duration) = importer.format(sequence.attribute("format"))?;
    if let Some(size) = size {
        project.canvas_size = size;
    } else {
        importer
            .warn("The FCPXML sequence has no usable frame size. The Shrimply default was used.");
    }
    if let Some(fps) = duration.and_then(frame_rate) {
        project.fps = fps;
    } else {
        importer
            .warn("The FCPXML sequence has no usable frame rate. The Shrimply default was used.");
    }
    importer.canvas = project.canvas_size;
    importer.frame_duration =
        panko_core::time_from_frame(1, project.fps).ok_or("Invalid FCPXML project frame rate")?;

    let start = time_attribute(sequence, "tcStart")?.unwrap_or(Time::ZERO);
    let bounds = Time::ZERO
        ..time_attribute(sequence, "duration")?
            .filter(|&duration| duration > Time::ZERO)
            .unwrap_or_else(|| Time::from_seconds(i64::MAX));
    let scope = Scope {
        origin: Time::ZERO.signed_sub(start),
        video: bounds.clone(),
        audio: bounds,
        layer: Layer::default(),
        components: Components::ALL,
        enabled: true,
        gain: 0.0,
        depth: 0,
    };
    let spine = child(sequence, "spine").ok_or("The FCPXML sequence is missing its storyline")?;
    importer.storyline(spine, &scope, start)?;

    project.video_tracks = importer
        .video
        .into_values()
        .flat_map(pack_tracks)
        .map(|items| VisualTrack {
            items,
            ..VisualTrack::default()
        })
        .collect();
    project.audio_tracks = importer
        .audio
        .into_values()
        .flat_map(pack_tracks)
        .map(|items| AudioTrack {
            items,
            ..AudioTrack::default()
        })
        .collect();
    project.caption_tracks = importer
        .captions
        .into_values()
        .flat_map(pack_tracks)
        .map(|items| CaptionTrack {
            items,
            ..CaptionTrack::default()
        })
        .collect();
    project.comment_tracks = pack_tracks(importer.comments)
        .into_iter()
        .map(|items| CommentTrack {
            items,
            ..CommentTrack::default()
        })
        .collect();
    document(project, importer.warnings.into_iter().collect())
}

#[derive(Clone, Copy)]
struct Components {
    video: bool,
    audio: bool,
}

impl Components {
    const ALL: Self = Self {
        video: true,
        audio: true,
    };

    fn selected(self, value: Option<&str>) -> Self {
        Self {
            video: self.video && !matches!(value, Some("none" | "audio")),
            audio: self.audio && !matches!(value, Some("none" | "video")),
        }
    }
}

// Nested lanes compare against their parent's zero lane at every level.
#[derive(Clone, Default, Eq, PartialEq)]
struct Layer(Vec<i32>);

impl Layer {
    fn track(&self) -> Self {
        let len = self
            .0
            .iter()
            .rposition(|lane| *lane != 0)
            .map_or(0, |index| index + 1);
        Self(self.0[..len].to_vec())
    }

    fn child(&self, lane: i32) -> Self {
        let mut levels = self.0.clone();
        levels.push(lane);
        Self(levels)
    }
}

impl PartialOrd for Layer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Layer {
    fn cmp(&self, other: &Self) -> Ordering {
        (0..self.0.len().max(other.0.len()))
            .map(|index| {
                self.0
                    .get(index)
                    .unwrap_or(&0)
                    .cmp(other.0.get(index).unwrap_or(&0))
            })
            .find(|&order| order != Ordering::Equal)
            .unwrap_or_else(|| self.0.len().cmp(&other.0.len()))
    }
}

#[derive(Clone)]
struct Scope {
    origin: Time,
    video: Range<Time>,
    audio: Range<Time>,
    layer: Layer,
    components: Components,
    enabled: bool,
    gain: f32,
    depth: usize,
}

struct Importer<'a> {
    base: &'a Path,
    resources: HashMap<&'a str, Element<'a>>,
    warnings: BTreeSet<String>,
    canvas: CanvasSize,
    frame_duration: Time,
    video: BTreeMap<Layer, Vec<Timed<VideoItem>>>,
    audio: BTreeMap<(Layer, &'a str), Vec<Timed<AudioItem>>>,
    captions: BTreeMap<&'a str, Vec<Timed<CaptionItem>>>,
    comments: Vec<Timed<CommentItem>>,
    group_count: u64,
}

impl<'a> Importer<'a> {
    fn warn(&mut self, warning: impl Into<String>) {
        self.warnings.insert(warning.into());
    }

    fn frame_range(&mut self, range: Range<Time>) -> Option<Range<Time>> {
        let aligned = math::frame_range(&range, self.frame_duration);
        if aligned.is_empty() {
            self.warn(
                "A Final Cut Pro edit collapsed when aligned to the frame grid and was skipped.",
            );
            return None;
        }
        if aligned != range {
            self.warn(
                "Final Cut Pro edit points between frames were aligned to the Shrimply frame grid.",
            );
        }
        Some(aligned)
    }

    fn format(&self, id: Option<&str>) -> Result<(Option<CanvasSize>, Option<Time>), String> {
        let Some(format) = id.and_then(|id| self.resources.get(id).copied()) else {
            return Ok((None, None));
        };
        let predefined = format.attribute("name").and_then(predefined_format);
        let width = format
            .attribute("width")
            .and_then(|value| value.parse::<u32>().ok())
            .or_else(|| predefined.map(|(size, _)| size.width));
        let height = format
            .attribute("height")
            .and_then(|value| value.parse::<u32>().ok())
            .or_else(|| predefined.map(|(size, _)| size.height));
        let size = width.zip(height).and_then(|(width, height)| {
            (width > 0 && height > 0).then_some(CanvasSize { width, height })
        });
        let duration = time_attribute(format, "frameDuration")?
            .or_else(|| predefined.map(|(_, duration)| duration));
        Ok((size, duration))
    }

    fn storyline(
        &mut self,
        spine: Element<'a>,
        scope: &Scope,
        start: Time,
    ) -> Result<Time, String> {
        let mut cursor = start;
        for node in spine.children().filter(|node| is_story(*node)) {
            if let Some(end) = self.visit(node, scope, cursor)? {
                cursor = cursor.max(end);
            }
        }
        Ok(cursor)
    }

    fn visit(
        &mut self,
        node: Element<'a>,
        parent: &Scope,
        offset: Time,
    ) -> Result<Option<Time>, String> {
        if parent.depth >= MAX_STORY_DEPTH {
            return Err(
                "The FCPXML storyline is nested too deeply or refers back to itself".into(),
            );
        }

        let tag = node.tag_name().name();
        if tag == "transition" {
            self.warn("Final Cut Pro transitions were imported as cuts.");
            return Ok(None);
        }
        if tag == "audition" {
            self.warn("Only the active clip in each Final Cut Pro audition was imported.");
            return match node.children().find(|node| is_story(*node)) {
                Some(active) => {
                    let parent = Scope {
                        depth: parent.depth + 1,
                        ..parent.clone()
                    };
                    self.visit(
                        active,
                        &parent,
                        time_attribute(node, "offset")?.unwrap_or(offset),
                    )
                }
                None => Ok(None),
            };
        }

        let lane = node
            .attribute("lane")
            .and_then(|lane| lane.parse::<i32>().ok())
            .unwrap_or(0);
        let resource = node
            .attribute("ref")
            .and_then(|id| self.resources.get(id).copied());
        let asset = resource.filter(|node| is(*node, "asset"));
        let nested =
            resource.and_then(|node| child(node, "sequence").or_else(|| child(node, "multicam")));
        let asset_start = asset
            .map(|asset| time_attribute(asset, "start"))
            .transpose()?
            .flatten();
        let source_duration = asset
            .map(|asset| time_attribute(asset, "duration"))
            .transpose()?
            .flatten();
        let nested_start = nested
            .map(|node| time_attribute(node, "tcStart"))
            .transpose()?
            .flatten();
        let offset = time_attribute(node, "offset")?.unwrap_or(offset);
        let start = time_attribute(node, "start")?
            .or(asset_start)
            .or(nested_start)
            .unwrap_or(Time::ZERO);
        let explicit_duration = time_attribute(node, "duration")?;
        let timeline_start = parent.origin.saturating_add(offset);
        let origin = timeline_start.signed_sub(start);
        if tag == "spine" {
            let mut scope = Scope {
                origin,
                layer: parent.layer.child(lane),
                depth: parent.depth + 1,
                ..parent.clone()
            };
            if let Some(duration) = explicit_duration {
                let end = timeline_start.saturating_add(duration);
                scope.audio.end = scope.audio.end.min(end);
                scope.video.end = scope.video.end.min(end);
            }
            let end = self.storyline(node, &scope, start)?;
            return Ok(Some(offset.saturating_add(
                explicit_duration.unwrap_or_else(|| end.saturating_sub(start)),
            )));
        }
        let duration = explicit_duration.or(source_duration);
        let Some(duration) = duration.filter(|&duration| duration > Time::ZERO) else {
            self.warn(format!(
                "An FCPXML {tag} has no usable duration and was skipped."
            ));
            return Ok(None);
        };
        let timeline_end = timeline_start.saturating_add(duration);
        let audio_start = time_attribute(node, "audioStart")?
            .map_or(timeline_start, |start| origin.saturating_add(start));
        let audio_end = match time_attribute(node, "audioDuration")? {
            Some(duration) => audio_start.saturating_add(duration),
            None => timeline_end,
        };
        let scope = Scope {
            origin,
            video: intersect(&(timeline_start..timeline_end), &parent.video),
            audio: intersect(&(audio_start..audio_end), &parent.audio),
            layer: parent.layer.child(lane),
            components: parent.components.selected(node.attribute("srcEnable")),
            enabled: parent.enabled && node.attribute("enabled") != Some("0"),
            gain: parent.gain + adjustments::volume(node),
            depth: parent.depth + 1,
        };
        self.warn_adjustments(node, tag);
        self.markers(node, &scope)?;

        match tag {
            "asset-clip" | "audio" | "video" => {
                if let Some(asset) = asset {
                    self.media(
                        node,
                        asset,
                        &scope,
                        asset_start.unwrap_or(Time::ZERO),
                        source_duration,
                    )?;
                } else {
                    self.warn(format!(
                        "An FCPXML {tag} has no supported media asset and was skipped."
                    ));
                }
            }
            "ref-clip" | "mc-clip" => {
                if let Some(nested) = nested {
                    if is(nested, "sequence") {
                        if let Some(spine) = child(nested, "spine") {
                            self.warn(
                                "Final Cut Pro compound clips were flattened to editable clips.",
                            );
                            self.storyline(spine, &scope, nested_start.unwrap_or(Time::ZERO))?;
                        }
                    } else {
                        self.multicam(node, nested, &scope, nested_start.unwrap_or(Time::ZERO))?;
                    }
                } else {
                    self.warn(format!(
                        "An FCPXML {tag} has no referenced sequence and was skipped."
                    ));
                }
            }
            "caption" => self.caption(node, &scope),
            "title" => self.title(node, &scope),
            "clip" | "sync-clip" | "gap" => {}
            _ => unreachable!("only story elements enter the timeline walk"),
        }

        // Anchored clips can extend outside their immediate anchor. Contained clips
        // are limited to the time range of their container.
        let anchored = Scope {
            origin,
            layer: scope.layer.clone(),
            depth: scope.depth,
            ..parent.clone()
        };
        for child in node.children().filter(|node| is_story(*node)) {
            let contained = child.attribute("lane").is_none_or(|lane| lane == "0");
            let child_scope = if contained { &scope } else { &anchored };
            self.visit(child, child_scope, Time::ZERO)?;
        }
        Ok(Some(offset.saturating_add(duration)))
    }

    fn multicam(
        &mut self,
        node: Element<'a>,
        multicam: Element<'a>,
        scope: &Scope,
        start: Time,
    ) -> Result<(), String> {
        let selections = node.children().filter(|node| is(*node, "mc-source"));
        let mut found = false;
        for source in selections {
            let Some(angle_id) = source.attribute("angleID") else {
                continue;
            };
            let Some(angle) = multicam.children().find(|angle| {
                is(*angle, "mc-angle") && angle.attribute("angleID") == Some(angle_id)
            }) else {
                continue;
            };
            found = true;
            let selected = Scope {
                components: scope.components.selected(source.attribute("srcEnable")),
                ..scope.clone()
            };
            self.storyline(angle, &selected, start)?;
        }
        self.warn(if found {
            "Final Cut Pro multicam edits were flattened to their explicitly selected angles."
        } else {
            "An FCPXML multicam edit has no explicit angle selection and was skipped."
        });
        Ok(())
    }

    fn media(
        &mut self,
        node: Element<'a>,
        asset: Element<'a>,
        scope: &Scope,
        asset_start: Time,
        duration: Option<Time>,
    ) -> Result<(), String> {
        let Some((path, proxy)) = self.path(asset) else {
            return Ok(());
        };
        if proxy {
            self.warn(format!("Using proxy media for {}", path.display()));
        }
        if !path.is_file() {
            self.warn(format!("Media is offline: {}", path.display()));
        }
        let source_begin = scope.origin.saturating_add(asset_start);
        let source_end = duration.filter(|&duration| duration > Time::ZERO);
        let media_range = source_begin..Time::from_seconds(i64::MAX);
        let video_range = intersect(&scope.video, &media_range);
        let audio_range = intersect(&scope.audio, &media_range);
        let tag = node.tag_name().name();
        let audio_only = matches!(file_kind(&path), Some(FileKind::Audio));
        let video = scope.components.video
            && video_range.start < video_range.end
            && (tag == "video"
                || (tag == "asset-clip"
                    && asset.attribute("hasVideo") != Some("0")
                    && !audio_only));
        let audio = scope.components.audio
            && audio_range.start < audio_range.end
            && (tag == "audio"
                || (tag == "asset-clip"
                    && (audio_only || asset.attribute("hasAudio") == Some("1"))))
            && adjustments::audio_enabled(node);
        let stream = node
            .attribute("srcID")
            .and_then(|id| id.parse::<u32>().ok())
            .unwrap_or(1)
            .saturating_sub(1);
        let media_clip = |importer: &mut Self, range: Range<Time>| {
            let source_offset = range.start.saturating_sub(source_begin);
            Some(MediaClip {
                path: path.clone(),
                range: importer.frame_range(range)?,
                source_offset,
                source_duration: source_end,
                stream,
            })
        };
        let video = video.then(|| media_clip(self, video_range)).flatten();
        let audio = audio.then(|| media_clip(self, audio_range)).flatten();
        let group_id = (video.is_some() && audio.is_some()).then(|| {
            self.group_count += 1;
            self.group_count
        });
        if let Some(clip) = video {
            let (size, frame_duration) =
                self.format(asset.attribute("format").or(node.attribute("format")))?;
            let mut item = clip.video(self.canvas);
            if let Some(fps) = frame_duration.and_then(frame_rate) {
                item.playback_fps = fps;
            }
            item.group_id = group_id;
            item.visibility = TimelineValue::new_const(scope.enabled.into());
            adjustments::visual(node, self.canvas, size, &mut item);
            self.video
                .entry(scope.layer.track())
                .or_default()
                .push((clip.range, item));
        }
        if let Some(clip) = audio {
            let mut item = clip.audio();
            item.group_id = group_id;
            item.enabled = scope.enabled;
            item.gain.decibels = TimelineValue::new_const(scope.gain);
            let role = node
                .attribute("audioRole")
                .or_else(|| node.attribute("role"))
                .unwrap_or("");
            self.audio
                .entry((scope.layer.track(), role))
                .or_default()
                .push((clip.range, item));
        }
        Ok(())
    }

    fn path(&mut self, asset: Element<'a>) -> Option<(PathBuf, bool)> {
        let mut original = asset.attribute("src");
        let mut proxy = None;
        for media in asset.children().filter(|node| is(*node, "media-rep")) {
            match media.attribute("kind") {
                Some("proxy-media") => proxy = media.attribute("src"),
                Some("original-media") => original = media.attribute("src").or(original),
                _ => {}
            }
        }
        let name = asset
            .attribute("name")
            .or_else(|| asset.attribute("id"))
            .unwrap_or("unnamed");
        for (source, proxy) in [(original, false), (proxy, true)] {
            if let Some(source) = source
                && let Some(path) = interchange_url(self.base, source)
            {
                return Some((path, proxy));
            }
        }
        self.warn(format!("{name} has no local media path and was skipped."));
        None
    }

    fn caption(&mut self, node: Element<'a>, scope: &Scope) {
        let range = scope.video.clone();
        if scope.enabled
            && range.start < range.end
            && let Some(text) = story_text(node)
            && let Some(range) = self.frame_range(range)
        {
            let role = node.attribute("role").unwrap_or("");
            self.captions.entry(role).or_default().push((
                range.clone(),
                CaptionItem::new(range.start, range.end, text),
            ));
            self.warn("Final Cut Pro captions were imported without their source styling.");
        }
    }

    fn title(&mut self, node: Element<'a>, scope: &Scope) {
        let range = scope.video.clone();
        if scope.components.video
            && range.start < range.end
            && let Some(title) = story_text(node)
            && let Some(range) = self.frame_range(range)
        {
            let mut item = VideoItem::text_item(self.canvas, range.start, range.end);
            let VisualSource::Text(text) = &mut item.content else {
                unreachable!("text item constructor must create text content");
            };
            text.text = TimelineValue::new_const(title);
            item.visibility = TimelineValue::new_const(scope.enabled.into());
            self.video
                .entry(scope.layer.track())
                .or_default()
                .push((range, item));
            self.warn(
                "Final Cut Pro titles with text were imported using Shrimply's default text style.",
            );
        } else {
            self.warn("An FCPXML title without editable text was skipped.");
        }
    }

    fn markers(&mut self, node: Element<'a>, scope: &Scope) -> Result<(), String> {
        for marker in node
            .children()
            .filter(|node| matches!(node.tag_name().name(), "marker" | "chapter-marker"))
        {
            let Some(text) = marker.attribute("value").filter(|text| !text.is_empty()) else {
                continue;
            };
            let position = scope
                .origin
                .saturating_add(time_attribute(marker, "start")?.unwrap_or(Time::ZERO));
            let duration = time_attribute(marker, "duration")?
                .unwrap_or(Time::ZERO)
                .max(self.frame_duration);
            let range = intersect(&(position..position.saturating_add(duration)), &scope.video);
            if range.start < range.end
                && let Some(range) = self.frame_range(range)
            {
                self.comments.push((
                    range.clone(),
                    CommentItem::new(range.start, range.end, text.to_owned()),
                ));
            }
        }
        Ok(())
    }

    fn warn_adjustments(&mut self, node: Element<'a>, tag: &str) {
        for adjustment in node
            .children()
            .filter(|node| node.is_element() && node.attribute("enabled") != Some("0"))
        {
            let name = adjustment.tag_name().name();
            match name {
                "timeMap" | "conform-rate" => {
                    self.warn(format!("An FCPXML {name} timing adjustment was omitted."))
                }
                "filter-video" | "filter-video-mask" | "filter-audio" | "filter" => {
                    self.warn("Final Cut Pro effects and color grades were omitted.");
                }
                "adjust-volume" | "adjust-transform" | "adjust-conform" | "adjust-blend" => {
                    if adjustment.children().any(|node| is(node, "param")) {
                        self.warn("Animated Final Cut Pro adjustments were reduced to their static values.");
                    }
                    if matches!(name, "adjust-transform" | "adjust-conform" | "adjust-blend")
                        && !matches!(tag, "asset-clip" | "video")
                    {
                        self.warn(
                            "Final Cut Pro adjustments on clip containers or titles were omitted.",
                        );
                    }
                    if name == "adjust-blend"
                        && adjustment
                            .attribute("mode")
                            .is_some_and(|value| value != "normal")
                    {
                        self.warn("Final Cut Pro blend modes were imported as Normal.");
                    }
                }
                name if name.starts_with("adjust-") => {
                    self.warn(format!("An FCPXML {name} effect was omitted."))
                }
                _ => {}
            }
        }
    }
}

fn child<'a>(node: Element<'a>, name: &str) -> Option<Element<'a>> {
    node.children().find(|node| is(*node, name))
}

fn is(node: Node<'_, '_>, name: &str) -> bool {
    node.has_tag_name(name)
}

fn is_story(node: Node<'_, '_>) -> bool {
    matches!(
        node.tag_name().name(),
        "asset-clip"
            | "audio"
            | "video"
            | "clip"
            | "ref-clip"
            | "sync-clip"
            | "gap"
            | "spine"
            | "title"
            | "caption"
            | "mc-clip"
            | "audition"
            | "transition"
    )
}

fn story_text(node: Element<'_>) -> Option<String> {
    let texts = node
        .children()
        .filter(|node| is(*node, "text"))
        .map(|text| {
            text.descendants()
                .filter(Node::is_text)
                .filter_map(|part| part.text())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    (!texts.trim().is_empty()).then_some(texts)
}
