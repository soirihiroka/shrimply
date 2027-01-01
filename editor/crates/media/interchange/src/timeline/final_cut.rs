use super::{
    AudioModKind, Clip, ClipKind, MarkerExport, Sequence, TextExport, Timeline, Track,
    TransformExport, VisualModKind,
    math::{self, AnimExport, EXPORT_EPS},
};
use crate::xml::Xml;
use panko::Vec2;
use panko_core::{FRACTION_ZERO, fraction_as_f64};
use shrimply_audio_modifiers::FilterMode;
use shrimply_project_document::project::{
    Color, LayerBlendMode, TextHorizontalAlign, default_playback_speed,
};
use std::collections::{BTreeMap, HashMap};

fn crop_edges(clip: &Clip) -> Option<[(&'static str, &AnimExport<f32>); 4]> {
    let [top, right, bottom, left] = clip.crop.as_ref()?;
    Some([
        ("left", left),
        ("right", right),
        ("top", top),
        ("bottom", bottom),
    ])
}

fn xml_bool(value: bool) -> &'static str {
    if value { "TRUE" } else { "FALSE" }
}

fn fcpxml_rgba(c: Color<u8>) -> String {
    let [r, g, b, a] = c.to_srgba();
    format!("{r:.4} {g:.4} {b:.4} {a:.4}")
}

fn visual_mod_meta(kind: &VisualModKind) -> (&'static str, &'static str, &'static str) {
    // Motion templates usually share the display name of the effect.
    macro_rules! effect {
        ($id:literal, $name:literal, $category:literal) => {
            effect!($id, $name, $category, $name)
        };
        ($id:literal, $name:literal, $category:literal, $template:literal) => {
            (
                $id,
                $name,
                concat!(
                    ".../Effects.localized/",
                    $category,
                    ".localized/",
                    $template,
                    ".localized/",
                    $template,
                    ".moef"
                ),
            )
        };
    }
    match kind {
        VisualModKind::GaussianBlur { .. } => {
            effect!("gaussian_blur", "Gaussian Blur", "Blur", "Gaussian")
        }
        VisualModKind::DirectionalBlur { .. } => effect!(
            "directional_blur",
            "Directional Blur",
            "Blur",
            "Directional"
        ),
        VisualModKind::RadialBlur => effect!("radial_blur", "Radial Blur", "Blur", "Radial"),
        VisualModKind::ZoomBlur => effect!("zoom_blur", "Zoom Blur", "Blur", "Zoom"),
        VisualModKind::ChromaKey { .. } => effect!("chroma_key", "Keyer", "Keying"),
        VisualModKind::LumaKey { .. } => effect!("luma_key", "Luma Keyer", "Keying"),
        VisualModKind::ColorCorrection { .. } => {
            effect!("color_correction", "Color Adjustments", "Color")
        }
        VisualModKind::ColorGrading { .. } => effect!("color_grading", "Color Wheels", "Color"),
        VisualModKind::Lut(_) => effect!("lut", "Custom LUT", "Color"),
        VisualModKind::Invert => effect!("invert", "Invert", "Color", "Negative"),
        VisualModKind::Mirror {
            horizontal: true,
            vertical: false,
        } => effect!("mirror_h", "Horizontal Flip", "Distortion", "Flipped"),
        VisualModKind::Mirror {
            horizontal: false,
            vertical: true,
        } => effect!("mirror_v", "Vertical Flip", "Distortion", "Flipped"),
        VisualModKind::Mirror { .. } => effect!("mirror", "Flipped", "Distortion"),
        VisualModKind::Pixelate { .. } => effect!("pixelate", "Pixelate", "Stylize"),
        VisualModKind::Vignette { .. } => effect!("vignette", "Vignette", "Stylize"),
        VisualModKind::Sharpen { .. } => effect!("sharpen", "Sharpen", "Blur"),
        VisualModKind::Duotone { .. } => effect!("duotone", "Colorize", "Color"),
        VisualModKind::Posterize(_) => effect!("posterize", "Posterize", "Stylize"),
        VisualModKind::Threshold(_) => effect!("threshold", "Threshold", "Stylize"),
        VisualModKind::Glow(_) => effect!("glow", "Glow", "Light"),
        VisualModKind::Emboss { .. } => effect!("emboss", "Emboss", "Stylize"),
        VisualModKind::EdgeDetection => effect!("edge", "Find Edges", "Stylize"),
        VisualModKind::Kaleidoscope => effect!("kaleidoscope", "Kaleidoscope", "Tiling"),
        VisualModKind::LensDistortion(_) => effect!("lens", "Fisheye", "Distortion"),
        VisualModKind::ChromaticAberration => effect!("chromatic_aberration", "Prism", "Blur"),
        VisualModKind::Glitch(_) => effect!("glitch", "Glitch", "Distortion", "Bad TV"),
        VisualModKind::FilmGrain(_) => effect!("film_grain", "Film Grain", "Stylize"),
        VisualModKind::Dithering => effect!("dithering", "Dither", "Stylize"),
        VisualModKind::DropShadow => effect!("drop_shadow", "Drop Shadow", "Stylize"),
    }
}

