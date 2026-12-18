mod ass;
mod comments;
mod effects;
mod math;
mod streams;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

use panko::Vec2;
use panko_core::{FRACTION_ZERO, Fraction, fraction_ceil_i64};
use roxmltree::Node;
use serde_json::Value;
use shrimply_media_import::interchange::{
    document, interchange_path, pack_tracks, project_name, sequence_reference,
    xml::{self, Element},
};
use shrimply_project_document::{
    AudioGenerator, AudioItem, AudioSource, AudioSpeedMethod, AudioTrack, AudioWaveform,
    Background, BackgroundGenerator, CanvasSize, CaptionTrack, Color, FoldedSequence, Project,
    SolidColor, Time, TrackItems, VideoItem, VideoItemContent, VisualTrack, WhiteNoise,
};
use shrimply_property_model::timeline_value::{TimelineExpression, TimelineValue};
use uuid::Uuid;

pub(crate) type ImportError = Box<dyn Error + Send + Sync>;

pub(crate) trait MltNode<'a> {
    fn property(self, name: &str) -> Option<&'a str>;
}

impl<'a, 'input> MltNode<'a> for Node<'a, 'input> {
    fn property(self, name: &str) -> Option<&'a str> {
        xml::children(self, "property")
            .find(|p| p.attribute("name") == Some(name))
            .map(|p| p.text().map(str::trim).unwrap_or(""))
    }
}

const COUNTER_BACKGROUND_CHANNEL: u8 = 0xd0;
const COUNTER_BEEP_FREQUENCY_HZ: f32 = 1_000.0;
const COUNTER_FONT_HEIGHT_PERCENT: u32 = 70;
const PERCENT: u32 = 100;

pub use shrimply_project_document::project::InterchangeDocument as ImportResult;

pub fn from_file(path: impl AsRef<Path>) -> Result<ImportResult, ImportError> {
    let path = path.as_ref();
    let source = xml::read_file(path).map_err(invalid)?;
    let xml = xml::parse_str(&source)
        .map_err(|error| invalid(format!("Could not parse {}: {error}", path.display())))?;
    let root = xml.root_element();
    if !root.has_tag_name("mlt") {
        return Err(invalid("not an MLT/Kdenlive document"));
    }

    let profile = xml::child(root, "profile").ok_or_else(|| invalid("missing MLT profile"))?;
    let fps = Fraction::new(
        positive_u64(profile.attribute("frame_rate_num"), "frame_rate_num")?,
        positive_u64(profile.attribute("frame_rate_den"), "frame_rate_den")?,
    );
    let canvas_size = CanvasSize {
        width: positive_u64(profile.attribute("width"), "profile width")?.try_into()?,
        height: positive_u64(profile.attribute("height"), "profile height")?.try_into()?,
    };
    let root_dir = root
        .attribute("root")
        .map(PathBuf::from)
        .or_else(|| path.parent().map(Path::to_path_buf))
        .unwrap_or_default();

    let index = root
        .children()
        .filter(Node::is_element)
        .filter_map(|node| node.attribute("id").map(|id| (id, node)))
        .collect::<HashMap<_, _>>();
    let main_bin = xml::children(root, "playlist")
        .find(|node| node.attribute("id") == Some("main_bin"))
        .ok_or_else(|| invalid("missing Kdenlive main bin"))?;
    let active_uuid = parse_uuid(
        main_bin
            .property("kdenlive:docproperties.activetimeline")
            .ok_or_else(|| invalid("missing active Kdenlive sequence"))?,
    )?;
    let active = sequence_by_uuid(root, active_uuid)
        .ok_or_else(|| invalid("active Kdenlive sequence does not exist"))?;

    let marker_colors = comments::marker_colors(main_bin)?;
    let bin_markers = comments::bin_markers(&index, main_bin);
    let mut converter = Converter {
        root_dir,
        fps,
        canvas_size,
        index,
        marker_colors,
        bin_markers,
        warnings: BTreeSet::new(),
        stream_catalogs: HashMap::new(),
    };
    let (video_tracks, audio_tracks) = converter.convert_sequence(active)?;

    let mut reachable = HashSet::new();
    converter.collect_reachable(active, &mut reachable);
    reachable.remove(&active_uuid);
    let mut folded_sequences = Vec::with_capacity(reachable.len());
    for id in reachable {
        let tractor = sequence_by_uuid(root, id)
            .ok_or_else(|| invalid("referenced Kdenlive sequence does not exist"))?;
        let (video_tracks, audio_tracks) = converter.convert_sequence(tractor)?;
        folded_sequences.push(FoldedSequence {
            name: tractor
                .property("kdenlive:clipname")
                .unwrap_or_default()
                .into(),
            id,
            comment_tracks: Vec::new(),
            video_tracks,
            audio_tracks,
        });
    }

    let caption_tracks = converter.caption_tracks(active)?;
    let comment_tracks = converter.comment_tracks(active, main_bin)?;
    let project = Project {
        name: project_name(None, path, "Imported Kdenlive project"),
        fps,
        canvas_size,
        caption_tracks,
        comment_tracks,
        video_tracks,
        audio_tracks,
        folded_sequences,
        ..Default::default()
    };
    document(project, converter.warnings).map_err(invalid)
}

