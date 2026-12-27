//! Editable timelines referencing the original media. No decoding or rendering.
mod kdenlive;
mod math;
mod xml;

use crate::project::{
    AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AlphaMaskShape, Asset,
    AudioClipTransitionCurve, AudioItem, AudioSource, AudioSpeedMethod, AudioTrack,
    BackgroundGenerator, CanvasSize, Color, CommentColor, FoldedSequence, LayerBlendMode,
    PlaybackSpeed, Project, ResolvedTransform, TextFontStyle, TextHorizontalAlign, Time, Transform,
    VideoItem, VisualAlphaMask, VisualClipTransitionKind, VisualSource, VisualTrack,
    default_playback_speed, integrate_playback_speed, playback_speed_const, project_directory,
};
use math::{AnimExport, Cut, EXPORT_EPS, MAX_CROP_PERCENT, extract_anim};
use panko::Vec2;
use panko_core::{FRACTION_ZERO, Fraction, fraction_as_f64};
use serde_json::{Value, json};
use shrimply_audio_modifiers::{AudioModifierEffect, FilterMode};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, crop::CropModifier, gaussian_blur::GaussianBlurChannels,
};
use std::{
    collections::{HashMap, hash_map::Entry},
    fmt::Write,
    path::{Path, PathBuf},
};
use url::Url;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xmeml,
    Fcpxml,
    Kdenlive,
    Otio,
    Edl,
}

impl Format {
    pub const ALL: [Self; 5] = [
        Self::Xmeml,
        Self::Fcpxml,
        Self::Kdenlive,
        Self::Otio,
        Self::Edl,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Xmeml => "xml",
            Self::Fcpxml => "fcpxml",
            Self::Kdenlive => "kdenlive",
            Self::Otio => "otio",
            Self::Edl => "edl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Xmeml => "Final Cut Pro 7 XML (.xml)",
            Self::Fcpxml => "Final Cut Pro XML (.fcpxml)",
            Self::Kdenlive => "Kdenlive (.kdenlive)",
            Self::Otio => "OpenTimelineIO (.otio)",
            Self::Edl => "CMX 3600 EDL (.edl)",
        }
    }

    pub fn export(self, project: &Project) -> Result<String, String> {
        let timeline = Timeline::collect(project, self)?;
        match self {
            Self::Xmeml => xml::xmeml(&timeline),
            Self::Fcpxml => xml::fcpxml(&timeline),
            Self::Kdenlive => kdenlive::kdenlive(&timeline),
            Self::Otio => Ok(timeline.otio()),
            Self::Edl => timeline.edl(),
        }
    }
}

struct Timeline<'a> {
    pub project: &'a Project,
    pub sources: Vec<Source>,
    pub tracks: Vec<Track>,
    pub folded: Vec<FoldedExport>,
    pub captions: Vec<CaptionTrackExport>,
    pub comments: Vec<MarkerExport>,
}

struct FoldedExport {
    pub id: Uuid,
    pub name: String,
    pub duration: i64,
    pub tracks: Vec<Track>,
}

struct Source {
    pub name: String,
    pub path: PathBuf,
    pub url: Url,
    pub duration: i64,
    pub video: bool,
    pub audio: bool,
}

struct Track {
    pub video: bool,
    pub enabled: bool,
    pub gain_db: f32,
    pub clips: Vec<Clip>,
}

struct CaptionTrackExport {
    pub language: Option<String>,
    pub cues: Vec<CaptionCueExport>,
}

struct CaptionCueExport {
    pub start: i64,
    pub end: i64,
    pub text: String,
}

struct MarkerExport {
    pub at: i64,
    pub duration: i64,
    pub text: String,
    pub color: CommentColor,
}

struct TextExport {
    pub text: String,
    pub font: Option<String>,
    pub font_size: f32,
    pub color: Color<u8>,
    pub bold: bool,
    pub italic: bool,
    pub align: TextHorizontalAlign,
}

struct TransformExport {
    pub base: ResolvedTransform,
    pub position_delta: AnimExport<Vec2>,
    pub scale_ratio: AnimExport<Vec2>,
    pub rotation_delta: AnimExport<f32>,
    pub anchor_delta: AnimExport<Vec2>,
    pub source_width: f32,
    pub source_height: f32,
    pub conformed_height: f32,
}

struct AlphaMaskExport {
    pub shape: AlphaMaskShape,
    pub center: AnimExport<Vec2>,
    pub size: AnimExport<Vec2>,
    pub rotation_degrees: AnimExport<f32>,
    pub feather: AnimExport<f32>,
    pub invert: bool,
}

struct VisualModifierExport {
    pub mask: Option<AlphaMaskExport>,
    pub kind: VisualModKind,
}

enum VisualModKind {
    GaussianBlur {
        radius: AnimExport<Vec2>,
        channels: GaussianBlurChannels,
    },
    DirectionalBlur {
        radius: AnimExport<f32>,
        angle_degrees: AnimExport<f32>,
    },
    RadialBlur,
    ZoomBlur,
    ChromaKey {
        key_color: Color<u8>,
        similarity: AnimExport<f32>,
    },
    LumaKey {
        threshold: AnimExport<f32>,
        softness: AnimExport<f32>,
        invert: bool,
    },
    ColorCorrection {
        brightness: AnimExport<f32>,
        contrast: AnimExport<f32>,
        saturation: AnimExport<f32>,
        gamma: AnimExport<f32>,
        hue_degrees: AnimExport<f32>,
        value: AnimExport<f32>,
    },
    ColorGrading {
        lift: [AnimExport<f32>; 3],
        gamma: [AnimExport<f32>; 3],
        gain: [AnimExport<f32>; 3],
        kelvin: AnimExport<f32>,
    },
    Lut(String),
    Invert,
    Mirror {
        horizontal: bool,
        vertical: bool,
    },
    Pixelate {
        block_width: AnimExport<f32>,
        block_height: AnimExport<f32>,
    },
    Vignette {
        amount: AnimExport<f32>,
        midpoint: AnimExport<f32>,
        softness: AnimExport<f32>,
    },
    Sharpen {
        amount: AnimExport<f32>,
        radius: AnimExport<f32>,
    },
    Duotone {
        shadow: Color<u8>,
        highlight: Color<u8>,
    },
    Posterize(AnimExport<f32>),
    Threshold(AnimExport<f32>),
    Glow(AnimExport<f32>),
    Emboss {
        direction: AnimExport<f32>,
        depth: AnimExport<f32>,
    },
    EdgeDetection,
    Kaleidoscope,
    LensDistortion(AnimExport<f32>),
    ChromaticAberration,
    Glitch(AnimExport<f32>),
    FilmGrain(AnimExport<f32>),
    Dithering,
    DropShadow,
}