fn audio_mod_meta(kind: &AudioModKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        AudioModKind::Filter {
            mode: FilterMode::LowPass,
            ..
        } => ("lowpass", "Lowpass", "FFAudioFilterLowpass"),
        AudioModKind::Filter {
            mode: FilterMode::HighPass,
            ..
        } => ("highpass", "Highpass", "FFAudioFilterHighpass"),
        AudioModKind::Pitch(_) => ("pitch", "Pitch", "FFAudioFilterPitch"),
        AudioModKind::Equalizer { .. } => ("eq", "Channel EQ", "FFAudioFilterEQ"),
        AudioModKind::Compressor { .. } => ("compressor", "Compressor", "FFAudioFilterCompressor"),
        AudioModKind::Limiter { .. } => ("limiter", "Limiter", "FFAudioFilterLimiter"),
        AudioModKind::NoiseGate { .. } => ("noise_gate", "Noise Gate", "FFAudioFilterNoiseGate"),
        AudioModKind::Echo { .. } => ("echo", "Echo", "FFAudioFilterEcho"),
        AudioModKind::Chorus => ("chorus", "Chorus", "FFAudioFilterChorus"),
        AudioModKind::Tremolo { .. } => ("tremolo", "Tremolo", "FFAudioFilterTremolo"),
        AudioModKind::Reverb => ("reverb", "Space Designer", "FFAudioFilterReverb"),
        AudioModKind::Distortion => ("distortion", "Distortion", "FFAudioFilterDistortion"),
        AudioModKind::LoudnessNormalize(_) => ("loudness", "Loudness", "FFAudioFilterLoudness"),
    }
}

// Final Cut's two interchange formats use different names for the same controls.
fn visual_params(
    kind: &VisualModKind,
    mut param: impl FnMut(&str, &str, &AnimExport<f32>, usize) -> Result<(), String>,
) -> Result<(), String> {
    use VisualModKind::*;
    match kind {
        DirectionalBlur {
            radius,
            angle_degrees,
        } => {
            param("Amount", "radius", radius, 3)?;
            param("Angle", "angle", angle_degrees, 3)
        }
        Vignette {
            amount,
            midpoint,
            softness,
        } => {
            param("Amount", "amount", amount, 3)?;
            param("Size", "midpoint", midpoint, 3)?;
            param("Falloff", "softness", softness, 3)
        }
        ColorCorrection {
            brightness,
            contrast,
            saturation,
            hue_degrees,
            ..
        } => {
            param("Brightness", "brightness", brightness, 3)?;
            param("Contrast", "contrast", contrast, 3)?;
            param("Saturation", "saturation", saturation, 3)?;
            param("Hue", "hue", hue_degrees, 3)
        }
        Glow(v) => param("Amount", "radius", v, 3),
        Posterize(v) => param("Levels", "levels", v, 1),
        Threshold(v) => param("Threshold", "threshold", v, 3),
        LensDistortion(v) => param("Amount", "distortion", v, 3),
        FilmGrain(v) => param("Amount", "amount", v, 3),
        _ => Ok(()),
    }
}

fn audio_params(
    kind: &AudioModKind,
    mut param: impl FnMut(&str, &str, &AnimExport<f32>, usize) -> Result<(), String>,
) -> Result<(), String> {
    use AudioModKind::*;
    match kind {
        Filter { cutoff_hz, .. } => param("Cutoff Frequency", "cutoff", cutoff_hz, 1),
        Pitch(v) => param("Pitch", "pitch", v, 2),
        Equalizer {
            low_db,
            mid_db,
            high_db,
        } => {
            param("Low", "low", low_db, 2)?;
            param("Mid", "mid", mid_db, 2)?;
            param("High", "high", high_db, 2)
        }
        Compressor {
            threshold_db,
            ratio,
            ..
        } => {
            param("Threshold", "threshold", threshold_db, 2)?;
            param("Ratio", "ratio", ratio, 2)
        }
        Limiter { ceiling_db, .. } => param("Output Level", "ceiling", ceiling_db, 2),
        NoiseGate { threshold_db, .. } => param("Threshold", "threshold", threshold_db, 2),
        Echo { delay_ms, feedback } => {
            param("Delay", "delay", delay_ms, 1)?;
            param("Feedback", "feedback", feedback, 3)
        }
        Tremolo { rate_hz, depth } => {
            param("Rate", "rate", rate_hz, 2)?;
            param("Depth", "depth", depth, 3)
        }
        LoudnessNormalize(v) => param("Target Loudness", "target", v, 1),
        Chorus | Reverb | Distortion => Ok(()),
    }
}

pub(super) fn fcpxml(timeline: &Timeline) -> Result<String, String> {
    let (fps_num, fps_den) = math::frame_rate_ratio(timeline.fps)?;
    FcpxmlWriter {
        timeline,
        fps_num,
        fps_den,
        style_id: 0,
        xml: Xml::document(Some("fcpxml")),
    }
    .write()
}

struct FcpxmlWriter<'a> {
    timeline: &'a Timeline,
    fps_num: i128,
    fps_den: i128,
    style_id: usize,
    xml: Xml,
}