struct Converter<'a> {
    stream_catalogs: HashMap<PathBuf, Option<Vec<shrimply_media_info::demux::StreamKind>>>,
    root_dir: PathBuf,
    fps: Fraction,
    canvas_size: CanvasSize,
    index: HashMap<&'a str, Element<'a>>,
    marker_colors: HashMap<i64, shrimply_project_document::CommentColor>,
    bin_markers: HashMap<&'a str, &'a str>,
    warnings: BTreeSet<String>,
}

impl<'a> Converter<'a> {
    pub(crate) fn warn(&mut self, msg: impl Into<String>) {
        self.warnings.insert(msg.into());
    }

    pub(crate) fn producer(&self, node: Element<'_>) -> Option<Element<'a>> {
        node.attribute("producer")
            .and_then(|id| self.index.get(id).copied())
    }

    fn track_lanes(&self, track: Element<'a>) -> Vec<Element<'a>> {
        xml::children(track, "track")
            .filter_map(|t| self.producer(t))
            .collect()
    }

    fn outer_tracks(
        &self,
        tractor: Element<'a>,
        skip_special: bool,
    ) -> impl Iterator<Item = (Element<'a>, Element<'a>)> {
        xml::children(tractor, "track")
            .enumerate()
            .filter(move |(pos, _)| !skip_special || *pos != 0)
            .filter_map(move |(_, outer)| Some((outer, self.producer(outer)?)))
            .filter(move |(_, target)| {
                !skip_special
                    || !matches!(
                        target.property("kdenlive:playlistid"),
                        Some("black_track" | "timeline_preview")
                    )
            })
    }

    pub(crate) fn sequence_lanes(
        &self,
        tractor: Element<'a>,
        skip_special: bool,
    ) -> Vec<Element<'a>> {
        self.outer_tracks(tractor, skip_special)
            .flat_map(|(_, target)| self.track_lanes(target))
            .collect()
    }

    fn convert_sequence(
        &mut self,
        tractor: Element<'a>,
    ) -> Result<(Vec<VisualTrack>, Vec<AudioTrack>), ImportError> {
        let (mut video_tracks, mut audio_tracks) = (Vec::new(), Vec::new());
        let outer_tracks: Vec<_> = self.outer_tracks(tractor, true).collect();
        for (outer_track, target) in outer_tracks {
            let hidden = outer_track.attribute("hide").unwrap_or_default();
            let is_audio = target.property("kdenlive:audio_track") == Some("1");
            let lanes = self.track_lanes(target);
            if lanes.is_empty() {
                continue;
            }
            let nonempty = lanes
                .iter()
                .filter(|lane| xml::child(**lane, "entry").is_some())
                .count();
            if nonempty > 1 {
                self.warn(
                    "A Kdenlive track used both playlist lanes; its second lane was imported as an adjacent track.",
                );
            }
            let limit = if nonempty == 0 { 1 } else { lanes.len() };
            for lane in lanes.into_iter().take(limit) {
                if nonempty != 0 && xml::child(lane, "entry").is_none() {
                    continue;
                }
                if is_audio {
                    audio_tracks.push(AudioTrack {
                        enabled: hidden != "audio" && hidden != "both",
                        items: self.walk_playlist(
                            lane,
                            "astream",
                            "audio_index",
                            |c, entry, prod, cursor, dur, items| {
                                items.extend(c.audio_item(entry, prod, cursor, dur)?);
                                Ok(())
                            },
                        )?,
                        ..AudioTrack::default()
                    });
                } else {
                    video_tracks.push(VisualTrack {
                        enabled: hidden != "video" && hidden != "both",
                        items: self.walk_playlist(
                            lane,
                            "vstream",
                            "video_index",
                            |c, entry, prod, cursor, dur, items| {
                                items.push(c.video_item(entry, prod, cursor, dur)?);
                                Ok(())
                            },
                        )?,
                        ..VisualTrack::default()
                    });
                }
            }
        }
        Ok((video_tracks, audio_tracks))
    }

    fn walk_playlist<T>(
        &mut self,
        playlist: Element<'a>,
        relative_stream: &str,
        absolute_stream: &str,
        mut build: impl FnMut(
            &mut Self,
            Element<'a>,
            Element<'a>,
            i64,
            i64,
            &mut Vec<T>,
        ) -> Result<(), ImportError>,
    ) -> Result<TrackItems<T>, ImportError> {
        let (mut cursor, mut items) = (0_i64, Vec::new());
        for node in playlist.children() {
            match node.tag_name().name() {
                "blank" => cursor += element_duration(node, self.fps)?,
                "entry" => {
                    let duration = element_duration(node, self.fps)?;
                    let producer = self.entry_producer(node)?;
                    if !streams::disabled(producer, relative_stream, absolute_stream) {
                        build(self, node, producer, cursor, duration, &mut items)?;
                    }
                    cursor += duration;
                }
                _ => {}
            }
        }
        Ok(items.into())
    }

    fn video_item(
        &mut self,
        entry: Element<'a>,
        producer: Element<'a>,
        start_frame: i64,
        duration_frames: i64,
    ) -> Result<VideoItem, ImportError> {
        let source = self.source(producer)?;
        let entry_in = entry_in(entry, self.fps)?;
        let (start, end, time_offset, source_duration) =
            source.clip_timing(start_frame, duration_frames, entry_in, self.fps)?;
        let mut item = VideoItem::background_item(self.canvas_size, start, end);
        if source.counter.is_some() {
            item.animation_time_offset = math::time(entry_in, self.fps);
        }
        item.time_offset = time_offset;
        item.source_duration = source_duration;
        item.playback_speed = source.speed.into();
        item.track_id = source.video_track_id;
        item.file = source.path.into();
        item.source_width = source.width;
        item.source_height = source.height;
        if matches!(&source.visual, VideoItemContent::LayeredImage(_)) {
            item.sample_method =
                TimelineValue::new_const(shrimply_property_model::VideoSampleMethod::Nearest);
        }
        item.content = source.visual;
        item.transform = shrimply_project_document::Transform::natural_size(
            self.canvas_size,
            source.width,
            source.height,
        );
        item.transform.rotation_degrees = TimelineValue::new_const(source.rotation_degrees);
        let oriented = math::oriented_size(
            Vec2::new(source.width.max(1) as f32, source.height.max(1) as f32),
            source.rotation_degrees,
        );
        item.transform.scale = TimelineValue::new_const(Vec2::splat(math::fit_scale(
            math::canvas_vec2(self.canvas_size),
            oriented,
        )));
        item.default_transform = Some(item.transform.clone());
        item.markers = self.producer_clip_markers(producer)?;
        self.apply_visual_effects(entry, entry_in, &mut item)?;
        Ok(item)
    }

    fn audio_item(
        &mut self,
        entry: Element<'a>,
        producer: Element<'a>,
        start_frame: i64,
        duration_frames: i64,
    ) -> Result<Vec<AudioItem>, ImportError> {
        let source = self.source(producer)?;
        let entry_in = entry_in(entry, self.fps)?;
        if let Some(counter) = source.counter {
            let mut items =
                self.counter_audio_items(entry, counter, start_frame, entry_in, duration_frames)?;
            let clip_markers = self.producer_clip_markers(producer)?;
            if !clip_markers.is_empty() {
                for item in &mut items {
                    item.markers = clip_markers.clone();
                }
            }
            return Ok(items);
        }
        let (start, end, time_offset, source_duration) =
            source.clip_timing(start_frame, duration_frames, entry_in, self.fps)?;
        let item = AudioItem::builder(start, end)
            .time_offset(time_offset)
            .source_duration(source_duration)
            .playback_speed(source.speed)
            .speed_method(if source.pitch_preserved {
                AudioSpeedMethod::PreservePitch
            } else {
                AudioSpeedMethod::Naive
            })
            .track_id(source.audio_track_id)
            .file(source.path)
            .source(source.audio)
            .build();
        let mut item = self.apply_audio_effects(entry, entry_in, item)?;
        item.markers = self.producer_clip_markers(producer)?;
        Ok(vec![item])
    }

    fn counter_audio_items(
        &mut self,
        entry: Element<'a>,
        counter: CounterGenerator,
        start_frame: i64,
        entry_in: i64,
        duration_frames: i64,
    ) -> Result<Vec<AudioItem>, ImportError> {
        if matches!(counter.sound, CounterSound::Silent) {
            return Ok(Vec::new());
        }
        let entry_out = entry_in
            .checked_add(duration_frames)
            .ok_or_else(|| invalid("counter clip duration overflowed"))?;
        let mut source_frames = Vec::new();
        match counter.sound {
            CounterSound::Silent => unreachable!(),
            CounterSound::TwoPop => {
                let nominal_fps = (self.fps > FRACTION_ZERO)
                    .then(|| fraction_ceil_i64(self.fps))
                    .flatten()
                    .ok_or_else(|| invalid("counter frame rate is not positive"))?;
                let source_frame = counter
                    .length
                    .checked_sub(1)
                    .and_then(|out| out.checked_sub(nominal_fps.checked_mul(2)?))
                    .ok_or_else(|| invalid("counter 2-pop position overflowed"))?;
                if (entry_in..entry_out).contains(&source_frame) {
                    source_frames.push(source_frame);
                }
            }
            CounterSound::FrameZero => {
                for f in entry_in..entry_out {
                    if counter_position(counter, f)
                        .and_then(|p| panko_core::smpte_timecode(p, self.fps, counter.drop_frame))
                        .is_some_and(|tc| tc.frames == 0)
                    {
                        source_frames.push(f);
                    }
                }
            }
        }
        let mut items = Vec::with_capacity(source_frames.len());
        for source_frame in source_frames {
            let rel = source_frame
                .checked_sub(entry_in)
                .ok_or_else(|| invalid("counter beep offset overflowed"))?;
            let item_start = start_frame
                .checked_add(rel)
                .ok_or_else(|| invalid("counter beep position overflowed"))?;
            let item_end = item_start
                .checked_add(1)
                .ok_or_else(|| invalid("counter beep duration overflowed"))?;
            let item = AudioItem::builder(
                math::time(item_start, self.fps),
                math::time(item_end, self.fps),
            )
            .source_duration(math::time(1, self.fps))
            .speed_method(AudioSpeedMethod::Naive)
            .source(AudioSource::Generator(Box::new(AudioGenerator {
                frequency_hz: TimelineValue::new_const(COUNTER_BEEP_FREQUENCY_HZ),
                ..AudioGenerator::default()
            })))
            .build();
            items.push(self.apply_audio_effects(entry, entry_in, item)?);
        }
        Ok(items)
    }

    fn source(&mut self, producer: Element<'a>) -> Result<Source, ImportError> {
        if producer.has_tag_name("tractor") {
            let sequence_id = parse_uuid(
                producer
                    .property("kdenlive:uuid")
                    .ok_or_else(|| invalid("nested sequence has no UUID"))?,
            )?;
            let reference = sequence_reference(sequence_id);
            return Ok(Source {
                visual: VideoItemContent::FoldedSequence(reference),
                audio: AudioSource::FoldedSequence(reference),
                source_duration: Some(math::time(sequence_duration(producer, self.fps)?, self.fps)),
                ..Source::default_for(self.canvas_size)
            });
        }
        let service = producer.property("mlt_service").unwrap_or_default();
        if matches!(service, "color" | "colour") {
            let color = parse_mlt_color(
                producer
                    .property("resource")
                    .ok_or_else(|| invalid("color producer has no color"))?,
            )?;
            return Ok(Source {
                visual: VideoItemContent::Background(Box::new(Background {
                    generator: BackgroundGenerator::SolidColor(Box::new(SolidColor {
                        color: TimelineValue::new_const(color),
                    })),
                })),
                ..Source::default_for(self.canvas_size)
            });
        }
        let resource = producer
            .property("kdenlive:originalurl")
            .or_else(|| producer.property("warp_resource"))
            .or_else(|| producer.property("resource"));
        let path = resource
            .map(|r| {
                interchange_path(
                    &self.root_dir,
                    r.strip_prefix("xml:")
                        .or_else(|| r.strip_prefix("consumer:"))
                        .unwrap_or(r),
                )
            })
            .transpose()?;
        if let Some(generator) =
            generator_source(producer, path.as_deref().unwrap_or(Path::new("")), self.fps)?
        {
            let (visual, audio, warning, counter) = match generator {
                GeneratorSource::ColorBars => (
                    VideoItemContent::Background(Box::new(Background {
                        generator: BackgroundGenerator::TestPattern,
                    })),
                    AudioSource::Media,
                    "Kdenlive Color Bars were approximated with the Shrimply test pattern.",
                    None,
                ),
                GeneratorSource::WhiteNoise => (
                    VideoItemContent::Background(Box::new(Background {
                        generator: BackgroundGenerator::WhiteNoise(Box::<WhiteNoise>::default()),
                    })),
                    AudioSource::Generator(Box::new(AudioGenerator {
                        waveform: AudioWaveform::WhiteNoise,
                        ..AudioGenerator::default()
                    })),
                    "Kdenlive White Noise was approximated with Shrimply video and audio generators.",
                    None,
                ),
                GeneratorSource::Counter(counter) => (
                    counter_visual(counter, self.canvas_size, self.fps)?,
                    AudioSource::Generator(Box::new(AudioGenerator {
                        frequency_hz: TimelineValue::new_const(COUNTER_BEEP_FREQUENCY_HZ),
                        ..AudioGenerator::default()
                    })),
                    if counter.clock_background {
                        "Kdenlive Counter was converted to animated Shrimply text; its typeface was approximated and film-leader graphics were omitted."
                    } else {
                        "Kdenlive Counter was converted to animated Shrimply text; its typeface was approximated."
                    },
                    Some(counter),
                ),
            };
            self.warn(warning);
            return Ok(Source {
                visual,
                audio,
                source_duration: counter.map(|c| math::time(c.length, self.fps)),
                counter,
                ..Source::default_for(self.canvas_size)
            });
        }
        let path = path.ok_or_else(|| invalid("media producer has no resource"))?;
        let speed = if service == "timewarp" {
            producer
                .property("warp_speed")
                .unwrap_or("1")
                .trim()
                .parse::<Fraction>()
                .map_err(|e| invalid(e.to_string()))?
        } else {
            Fraction::from(1_u64)
        };
        let pitch_preserved = producer.property("warp_pitch") == Some("1");
        let opt_frame = |v: Option<&str>| {
            v.map(|s| math::parse_frame(s, self.fps).map_err(invalid))
                .transpose()
        };
        let length = opt_frame(producer.property("length"))?;
        let producer_out = opt_frame(producer.attribute("out"))?;
        let source_duration_frames = match (length, producer_out) {
            (Some(l), _) => Some(l),
            (None, Some(out)) => Some(
                out.checked_add(1)
                    .ok_or_else(|| invalid("producer duration overflowed"))?,
            ),
            (None, None) => None,
        };
        let source_duration =
            source_duration_frames.map(|frames| math::source_time(frames, speed.abs(), self.fps));
        let reverse_origin_frame = if speed < FRACTION_ZERO {
            let producer_in = opt_frame(producer.attribute("in"))?.unwrap_or(0);
            let producer_out = producer_out
                .or_else(|| length.and_then(|l| l.checked_sub(1)))
                .ok_or_else(|| invalid("reverse timewarp producer has no out or length"))?;
            Some(
                producer_in
                    .checked_add(producer_out)
                    .ok_or_else(|| invalid("reverse clip origin overflowed"))?,
            )
        } else {
            None
        };
        let (video_track_id, video_index, audio_track_id) =
            if shrimply_media_import::image_kind(&path).is_some() {
                (0, 0, 0)
            } else {
                streams::select(producer, &path, &mut self.stream_catalogs).map_err(invalid)?
            };
        let rotation_degrees = if producer.property("autorotate") == Some("0")
            || producer.property("disable_exif") == Some("1")
        {
            0.0
        } else {
            producer
                .property(&format!("meta.media.{video_index}.codec.rotate"))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0)
        };
        let prop_dim = |name: &str| {
            [
                name,
                &format!("meta.media.{video_index}.codec.{}", &name[11..]),
            ]
            .into_iter()
            .find_map(|k| producer.property(k)?.parse::<u32>().ok())
            .filter(|&n| n > 0)
        };
        let (producer_width, producer_height) =
            (prop_dim("meta.media.width"), prop_dim("meta.media.height"));
        let (visual, size) = match shrimply_media_import::image_reference(
            &path,
            self.canvas_size,
            source_duration.unwrap_or(Time::ZERO),
        ) {
            Some((content @ (VideoItemContent::Pdf(_) | VideoItemContent::LayeredImage(_)), s)) => {
                (content, Some(s.map_err(invalid)?))
            }
            Some((content, s)) => (content, s.ok()),
            None if producer_width.is_none() || producer_height.is_none() => (
                VideoItemContent::Media,
                shrimply_media_import::video_dimensions(&path, video_track_id),
            ),
            None => (VideoItemContent::Media, None),
        };
        let (width, height) = if let (VideoItemContent::Pdf(_), Some(s)) = (&visual, size) {
            (s.x, s.y)
        } else {
            (
                producer_width
                    .or_else(|| size.map(|s| s.x))
                    .unwrap_or(self.canvas_size.width),
                producer_height
                    .or_else(|| size.map(|s| s.y))
                    .unwrap_or(self.canvas_size.height),
            )
        };
        Ok(Source {
            path,
            visual,
            audio: AudioSource::Media,
            width,
            height,
            speed,
            pitch_preserved,
            video_track_id,
            audio_track_id,
            source_duration,
            reverse_origin_frame,
            rotation_degrees,
            counter: None,
        })
    }