enum AudioModKind {
    Filter {
        mode: FilterMode,
        cutoff_hz: AnimExport<f32>,
    },
    Pitch(AnimExport<f32>),
    Equalizer {
        low_db: AnimExport<f32>,
        mid_db: AnimExport<f32>,
        high_db: AnimExport<f32>,
    },
    Compressor {
        threshold_db: AnimExport<f32>,
        ratio: AnimExport<f32>,
        attack_ms: AnimExport<f32>,
        release_ms: AnimExport<f32>,
        makeup_db: AnimExport<f32>,
    },
    Limiter {
        ceiling_db: AnimExport<f32>,
        release_ms: AnimExport<f32>,
    },
    NoiseGate {
        threshold_db: AnimExport<f32>,
        attack_ms: AnimExport<f32>,
        release_ms: AnimExport<f32>,
    },
    Echo {
        delay_ms: AnimExport<f32>,
        feedback: AnimExport<f32>,
    },
    Chorus,
    Tremolo {
        rate_hz: AnimExport<f32>,
        depth: AnimExport<f32>,
    },
    Reverb,
    Distortion,
    LoudnessNormalize(AnimExport<f32>),
}

struct CutTransitionExport {
    pub target_id: Uuid,
    pub duration: i64,
    pub name: &'static str,
    pub is_crossfade: bool,
}

enum ClipKind {
    Media {
        source: usize,
        stream: u32,
        speed: Option<Fraction>,
        /// Sampled `(clip_local_frame, source_frame)` points for variable speed ramps.
        speed_points: Vec<(i64, i64)>,
        preserve_pitch: bool,
    },
    SolidColor(Color<u8>),
    TestPattern,
    WhiteNoise,
    Text(TextExport),
    FoldedSequence(usize),
}

struct Clip {
    pub item_id: Uuid,
    pub kind: ClipKind,
    pub enabled: bool,
    pub cut: Cut,
    pub group_id: Option<u64>,
    pub opacity: AnimExport<f32>,
    pub blend_mode: LayerBlendMode,
    pub transform: Option<TransformExport>,
    pub crop: Option<[AnimExport<f32>; 4]>,
    pub clip_gain_db: AnimExport<f32>,
    pub effective_gain_db: AnimExport<f32>,
    pub pan: Option<AnimExport<f32>>,
    pub visual_modifiers: Vec<VisualModifierExport>,
    pub audio_modifiers: Vec<AudioModKind>,
    pub intro_fade: Option<i64>,
    pub outro_fade: Option<i64>,
    pub cut_transition: Option<CutTransitionExport>,
    pub markers: Vec<MarkerExport>,
}

impl Clip {
    pub fn media_source(&self) -> Option<(usize, u32, Option<Fraction>)> {
        match self.kind {
            ClipKind::Media {
                source,
                stream,
                speed,
                ..
            } => Some((source, stream, speed)),
            _ => None,
        }
    }

    pub fn is_generator(&self) -> bool {
        matches!(
            self.kind,
            ClipKind::SolidColor(_)
                | ClipKind::TestPattern
                | ClipKind::WhiteNoise
                | ClipKind::Text(_)
        )
    }
}

struct MediaRequest<'a> {
    asset: &'a Asset,
    video: bool,
    stream: u32,
    times: (Time, Time),
    offset: Time,
    duration: Time,
    speed: &'a PlaybackSpeed,
}

struct Collector<'a> {
    project: &'a Project,
    format: Format,
    directory: PathBuf,
    sources: Vec<Source>,
    source_ids: HashMap<PathBuf, usize>,
    folded: Vec<FoldedExport>,
    folded_ids: HashMap<Uuid, usize>,
    visiting: Vec<Uuid>,
}

impl<'a> Collector<'a> {
    fn collect_tracks(
        &mut self,
        video_tracks: &[VisualTrack],
        audio_tracks: &[AudioTrack],
    ) -> Result<Vec<Track>, String> {
        let mut tracks = Vec::new();
        let picture_only = self.format == Format::Edl;
        for track in video_tracks {
            if picture_only && !track.enabled {
                continue;
            }
            let clips = self.collect_video_items(&track.items)?;
            if !clips.is_empty() {
                tracks.push(Track {
                    video: true,
                    enabled: track.enabled,
                    gain_db: 0.0,
                    clips,
                });
            }
        }
        if !picture_only {
            for track in audio_tracks {
                let clips = self.collect_audio_items(&track.items, track.gain_db)?;
                if !clips.is_empty() {
                    tracks.push(Track {
                        video: false,
                        enabled: track.enabled,
                        gain_db: track.gain_db,
                        clips,
                    });
                }
            }
        }
        Ok(tracks)
    }