impl FcpxmlWriter<'_> {
    fn seconds(&self, frames: i64) -> Result<String, String> {
        math::fcpxml_seconds(frames, self.fps_num, self.fps_den)
    }

    fn write(mut self) -> Result<String, String> {
        let timeline = self.timeline;
        let size = timeline.canvas_size;
        self.xml.start("fcpxml", &[("version", "1.11")]);
        self.xml.start("resources", &[]);
        self.xml.empty(
            "format",
            &[
                ("id", "sequenceFormat"),
                (
                    "frameDuration",
                    &format!("{}/{}s", self.fps_den, self.fps_num),
                ),
                ("width", &size.width.to_string()),
                ("height", &size.height.to_string()),
            ],
        );
        for (id, source) in timeline.sources.iter().enumerate() {
            self.xml.start(
                "asset",
                &[
                    ("id", &format!("r{id}")),
                    ("name", &source.name),
                    ("start", "0s"),
                    ("duration", &self.seconds(source.duration)?),
                    ("hasVideo", if source.video { "1" } else { "0" }),
                    ("hasAudio", if source.audio { "1" } else { "0" }),
                ],
            );
            self.xml.empty(
                "media-rep",
                &[("kind", "original-media"), ("src", source.url.as_str())],
            );
            self.xml.end();
        }
        self.emit_effects();
        for (idx, seq) in timeline.folded.iter().enumerate() {
            self.xml
                .start("media", &[("id", &format!("m{idx}")), ("name", &seq.name)]);
            self.emit_sequence(seq, &[])?;
            self.xml.end();
        }
        self.xml.end();
        self.xml.start("project", &[("name", &timeline.main.name)]);
        self.emit_sequence(&timeline.main, &timeline.captions)?;
        self.xml.end();
        self.xml.end();
        self.xml.finish()
    }

    fn emit_effects(&mut self) {
        let mut effects = BTreeMap::new();
        for track in self.timeline.sequences().flat_map(|s| &s.tracks) {
            if has_spine_transition(track) {
                if track.video {
                    effects.insert(("", "dissolve"), ("Cross Dissolve", ".../Transitions.localized/Dissolves.localized/Cross Dissolve.localized/Cross Dissolve.motn"));
                } else {
                    effects.insert(
                        ("", "audio_dissolve"),
                        ("Cross Fade (+3dB)", "FFAudioTransition"),
                    );
                }
            }
            for clip in &track.clips {
                let effect = match clip.kind {
                    ClipKind::Text(_) => Some((
                        "title",
                        "Basic Title",
                        ".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti",
                    )),
                    ClipKind::SolidColor(_) => Some((
                        "solid",
                        "Custom",
                        ".../Generators.localized/Solids.localized/Custom.localized/Custom.motn",
                    )),
                    ClipKind::TestPattern => Some((
                        "bars",
                        "SMPTE Color Bars",
                        ".../Generators.localized/Elements.localized/Color Bars.localized/Color Bars.motn",
                    )),
                    ClipKind::WhiteNoise => Some((
                        "noise",
                        "White Noise",
                        ".../Generators.localized/Textures.localized/Noise.localized/Noise.motn",
                    )),
                    _ => None,
                };
                if let Some((slug, name, uid)) = effect {
                    effects.insert(("", slug), (name, uid));
                }
                for m in &clip.visual_modifiers {
                    let (slug, name, uid) = visual_mod_meta(&m.kind);
                    effects.insert(("vf_", slug), (name, uid));
                }
                for m in &clip.audio_modifiers {
                    let (slug, name, uid) = audio_mod_meta(m);
                    effects.insert(("af_", slug), (name, uid));
                }
            }
        }
        for ((prefix, slug), (name, uid)) in effects {
            self.xml.empty(
                "effect",
                &[
                    ("id", &format!("e_{prefix}{slug}")),
                    ("name", name),
                    ("uid", uid),
                ],
            );
        }
    }

    fn emit_sequence(
        &mut self,
        sequence: &Sequence,
        captions: &[super::CaptionTrackExport],
    ) -> Result<(), String> {
        let duration = self.seconds(sequence.duration)?;
        self.xml.start(
            "sequence",
            &[
                ("format", "sequenceFormat"),
                ("duration", &duration),
                ("tcStart", "0s"),
            ],
        );
        self.xml.start("spine", &[]);
        self.xml.start(
            "gap",
            &[("start", "0s"), ("offset", "0s"), ("duration", &duration)],
        );
        self.emit_markers(&sequence.comments)?;
        let tracks = &sequence.tracks;
        let mut video = 0_usize;
        let mut audio = tracks.iter().filter(|t| !t.video).count();
        for track in tracks {
            let lane = if track.video {
                video += 1;
                video.to_string()
            } else {
                let lane = format!("-{audio}");
                audio -= 1;
                lane
            };
            if has_spine_transition(track) {
                let first_start = track.clips.first().map_or(0, |c| c.cut.start);
                let spine_off = self.seconds(first_start)?;
                self.xml
                    .start("spine", &[("lane", &lane), ("offset", &spine_off)]);
                let mut cursor = first_start;
                for (ci, clip) in track.clips.iter().enumerate() {
                    if clip.cut.start > cursor {
                        let gap_off = self.seconds(cursor - first_start)?;
                        let gap_dur = self.seconds(clip.cut.start - cursor)?;
                        self.xml
                            .empty("gap", &[("offset", &gap_off), ("duration", &gap_dur)]);
                    }
                    if track.video
                        && track.incoming_transition(ci).is_none()
                        && let Some(intro) = clip.intro_fade
                    {
                        self.emit_transition(
                            clip.cut.start - first_start,
                            intro,
                            "Cross Dissolve",
                            true,
                        )?;
                    }
                    self.emit_clip(track, clip, None, clip.cut.start - first_start)?;
                    if let Some(tr) = &clip.cut_transition {
                        let half = tr.duration / 2;
                        let tr_offset = (clip.cut.end - first_start - half).max(0);
                        self.emit_transition(tr_offset, tr.duration, tr.name, track.video)?;
                    } else if track.video
                        && let Some(outro) = clip.outro_fade
                    {
                        let tr_offset = (clip.cut.end - first_start - outro).max(0);
                        self.emit_transition(tr_offset, outro, "Cross Dissolve", true)?;
                    }
                    cursor = clip.cut.end;
                }
                self.xml.end();
            } else {
                for clip in &track.clips {
                    self.emit_clip(track, clip, Some(&lane), clip.cut.start)?;
                }
            }
        }
        for (idx, track) in captions.iter().enumerate() {
            let lang = track.language.as_deref().unwrap_or("en").replace('_', "-");
            let role = format!("iTT?captionFormat=ITT.{lang}");
            let lane = (video + 1 + idx).to_string();
            for cue in &track.cues {
                self.xml.start(
                    "caption",
                    &[
                        ("lane", &lane),
                        ("offset", &self.seconds(cue.start)?),
                        ("duration", &self.seconds(cue.end - cue.start)?),
                        ("role", &role),
                    ],
                );
                self.xml.element("text", &cue.text);
                self.xml.end();
            }
        }
        self.xml.end();
        self.xml.end();
        self.xml.end();
        Ok(())
    }

    fn emit_transition(
        &mut self,
        offset_frames: i64,
        duration_frames: i64,
        name: &str,
        video: bool,
    ) -> Result<(), String> {
        let off = self.seconds(offset_frames)?;
        let dur = self.seconds(duration_frames)?;
        let (tag, id) = if video {
            ("filter-video", "e_dissolve")
        } else {
            ("filter-audio", "e_audio_dissolve")
        };
        self.xml.start(
            "transition",
            &[("name", name), ("offset", &off), ("duration", &dur)],
        );
        self.xml.empty(tag, &[("ref", id), ("name", name)]);
        self.xml.end();
        Ok(())
    }

    fn emit_clip(
        &mut self,
        track: &Track,
        clip: &Clip,
        lane: Option<&str>,
        offset_frames: i64,
    ) -> Result<(), String> {
        let cut = &clip.cut;
        let id;
        let (tag, reference, name) = match &clip.kind {
            ClipKind::Media { source, .. } => {
                id = format!("r{source}");
                (
                    "asset-clip",
                    id.as_str(),
                    self.timeline.sources[*source].name.as_str(),
                )
            }
            ClipKind::FoldedSequence(idx) => {
                id = format!("m{idx}");
                (
                    "ref-clip",
                    id.as_str(),
                    self.timeline.folded[*idx].name.as_ref(),
                )
            }
            ClipKind::SolidColor(_) => ("video", "e_solid", "Solid Color"),
            ClipKind::TestPattern => ("video", "e_bars", "SMPTE Color Bars"),
            ClipKind::WhiteNoise => ("video", "e_noise", "White Noise"),
            ClipKind::Text(_) => ("title", "e_title", "Title"),
        };
        let off = self.seconds(offset_frames)?;
        let dur = self.seconds(cut.end - cut.start)?;
        let enabled = if track.enabled && clip.enabled {
            "1"
        } else {
            "0"
        };
        let mut attrs = Vec::with_capacity(9);
        attrs.extend([
            ("ref", reference),
            ("name", name),
            ("offset", off.as_str()),
            ("duration", dur.as_str()),
            ("enabled", enabled),
        ]);
        if let Some(lane) = lane {
            attrs.push(("lane", lane));
        }
        let start;
        let stream_id;
        if matches!(
            clip.kind,
            ClipKind::Media { .. } | ClipKind::FoldedSequence(_)
        ) {
            start = self.seconds(cut.source_in)?;
            attrs.push(("start", &start));
            attrs.push(("srcEnable", if track.video { "video" } else { "audio" }));
            if let ClipKind::Media { stream, .. } = clip.kind
                && stream != 0
            {
                stream_id = (u64::from(stream) + 1).to_string();
                attrs.push(("srcID", &stream_id));
            }
        }
        self.xml.start(tag, &attrs);
        match &clip.kind {
            ClipKind::Media {
                speed,
                speed_points,
                ..
            } => self.emit_time_map(cut, *speed, speed_points)?,
            ClipKind::SolidColor(color) => self.xml.empty(
                "param",
                &[("name", "Color"), ("value", &fcpxml_rgba(*color))],
            ),
            ClipKind::Text(t) => {
                self.style_id += 1;
                emit_fcpxml_title_text(t, self.style_id, &mut self.xml);
            }
            _ => {}
        }
        self.emit_clip_body(track.video, clip)?;
        self.xml.end();
        Ok(())
    }

    fn emit_time_map(
        &mut self,
        cut: &math::Cut,
        speed: Option<panko_core::Fraction>,
        speed_points: &[(i64, i64)],
    ) -> Result<(), String> {
        let endpoints;
        let points = if let Some(s) = speed {
            if s == default_playback_speed() {
                return Ok(());
            }
            let (start, end) = if s < FRACTION_ZERO {
                (cut.source_out, cut.source_in)
            } else if s == FRACTION_ZERO {
                (cut.source_in, cut.source_in)
            } else {
                (cut.source_in, cut.source_out)
            };
            endpoints = [(0, start), (cut.end - cut.start, end)];
            &endpoints[..]
        } else if speed_points.len() >= 2 {
            speed_points
        } else {
            return Ok(());
        };
        self.xml.start("timeMap", &[]);
        for &(local, source) in points {
            self.xml.empty(
                "timept",
                &[
                    ("time", &self.seconds(local)?),
                    ("value", &self.seconds(source)?),
                    ("interp", "linear"),
                ],
            );
        }
        self.xml.end();
        Ok(())
    }

    fn emit_param_anim<T: Copy>(
        &mut self,
        name: &str,
        anim: &AnimExport<T>,
        base_frame: i64,
        include_value: bool,
        fmt: impl Fn(T) -> String,
    ) -> Result<(), String> {
        let AnimExport::Keyframes(kfs) = anim else {
            return Ok(());
        };
        if include_value {
            self.xml
                .start("param", &[("name", name), ("value", &fmt(anim.first()))]);
        } else {
            self.xml.start("param", &[("name", name)]);
        }
        self.xml.start("keyframeAnimation", &[]);
        for &(frame, val, interp) in kfs {
            let at = base_frame
                .checked_add(frame)
                .ok_or("Keyframe time is too large")?;
            self.xml.empty(
                "keyframe",
                &[
                    ("time", &self.seconds(at)?),
                    ("value", &fmt(val)),
                    ("interp", math::fcpxml_interp(interp)),
                ],
            );
        }
        self.xml.end();
        self.xml.end();
        Ok(())
    }

    fn emit_param<T: Copy>(
        &mut self,
        name: &str,
        anim: &AnimExport<T>,
        base_frame: i64,
        fmt: impl Fn(T) -> String,
    ) -> Result<(), String> {
        if anim.is_animated() {
            self.emit_param_anim(name, anim, base_frame, true, fmt)
        } else {
            self.xml
                .empty("param", &[("name", name), ("value", &fmt(anim.first()))]);
            Ok(())
        }
    }

    /// FCPXML 1.11 requires adjustments before markers and then filters.
    fn emit_clip_body(&mut self, video: bool, clip: &Clip) -> Result<(), String> {
        let base = clip.cut.source_in;
        if video {
            if let Some(edges) = crop_edges(clip) {
                let fmt = |v: f32| format!("{v:.3}");
                let values = edges.map(|(name, edge)| (name, fmt(edge.first())));
                self.xml.start("adjust-crop", &[("mode", "trim")]);
                self.xml.start(
                    "trim-rect",
                    &values.each_ref().map(|(name, v)| (*name, v.as_str())),
                );
                for (name, edge) in edges {
                    self.emit_param_anim(name, edge, base, false, fmt)?;
                }
                self.xml.end();
                self.xml.end();
            }
            if let Some(tr) = &clip.transform {
                self.emit_transform(tr, base)?;
            }
            if clip.opacity.is_animated()
                || (clip.opacity.first() - 1.0).abs() > EXPORT_EPS
                || clip.blend_mode != LayerBlendMode::Normal
            {
                let fmt = |v: f32| format!("{v:.4}");
                self.xml.start(
                    "adjust-blend",
                    &[
                        ("amount", &fmt(clip.opacity.first())),
                        ("mode", math::blend_mode_fcpxml(clip.blend_mode)),
                    ],
                );
                self.emit_param_anim("amount", &clip.opacity, base, false, fmt)?;
                self.xml.end();
            }
        } else {
            if clip.gain_db.is_animated()
                || clip.gain_db.first().abs() > EXPORT_EPS
                || clip.intro_fade.is_some()
                || clip.outro_fade.is_some()
            {
                let fmt = |v: f32| format!("{v:.2}dB");
                self.xml
                    .start("adjust-volume", &[("amount", &fmt(clip.gain_db.first()))]);
                self.emit_param_anim("amount", &clip.gain_db, base, false, fmt)?;
                for (tag, kind, duration) in [
                    ("fadeIn", "easeIn", clip.intro_fade),
                    ("fadeOut", "easeOut", clip.outro_fade),
                ] {
                    if let Some(duration) = duration {
                        self.xml.empty(
                            tag,
                            &[("type", kind), ("duration", &self.seconds(duration)?)],
                        );
                    }
                }
                self.xml.end();
            }
            if let Some(pan) = &clip.pan
                && (pan.is_animated() || pan.first().abs() > EXPORT_EPS)
            {
                let fmt = |v: f32| format!("{:.2}", v * 100.0);
                self.xml
                    .start("adjust-panner", &[("amount", &fmt(pan.first()))]);
                self.emit_param_anim("amount", pan, base, false, fmt)?;
                self.xml.end();
            }
        }
        self.emit_markers(&clip.markers)?;
        for m in &clip.visual_modifiers {
            self.emit_visual_modifier(&m.kind, base)?;
        }
        for m in &clip.audio_modifiers {
            self.emit_audio_modifier(m, base)?;
        }
        Ok(())
    }

    fn emit_transform(&mut self, tr: &TransformExport, base: i64) -> Result<(), String> {
        let coordinates = |height: f32| {
            let unit = height / 100.0;
            move |v: Vec2| format!("{:.3} {:.3}", v.x / unit, -v.y / unit)
        };
        let pos_fmt = coordinates(tr.conformed_height);
        let anc_fmt = coordinates(tr.source_height);
        let scale_fmt = |s: Vec2| format!("{:.4} {:.4}", s.x, s.y);
        let rot_fmt = |r: f32| format!("{:.3}", -r);
        self.xml.start(
            "adjust-transform",
            &[
                ("position", &pos_fmt(tr.position_delta.first())),
                ("scale", &scale_fmt(tr.scale_ratio.first())),
                ("rotation", &rot_fmt(tr.rotation_delta.first())),
                ("anchor", &anc_fmt(tr.anchor_delta.first())),
            ],
        );
        self.emit_param_anim("position", &tr.position_delta, base, false, pos_fmt)?;
        self.emit_param_anim("scale", &tr.scale_ratio, base, false, scale_fmt)?;
        self.emit_param_anim("rotation", &tr.rotation_delta, base, false, rot_fmt)?;
        self.emit_param_anim("anchor", &tr.anchor_delta, base, false, anc_fmt)?;
        self.xml.end();
        Ok(())
    }

    fn emit_visual_modifier(&mut self, kind: &VisualModKind, base: i64) -> Result<(), String> {
        let (slug, name, _) = visual_mod_meta(kind);
        self.xml.start(
            "filter-video",
            &[("ref", &format!("e_vf_{slug}")), ("name", name)],
        );
        match kind {
            VisualModKind::GaussianBlur { radius, .. } => {
                self.emit_param("Amount", radius, base, |r| {
                    format!("{:.3}", (r.x + r.y) * 0.5)
                })?;
            }
            VisualModKind::Sharpen { amount, .. } => {
                self.emit_param("Amount", amount, base, |v| format!("{:.3}", v * 5.0))?;
            }
            VisualModKind::Lut(path) => {
                self.xml.empty("param", &[("name", "LUT"), ("value", path)])
            }
            _ => visual_params(kind, |name, _, anim, precision| {
                self.emit_param(name, anim, base, |v| format!("{v:.precision$}"))
            })?,
        }
        self.xml.end();
        Ok(())
    }

    fn emit_audio_modifier(&mut self, kind: &AudioModKind, base: i64) -> Result<(), String> {
        let (slug, name, _) = audio_mod_meta(kind);
        self.xml.start(
            "filter-audio",
            &[("ref", &format!("e_af_{slug}")), ("name", name)],
        );
        audio_params(kind, |name, _, anim, precision| {
            self.emit_param(name, anim, base, |v| format!("{v:.precision$}"))
        })?;
        self.xml.end();
        Ok(())
    }

    fn emit_markers(&mut self, markers: &[MarkerExport]) -> Result<(), String> {
        for m in markers {
            self.xml.empty(
                "marker",
                &[
                    ("start", &self.seconds(m.at)?),
                    ("duration", &self.seconds(m.duration.max(1))?),
                    ("value", &m.text),
                ],
            );
        }
        Ok(())
    }
}