    fn entry_producer(&self, entry: Element<'_>) -> Result<Element<'a>, ImportError> {
        self.producer(entry)
            .ok_or_else(|| invalid("timeline entry references a missing producer"))
    }

    fn collect_reachable(&self, tractor: Element<'a>, sequences: &mut HashSet<Uuid>) {
        let Some(uuid) = tractor
            .property("kdenlive:uuid")
            .and_then(|v| parse_uuid(v).ok())
        else {
            return;
        };
        if !sequences.insert(uuid) {
            return;
        }
        for lane in self.sequence_lanes(tractor, false) {
            for nested in xml::children(lane, "entry")
                .filter_map(|e| self.producer(e))
                .filter(|p| p.has_tag_name("tractor"))
            {
                self.collect_reachable(nested, sequences);
            }
        }
    }

    fn caption_tracks(&mut self, tractor: Element<'_>) -> Result<Vec<CaptionTrack>, ImportError> {
        let Some(list) = tractor
            .property("kdenlive:sequenceproperties.subtitlesList")
            .or_else(|| tractor.property("kdenlive:subtitlesList"))
        else {
            return Ok(Vec::new());
        };
        let disabled = tractor.property("kdenlive:sequenceproperties.hidesubtitle") == Some("1")
            || xml::children(tractor, "filter").any(|f| {
                matches!(
                    f.property("mlt_service"),
                    Some("avfilter.ass" | "avfilter.subtitles")
                ) && f.property("disable") == Some("1")
            });
        let value: Value = serde_json::from_str(list)?;
        let mut tracks = Vec::new();
        for file in value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e.get("file").and_then(Value::as_str))
        {
            tracks.push(CaptionTrack {
                enabled: !disabled,
                items: ass::read(&interchange_path(&self.root_dir, file)?, self.fps)
                    .map_err(invalid)?
                    .into(),
                ..CaptionTrack::default()
            });
            self.warn(
                "ASS subtitle fonts, outlines, and positioning were approximated with Shrimply caption styling.",
            );
        }
        Ok(tracks)
    }
}