    fn collect_video_items(&mut self, items: &[VideoItem]) -> Result<Vec<Clip>, String> {
        let fps = self.project.fps;
        let canvas = self.project.canvas_size;
        let picture_only = self.format == Format::Edl;
        let mut clips = Vec::new();
        for v in items {
            let visible = v.visibility.value_at(Time::ZERO).get();
            if picture_only && !visible {
                continue;
            }
            let (kind, cut) = match &v.content {
                VisualSource::Image => {
                    if v.file.path().as_os_str().is_empty() {
                        continue;
                    }
                    let (source, cut) = self.register_media(MediaRequest {
                        asset: &v.file,
                        video: true,
                        stream: v.track_id,
                        times: (v.start, v.end),
                        offset: Time::ZERO,
                        duration: Time::ZERO,
                        speed: &v.playback_speed,
                    })?;
                    (
                        ClipKind::Media {
                            source,
                            stream: v.track_id,
                            speed: Some(default_playback_speed()),
                            speed_points: Vec::new(),
                            preserve_pitch: true,
                        },
                        cut,
                    )
                }
                _ if v.is_video_media()
                    || matches!(v.content, VisualSource::Gif | VisualSource::AnimatedImage) =>
                {
                    let (source, cut) = self.register_media(MediaRequest {
                        asset: &v.file,
                        video: true,
                        stream: v.track_id,
                        times: (v.start, v.end),
                        offset: v.time_offset,
                        duration: v.source_duration,
                        speed: &v.playback_speed,
                    })?;
                    let (speed, speed_points) =
                        collect_speed(v.start, v.end, v.time_offset, &v.playback_speed, fps);
                    (
                        ClipKind::Media {
                            source,
                            stream: v.track_id,
                            speed,
                            speed_points,
                            preserve_pitch: true,
                        },
                        cut,
                    )
                }
                VisualSource::Background(bg) if !picture_only => {
                    let cut = Cut::generated(fps, (v.start, v.end))?;
                    let kind = match &bg.generator {
                        BackgroundGenerator::SolidColor(solid) => {
                            ClipKind::SolidColor(solid.color.value_at(Time::ZERO))
                        }
                        BackgroundGenerator::TestPattern => ClipKind::TestPattern,
                        BackgroundGenerator::WhiteNoise(_) => ClipKind::WhiteNoise,
                        _ => continue,
                    };
                    (kind, cut)
                }
                VisualSource::Text(t) if !picture_only => {
                    let cut = Cut::generated(fps, (v.start, v.end))?;
                    let text = t.text.value_at(Time::ZERO);
                    let font = t.font_families.first().map(|f| f.name().to_owned());
                    (
                        ClipKind::Text(TextExport {
                            text,
                            font,
                            font_size: t.font_size.value_at(Time::ZERO),
                            color: t.color.value_at(Time::ZERO),
                            bold: t.font_weight.value_at(Time::ZERO) >= 600.0,
                            italic: t.font_style.value_at(Time::ZERO) == TextFontStyle::Italic,
                            align: t.h_align.value_at(Time::ZERO),
                        }),
                        cut,
                    )
                }
                VisualSource::FoldedSequence(seq_ref) if !picture_only => {
                    let Some(folded_idx) = self.register_folded(seq_ref.sequence_id)? else {
                        continue;
                    };
                    let cut = Cut::new(
                        fps,
                        (v.start, v.end),
                        v.time_offset,
                        v.source_duration,
                        &v.playback_speed,
                    )?;
                    (ClipKind::FoldedSequence(folded_idx), cut)
                }
                _ => continue,
            };

            let cut_transition = v.transitions.to_next.as_ref().and_then(|tr| {
                let dur = math::frame_of(tr.duration, fps);
                (dur > 0).then_some(CutTransitionExport {
                    target_id: tr.target_item_id,
                    duration: dur,
                    name: math::visual_transition_name(tr.kind),
                    is_crossfade: tr.kind == VisualClipTransitionKind::CrossFade,
                })
            });
            let (intro_fade, outro_fade) = fade_frames(
                v.transitions.intro.as_ref().map(|t| t.duration),
                v.transitions.outro.as_ref().map(|t| t.duration),
                fps,
            );
            clips.push(Clip {
                item_id: v.id,
                kind,
                enabled: visible,
                cut,
                group_id: v.group_id,
                opacity: extract_anim(&v.compositing.opacity, fps, |x| x.clamp(0.0, 1.0)),
                blend_mode: v.compositing.blend_mode.value_at(Time::ZERO),
                transform: extract_transform(v, canvas, fps),
                crop: extract_crop(v, fps),
                clip_gain_db: AnimExport::Static(0.0),
                effective_gain_db: AnimExport::Static(0.0),
                pan: None,
                visual_modifiers: extract_visual_modifiers(v, fps),
                audio_modifiers: Vec::new(),
                intro_fade,
                outro_fade,
                cut_transition,
                markers: export_markers(&v.markers, fps),
            });
        }
        prune_dangling_transitions(&mut clips);
        Ok(clips)
    }

    fn collect_audio_items(
        &mut self,
        items: &[AudioItem],
        track_gain_db: f32,
    ) -> Result<Vec<Clip>, String> {
        let fps = self.project.fps;
        let mut clips = Vec::new();
        for a in items {
            let (kind, cut) = if a.uses_file_asset() {
                let (source, cut) = self.register_media(MediaRequest {
                    asset: &a.file,
                    video: false,
                    stream: a.track_id,
                    times: (a.start, a.end),
                    offset: a.time_offset,
                    duration: a.source_duration,
                    speed: &a.playback_speed,
                })?;
                let (speed, speed_points) =
                    collect_speed(a.start, a.end, a.time_offset, &a.playback_speed, fps);
                (
                    ClipKind::Media {
                        source,
                        stream: a.track_id,
                        speed,
                        speed_points,
                        preserve_pitch: a.speed_method == AudioSpeedMethod::PreservePitch,
                    },
                    cut,
                )
            } else if let AudioSource::FoldedSequence(seq_ref) = &a.source {
                let Some(folded_idx) = self.register_folded(seq_ref.sequence_id)? else {
                    continue;
                };
                let cut = Cut::new(
                    fps,
                    (a.start, a.end),
                    a.time_offset,
                    a.source_duration,
                    &a.playback_speed,
                )?;
                (ClipKind::FoldedSequence(folded_idx), cut)
            } else {
                continue;
            };

            let (clip_gain_db, effective_gain_db) = extract_audio_gain(a, track_gain_db, fps);
            let pan = a.modifiers.iter().find_map(|m| match &m.effect {
                AudioModifierEffect::Pan(p) if m.enabled => {
                    Some(extract_anim(&p.position, fps, |v| v.clamp(-1.0, 1.0)))
                }
                _ => None,
            });
            let cut_transition = a.transitions.to_next.as_ref().and_then(|tr| {
                let dur = math::frame_of(tr.duration, fps);
                (dur > 0).then_some(CutTransitionExport {
                    target_id: tr.target_item_id,
                    duration: dur,
                    name: match tr.curve {
                        AudioClipTransitionCurve::Linear => "Cross Fade (0dB)",
                        AudioClipTransitionCurve::EqualPower => "Cross Fade (+3dB)",
                    },
                    is_crossfade: true,
                })
            });
            let (intro_fade, outro_fade) = fade_frames(
                a.transitions.intro.as_ref().map(|t| t.duration),
                a.transitions.outro.as_ref().map(|t| t.duration),
                fps,
            );
            clips.push(Clip {
                item_id: a.id,
                kind,
                enabled: a.enabled,
                cut,
                group_id: a.group_id,
                opacity: AnimExport::Static(1.0),
                blend_mode: LayerBlendMode::Normal,
                transform: None,
                crop: None,
                clip_gain_db,
                effective_gain_db,
                pan,
                visual_modifiers: Vec::new(),
                audio_modifiers: extract_audio_modifiers(a, fps),
                intro_fade,
                outro_fade,
                cut_transition,
                markers: export_markers(&a.markers, fps),
            });
        }
        prune_dangling_transitions(&mut clips);
        Ok(clips)
    }