fn has_spine_transition(track: &Track) -> bool {
    track.clips.iter().any(|c| {
        c.cut_transition.is_some()
            || (track.video && (c.intro_fade.is_some() || c.outro_fade.is_some()))
    })
}

fn emit_fcpxml_title_text(t: &TextExport, style_id: usize, xml: &mut Xml) {
    let align = match t.align {
        TextHorizontalAlign::Left => "left",
        TextHorizontalAlign::Right => "right",
        TextHorizontalAlign::Center => "center",
        TextHorizontalAlign::Fill => "justified",
    };
    let id = format!("ts{style_id}");
    xml.start("text", &[]);
    xml.start("text-style", &[("ref", &id)]);
    xml.text(&t.text);
    xml.end();
    xml.end();
    xml.start("text-style-def", &[("id", &id)]);
    let size = format!("{:.1}", t.font_size);
    let color = fcpxml_rgba(t.color);
    let mut attrs = Vec::with_capacity(6);
    attrs.extend([
        ("fontSize", size.as_str()),
        ("fontColor", color.as_str()),
        ("alignment", align),
    ]);
    if let Some(font) = t.font.as_deref() {
        attrs.push(("font", font));
    }
    if t.bold {
        attrs.push(("bold", "1"));
    }
    if t.italic {
        attrs.push(("italic", "1"));
    }
    xml.empty("text-style", &attrs);
    xml.end();
}