struct Source {
    path: PathBuf,
    visual: VideoItemContent,
    audio: AudioSource,
    width: u32,
    height: u32,
    speed: Fraction,
    pitch_preserved: bool,
    video_track_id: u32,
    audio_track_id: u32,
    source_duration: Option<Time>,
    reverse_origin_frame: Option<i64>,
    rotation_degrees: f32,
    counter: Option<CounterGenerator>,
}

impl Source {
    fn default_for(canvas_size: CanvasSize) -> Self {
        Self {
            path: PathBuf::new(),
            visual: VideoItemContent::Media,
            audio: AudioSource::Media,
            width: canvas_size.width,
            height: canvas_size.height,
            speed: Fraction::from(1_u64),
            pitch_preserved: true,
            video_track_id: 0,
            audio_track_id: 0,
            source_duration: None,
            reverse_origin_frame: None,
            rotation_degrees: 0.0,
            counter: None,
        }
    }

    fn source_frame(&self, entry_in: i64, overflow_message: &str) -> Result<i64, ImportError> {
        match self.reverse_origin_frame {
            Some(origin) => origin
                .checked_sub(entry_in)
                .ok_or_else(|| invalid(overflow_message)),
            None => Ok(entry_in),
        }
    }

    fn clip_timing(
        &self,
        start_frame: i64,
        duration_frames: i64,
        entry_in: i64,
        fps: Fraction,
    ) -> Result<(Time, Time, Time, Time), ImportError> {
        let source_frame = self.source_frame(entry_in, "reverse clip source offset overflowed")?;
        let speed = self.speed.abs();
        Ok((
            math::time(start_frame, fps),
            math::time(start_frame + duration_frames, fps),
            math::source_time(source_frame, speed, fps),
            self.source_duration
                .unwrap_or_else(|| math::source_time(duration_frames, speed, fps)),
        ))
    }
}