    fn register_media(&mut self, req: MediaRequest<'_>) -> Result<(usize, Cut), String> {
        let path = req.asset.path();
        if req.asset.is_bound() {
            return Err(format!(
                "Timeline export requires local media. Relink {} to a file first.",
                path.display()
            ));
        }
        if self.format == Format::Edl {
            if req.stream != 0 {
                return Err(format!(
                    "Use XML, FCPXML, Kdenlive or OTIO to export alternate streams of {}.",
                    path.display()
                ));
            }
            if playback_speed_const(req.speed).is_none_or(|s| s <= FRACTION_ZERO) {
                return Err(format!(
                    "CMX 3600 EDL only supports constant forward playback speed for {}. Use XML, FCPXML, Kdenlive or OTIO.",
                    path.display()
                ));
            }
        }
        let cut = Cut::new(
            self.project.fps,
            req.times,
            req.offset,
            req.duration,
            req.speed,
        )
        .map_err(|error| format!("{}: {error}", path.display()))?;
        let source = match self.source_ids.entry(path.to_path_buf()) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let id = self.sources.len();
                self.sources.push(Source::new(path, &self.directory)?);
                entry.insert(id);
                id
            }
        };
        let media = &mut self.sources[source];
        media.duration = media.duration.max(cut.source_duration);
        media.video |= req.video;
        media.audio |= !req.video;
        Ok((source, cut))
    }

    fn register_folded(&mut self, seq_id: Uuid) -> Result<Option<usize>, String> {
        if let Some(&idx) = self.folded_ids.get(&seq_id) {
            return Ok(Some(idx));
        }
        if self.visiting.contains(&seq_id) {
            return Ok(None);
        }
        let Some(seq): Option<&FoldedSequence> = self
            .project
            .folded_sequences
            .iter()
            .find(|s| s.id == seq_id)
        else {
            return Ok(None);
        };
        self.visiting.push(seq_id);
        let tracks = self.collect_tracks(&seq.video_tracks, &seq.audio_tracks)?;
        self.visiting.pop();
        if tracks.is_empty() {
            return Ok(None);
        }
        let duration = tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(|c| c.cut.end)
            .max()
            .unwrap_or(0);
        let idx = self.folded.len();
        self.folded.push(FoldedExport {
            id: seq.id,
            name: if seq.name.is_empty() {
                format!("Compound Clip {}", idx + 1)
            } else {
                seq.name.to_string()
            },
            duration,
            tracks,
        });
        self.folded_ids.insert(seq_id, idx);
        Ok(Some(idx))
    }
}

fn extract_audio_gain(
    a: &AudioItem,
    track_gain_db: f32,
    fps: Fraction,
) -> (AnimExport<f32>, AnimExport<f32>) {
    let clamp = |db: f32| db.clamp(AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB);
    let gains: Vec<_> = a.gains().collect();
    if let [single] = gains.as_slice() {
        let clip_gain = extract_anim(&single.decibels, fps, clamp);
        let effective = clip_gain.map(|db| clamp(db + track_gain_db));
        return (clip_gain, effective);
    }
    let static_sum: f32 = gains.iter().map(|g| g.decibels.value_at(Time::ZERO)).sum();
    let clip_gain = AnimExport::Static(clamp(static_sum));
    let effective = AnimExport::Static(clamp(static_sum + track_gain_db));
    (clip_gain, effective)
}

fn extract_mask(mask: Option<&VisualAlphaMask>, fps: Fraction) -> Option<AlphaMaskExport> {
    let m = mask.filter(|m| m.enabled)?;
    if !matches!(m.shape, AlphaMaskShape::Rectangle | AlphaMaskShape::Ellipse) {
        return None;
    }
    Some(AlphaMaskExport {
        shape: m.shape,
        center: extract_anim(&m.center, fps, |v| v),
        size: extract_anim(&m.size, fps, |v| v),
        rotation_degrees: extract_anim(&m.rotation_degrees, fps, |v| v),
        feather: extract_anim(&m.feather, fps, |v| v.clamp(0.0, 1.0)),
        invert: m.invert,
    })
}

fn extract_visual_modifiers(v: &VideoItem, fps: Fraction) -> Vec<VisualModifierExport> {
    let mut out = Vec::new();
    for m in &v.modifiers {
        if !m.enabled {
            continue;
        }
        let ModifierEffect::Raster(raster) = &m.effect else {
            continue;
        };
        let kind = match raster.as_ref() {
            RasterModifierEffect::GaussianBlur(g) => VisualModKind::GaussianBlur {
                radius: extract_anim(&g.radius, fps, |r| r.clamp(Vec2::ZERO, Vec2::splat(100.0))),
                channels: g.channels,
            },
            RasterModifierEffect::DirectionalBlur(d) => VisualModKind::DirectionalBlur {
                radius: extract_anim(&d.radius, fps, |x| x.clamp(0.0, 100.0)),
                angle_degrees: extract_anim(&d.angle_degrees, fps, |x| x),
            },
            RasterModifierEffect::RadialBlur(_) => VisualModKind::RadialBlur,
            RasterModifierEffect::ZoomBlur(_) => VisualModKind::ZoomBlur,
            RasterModifierEffect::ChromaKey(c) => VisualModKind::ChromaKey {
                key_color: c.key_color.value_at(Time::ZERO),
                similarity: extract_anim(&c.similarity, fps, |x| x.clamp(0.0, 1.0)),
            },
            RasterModifierEffect::LumaKey(l) => VisualModKind::LumaKey {
                threshold: extract_anim(&l.threshold, fps, |x| x.clamp(0.0, 1.0)),
                softness: extract_anim(&l.softness, fps, |x| x.clamp(0.0, 1.0)),
                invert: l.invert,
            },
            RasterModifierEffect::ColorCorrection(cc) => VisualModKind::ColorCorrection {
                brightness: extract_anim(&cc.brightness, fps, |x| x.clamp(-1.0, 1.0)),
                contrast: extract_anim(&cc.contrast, fps, |x| x.clamp(-1.0, 1.0)),
                saturation: extract_anim(&cc.saturation, fps, |x| x.clamp(0.0, 2.0)),
                gamma: extract_anim(&cc.gamma, fps, |x| x.clamp(0.01, 10.0)),
                hue_degrees: extract_anim(&cc.hue_degrees, fps, |x| x),
                value: extract_anim(&cc.value, fps, |x| x.clamp(0.0, 2.0)),
            },
            RasterModifierEffect::ColorGrading(cg) => VisualModKind::ColorGrading {
                lift: cg
                    .lift
                    .each_ref()
                    .map(|c| extract_anim(c, fps, |x| x.clamp(-1.0, 1.0))),
                gamma: cg
                    .gamma
                    .each_ref()
                    .map(|c| extract_anim(c, fps, |x| x.clamp(0.1, 4.0))),
                gain: cg
                    .gain
                    .each_ref()
                    .map(|c| extract_anim(c, fps, |x| x.clamp(0.0, 4.0))),
                kelvin: extract_anim(&cg.kelvin, fps, |x| x.clamp(1000.0, 15000.0)),
            },
            RasterModifierEffect::Lut(l) if !l.lut_path.is_empty() => {
                VisualModKind::Lut(l.lut_path.clone())
            }
            RasterModifierEffect::Invert(_) => VisualModKind::Invert,
            RasterModifierEffect::Mirror(mr) => VisualModKind::Mirror {
                horizontal: mr.horizontal,
                vertical: mr.vertical,
            },
            RasterModifierEffect::PixelateMosaic(p) => VisualModKind::Pixelate {
                block_width: extract_anim(&p.block_width, fps, |x| x.clamp(1.0, 512.0)),
                block_height: extract_anim(&p.block_height, fps, |x| x.clamp(1.0, 512.0)),
            },
            RasterModifierEffect::Vignette(vg) => VisualModKind::Vignette {
                amount: extract_anim(&vg.amount, fps, |x| x.clamp(0.0, 1.0)),
                midpoint: extract_anim(&vg.midpoint, fps, |x| x.clamp(0.0, 1.0)),
                softness: extract_anim(&vg.softness, fps, |x| x.clamp(0.0, 1.0)),
            },
            RasterModifierEffect::Sharpen(sh) => VisualModKind::Sharpen {
                amount: extract_anim(&sh.amount, fps, |x| x.clamp(0.0, 2.0)),
                radius: extract_anim(&sh.radius, fps, |x| x.clamp(0.0, 20.0)),
            },
            RasterModifierEffect::ColorizeDuotone(d) => VisualModKind::Duotone {
                shadow: d.shadow_color.value_at(Time::ZERO),
                highlight: d.highlight_color.value_at(Time::ZERO),
            },
            RasterModifierEffect::Posterize(p) => {
                VisualModKind::Posterize(extract_anim(&p.levels, fps, |x| x.clamp(2.0, 256.0)))
            }
            RasterModifierEffect::Threshold(t) => {
                VisualModKind::Threshold(extract_anim(&t.threshold, fps, |x| x.clamp(0.0, 1.0)))
            }
            RasterModifierEffect::GlowBloom(g) => {
                VisualModKind::Glow(extract_anim(&g.radius, fps, |x| x.clamp(0.0, 100.0)))
            }
            RasterModifierEffect::Emboss(e) => VisualModKind::Emboss {
                direction: extract_anim(&e.direction_degrees, fps, |x| x),
                depth: extract_anim(&e.depth, fps, |x| x.clamp(0.0, 20.0)),
            },
            RasterModifierEffect::EdgeDetection(_) => VisualModKind::EdgeDetection,
            RasterModifierEffect::Kaleidoscope(_) => VisualModKind::Kaleidoscope,
            RasterModifierEffect::LensDistortion(l) => {
                VisualModKind::LensDistortion(extract_anim(&l.distortion, fps, |x| {
                    x.clamp(-1.0, 1.0)
                }))
            }
            RasterModifierEffect::ChromaticAberration(_) => VisualModKind::ChromaticAberration,
            RasterModifierEffect::Glitch(g) => {
                VisualModKind::Glitch(extract_anim(&g.strength, fps, |x| x.clamp(0.0, 1.0)))
            }
            RasterModifierEffect::FilmGrain(g) => {
                VisualModKind::FilmGrain(extract_anim(&g.amount, fps, |x| x.clamp(0.0, 1.0)))
            }
            RasterModifierEffect::Dithering(_) => VisualModKind::Dithering,
            RasterModifierEffect::DropShadow(_) => VisualModKind::DropShadow,
            _ => continue,
        };
        out.push(VisualModifierExport {
            mask: extract_mask(m.alpha_mask.as_ref(), fps),
            kind,
        });
    }
    out
}