pub(super) fn xmeml(timeline: &Timeline) -> Result<String, String> {
    let (timebase, ntsc) = math::timebase(timeline.fps)?;
    let mut writer = XmemlWriter {
        timeline,
        timebase,
        ntsc,
        defined: vec![false; timeline.sources.len()],
        next_clip_id: 0,
        xml: Xml::document(Some("xmeml")),
    };
    writer.xml.start("xmeml", &[("version", "5")]);
    writer.emit_sequence(&timeline.main)?;
    writer.xml.end();
    writer.xml.finish()
}

fn xmeml_tag(clip: &Clip) -> (&'static str, &'static str) {
    match clip.kind {
        ClipKind::Media { .. } | ClipKind::FoldedSequence(_) => ("clipitem", "clip"),
        _ => ("generatoritem", "gen"),
    }
}

struct LinkMember {
    xml_id: String,
    kind: &'static str,
    track_index: usize,
}

struct XmemlWriter<'a> {
    timeline: &'a Timeline,
    timebase: u32,
    ntsc: bool,
    defined: Vec<bool>,
    next_clip_id: usize,
    xml: Xml,
}

impl Xml {
    fn effect(&mut self, name: &str, id: &str, category: &str, kind: &str) {
        self.start("effect", &[]);
        self.element("name", name);
        self.element("effectid", id);
        self.element("effectcategory", category);
        self.element("effecttype", kind);
    }