#[derive(Clone, Copy)]
enum GeneratorSource {
    ColorBars,
    WhiteNoise,
    Counter(CounterGenerator),
}

#[derive(Clone, Copy)]
struct CounterGenerator {
    length: i64,
    direction: CounterDirection,
    style: CounterStyle,
    sound: CounterSound,
    clock_background: bool,
    drop_frame: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CounterDirection {
    Down,
    Up,
}

#[derive(Clone, Copy)]
enum CounterStyle {
    Seconds,
    SecondsPlusOne,
    Frames,
    Timecode,
    Clock,
}

#[derive(Clone, Copy)]
enum CounterSound {
    Silent,
    TwoPop,
    FrameZero,
}

fn mlt_service<'a>(node: Element<'a>) -> Option<&'a str> {
    node.property("mlt_service")
        .or_else(|| node.attribute("mlt_service"))
}

fn generator_source(
    producer: Element<'_>,
    path: &Path,
    fps: Fraction,
) -> Result<Option<GeneratorSource>, ImportError> {
    let service = producer.property("mlt_service").unwrap_or_default();
    if matches!(service, "xml" | "consumer")
        && path
            .extension()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.eq_ignore_ascii_case("mlt"))
    {
        let source = xml::read_file(path).map_err(invalid)?;
        let xml = xml::parse_str(&source)
            .map_err(|error| invalid(format!("Could not parse {}: {error}", path.display())))?;
        let mut generators = xml
            .root_element()
            .children()
            .filter(|n| matches!(n.tag_name().name(), "producer" | "chain"))
            .filter(|n| mlt_service(*n).is_some());
        return match (generators.next(), generators.next()) {
            (Some(generator), None) => classify_generator(generator, fps),
            _ => Ok(None),
        };
    }
    classify_generator(producer, fps)
}