fn extract_audio_modifiers(a: &AudioItem, fps: Fraction) -> Vec<AudioModKind> {
    let mut out = Vec::new();
    for m in &a.modifiers {
        if !m.enabled {
            continue;
        }
        let kind = match &m.effect {
            AudioModifierEffect::Filter(f) => AudioModKind::Filter {
                mode: f.mode,
                cutoff_hz: extract_anim(&f.cutoff_hz, fps, |x| x.clamp(20.0, 20_000.0)),
            },
            AudioModifierEffect::Pitch(p) => {
                AudioModKind::Pitch(extract_anim(&p.semitones, fps, |x| x.clamp(-24.0, 24.0)))
            }
            AudioModifierEffect::Equalizer(e) => AudioModKind::Equalizer {
                low_db: extract_anim(&e.low_db, fps, |x| x.clamp(-24.0, 24.0)),
                mid_db: extract_anim(&e.mid_db, fps, |x| x.clamp(-24.0, 24.0)),
                high_db: extract_anim(&e.high_db, fps, |x| x.clamp(-24.0, 24.0)),
            },
            AudioModifierEffect::Compressor(c) => AudioModKind::Compressor {
                threshold_db: extract_anim(&c.threshold_db, fps, |x| x.clamp(-60.0, 0.0)),
                ratio: extract_anim(&c.ratio, fps, |x| x.clamp(1.0, 20.0)),
                attack_ms: extract_anim(&c.attack_ms, fps, |x| x.clamp(0.01, 2_000.0)),
                release_ms: extract_anim(&c.release_ms, fps, |x| x.clamp(0.01, 9_000.0)),
                makeup_db: extract_anim(&c.makeup_db, fps, |x| x.clamp(0.0, 36.0)),
            },
            AudioModifierEffect::Limiter(l) => AudioModKind::Limiter {
                ceiling_db: extract_anim(&l.ceiling_db, fps, |x| x.clamp(-24.0, 0.0)),
                release_ms: extract_anim(&l.release_ms, fps, |x| x.clamp(1.0, 8_000.0)),
            },
            AudioModifierEffect::NoiseGate(g) => AudioModKind::NoiseGate {
                threshold_db: extract_anim(&g.threshold_db, fps, |x| x.clamp(-80.0, 0.0)),
                attack_ms: extract_anim(&g.attack_ms, fps, |x| x.clamp(0.1, 500.0)),
                release_ms: extract_anim(&g.release_ms, fps, |x| x.clamp(1.0, 2_000.0)),
            },
            AudioModifierEffect::Echo(e) => AudioModKind::Echo {
                delay_ms: extract_anim(&e.delay_ms, fps, |x| x.clamp(1.0, 2_000.0)),
                feedback: extract_anim(&e.feedback, fps, |x| x.clamp(0.0, 0.95)),
            },
            AudioModifierEffect::Chorus(_) => AudioModKind::Chorus,
            AudioModifierEffect::Tremolo(t) => AudioModKind::Tremolo {
                rate_hz: extract_anim(&t.rate_hz, fps, |x| x.clamp(0.1, 20.0)),
                depth: extract_anim(&t.depth, fps, |x| x.clamp(0.0, 1.0)),
            },
            AudioModifierEffect::Reverb(_) => AudioModKind::Reverb,
            AudioModifierEffect::Distortion(_) => AudioModKind::Distortion,
            AudioModifierEffect::LoudnessNormalize(l) => {
                AudioModKind::LoudnessNormalize(extract_anim(&l.target_lufs, fps, |x| {
                    x.clamp(-36.0, 0.0)
                }))
            }
            _ => continue,
        };
        out.push(kind);
    }
    out
}

fn prune_dangling_transitions(clips: &mut [Clip]) {
    for i in 0..clips.len() {
        let valid = clips[i].cut_transition.as_ref().is_some_and(|tr| {
            clips.get(i + 1).is_some_and(|next| {
                next.item_id == tr.target_id && clips[i].cut.end == next.cut.start
            })
        });
        if !valid {
            clips[i].cut_transition = None;
        }
    }
}