    fn parameter(&mut self, id: &str, value: impl std::fmt::Display) {
        self.group("parameter", |xml| {
            xml.element("parameterid", id);
            xml.element("value", value);
        });
    }

    fn color_channels(&mut self, color: Color<u8>) {
        self.element("alpha", color.a);
        self.element("red", color.r);
        self.element("green", color.g);
        self.element("blue", color.b);
    }

    fn color_parameter(&mut self, id: &str, color: Color<u8>) {
        self.group("parameter", |xml| {
            xml.element("parameterid", id);
            xml.group("value", |xml| xml.color_channels(color));
        });
    }

    fn markers(&mut self, markers: &[MarkerExport]) {
        for m in markers {
            self.group("marker", |xml| {
                xml.element("name", &m.text);
                xml.empty("comment", &[]);
                xml.element("in", m.at);
                xml.element(
                    "out",
                    if m.duration > 0 {
                        m.at.saturating_add(m.duration)
                    } else {
                        -1
                    },
                );
                let [r, g, b] = math::comment_color_rgb(m.color);
                xml.group("color", |xml| {
                    xml.color_channels(Color::from_rgba(r, g, b, 0))
                });
            });
        }
    }
}

impl XmemlWriter<'_> {
    fn rate(&mut self) {
        self.xml.group("rate", |xml| {
            xml.element("timebase", self.timebase);
            xml.element("ntsc", xml_bool(self.ntsc));
        });
    }

    fn emit_sequence(&mut self, sequence: &Sequence) -> Result<(), String> {
        let size = self.timeline.canvas_size;
        self.xml.start("sequence", &[]);
        self.xml.element("name", &sequence.name);
        self.xml.element("duration", sequence.duration);
        self.rate();
        self.xml.start("media", &[]);

        // Reserve IDs in output order before recursing into nested sequences.
        let mut id = self.next_clip_id;
        let mut groups: HashMap<u64, Vec<LinkMember>> = HashMap::new();
        let tracks = |video| sequence.tracks.iter().filter(move |t| t.video == video);
        let kinds = [(true, "video"), (false, "audio")];
        for (video, kind) in kinds {
            for (index, track) in tracks(video).enumerate() {
                for clip in &track.clips {
                    self.next_clip_id += 1;
                    if let Some(group) = clip.group_id {
                        let (_, prefix) = xmeml_tag(clip);
                        groups.entry(group).or_default().push(LinkMember {
                            xml_id: format!("{prefix}-{}", self.next_clip_id),
                            kind,
                            track_index: index + 1,
                        });
                    }
                }
            }
        }
        for (video, kind) in kinds {
            self.xml.start(kind, &[]);
            if video {
                self.xml.start("format", &[]);
                self.xml.start("samplecharacteristics", &[]);
                self.rate();
                self.xml.element("width", size.width);
                self.xml.element("height", size.height);
                self.xml.element("pixelaspectratio", "square");
                self.xml.element("fielddominance", "none");
                self.xml.end();
                self.xml.end();
            }
            let fade = if video {
                "Cross Dissolve"
            } else {
                "Cross Fade (+3dB)"
            };
            for track in tracks(video) {
                self.xml.start("track", &[]);
                self.xml.element("enabled", xml_bool(track.enabled));
                for (ci, clip) in track.clips.iter().enumerate() {
                    id += 1;
                    let incoming = track.incoming_transition(ci).is_some();
                    let cut = &clip.cut;
                    if !incoming && let Some(len) = clip.intro_fade {
                        self.transition(cut.start, cut.start + len, "start-black", fade, kind);
                    }
                    let start = if incoming { -1 } else { cut.start };
                    let end = if clip.cut_transition.is_some() {
                        -1
                    } else {
                        cut.end
                    };
                    let links = clip
                        .group_id
                        .and_then(|g| groups.get(&g))
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    self.emit_clip(clip, id, kind, (start, end), links)?;
                    if let Some(tr) = &clip.cut_transition {
                        let at = (cut.end - tr.duration / 2).max(0);
                        self.transition(at, at + tr.duration, "center", tr.name, kind);
                    } else if let Some(len) = clip.outro_fade {
                        self.transition(
                            (cut.end - len).max(cut.start),
                            cut.end,
                            "end-black",
                            fade,
                            kind,
                        );
                    }
                }
                self.xml.end();
            }
            self.xml.end();
        }
        self.xml.end();
        self.xml.markers(&sequence.comments);
        self.xml.end();
        Ok(())
    }

    fn transition(&mut self, start: i64, end: i64, alignment: &str, name: &str, kind: &str) {
        self.xml.start("transitionitem", &[]);
        self.rate();
        self.xml.element("start", start);
        self.xml.element("end", end);
        self.xml.element("alignment", alignment);
        self.xml.group("effect", |xml| {
            xml.element("name", name);
            xml.element("effectid", name);
            xml.element("effecttype", "transition");
            xml.element("mediatype", kind);
        });
        self.xml.end();
    }

    fn emit_clip(
        &mut self,
        clip: &Clip,
        id: usize,
        kind: &str,
        (start, end): (i64, i64),
        links: &[LinkMember],
    ) -> Result<(), String> {
        let cut = &clip.cut;
        let (tag, prefix) = xmeml_tag(clip);
        let timeline = self.timeline;
        let (name, duration) = match &clip.kind {
            ClipKind::Media { source, .. } => {
                let src = &timeline.sources[*source];
                (src.name.as_str(), src.duration)
            }
            ClipKind::FoldedSequence(idx) => {
                let seq = &timeline.folded[*idx];
                (seq.name.as_ref(), seq.duration)
            }
            ClipKind::SolidColor(_) => ("Solid Color", cut.source_duration),
            ClipKind::TestPattern => ("Bars and Tone", cut.source_duration),
            ClipKind::WhiteNoise => ("Noise", cut.source_duration),
            ClipKind::Text(_) => ("Text", cut.source_duration),
        };
        self.xml.start(tag, &[("id", &format!("{prefix}-{id}"))]);
        self.xml.element("name", name);
        self.xml.element("enabled", xml_bool(clip.enabled));
        self.xml.element("duration", duration);
        self.rate();
        self.xml.element("start", start);
        self.xml.element("end", end);
        self.xml.element("in", cut.source_in);
        self.xml.element("out", cut.source_out);
        match &clip.kind {
            ClipKind::Media {
                source,
                stream,
                speed,
                ..
            } => {
                let file = format!("file-{source}");
                if self.defined[*source] {
                    self.xml.empty("file", &[("id", &file)]);
                } else {
                    self.defined[*source] = true;
                    let src = &timeline.sources[*source];
                    self.xml.start("file", &[("id", &file)]);
                    self.xml.element("name", name);
                    self.xml.element("pathurl", src.url.as_str());
                    self.rate();
                    self.xml.element("duration", duration);
                    self.xml.group("media", |xml| {
                        if src.video {
                            xml.empty("video", &[]);
                        }
                        if src.audio {
                            xml.empty("audio", &[]);
                        }
                    });
                    self.xml.end();
                }
                self.xml.group("sourcetrack", |xml| {
                    xml.element("mediatype", kind);
                    xml.element("trackindex", u64::from(*stream) + 1);
                });
                if kind == "video" && clip.blend_mode != LayerBlendMode::Normal {
                    self.xml.element(
                        "compositeMode",
                        math::blend_mode_fcpxml(clip.blend_mode).to_ascii_lowercase(),
                    );
                }
                if let Some(s) = *speed
                    && s != default_playback_speed()
                {
                    self.xml.group("filter", |xml| {
                        xml.effect("Time Remap", "timeremap", "motion", "motion");
                        xml.parameter(
                            "speed",
                            format_args!("{:.3}", fraction_as_f64(s.abs()) * 100.0),
                        );
                        xml.parameter("reverse", xml_bool(s < FRACTION_ZERO));
                        xml.end();
                    });
                }
            }
            ClipKind::FoldedSequence(idx) => self.emit_sequence(&timeline.folded[*idx])?,
            ClipKind::SolidColor(color) => {
                self.xml.effect("Color", "matte", "Matte", "generator");
                self.xml.color_parameter("fillcolor", *color);
                self.xml.end();
            }
            ClipKind::TestPattern | ClipKind::WhiteNoise => {
                let (id, category) = if matches!(clip.kind, ClipKind::TestPattern) {
                    ("bars", "Bars")
                } else {
                    ("noise", "Render")
                };
                self.xml.effect(name, id, category, "generator");
                self.xml.end();
            }
            ClipKind::Text(t) => {
                self.xml.effect("Text", "Text", "Text", "generator");
                self.xml.parameter("str", &t.text);
                self.xml
                    .parameter("fontsize", format_args!("{:.1}", t.font_size));
                self.xml.color_parameter("fontcolor", t.color);
                if let Some(font) = &t.font {
                    self.xml.parameter("fontname", font);
                }
                self.xml.end();
            }
        }
        self.emit_clip_filters(clip, kind == "video")?;
        if links.len() > 1 {
            for link in links {
                self.xml.group("link", |xml| {
                    xml.element("linkclipref", &link.xml_id);
                    xml.element("mediatype", link.kind);
                    xml.element("trackindex", link.track_index);
                });
            }
        }
        self.xml.markers(&clip.markers);
        self.xml.end();
        Ok(())
    }

    fn emit_param<T: Copy>(
        &mut self,
        id: &str,
        anim: &AnimExport<T>,
        base: i64,
        value: impl Fn(&mut Xml, T),
    ) -> Result<(), String> {
        self.xml.start("parameter", &[]);
        self.xml.element("parameterid", id);
        self.xml.group("value", |xml| value(xml, anim.first()));
        if let AnimExport::Keyframes(keys) = anim {
            for &(frame, v, _) in keys {
                let at = base
                    .checked_add(frame)
                    .ok_or("Keyframe time is too large")?;
                self.xml.group("keyframe", |xml| {
                    xml.element("when", at);
                    xml.group("value", |xml| value(xml, v));
                });
            }
        }
        self.xml.end();
        Ok(())
    }

    fn filter(
        &mut self,
        name: &str,
        id: &str,
        category: &str,
        kind: &str,
        content: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.xml.start("filter", &[]);
        self.xml.effect(name, id, category, kind);
        content(self)?;
        self.xml.end();
        self.xml.end();
        Ok(())
    }

    fn emit_clip_filters(&mut self, clip: &Clip, video: bool) -> Result<(), String> {
        let base = clip.cut.source_in;
        if !video {
            if clip.gain_db.is_animated() || clip.gain_db.first().abs() > EXPORT_EPS {
                self.filter(
                    "Audio Levels",
                    "audiolevels",
                    "audiolevels",
                    "audiolevels",
                    |w| {
                        w.emit_param("level", &clip.gain_db, base, |xml, db| {
                            xml.text(format_args!("{:.5}", math::db_to_linear(db)))
                        })
                    },
                )?;
            }
            if let Some(pan) = &clip.pan
                && (pan.is_animated() || pan.first().abs() > EXPORT_EPS)
            {
                self.filter("Audio Pan", "audiopan", "audiopan", "audiopan", |w| {
                    w.emit_param("pan", pan, base, |xml, v| xml.text(format_args!("{v:.4}")))
                })?;
            }
            for kind in &clip.audio_modifiers {
                let (id, name, _) = audio_mod_meta(kind);
                self.filter(name, id, "audio", "filter", |w| {
                    audio_params(kind, |_, id, anim, precision| {
                        w.emit_param(id, anim, base, |xml, v| {
                            xml.text(format_args!("{v:.precision$}"))
                        })
                    })
                })?;
            }
            return Ok(());
        }
        let decimal = |xml: &mut Xml, v: f32| xml.text(format_args!("{v:.3}"));
        if let Some(tr) = &clip.transform {
            let point = |width: f32, height: f32| {
                move |xml: &mut Xml, v: Vec2| {
                    xml.element("horiz", format_args!("{:.5}", v.x / width.max(1.0)));
                    xml.element("vert", format_args!("{:.5}", v.y / height.max(1.0)));
                }
            };
            self.filter("Basic Motion", "basic", "motion", "motion", |w| {
                let size = w.timeline.canvas_size;
                w.emit_param("scale", &tr.scale_ratio, base, |xml, v| {
                    decimal(xml, (v.x + v.y) * 50.0)
                })?;
                w.emit_param("rotation", &tr.rotation_delta, base, decimal)?;
                w.emit_param(
                    "center",
                    &tr.position_delta,
                    base,
                    point(size.width as f32, size.height as f32),
                )?;
                if tr.anchor_delta.is_animated() || tr.anchor_delta.first().length() >= EXPORT_EPS {
                    w.emit_param(
                        "anchorpoint",
                        &tr.anchor_delta,
                        base,
                        point(tr.source_width, tr.source_height),
                    )?;
                }
                Ok(())
            })?;
        }
        if clip.opacity.is_animated() || (clip.opacity.first() - 1.0).abs() > EXPORT_EPS {
            self.filter("Opacity", "opacity", "motion", "motion", |w| {
                w.emit_param("opacity", &clip.opacity, base, |xml, v| {
                    decimal(xml, v * 100.0)
                })
            })?;
        }
        if let Some(edges) = crop_edges(clip) {
            self.filter("Crop", "crop", "motion", "motion", |w| {
                for (id, edge) in edges {
                    w.emit_param(id, edge, base, decimal)?;
                }
                Ok(())
            })?;
        }
        for m in &clip.visual_modifiers {
            let (id, name, _) = visual_mod_meta(&m.kind);
            self.filter(name, id, "video", "filter", |w| match &m.kind {
                VisualModKind::GaussianBlur { radius, .. } => {
                    w.emit_param("radius", radius, base, |xml, r| {
                        decimal(xml, (r.x + r.y) * 0.5)
                    })
                }
                VisualModKind::Sharpen { amount, .. } => {
                    w.emit_param("amount", amount, base, |xml, v| decimal(xml, v * 100.0))
                }
                VisualModKind::Lut(path) => {
                    w.xml.parameter("lut", path);
                    Ok(())
                }
                kind => visual_params(kind, |_, id, anim, precision| {
                    w.emit_param(id, anim, base, |xml, v| {
                        xml.text(format_args!("{v:.precision$}"))
                    })
                }),
            })?;
        }
        Ok(())
    }
}