fn classify_generator(
    producer: Element<'_>,
    fps: Fraction,
) -> Result<Option<GeneratorSource>, ImportError> {
    Ok(match mlt_service(producer).unwrap_or_default() {
        "frei0r.test_pat_B" => Some(GeneratorSource::ColorBars),
        "noise" => Some(GeneratorSource::WhiteNoise),
        "count" => {
            let length = producer
                .property("length")
                .map(|v| math::parse_frame(v, fps).map_err(invalid))
                .transpose()?
                .or_else(|| {
                    producer
                        .attribute("out")
                        .and_then(|v| math::parse_frame(v, fps).ok())
                        .and_then(|out| out.checked_add(1))
                })
                .ok_or_else(|| invalid("counter generator has no duration"))?;
            if length <= 0 {
                return Err(invalid("counter generator duration is not positive"));
            }
            Some(GeneratorSource::Counter(CounterGenerator {
                length,
                direction: if producer.property("direction").unwrap_or("down") == "down" {
                    CounterDirection::Down
                } else {
                    CounterDirection::Up
                },
                style: match producer.property("style").unwrap_or("seconds+1") {
                    "frames" => CounterStyle::Frames,
                    "timecode" => CounterStyle::Timecode,
                    "clock" => CounterStyle::Clock,
                    "seconds+1" => CounterStyle::SecondsPlusOne,
                    _ => CounterStyle::Seconds,
                },
                sound: match producer.property("sound").unwrap_or("silent") {
                    "2pop" => CounterSound::TwoPop,
                    "frame0" => CounterSound::FrameZero,
                    _ => CounterSound::Silent,
                },
                clock_background: producer.property("background").unwrap_or("clock") == "clock",
                drop_frame: producer
                    .property("drop")
                    .and_then(|v| v.parse::<i64>().ok())
                    .is_some_and(|v| v != 0),
            }))
        }
        _ => None,
    })
}