fn fade_frames(
    intro: Option<Time>,
    outro: Option<Time>,
    fps: Fraction,
) -> (Option<i64>, Option<i64>) {
    let conv = |d: Option<Time>| d.map(|t| math::frame_of(t, fps)).filter(|&f| f > 0);
    (conv(intro), conv(outro))
}

fn collect_speed(
    start: Time,
    end: Time,
    offset: Time,
    speed: &PlaybackSpeed,
    fps: Fraction,
) -> (Option<Fraction>, Vec<(i64, i64)>) {
    let constant = playback_speed_const(speed);
    let points = if constant.is_none() {
        sample_speed_points(start, end, offset, speed, fps)
    } else {
        Vec::new()
    };
    (constant, points)
}

fn sample_speed_points(
    start: Time,
    end: Time,
    offset: Time,
    speed: &PlaybackSpeed,
    fps: Fraction,
) -> Vec<(i64, i64)> {
    let total_frames = math::frame_of(end.saturating_sub(start), fps).max(1);
    let steps = total_frames.clamp(2, 16);
    let mut pts = Vec::with_capacity(steps as usize + 1);
    for i in 0..=steps {
        let local_f = (total_frames * i) / steps;
        let local_t = panko_core::time_from_signed_frame(local_f, fps).unwrap_or(Time::ZERO);
        let src_t = offset.saturating_add(integrate_playback_speed(speed, Time::ZERO, local_t));
        pts.push((local_f, math::frame_of(src_t, fps).max(0)));
    }
    pts
}

fn extract_transform(v: &VideoItem, canvas: CanvasSize, fps: Fraction) -> Option<TransformExport> {
    let base = v
        .default_transform
        .as_ref()
        .map(Transform::fallback)
        .unwrap_or_else(|| {
            if v.source_width > 0 && v.source_height > 0 {
                ResolvedTransform::contain(canvas, v.source_width, v.source_height)
            } else {
                ResolvedTransform {
                    position: Vec2::new(canvas.width as f32 * 0.5, canvas.height as f32 * 0.5),
                    anchor: Vec2::ZERO,
                    scale: Vec2::ONE,
                    shear: Vec2::ZERO,
                    rotation_degrees: 0.0,
                }
            }
        });
    let position_delta = extract_anim(&v.transform.position, fps, |p| p - base.position);
    let scale_ratio = extract_anim(&v.transform.scale, fps, |s| {
        Vec2::new(
            if base.scale.x.abs() > f32::EPSILON {
                s.x / base.scale.x
            } else {
                1.0
            },
            if base.scale.y.abs() > f32::EPSILON {
                s.y / base.scale.y
            } else {
                1.0
            },
        )
    });
    let rotation_delta = extract_anim(&v.transform.rotation_degrees, fps, |r| {
        r - base.rotation_degrees
    });
    let anchor_delta = extract_anim(&v.transform.anchor, fps, |a| a - base.anchor);
    let changed = position_delta.is_animated()
        || scale_ratio.is_animated()
        || rotation_delta.is_animated()
        || anchor_delta.is_animated()
        || position_delta.first().length() >= EXPORT_EPS
        || (scale_ratio.first() - Vec2::ONE).length() >= EXPORT_EPS
        || rotation_delta.first().abs() >= EXPORT_EPS
        || anchor_delta.first().length() >= EXPORT_EPS;
    if !changed {
        return None;
    }
    let source_width = if v.source_width > 0 {
        v.source_width as f32
    } else {
        canvas.width.max(1) as f32
    };
    let source_height = if v.source_height > 0 {
        v.source_height as f32
    } else {
        canvas.height.max(1) as f32
    };
    let conformed_height = (source_height * base.scale.y).max(1.0);
    Some(TransformExport {
        base,
        position_delta,
        scale_ratio,
        rotation_delta,
        anchor_delta,
        source_width,
        source_height,
        conformed_height,
    })
}

fn extract_crop(v: &VideoItem, fps: Fraction) -> Option<[AnimExport<f32>; 4]> {
    for modifier in &v.modifiers {
        if !modifier.enabled {
            continue;
        }
        let ModifierEffect::Raster(raster) = &modifier.effect else {
            continue;
        };
        let RasterModifierEffect::Crop(crop) = raster.as_ref() else {
            continue;
        };
        let edges = match crop {
            CropModifier::Percentage(e) => [
                extract_anim(&e.top, fps, |x| x.clamp(0.0, MAX_CROP_PERCENT)),
                extract_anim(&e.right, fps, |x| x.clamp(0.0, MAX_CROP_PERCENT)),
                extract_anim(&e.bottom, fps, |x| x.clamp(0.0, MAX_CROP_PERCENT)),
                extract_anim(&e.left, fps, |x| x.clamp(0.0, MAX_CROP_PERCENT)),
            ],
            CropModifier::Pixels(e) => {
                let w = v.source_width.max(1) as f32;
                let h = v.source_height.max(1) as f32;
                [
                    extract_anim(&e.top, fps, |x| {
                        (x / h * 100.0).clamp(0.0, MAX_CROP_PERCENT)
                    }),
                    extract_anim(&e.right, fps, |x| {
                        (x / w * 100.0).clamp(0.0, MAX_CROP_PERCENT)
                    }),
                    extract_anim(&e.bottom, fps, |x| {
                        (x / h * 100.0).clamp(0.0, MAX_CROP_PERCENT)
                    }),
                    extract_anim(&e.left, fps, |x| {
                        (x / w * 100.0).clamp(0.0, MAX_CROP_PERCENT)
                    }),
                ]
            }
        };
        if edges
            .iter()
            .any(|e| e.is_animated() || e.first() > EXPORT_EPS)
        {
            return Some(edges);
        }
    }
    None
}

fn export_markers(markers: &[crate::project::ClipMarker], fps: Fraction) -> Vec<MarkerExport> {
    markers
        .iter()
        .map(|m| MarkerExport {
            at: math::frame_of(m.at, fps).max(0),
            duration: math::frame_of(m.duration, fps).max(0),
            text: m.text.clone(),
            color: m.color,
        })
        .collect()
}

impl<'a> Timeline<'a> {
    fn collect(project: &'a Project, format: Format) -> Result<Self, String> {
        let mut collector = Collector {
            project,
            format,
            directory: project_directory(),
            sources: Vec::new(),
            source_ids: HashMap::new(),
            folded: Vec::new(),
            folded_ids: HashMap::new(),
            visiting: Vec::new(),
        };
        let tracks = collector.collect_tracks(&project.video_tracks, &project.audio_tracks)?;
        let fps = project.fps;
        let captions = if format == Format::Fcpxml {
            project
                .caption_tracks
                .iter()
                .filter(|t| t.enabled && !t.items.is_empty())
                .map(|t| CaptionTrackExport {
                    language: t.language.clone(),
                    cues: t
                        .items
                        .iter()
                        .filter_map(|c| {
                            let start = math::frame_of(c.start, fps);
                            let end = math::frame_of(c.end, fps);
                            (end > start && !c.text.trim().is_empty()).then(|| CaptionCueExport {
                                start,
                                end,
                                text: c.text.clone(),
                            })
                        })
                        .collect(),
                })
                .filter(|t| !t.cues.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        let comments = project
            .comment_tracks
            .iter()
            .filter(|t| t.enabled)
            .flat_map(|t| t.items.iter())
            .map(|c| {
                let at = math::frame_of(c.start, fps).max(0);
                let end = math::frame_of(c.end, fps).max(at);
                MarkerExport {
                    at,
                    duration: end - at,
                    text: c.text.clone(),
                    color: c.color,
                }
            })
            .collect();
        if tracks.is_empty() && captions.is_empty() {
            return Err(if format == Format::Edl {
                "EDL requires an enabled video track with local media."
            } else {
                "There are no exportable clips on the main timeline."
            }
            .into());
        }
        Ok(Self {
            project,
            sources: collector.sources,
            tracks,
            folded: collector.folded,
            captions,
            comments,
        })
    }

    pub(super) fn duration(&self) -> i64 {
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .map(|clip| clip.cut.end)
            .chain(self.captions.iter().flat_map(|t| &t.cues).map(|c| c.end))
            .max()
            .unwrap_or(0)
    }

    pub(super) fn all_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks
            .iter()
            .chain(self.folded.iter().flat_map(|f| f.tracks.iter()))
    }

    fn otio(&self) -> String {
        let rate = fraction_as_f64(self.project.fps);
        let stack = self.otio_stack(&self.tracks, &self.comments, rate);
        json!({
            "OTIO_SCHEMA": "Timeline.1",
            "name": self.project.name,
            "tracks": stack,
        })
        .to_string()
    }

    fn otio_stack(&self, tracks: &[Track], comments: &[MarkerExport], rate: f64) -> Value {
        let otio_tracks: Vec<Value> = tracks
            .iter()
            .map(|track| self.otio_track(track, rate))
            .collect();
        let markers = otio_markers(comments, rate);
        let mut stack = json!({
            "OTIO_SCHEMA": "Stack.1",
            "children": otio_tracks,
        });
        if !markers.is_empty() {
            stack["markers"] = Value::Array(markers);
        }
        stack
    }

    fn otio_track(&self, track: &Track, rate: f64) -> Value {
        let time = |value: i64| json!({"OTIO_SCHEMA":"RationalTime.1", "value":value, "rate":rate});
        let range = |start: i64, duration: i64| {
            json!({
                "OTIO_SCHEMA":"TimeRange.1", "start_time":time(start), "duration":time(duration)
            })
        };
        let mut children = Vec::new();
        let mut cursor = 0_i64;
        for (idx, clip) in track.clips.iter().enumerate() {
            let cut = &clip.cut;
            let gap = cut.start - cursor;
            if gap > 0 {
                children.push(json!({"OTIO_SCHEMA":"Gap.1", "source_range":range(0, gap)}));
            }
            if let Some(intro) = clip.intro_fade
                && (idx == 0 || gap > 0 || track.clips[idx - 1].cut_transition.is_none())
            {
                children.push(json!({
                    "OTIO_SCHEMA": "Transition.1",
                    "name": "Fade In",
                    "transition_type": "SMPTE_Dissolve",
                    "in_offset": time(0),
                    "out_offset": time(intro),
                }));
            }
            let clip_len = cut.end - cut.start;
            let mut shrimply_meta = serde_json::Map::new();
            if track.video {
                let op = clip.opacity.first();
                if (op - 1.0).abs() > EXPORT_EPS {
                    shrimply_meta.insert("opacity".into(), json!(op));
                }
                if clip.blend_mode != LayerBlendMode::Normal {
                    shrimply_meta.insert(
                        "blend_mode".into(),
                        json!(math::blend_mode_fcpxml(clip.blend_mode)),
                    );
                }
            } else {
                let db = clip.clip_gain_db.first();
                if db.abs() > EXPORT_EPS {
                    shrimply_meta.insert("gain_db".into(), json!(db));
                }
                if let Some(pan) = clip.pan.as_ref().map(AnimExport::first)
                    && pan.abs() > EXPORT_EPS
                {
                    shrimply_meta.insert("pan".into(), json!(pan));
                }
            }
            let mut node = match &clip.kind {
                ClipKind::Media {
                    source,
                    stream,
                    speed,
                    ..
                } => {
                    let src = &self.sources[*source];
                    if *stream != 0 {
                        shrimply_meta.insert("stream".into(), json!(stream));
                    }
                    let mut effects = Vec::new();
                    if let Some(s) = *speed
                        && s != default_playback_speed()
                    {
                        effects.push(if s == FRACTION_ZERO {
                            json!({"OTIO_SCHEMA": "FreezeFrame.1"})
                        } else {
                            json!({
                                "OTIO_SCHEMA": "LinearTimeWarp.1",
                                "time_scalar": fraction_as_f64(s),
                            })
                        });
                    }
                    let src_start = if speed.is_some_and(|s| s < FRACTION_ZERO) {
                        cut.source_out
                    } else {
                        cut.source_in
                    };
                    let mut c = json!({
                        "OTIO_SCHEMA": "Clip.2",
                        "name": src.name,
                        "enabled": clip.enabled,
                        "source_range": range(src_start, clip_len),
                        "active_media_reference_key": "DEFAULT_MEDIA",
                        "media_references": {
                            "DEFAULT_MEDIA": {
                                "OTIO_SCHEMA": "ExternalReference.1",
                                "target_url": src.url.as_str(),
                                "available_range": range(0, src.duration),
                            }
                        }
                    });
                    if !effects.is_empty() {
                        c["effects"] = Value::Array(effects);
                    }
                    c
                }
                ClipKind::SolidColor(color) => {
                    let hex = format!(
                        "0x{:02x}{:02x}{:02x}{:02x}",
                        color.a, color.r, color.g, color.b
                    );
                    otio_generator(
                        "Solid Color",
                        clip.enabled,
                        range(0, clip_len),
                        "kdenlive:SolidColor",
                        Some(json!({"kdenlive": {"color": hex}})),
                    )
                }
                ClipKind::TestPattern => otio_generator(
                    "SMPTE Bars",
                    clip.enabled,
                    range(0, clip_len),
                    "SMPTEBars",
                    None,
                ),
                ClipKind::WhiteNoise => otio_generator(
                    "White Noise",
                    clip.enabled,
                    range(0, clip_len),
                    "WhiteNoise",
                    None,
                ),
                ClipKind::Text(t) => otio_generator(
                    &t.text,
                    clip.enabled,
                    range(0, clip_len),
                    "shrimply:Text",
                    Some(json!({"text": t.text})),
                ),
                ClipKind::FoldedSequence(idx) => {
                    let seq = &self.folded[*idx];
                    let mut stack = self.otio_stack(&seq.tracks, &[], rate);
                    stack["name"] = json!(seq.name);
                    stack["enabled"] = json!(clip.enabled);
                    stack["source_range"] = range(cut.source_in, clip_len);
                    stack
                }
            };
            let markers = otio_markers(&clip.markers, rate);
            if !markers.is_empty() {
                node["markers"] = Value::Array(markers);
            }
            if !shrimply_meta.is_empty() {
                node["metadata"] = json!({"shrimply": shrimply_meta});
            }
            children.push(node);

            if let Some(tr) = &clip.cut_transition {
                let half = tr.duration / 2;
                let other = tr.duration - half;
                children.push(json!({
                    "OTIO_SCHEMA": "Transition.1",
                    "name": tr.name,
                    "transition_type": if tr.is_crossfade { "SMPTE_Dissolve" } else { "Custom_Transition" },
                    "in_offset": time(half),
                    "out_offset": time(other),
                }));
            } else if let Some(outro) = clip.outro_fade {
                children.push(json!({
                    "OTIO_SCHEMA": "Transition.1",
                    "name": "Fade Out",
                    "transition_type": "SMPTE_Dissolve",
                    "in_offset": time(outro),
                    "out_offset": time(0),
                }));
            }
            cursor = cut.end;
        }
        let mut obj = json!({
            "OTIO_SCHEMA": "Track.1",
            "kind": if track.video { "Video" } else { "Audio" },
            "enabled": track.enabled,
            "children": children,
        });
        if !track.video && track.gain_db.abs() > EXPORT_EPS {
            obj["metadata"] = json!({"shrimply": {"gain_db": track.gain_db}});
        }
        obj
    }

    fn edl(&self) -> Result<String, String> {
        let [track] = self.tracks.as_slice() else {
            return Err(
                "EDL supports one enabled video track. Use XML, FCPXML, Kdenlive or OTIO for multiple tracks."
                    .into(),
            );
        };
        if track.clips.len() > 999 {
            return Err(
                "CMX 3600 supports up to 999 events. Use XML, FCPXML, Kdenlive or OTIO for longer edits."
                    .into(),
            );
        }
        let fps = self.project.fps;
        if !matches!(math::timebase(fps)?, (24 | 30, _) | (25, false)) {
            return Err("CMX 3600 export supports 23.976, 24, 25, 29.97 or 30 fps.".into());
        }
        let tc = |frame| math::timecode(frame, fps);
        let title = self.project.name.replace(['\r', '\n'], " ");
        let mut output = format!("TITLE: {title}\r\nFCM: NON-DROP FRAME\r\n");
        let mut event_num = 0_usize;
        for (index, clip) in track.clips.iter().enumerate() {
            let Some((source_id, _, speed)) = clip.media_source() else {
                continue;
            };
            event_num += 1;
            let cut = &clip.cut;
            let source = &self.sources[source_id];
            let name = source.name.replace(['\r', '\n'], " ");
            let edit_code = index
                .checked_sub(1)
                .and_then(|p| track.clips[p].cut_transition.as_ref())
                .filter(|_| track.clips[index - 1].cut.end == cut.start)
                .map_or_else(
                    || "C       ".to_owned(),
                    |tr| format!("D    {:03}", tr.duration.clamp(1, 999)),
                );
            write!(
                output,
                "\r\n{:03}  AX       V     {edit_code} {} {} {} {}\r\n* FROM CLIP NAME: {name}\r\n* FROM CLIP: {}\r\n",
                event_num,
                tc(cut.source_in)?,
                tc(cut.source_out)?,
                tc(cut.start)?,
                tc(cut.end)?,
                source.url
            )
            .unwrap();
            if let Some(s) = speed
                && s != default_playback_speed()
            {
                writeln!(
                    output,
                    "M2   AX       {:05.1}                {}\r",
                    math::edl_speed_fps(fps, s),
                    tc(cut.source_in)?
                )
                .unwrap();
            }
            for m in &clip.markers {
                if m.at < cut.source_in {
                    continue;
                }
                let rec = math::edl_marker_frame(cut.start, cut.source_in, m.at, speed);
                if rec < cut.end {
                    let clean = m.text.replace(['\r', '\n'], " ");
                    writeln!(
                        output,
                        "* LOC: {} {} {clean}\r",
                        tc(rec)?,
                        math::comment_color_name(m.color)
                    )
                    .unwrap();
                }
            }
        }
        for c in &self.comments {
            let clean = c.text.replace(['\r', '\n'], " ");
            writeln!(
                output,
                "\r\n* LOC: {} {} {clean}\r",
                tc(c.at)?,
                math::comment_color_name(c.color)
            )
            .unwrap();
        }
        Ok(output)
    }
}

fn otio_generator(
    name: &str,
    enabled: bool,
    source_range: Value,
    kind: &str,
    params: Option<Value>,
) -> Value {
    let mut reference = json!({
        "OTIO_SCHEMA": "GeneratorReference.1",
        "generator_kind": kind,
    });
    if let Some(p) = params {
        reference["parameters"] = p;
    }
    json!({
        "OTIO_SCHEMA": "Clip.2",
        "name": name,
        "enabled": enabled,
        "source_range": source_range,
        "active_media_reference_key": "DEFAULT_MEDIA",
        "media_references": {"DEFAULT_MEDIA": reference},
    })
}

fn otio_markers(markers: &[MarkerExport], rate: f64) -> Vec<Value> {
    markers
        .iter()
        .map(|m| {
            json!({
                "OTIO_SCHEMA": "Marker.2",
                "name": m.text,
                "color": math::comment_color_name(m.color),
                "marked_range": {
                    "OTIO_SCHEMA": "TimeRange.1",
                    "start_time": {"OTIO_SCHEMA": "RationalTime.1", "value": m.at, "rate": rate},
                    "duration": {"OTIO_SCHEMA": "RationalTime.1", "value": m.duration, "rate": rate},
                }
            })
        })
        .collect()
}

impl Source {
    fn new(path: &Path, directory: &Path) -> Result<Self, String> {
        let path_error = || format!("Invalid media path: {}", path.display());
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(path_error)?
            .to_owned();
        let absolute = std::path::absolute(directory.join(path)).map_err(|_| path_error())?;
        let url = Url::from_file_path(&absolute).map_err(|_| path_error())?;
        Ok(Self {
            name,
            path: absolute,
            url,
            duration: 0,
            video: false,
            audio: false,
        })
    }
}