fn counter_visual(
    counter: CounterGenerator,
    canvas_size: CanvasSize,
    fps: Fraction,
) -> Result<VideoItemContent, ImportError> {
    let initial = counter_position(counter, 0)
        .ok_or_else(|| invalid("counter initial position overflowed"))?;
    let mut item = VideoItem::text_item(canvas_size, Time::ZERO, Time::ZERO);
    let VideoItemContent::Text(text) = &mut item.content else {
        unreachable!("text item constructor must create text content");
    };
    text.text = TimelineValue::new_const(counter_text(counter, initial, fps)?);
    text.text.expression = Some(TimelineExpression::new(counter_expression(counter), true));
    text.font_size = TimelineValue::new_const(
        (canvas_size
            .height
            .saturating_mul(COUNTER_FONT_HEIGHT_PERCENT)
            / PERCENT) as f32,
    );
    text.font_weight = TimelineValue::new_const(400.0);
    text.color = TimelineValue::new_const(Color::<u8>::BLACK);
    text.background_color = TimelineValue::new_const(Color::<u8>::from_rgba(
        COUNTER_BACKGROUND_CHANNEL,
        COUNTER_BACKGROUND_CHANNEL,
        COUNTER_BACKGROUND_CHANNEL,
        u8::MAX,
    ));
    text.background_padding = TimelineValue::new_const(Vec2::new(
        canvas_size.width as f32,
        canvas_size.height as f32,
    ));
    Ok(item.content)
}

fn counter_position(counter: CounterGenerator, source_frame: i64) -> Option<i64> {
    if counter.direction == CounterDirection::Down {
        counter.length.checked_sub(1)?.checked_sub(source_frame)
    } else {
        Some(source_frame)
    }
}

fn counter_text(
    counter: CounterGenerator,
    position: i64,
    fps: Fraction,
) -> Result<String, ImportError> {
    if matches!(counter.style, CounterStyle::Frames) {
        return Ok(position.to_string());
    }
    let tc = panko_core::smpte_timecode(position, fps, counter.drop_frame)
        .ok_or_else(|| invalid("could not format counter timecode"))?;
    Ok(match counter.style {
        CounterStyle::Frames => unreachable!(),
        CounterStyle::Timecode => panko_core::format_smpte_timecode(tc),
        CounterStyle::Clock => format!("{:02}:{:02}:{:02}", tc.hours, tc.minutes, tc.seconds),
        CounterStyle::Seconds => tc.seconds.to_string(),
        CounterStyle::SecondsPlusOne => (tc.seconds + 1).to_string(),
    })
}

fn counter_expression(counter: CounterGenerator) -> String {
    let pos = if counter.direction == CounterDirection::Down {
        format!("{} - frame_index(time, fps)", counter.length - 1)
    } else {
        "frame_index(time, fps)".to_owned()
    };
    let drop = counter.drop_frame;
    let value = match counter.style {
        CounterStyle::Frames => "str(frame)".to_owned(),
        CounterStyle::Timecode => format!("timecode(frame, fps, {drop})"),
        style => {
            let text = match style {
                CounterStyle::Clock => {
                    r#""{parts.hours:02d}:{parts.minutes:02d}:{parts.seconds:02d}""#
                }
                CounterStyle::Seconds => "str(parts.seconds)",
                CounterStyle::SecondsPlusOne => "str(parts.seconds + 1)",
                _ => unreachable!(),
            };
            format!("let parts = timecode_parts(frame, fps, {drop})\n{text}")
        }
    };
    format!("let frame = {pos}\n{value}")
}

fn sequence_by_uuid<'a>(root: Element<'a>, uuid: Uuid) -> Option<Element<'a>> {
    xml::children(root, "tractor")
        .find(|t| t.property("kdenlive:uuid").and_then(|v| parse_uuid(v).ok()) == Some(uuid))
}

fn sequence_duration(tractor: Element<'_>, fps: Fraction) -> Result<i64, ImportError> {
    match tractor.property("kdenlive:maxduration") {
        Some(d) => math::parse_frame(d, fps).map_err(invalid),
        None => element_duration(tractor, fps),
    }
}

fn element_duration(node: Element<'_>, fps: Fraction) -> Result<i64, ImportError> {
    if let Some(length) = node.attribute("length") {
        return math::parse_frame(length, fps).map_err(invalid);
    }
    let start = math::parse_frame(node.attribute("in").unwrap_or("0"), fps).map_err(invalid)?;
    let out = node
        .attribute("out")
        .ok_or_else(|| invalid("timeline element has no out point"))?;
    Ok(math::parse_frame(out, fps).map_err(invalid)? - start + 1)
}

fn entry_in(entry: Element<'_>, fps: Fraction) -> Result<i64, ImportError> {
    math::parse_frame(entry.attribute("in").unwrap_or("0"), fps).map_err(invalid)
}

fn parse_mlt_color(value: &str) -> Result<Color<u8>, ImportError> {
    let hex = value
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches('#');
    if hex.len() != 8 {
        return Err(invalid("MLT color must contain RGBA bytes"));
    }
    let [r, g, b, a] = u32::from_str_radix(hex, 16)?.to_be_bytes();
    Ok(Color::<u8>::from_rgba(r, g, b, a))
}

fn parse_uuid(value: &str) -> Result<Uuid, ImportError> {
    Ok(Uuid::parse_str(value.trim_matches(['{', '}']))?)
}

fn positive_u64(value: Option<&str>, name: &str) -> Result<u64, ImportError> {
    let value = value
        .ok_or_else(|| invalid(format!("missing {name}")))?
        .parse::<u64>()?;
    if value == 0 {
        return Err(invalid(format!("{name} must be positive")));
    }
    Ok(value)
}

fn invalid(message: impl Into<String>) -> ImportError {
    Box::new(io::Error::new(io::ErrorKind::InvalidData, message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ebi_lang::{
        Limits,
        core::{Number, Type, Unit, Value},
        expression::{Bindings, CheckedExpression, Interface},
    };

    #[test]
    fn generated_ebi_counters_match_the_importers_initial_formatting() {
        let fps = Fraction::new(30_000_u64, 1_001_u64);
        for direction in [CounterDirection::Up, CounterDirection::Down] {
            for style in [
                CounterStyle::Frames,
                CounterStyle::Timecode,
                CounterStyle::Clock,
                CounterStyle::Seconds,
                CounterStyle::SecondsPlusOne,
            ] {
                let counter = CounterGenerator {
                    direction,
                    style,
                    length: 3601,
                    sound: CounterSound::Silent,
                    drop_frame: true,
                    clock_background: false,
                };
                let source = counter_expression(counter);
                let expression = CheckedExpression::check(
                    "Kdenlive counter",
                    &source,
                    Interface::new(Type::String)
                        .input("time", Type::Numeric(Unit::Duration))
                        .input("fps", Type::Numeric(Unit::Rate)),
                    Limits::default(),
                )
                .unwrap();
                for source_frame in [0, 1, 1_799, 1_800, 3_600] {
                    let values = Bindings::from(vec![
                        (
                            "time".to_owned(),
                            Value::Number(Number {
                                value: Fraction::from(source_frame) / fps,
                                unit: Unit::Duration,
                            }),
                        ),
                        (
                            "fps".to_owned(),
                            Value::Number(Number {
                                value: fps,
                                unit: Unit::Rate,
                            }),
                        ),
                    ]);
                    let expected = counter_text(
                        counter,
                        counter_position(counter, source_frame).unwrap(),
                        fps,
                    )
                    .unwrap();
                    let values = expression
                        .inputs()
                        .map(|name| (name.to_owned(), values[name].clone()))
                        .collect();
                    let output = expression.evaluate(values, &|_, _| unreachable!()).unwrap();
                    assert_eq!(output.string().unwrap(), expected);
                }
            }
        }
    }
}
