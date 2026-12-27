use super::{
    AudioModKind, Clip, ClipKind, MarkerExport, TextExport, Timeline, Track, TransformExport,
    VisualModKind,
    math::{self, AnimExport, EXPORT_EPS},
};
use crate::project::{Color, LayerBlendMode, TextHorizontalAlign, default_playback_speed};
use panko::Vec2;
use panko_core::{FRACTION_ZERO, fraction_as_f64, fraction_denominator, fraction_numerator};
use shrimply_audio_modifiers::FilterMode;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

pub(super) const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

pub(super) fn escape(value: &str) -> String {
    quick_xml::escape::escape(value).into_owned()
}

fn xml_bool(value: bool) -> &'static str {
    if value { "TRUE" } else { "FALSE" }
}

fn fcpxml_rgba(c: Color<u8>) -> String {
    format!(
        "{:.4} {:.4} {:.4} {:.4}",
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        f32::from(c.a) / 255.0
    )
}

fn visual_mod_meta(kind: &VisualModKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        VisualModKind::GaussianBlur { .. } => (
            "gaussian_blur",
            "Gaussian Blur",
            ".../Effects.localized/Blur.localized/Gaussian.localized/Gaussian.moef",
        ),
        VisualModKind::DirectionalBlur { .. } => (
            "directional_blur",
            "Directional Blur",
            ".../Effects.localized/Blur.localized/Directional.localized/Directional.moef",
        ),
        VisualModKind::RadialBlur => (
            "radial_blur",
            "Radial Blur",
            ".../Effects.localized/Blur.localized/Radial.localized/Radial.moef",
        ),
        VisualModKind::ZoomBlur => (
            "zoom_blur",
            "Zoom Blur",
            ".../Effects.localized/Blur.localized/Zoom.localized/Zoom.moef",
        ),
        VisualModKind::ChromaKey { .. } => (
            "chroma_key",
            "Keyer",
            ".../Effects.localized/Keying.localized/Keyer.localized/Keyer.moef",
        ),
        VisualModKind::LumaKey { .. } => (
            "luma_key",
            "Luma Keyer",
            ".../Effects.localized/Keying.localized/Luma Keyer.localized/Luma Keyer.moef",
        ),
        VisualModKind::ColorCorrection { .. } => (
            "color_correction",
            "Color Adjustments",
            ".../Effects.localized/Color.localized/Color Adjustments.localized/Color Adjustments.moef",
        ),
        VisualModKind::ColorGrading { .. } => (
            "color_grading",
            "Color Wheels",
            ".../Effects.localized/Color.localized/Color Wheels.localized/Color Wheels.moef",
        ),
        VisualModKind::Lut(_) => (
            "lut",
            "Custom LUT",
            ".../Effects.localized/Color.localized/Custom LUT.localized/Custom LUT.moef",
        ),
        VisualModKind::Invert => (
            "invert",
            "Invert",
            ".../Effects.localized/Color.localized/Negative.localized/Negative.moef",
        ),
        VisualModKind::Mirror {
            horizontal: true,
            vertical: false,
        } => (
            "mirror_h",
            "Horizontal Flip",
            ".../Effects.localized/Distortion.localized/Flipped.localized/Flipped.moef",
        ),
        VisualModKind::Mirror {
            horizontal: false,
            vertical: true,
        } => (
            "mirror_v",
            "Vertical Flip",
            ".../Effects.localized/Distortion.localized/Flipped.localized/Flipped.moef",
        ),
        VisualModKind::Mirror { .. } => (
            "mirror",
            "Flipped",
            ".../Effects.localized/Distortion.localized/Flipped.localized/Flipped.moef",
        ),
        VisualModKind::Pixelate { .. } => (
            "pixelate",
            "Pixelate",
            ".../Effects.localized/Stylize.localized/Pixelate.localized/Pixelate.moef",
        ),
        VisualModKind::Vignette { .. } => (
            "vignette",
            "Vignette",
            ".../Effects.localized/Stylize.localized/Vignette.localized/Vignette.moef",
        ),
        VisualModKind::Sharpen { .. } => (
            "sharpen",
            "Sharpen",
            ".../Effects.localized/Blur.localized/Sharpen.localized/Sharpen.moef",
        ),
        VisualModKind::Duotone { .. } => (
            "duotone",
            "Colorize",
            ".../Effects.localized/Color.localized/Colorize.localized/Colorize.moef",
        ),
        VisualModKind::Posterize(_) => (
            "posterize",
            "Posterize",
            ".../Effects.localized/Stylize.localized/Posterize.localized/Posterize.moef",
        ),
        VisualModKind::Threshold(_) => (
            "threshold",
            "Threshold",
            ".../Effects.localized/Stylize.localized/Threshold.localized/Threshold.moef",
        ),
        VisualModKind::Glow(_) => (
            "glow",
            "Glow",
            ".../Effects.localized/Light.localized/Glow.localized/Glow.moef",
        ),
        VisualModKind::Emboss { .. } => (
            "emboss",
            "Emboss",
            ".../Effects.localized/Stylize.localized/Emboss.localized/Emboss.moef",
        ),
        VisualModKind::EdgeDetection => (
            "edge",
            "Find Edges",
            ".../Effects.localized/Stylize.localized/Find Edges.localized/Find Edges.moef",
        ),
        VisualModKind::Kaleidoscope => (
            "kaleidoscope",
            "Kaleidoscope",
            ".../Effects.localized/Tiling.localized/Kaleidoscope.localized/Kaleidoscope.moef",
        ),
        VisualModKind::LensDistortion(_) => (
            "lens",
            "Fisheye",
            ".../Effects.localized/Distortion.localized/Fisheye.localized/Fisheye.moef",
        ),
        VisualModKind::ChromaticAberration => (
            "chromatic_aberration",
            "Prism",
            ".../Effects.localized/Blur.localized/Prism.localized/Prism.moef",
        ),
        VisualModKind::Glitch(_) => (
            "glitch",
            "Glitch",
            ".../Effects.localized/Distortion.localized/Bad TV.localized/Bad TV.moef",
        ),
        VisualModKind::FilmGrain(_) => (
            "film_grain",
            "Film Grain",
            ".../Effects.localized/Stylize.localized/Film Grain.localized/Film Grain.moef",
        ),
        VisualModKind::Dithering => (
            "dithering",
            "Dither",
            ".../Effects.localized/Stylize.localized/Dither.localized/Dither.moef",
        ),
        VisualModKind::DropShadow => (
            "drop_shadow",
            "Drop Shadow",
            ".../Effects.localized/Stylize.localized/Drop Shadow.localized/Drop Shadow.moef",
        ),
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

pub(super) fn fcpxml(timeline: &Timeline<'_>) -> Result<String, String> {
    let fps_num = fraction_numerator(timeline.project.fps);
    let fps_den = fraction_denominator(timeline.project.fps);
    if fps_num <= 0 || fps_den <= 0 {
        return Err("Invalid timeline frame rate.".into());
    }
    FcpxmlWriter {
        timeline,
        fps_num: fps_num.into(),
        fps_den: fps_den.into(),
        style_id: 0,
        xml: String::new(),
    }
    .write()
}

struct FcpxmlWriter<'a> {
    timeline: &'a Timeline<'a>,
    fps_num: i128,
    fps_den: i128,
    style_id: usize,
    xml: String,
}

impl FcpxmlWriter<'_> {
    fn seconds(&self, frames: i64) -> Result<String, String> {
        math::fcpxml_seconds(frames, self.fps_num, self.fps_den)
    }

    fn write(mut self) -> Result<String, String> {
        let project = self.timeline.project;
        let size = project.canvas_size;
        writeln!(
            self.xml,
            r#"{HEADER}
<!DOCTYPE fcpxml>
<fcpxml version="1.11">
<resources>
<format id="sequenceFormat" frameDuration="{}/{}s" width="{}" height="{}"/>"#,
            self.fps_den, self.fps_num, size.width, size.height
        )
        .unwrap();

        for (id, source) in self.timeline.sources.iter().enumerate() {
            let dur = self.seconds(source.duration)?;
            writeln!(
                self.xml,
                r#"<asset id="r{id}" name="{}" start="0s" duration="{dur}" hasVideo="{}" hasAudio="{}"><media-rep kind="original-media" src="{}"/></asset>"#,
                escape(&source.name),
                u8::from(source.video),
                u8::from(source.audio),
                escape(source.url.as_str())
            )
            .unwrap();
        }

        let (mut has_text, mut has_solid, mut has_bars, mut has_noise) =
            (false, false, false, false);
        let (mut has_video_tr, mut has_audio_tr) = (false, false);
        let mut visual_effects: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
        let mut audio_effects: BTreeMap<&str, (&str, &str)> = BTreeMap::new();

        for track in self.timeline.all_tracks() {
            for clip in &track.clips {
                match clip.kind {
                    ClipKind::Text(_) => has_text = true,
                    ClipKind::SolidColor(_) => has_solid = true,
                    ClipKind::TestPattern => has_bars = true,
                    ClipKind::WhiteNoise => has_noise = true,
                    _ => {}
                }
                if clip.cut_transition.is_some()
                    || (track.video && (clip.intro_fade.is_some() || clip.outro_fade.is_some()))
                {
                    if track.video {
                        has_video_tr = true;
                    } else {
                        has_audio_tr = true;
                    }
                }
                for m in &clip.visual_modifiers {
                    let (slug, name, uid) = visual_mod_meta(&m.kind);
                    visual_effects.entry(slug).or_insert((name, uid));
                }
                for m in &clip.audio_modifiers {
                    let (slug, name, uid) = audio_mod_meta(m);
                    audio_effects.entry(slug).or_insert((name, uid));
                }
            }
        }

        for (flag, tag) in [
            (
                has_text,
                r#"<effect id="e_title" name="Basic Title" uid=".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti"/>"#,
            ),
            (
                has_solid,
                r#"<effect id="e_solid" name="Custom" uid=".../Generators.localized/Solids.localized/Custom.localized/Custom.motn"/>"#,
            ),
            (
                has_bars,
                r#"<effect id="e_bars" name="SMPTE Color Bars" uid=".../Generators.localized/Elements.localized/Color Bars.localized/Color Bars.motn"/>"#,
            ),
            (
                has_noise,
                r#"<effect id="e_noise" name="White Noise" uid=".../Generators.localized/Textures.localized/Noise.localized/Noise.motn"/>"#,
            ),
            (
                has_video_tr,
                r#"<effect id="e_dissolve" name="Cross Dissolve" uid=".../Transitions.localized/Dissolves.localized/Cross Dissolve.localized/Cross Dissolve.motn"/>"#,
            ),
            (
                has_audio_tr,
                r#"<effect id="e_audio_dissolve" name="Cross Fade (+3dB)" uid="FFAudioTransition"/>"#,
            ),
        ] {
            if flag {
                writeln!(self.xml, "{tag}").unwrap();
            }
        }
        for (slug, (name, uid)) in visual_effects {
            writeln!(
                self.xml,
                r#"<effect id="e_vf_{slug}" name="{name}" uid="{uid}"/>"#
            )
            .unwrap();
        }
        for (slug, (name, uid)) in audio_effects {
            writeln!(
                self.xml,
                r#"<effect id="e_af_{slug}" name="{name}" uid="{uid}"/>"#
            )
            .unwrap();
        }

        for (idx, seq) in self.timeline.folded.iter().enumerate() {
            let dur = self.seconds(seq.duration)?;
            writeln!(
                self.xml,
                r#"<media id="m{idx}" name="{}"><sequence format="sequenceFormat" duration="{dur}" tcStart="0s"><spine><gap start="0s" offset="0s" duration="{dur}">"#,
                escape(&seq.name)
            )
            .unwrap();
            self.emit_tracks(&seq.tracks)?;
            self.xml.push_str("</gap></spine></sequence></media>\n");
        }

        let duration = self.seconds(self.timeline.duration())?;
        writeln!(
            self.xml,
            r#"</resources>
<project name="{}"><sequence format="sequenceFormat" duration="{duration}" tcStart="0s">
<spine><gap start="0s" offset="0s" duration="{duration}">"#,
            escape(&project.name)
        )
        .unwrap();
        self.emit_markers(&self.timeline.comments)?;
        self.emit_tracks(&self.timeline.tracks)?;
        let video_count = self.timeline.tracks.iter().filter(|t| t.video).count();
        for (idx, cap_track) in self.timeline.captions.iter().enumerate() {
            let lang = escape(
                &cap_track
                    .language
                    .as_deref()
                    .unwrap_or("en")
                    .replace('_', "-"),
            );
            let lane = video_count + 1 + idx;
            for cue in &cap_track.cues {
                let off = self.seconds(cue.start)?;
                let dur = self.seconds(cue.end - cue.start)?;
                writeln!(
                    self.xml,
                    r#"<caption lane="{lane}" offset="{off}" duration="{dur}" role="iTT?captionFormat=ITT.{lang}"><text>{}</text></caption>"#,
                    escape(&cue.text)
                )
                .unwrap();
            }
        }
        self.xml
            .push_str("</gap></spine></sequence></project>\n</fcpxml>\n");
        Ok(self.xml)
    }

    fn emit_tracks(&mut self, tracks: &[Track]) -> Result<(), String> {
        let mut video = 0_usize;
        let mut audio = tracks.iter().filter(|t| !t.video).count();
        for track in tracks {
            let (lane, component) = if track.video {
                video += 1;
                (video.to_string(), "video")
            } else {
                let lane = format!("-{audio}");
                audio -= 1;
                (lane, "audio")
            };
            let has_spine_tr = track.clips.iter().any(|c| {
                c.cut_transition.is_some()
                    || (track.video && (c.intro_fade.is_some() || c.outro_fade.is_some()))
            });
            if has_spine_tr {
                let first_start = track.clips.first().map_or(0, |c| c.cut.start);
                let spine_off = self.seconds(first_start)?;
                writeln!(self.xml, r#"<spine lane="{lane}" offset="{spine_off}">"#).unwrap();
                let mut cursor = first_start;
                for (ci, clip) in track.clips.iter().enumerate() {
                    if clip.cut.start > cursor {
                        let gap_off = self.seconds(cursor - first_start)?;
                        let gap_dur = self.seconds(clip.cut.start - cursor)?;
                        writeln!(
                            self.xml,
                            r#"<gap offset="{gap_off}" duration="{gap_dur}"/>"#
                        )
                        .unwrap();
                    }
                    let prev_tr = ci
                        .checked_sub(1)
                        .and_then(|p| track.clips[p].cut_transition.as_ref())
                        .is_some();
                    if track.video
                        && !prev_tr
                        && let Some(intro) = clip.intro_fade
                    {
                        self.emit_transition(
                            clip.cut.start - first_start,
                            intro,
                            "Cross Dissolve",
                            true,
                        )?;
                    }
                    self.emit_clip(track, clip, None, component, clip.cut.start - first_start)?;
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
                self.xml.push_str("</spine>\n");
            } else {
                for clip in &track.clips {
                    self.emit_clip(track, clip, Some(&lane), component, clip.cut.start)?;
                }
            }
        }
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
        let esc = escape(name);
        let (tag, id) = if video {
            ("filter-video", "e_dissolve")
        } else {
            ("filter-audio", "e_audio_dissolve")
        };
        writeln!(
            self.xml,
            r#"<transition name="{esc}" offset="{off}" duration="{dur}"><{tag} ref="{id}" name="{esc}"/></transition>"#
        )
        .unwrap();
        Ok(())
    }

    fn emit_clip(
        &mut self,
        track: &Track,
        clip: &Clip,
        lane: Option<&str>,
        component: &str,
        offset_frames: i64,
    ) -> Result<(), String> {
        let cut = &clip.cut;
        let dur = self.seconds(cut.end - cut.start)?;
        let off = self.seconds(offset_frames)?;
        let enabled = u8::from(track.enabled && clip.enabled);
        let lane_attr = lane.map_or_else(String::new, |l| format!(r#" lane="{l}""#));

        match &clip.kind {
            ClipKind::Media {
                source,
                stream,
                speed,
                speed_points,
                ..
            } => {
                let src_attr = if *stream != 0 {
                    format!(r#" srcID="{}""#, u64::from(*stream) + 1)
                } else {
                    String::new()
                };
                let start_s = self.seconds(cut.source_in)?;
                writeln!(
                    self.xml,
                    r#"<asset-clip ref="r{source}" name="{}"{lane_attr} srcEnable="{component}"{src_attr} offset="{off}" start="{start_s}" duration="{dur}" enabled="{enabled}">"#,
                    escape(&self.timeline.sources[*source].name),
                )
                .unwrap();
                self.emit_time_map(cut, *speed, speed_points)?;
                self.emit_clip_body(track.video, clip)?;
                self.xml.push_str("</asset-clip>\n");
            }
            ClipKind::SolidColor(color) => {
                writeln!(
                    self.xml,
                    r#"<video ref="e_solid" name="Solid Color"{lane_attr} offset="{off}" duration="{dur}" enabled="{enabled}">"#
                )
                .unwrap();
                writeln!(
                    self.xml,
                    r#"<param name="Color" value="{}"/>"#,
                    fcpxml_rgba(*color)
                )
                .unwrap();
                self.emit_clip_body(true, clip)?;
                self.xml.push_str("</video>\n");
            }
            ClipKind::TestPattern | ClipKind::WhiteNoise => {
                let (eref, name) = if matches!(clip.kind, ClipKind::TestPattern) {
                    ("e_bars", "SMPTE Color Bars")
                } else {
                    ("e_noise", "White Noise")
                };
                writeln!(
                    self.xml,
                    r#"<video ref="{eref}" name="{name}"{lane_attr} offset="{off}" duration="{dur}" enabled="{enabled}">"#
                )
                .unwrap();
                self.emit_clip_body(true, clip)?;
                self.xml.push_str("</video>\n");
            }
            ClipKind::Text(t) => {
                self.style_id += 1;
                let sid = self.style_id;
                writeln!(
                    self.xml,
                    r#"<title ref="e_title" name="Title"{lane_attr} offset="{off}" duration="{dur}" enabled="{enabled}">"#
                )
                .unwrap();
                emit_fcpxml_title_text(t, sid, &mut self.xml);
                self.emit_clip_body(true, clip)?;
                self.xml.push_str("</title>\n");
            }
            ClipKind::FoldedSequence(idx) => {
                let start_s = self.seconds(cut.source_in)?;
                writeln!(
                    self.xml,
                    r#"<ref-clip ref="m{idx}" name="{}"{lane_attr} srcEnable="{component}" offset="{off}" start="{start_s}" duration="{dur}" enabled="{enabled}">"#,
                    escape(&self.timeline.folded[*idx].name),
                )
                .unwrap();
                self.emit_clip_body(track.video, clip)?;
                self.xml.push_str("</ref-clip>\n");
            }
        }
        Ok(())
    }

    fn emit_time_map(
        &mut self,
        cut: &math::Cut,
        speed: Option<panko_core::Fraction>,
        speed_points: &[(i64, i64)],
    ) -> Result<(), String> {
        let dur = cut.end - cut.start;
        if let Some(s) = speed {
            if s == default_playback_speed() {
                return Ok(());
            }
            let (start_src, end_src) = if s < FRACTION_ZERO {
                (cut.source_out, cut.source_in)
            } else if s == FRACTION_ZERO {
                (cut.source_in, cut.source_in)
            } else {
                (cut.source_in, cut.source_out)
            };
            let v0 = self.seconds(start_src)?;
            let t1 = self.seconds(dur)?;
            let v1 = self.seconds(end_src)?;
            writeln!(
                self.xml,
                r#"<timeMap><timept time="0s" value="{v0}" interp="linear"/><timept time="{t1}" value="{v1}" interp="linear"/></timeMap>"#
            )
            .unwrap();
        } else if speed_points.len() >= 2 {
            self.xml.push_str("<timeMap>");
            for &(local_f, src_f) in speed_points {
                let t = self.seconds(local_f)?;
                let v = self.seconds(src_f)?;
                write!(
                    self.xml,
                    r#"<timept time="{t}" value="{v}" interp="linear"/>"#
                )
                .unwrap();
            }
            self.xml.push_str("</timeMap>\n");
        }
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
        if kfs.len() <= 1 {
            return Ok(());
        }
        write!(self.xml, r#"<param name="{name}""#).unwrap();
        if include_value {
            write!(self.xml, r#" value="{}""#, fmt(anim.first())).unwrap();
        }
        self.xml.push_str("><keyframeAnimation>");
        for &(frame, val, interp) in kfs {
            let t = self.seconds(base_frame + frame)?;
            write!(
                self.xml,
                r#"<keyframe time="{t}" value="{}" interp="{}"/>"#,
                fmt(val),
                math::fcpxml_interp(interp)
            )
            .unwrap();
        }
        self.xml.push_str("</keyframeAnimation></param>");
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
            write!(
                self.xml,
                r#"<param name="{name}" value="{}"/>"#,
                fmt(anim.first())
            )
            .unwrap();
            Ok(())
        }
    }

    /// Emits adjustments, markers, and filters in FCPXML 1.11 DTD order:
    /// crop -> transform -> blend / volume -> panner -> markers -> filters.
    fn emit_clip_body(&mut self, video: bool, clip: &Clip) -> Result<(), String> {
        let base = clip.cut.source_in;
        if video {
            if let Some([top, right, bottom, left]) = &clip.crop {
                let any_anim = top.is_animated()
                    || right.is_animated()
                    || bottom.is_animated()
                    || left.is_animated();
                write!(
                    self.xml,
                    r#"<adjust-crop mode="trim"><trim-rect left="{:.3}" right="{:.3}" top="{:.3}" bottom="{:.3}""#,
                    left.first(),
                    right.first(),
                    top.first(),
                    bottom.first()
                )
                .unwrap();
                if any_anim {
                    self.xml.push('>');
                    self.emit_param_anim("left", left, base, false, |v| format!("{v:.3}"))?;
                    self.emit_param_anim("right", right, base, false, |v| format!("{v:.3}"))?;
                    self.emit_param_anim("top", top, base, false, |v| format!("{v:.3}"))?;
                    self.emit_param_anim("bottom", bottom, base, false, |v| format!("{v:.3}"))?;
                    self.xml.push_str("</trim-rect></adjust-crop>\n");
                } else {
                    self.xml.push_str("/></adjust-crop>\n");
                }
            }
            if let Some(tr) = &clip.transform {
                self.emit_transform(tr, base)?;
            }
            if clip.opacity.is_animated()
                || (clip.opacity.first() - 1.0).abs() > EXPORT_EPS
                || clip.blend_mode != LayerBlendMode::Normal
            {
                write!(
                    self.xml,
                    r#"<adjust-blend amount="{:.4}" mode="{}""#,
                    clip.opacity.first(),
                    math::blend_mode_fcpxml(clip.blend_mode)
                )
                .unwrap();
                if clip.opacity.is_animated() {
                    self.xml.push('>');
                    self.emit_param_anim("amount", &clip.opacity, base, false, |v| {
                        format!("{v:.4}")
                    })?;
                    self.xml.push_str("</adjust-blend>\n");
                } else {
                    self.xml.push_str("/>\n");
                }
            }
            self.emit_markers(&clip.markers)?;
            for m in &clip.visual_modifiers {
                self.emit_visual_modifier(&m.kind, base)?;
            }
        } else {
            if clip.effective_gain_db.is_animated()
                || clip.effective_gain_db.first().abs() > EXPORT_EPS
                || clip.intro_fade.is_some()
                || clip.outro_fade.is_some()
            {
                write!(
                    self.xml,
                    r#"<adjust-volume amount="{:.2}dB">"#,
                    clip.effective_gain_db.first()
                )
                .unwrap();
                self.emit_param_anim("amount", &clip.effective_gain_db, base, false, |v| {
                    format!("{v:.2}dB")
                })?;
                if let Some(fade_in) = clip.intro_fade {
                    let dur = self.seconds(fade_in)?;
                    write!(self.xml, r#"<fadeIn type="easeIn" duration="{dur}"/>"#).unwrap();
                }
                if let Some(fade_out) = clip.outro_fade {
                    let dur = self.seconds(fade_out)?;
                    write!(self.xml, r#"<fadeOut type="easeOut" duration="{dur}"/>"#).unwrap();
                }
                self.xml.push_str("</adjust-volume>\n");
            }
            if let Some(pan) = &clip.pan
                && (pan.is_animated() || pan.first().abs() > EXPORT_EPS)
            {
                write!(
                    self.xml,
                    r#"<adjust-panner amount="{:.2}""#,
                    pan.first() * 100.0
                )
                .unwrap();
                if pan.is_animated() {
                    self.xml.push('>');
                    self.emit_param_anim("amount", pan, base, false, |v| {
                        format!("{:.2}", v * 100.0)
                    })?;
                    self.xml.push_str("</adjust-panner>\n");
                } else {
                    self.xml.push_str("/>\n");
                }
            }
            self.emit_markers(&clip.markers)?;
            for m in &clip.audio_modifiers {
                self.emit_audio_modifier(m, base)?;
            }
        }
        Ok(())
    }

    fn emit_transform(&mut self, tr: &TransformExport, base: i64) -> Result<(), String> {
        let pos_fmt = |p: Vec2| {
            format!(
                "{:.3} {:.3}",
                p.x / (tr.conformed_height / 100.0),
                -p.y / (tr.conformed_height / 100.0)
            )
        };
        let anc_fmt = |a: Vec2| {
            format!(
                "{:.3} {:.3}",
                a.x / (tr.source_height / 100.0),
                -a.y / (tr.source_height / 100.0)
            )
        };
        let scale_fmt = |s: Vec2| format!("{:.4} {:.4}", s.x, s.y);
        let rot_fmt = |r: f32| format!("{:.3}", -r);
        let animated = tr.position_delta.is_animated()
            || tr.scale_ratio.is_animated()
            || tr.rotation_delta.is_animated()
            || tr.anchor_delta.is_animated();
        write!(
            self.xml,
            r#"<adjust-transform position="{}" scale="{}" rotation="{}" anchor="{}""#,
            pos_fmt(tr.position_delta.first()),
            scale_fmt(tr.scale_ratio.first()),
            rot_fmt(tr.rotation_delta.first()),
            anc_fmt(tr.anchor_delta.first())
        )
        .unwrap();
        if animated {
            self.xml.push('>');
            self.emit_param_anim("position", &tr.position_delta, base, false, pos_fmt)?;
            self.emit_param_anim("scale", &tr.scale_ratio, base, false, scale_fmt)?;
            self.emit_param_anim("rotation", &tr.rotation_delta, base, false, rot_fmt)?;
            self.emit_param_anim("anchor", &tr.anchor_delta, base, false, anc_fmt)?;
            self.xml.push_str("</adjust-transform>\n");
        } else {
            self.xml.push_str("/>\n");
        }
        Ok(())
    }

    fn emit_visual_modifier(&mut self, kind: &VisualModKind, base: i64) -> Result<(), String> {
        let (slug, name, _) = visual_mod_meta(kind);
        write!(
            self.xml,
            r#"<filter-video ref="e_vf_{slug}" name="{name}">"#
        )
        .unwrap();
        match kind {
            VisualModKind::GaussianBlur { radius, .. } => {
                self.emit_param("Amount", radius, base, |r| {
                    format!("{:.3}", (r.x + r.y) * 0.5)
                })?;
            }
            VisualModKind::DirectionalBlur {
                radius,
                angle_degrees,
            } => {
                self.emit_param("Amount", radius, base, |v| format!("{v:.3}"))?;
                self.emit_param("Angle", angle_degrees, base, |v| format!("{v:.3}"))?;
            }
            VisualModKind::Sharpen { amount, .. } => {
                self.emit_param("Amount", amount, base, |v| format!("{:.3}", v * 5.0))?;
            }
            VisualModKind::Vignette {
                amount,
                midpoint,
                softness,
            } => {
                self.emit_param("Amount", amount, base, |v| format!("{v:.3}"))?;
                self.emit_param("Size", midpoint, base, |v| format!("{v:.3}"))?;
                self.emit_param("Falloff", softness, base, |v| format!("{v:.3}"))?;
            }
            VisualModKind::ColorCorrection {
                brightness,
                contrast,
                saturation,
                hue_degrees,
                ..
            } => {
                self.emit_param("Brightness", brightness, base, |v| format!("{v:.3}"))?;
                self.emit_param("Contrast", contrast, base, |v| format!("{v:.3}"))?;
                self.emit_param("Saturation", saturation, base, |v| format!("{v:.3}"))?;
                self.emit_param("Hue", hue_degrees, base, |v| format!("{v:.3}"))?;
            }
            VisualModKind::Lut(path) => {
                write!(self.xml, r#"<param name="LUT" value="{}"/>"#, escape(path)).unwrap();
            }
            VisualModKind::Glow(radius) => {
                self.emit_param("Amount", radius, base, |v| format!("{v:.3}"))?;
            }
            VisualModKind::Posterize(levels) => {
                self.emit_param("Levels", levels, base, |v| format!("{v:.1}"))?;
            }
            VisualModKind::Threshold(threshold) => {
                self.emit_param("Threshold", threshold, base, |v| format!("{v:.3}"))?;
            }
            VisualModKind::LensDistortion(dist) => {
                self.emit_param("Amount", dist, base, |v| format!("{v:.3}"))?;
            }
            VisualModKind::FilmGrain(amount) => {
                self.emit_param("Amount", amount, base, |v| format!("{v:.3}"))?;
            }
            _ => {}
        }
        self.xml.push_str("</filter-video>\n");
        Ok(())
    }

    fn emit_audio_modifier(&mut self, kind: &AudioModKind, base: i64) -> Result<(), String> {
        let (slug, name, _) = audio_mod_meta(kind);
        write!(
            self.xml,
            r#"<filter-audio ref="e_af_{slug}" name="{name}">"#
        )
        .unwrap();
        match kind {
            AudioModKind::Filter { cutoff_hz, .. } => {
                self.emit_param("Cutoff Frequency", cutoff_hz, base, |v| format!("{v:.1}"))?;
            }
            AudioModKind::Pitch(semitones) => {
                self.emit_param("Pitch", semitones, base, |v| format!("{v:.2}"))?;
            }
            AudioModKind::Equalizer {
                low_db,
                mid_db,
                high_db,
            } => {
                self.emit_param("Low", low_db, base, |v| format!("{v:.2}"))?;
                self.emit_param("Mid", mid_db, base, |v| format!("{v:.2}"))?;
                self.emit_param("High", high_db, base, |v| format!("{v:.2}"))?;
            }
            AudioModKind::Compressor {
                threshold_db,
                ratio,
                ..
            } => {
                self.emit_param("Threshold", threshold_db, base, |v| format!("{v:.2}"))?;
                self.emit_param("Ratio", ratio, base, |v| format!("{v:.2}"))?;
            }
            AudioModKind::Limiter { ceiling_db, .. } => {
                self.emit_param("Output Level", ceiling_db, base, |v| format!("{v:.2}"))?;
            }
            AudioModKind::NoiseGate { threshold_db, .. } => {
                self.emit_param("Threshold", threshold_db, base, |v| format!("{v:.2}"))?;
            }
            AudioModKind::Echo { delay_ms, feedback } => {
                self.emit_param("Delay", delay_ms, base, |v| format!("{v:.1}"))?;
                self.emit_param("Feedback", feedback, base, |v| format!("{v:.3}"))?;
            }
            AudioModKind::Tremolo { rate_hz, depth } => {
                self.emit_param("Rate", rate_hz, base, |v| format!("{v:.2}"))?;
                self.emit_param("Depth", depth, base, |v| format!("{v:.3}"))?;
            }
            AudioModKind::LoudnessNormalize(lufs) => {
                self.emit_param("Target Loudness", lufs, base, |v| format!("{v:.1}"))?;
            }
            _ => {}
        }
        self.xml.push_str("</filter-audio>\n");
        Ok(())
    }

    fn emit_markers(&mut self, markers: &[MarkerExport]) -> Result<(), String> {
        for m in markers {
            let start = self.seconds(m.at)?;
            let dur = self.seconds(m.duration.max(1))?;
            writeln!(
                self.xml,
                r#"<marker start="{start}" duration="{dur}" value="{}"/>"#,
                escape(&m.text)
            )
            .unwrap();
        }
        Ok(())
    }
}

fn emit_fcpxml_title_text(t: &TextExport, style_id: usize, xml: &mut String) {
    let align = match t.align {
        TextHorizontalAlign::Left => "left",
        TextHorizontalAlign::Right => "right",
        TextHorizontalAlign::Center => "center",
        TextHorizontalAlign::Fill => "justified",
    };
    let font_attr = t
        .font
        .as_deref()
        .map_or_else(String::new, |f| format!(r#" font="{}""#, escape(f)));
    let bold_attr = if t.bold { r#" bold="1""# } else { "" };
    let italic_attr = if t.italic { r#" italic="1""# } else { "" };
    writeln!(
        xml,
        r#"<text><text-style ref="ts{style_id}">{}</text-style></text><text-style-def id="ts{style_id}"><text-style{font_attr} fontSize="{:.1}" fontColor="{}" alignment="{align}"{bold_attr}{italic_attr}/></text-style-def>"#,
        escape(&t.text),
        t.font_size,
        fcpxml_rgba(t.color),
    )
    .unwrap();
}

pub(super) fn xmeml(timeline: &Timeline<'_>) -> Result<String, String> {
    let (timebase, ntsc) = math::timebase(timeline.project.fps)?;
    let rate = format!(
        "<rate><timebase>{timebase}</timebase><ntsc>{}</ntsc></rate>",
        xml_bool(ntsc)
    );
    let mut writer = XmemlWriter {
        timeline,
        rate,
        defined: vec![false; timeline.sources.len()],
        next_clip_id: 0,
        xml: format!("{HEADER}\n<!DOCTYPE xmeml>\n<xmeml version=\"5\">\n"),
    };
    writer.emit_sequence(
        &timeline.project.name,
        timeline.duration(),
        &timeline.tracks,
        &timeline.comments,
    );
    writer.xml.push_str("</xmeml>\n");
    Ok(writer.xml)
}

struct LinkMember {
    xml_id: String,
    video: bool,
    track_index: usize,
}

struct XmemlWriter<'a> {
    timeline: &'a Timeline<'a>,
    rate: String,
    defined: Vec<bool>,
    next_clip_id: usize,
    xml: String,
}

impl XmemlWriter<'_> {
    fn emit_sequence(
        &mut self,
        name: &str,
        duration: i64,
        tracks: &[Track],
        comments: &[MarkerExport],
    ) {
        let size = self.timeline.project.canvas_size;
        writeln!(
            self.xml,
            r#"<sequence><name>{}</name><duration>{duration}</duration>{}
<media><video>
<format><samplecharacteristics>{}<width>{}</width><height>{}</height><pixelaspectratio>square</pixelaspectratio><fielddominance>none</fielddominance></samplecharacteristics></format>"#,
            escape(name),
            self.rate,
            self.rate,
            size.width,
            size.height
        )
        .unwrap();

        let mut clip_ids: HashMap<(usize, usize), usize> = HashMap::new();
        let mut group_members: HashMap<u64, Vec<LinkMember>> = HashMap::new();
        let (mut video_track_num, mut audio_track_num) = (0_usize, 0_usize);
        for (ti, track) in tracks.iter().enumerate() {
            let per_kind_index = if track.video {
                video_track_num += 1;
                video_track_num
            } else {
                audio_track_num += 1;
                audio_track_num
            };
            for (ci, clip) in track.clips.iter().enumerate() {
                self.next_clip_id += 1;
                let cid = self.next_clip_id;
                clip_ids.insert((ti, ci), cid);
                if let Some(g) = clip.group_id {
                    let prefix = if clip.is_generator() { "gen" } else { "clip" };
                    group_members.entry(g).or_default().push(LinkMember {
                        xml_id: format!("{prefix}-{cid}"),
                        video: track.video,
                        track_index: per_kind_index,
                    });
                }
            }
        }

        for is_video in [true, false] {
            if !is_video {
                self.xml.push_str("</video>\n<audio>\n");
            }
            for (ti, track) in tracks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.video == is_video)
            {
                writeln!(
                    self.xml,
                    "<track><enabled>{}</enabled>",
                    xml_bool(track.enabled)
                )
                .unwrap();
                for (ci, clip) in track.clips.iter().enumerate() {
                    let id = clip_ids[&(ti, ci)];
                    let prev_tr = ci
                        .checked_sub(1)
                        .and_then(|p| track.clips[p].cut_transition.as_ref())
                        .filter(|_| track.clips[ci - 1].cut.end == clip.cut.start);
                    if prev_tr.is_none()
                        && let Some(intro) = clip.intro_fade
                    {
                        self.emit_transition(
                            clip.cut.start,
                            clip.cut.start + intro,
                            "start-black",
                            if is_video {
                                "Cross Dissolve"
                            } else {
                                "Cross Fade (+3dB)"
                            },
                            is_video,
                        );
                    }
                    let start_field = if prev_tr.is_some() {
                        -1
                    } else {
                        clip.cut.start
                    };
                    let end_field = if clip.cut_transition.is_some() {
                        -1
                    } else {
                        clip.cut.end
                    };
                    self.emit_clip(clip, id, is_video, (start_field, end_field), &group_members);
                    if let Some(tr) = &clip.cut_transition {
                        let half = tr.duration / 2;
                        let tr_start = (clip.cut.end - half).max(0);
                        self.emit_transition(
                            tr_start,
                            tr_start + tr.duration,
                            "center",
                            tr.name,
                            is_video,
                        );
                    } else if let Some(outro) = clip.outro_fade {
                        self.emit_transition(
                            (clip.cut.end - outro).max(clip.cut.start),
                            clip.cut.end,
                            "end-black",
                            if is_video {
                                "Cross Dissolve"
                            } else {
                                "Cross Fade (+3dB)"
                            },
                            is_video,
                        );
                    }
                }
                self.xml.push_str("</track>\n");
            }
        }
        self.xml.push_str("</audio></media>");
        for marker in comments {
            emit_xmeml_marker(marker, &mut self.xml);
        }
        self.xml.push_str("</sequence>\n");
    }

    fn emit_clip_tail(
        &mut self,
        clip: &Clip,
        is_video: bool,
        group_members: &HashMap<u64, Vec<LinkMember>>,
    ) {
        self.emit_clip_filters(clip, is_video);
        if let Some(group) = clip.group_id
            && let Some(members) = group_members.get(&group)
            && members.len() > 1
        {
            for member in members {
                writeln!(
                    self.xml,
                    "<link><linkclipref>{}</linkclipref><mediatype>{}</mediatype><trackindex>{}</trackindex></link>",
                    member.xml_id,
                    if member.video { "video" } else { "audio" },
                    member.track_index
                )
                .unwrap();
            }
        }
        for marker in &clip.markers {
            emit_xmeml_marker(marker, &mut self.xml);
        }
    }

    fn emit_generator(
        &mut self,
        clip: &Clip,
        id: usize,
        (start_field, end_field): (i64, i64),
        name: &str,
        effect_xml: &str,
        group_members: &HashMap<u64, Vec<LinkMember>>,
    ) {
        writeln!(
            self.xml,
            r#"<generatoritem id="gen-{id}"><name>{name}</name><enabled>{}</enabled><duration>{}</duration>{}
<start>{start_field}</start><end>{end_field}</end><in>0</in><out>{}</out>
{effect_xml}"#,
            xml_bool(clip.enabled),
            clip.cut.source_duration,
            self.rate,
            clip.cut.source_duration
        )
        .unwrap();
        self.emit_clip_tail(clip, true, group_members);
        self.xml.push_str("</generatoritem>\n");
    }

    fn emit_clip(
        &mut self,
        clip: &Clip,
        id: usize,
        is_video: bool,
        (start_field, end_field): (i64, i64),
        group_members: &HashMap<u64, Vec<LinkMember>>,
    ) {
        let cut = &clip.cut;
        let kind = if is_video { "video" } else { "audio" };
        match &clip.kind {
            ClipKind::Media {
                source,
                stream,
                speed,
                ..
            } => {
                let src = &self.timeline.sources[*source];
                let name = escape(&src.name);
                writeln!(
                    self.xml,
                    r#"<clipitem id="clip-{id}"><name>{name}</name><enabled>{}</enabled><duration>{}</duration>{}
<start>{start_field}</start><end>{end_field}</end><in>{}</in><out>{}</out>"#,
                    xml_bool(clip.enabled),
                    src.duration,
                    self.rate,
                    cut.source_in,
                    cut.source_out
                )
                .unwrap();
                if self.defined[*source] {
                    writeln!(self.xml, r#"<file id="file-{source}"/>"#).unwrap();
                } else {
                    self.defined[*source] = true;
                    writeln!(
                        self.xml,
                        r#"<file id="file-{source}"><name>{name}</name><pathurl>{}</pathurl>{}<duration>{}</duration><media>{}{}</media></file>"#,
                        escape(src.url.as_str()),
                        self.rate,
                        src.duration,
                        if src.video { "<video/>" } else { "" },
                        if src.audio { "<audio/>" } else { "" }
                    )
                    .unwrap();
                }
                writeln!(
                    self.xml,
                    "<sourcetrack><mediatype>{kind}</mediatype><trackindex>{}</trackindex></sourcetrack>",
                    u64::from(*stream) + 1
                )
                .unwrap();
                if is_video && clip.blend_mode != LayerBlendMode::Normal {
                    writeln!(
                        self.xml,
                        "<compositeMode>{}</compositeMode>",
                        math::blend_mode_fcpxml(clip.blend_mode).to_ascii_lowercase()
                    )
                    .unwrap();
                }
                if let Some(s) = *speed
                    && s != default_playback_speed()
                {
                    let pct = fraction_as_f64(s.abs()) * 100.0;
                    let rev = xml_bool(s < FRACTION_ZERO);
                    writeln!(
                        self.xml,
                        "<filter><effect><name>Time Remap</name><effectid>timeremap</effectid><effectcategory>motion</effectcategory><effecttype>motion</effecttype><parameter><parameterid>speed</parameterid><value>{pct:.3}</value></parameter><parameter><parameterid>reverse</parameterid><value>{rev}</value></parameter></effect></filter>"
                    )
                    .unwrap();
                }
                self.emit_clip_tail(clip, is_video, group_members);
                self.xml.push_str("</clipitem>\n");
            }
            ClipKind::SolidColor(color) => {
                let effect = format!(
                    "<effect><name>Color</name><effectid>matte</effectid><effectcategory>Matte</effectcategory><effecttype>generator</effecttype><parameter><parameterid>fillcolor</parameterid><value><alpha>{}</alpha><red>{}</red><green>{}</green><blue>{}</blue></value></parameter></effect>",
                    color.a, color.r, color.g, color.b
                );
                self.emit_generator(
                    clip,
                    id,
                    (start_field, end_field),
                    "Solid Color",
                    &effect,
                    group_members,
                );
            }
            ClipKind::TestPattern => {
                self.emit_generator(
                    clip,
                    id,
                    (start_field, end_field),
                    "Bars and Tone",
                    "<effect><name>Bars and Tone</name><effectid>bars</effectid><effectcategory>Bars</effectcategory><effecttype>generator</effecttype></effect>",
                    group_members,
                );
            }
            ClipKind::WhiteNoise => {
                self.emit_generator(
                    clip,
                    id,
                    (start_field, end_field),
                    "Noise",
                    "<effect><name>Noise</name><effectid>noise</effectid><effectcategory>Render</effectcategory><effecttype>generator</effecttype></effect>",
                    group_members,
                );
            }
            ClipKind::Text(t) => {
                let font_param = t.font.as_deref().map_or_else(String::new, |f| {
                    format!(
                        "<parameter><parameterid>fontname</parameterid><value>{}</value></parameter>",
                        escape(f)
                    )
                });
                let effect = format!(
                    "<effect><name>Text</name><effectid>Text</effectid><effectcategory>Text</effectcategory><effecttype>generator</effecttype><parameter><parameterid>str</parameterid><value>{}</value></parameter><parameter><parameterid>fontsize</parameterid><value>{:.1}</value></parameter><parameter><parameterid>fontcolor</parameterid><value><alpha>{}</alpha><red>{}</red><green>{}</green><blue>{}</blue></value></parameter>{font_param}</effect>",
                    escape(&t.text),
                    t.font_size,
                    t.color.a,
                    t.color.r,
                    t.color.g,
                    t.color.b
                );
                self.emit_generator(
                    clip,
                    id,
                    (start_field, end_field),
                    "Text",
                    &effect,
                    group_members,
                );
            }
            ClipKind::FoldedSequence(idx) => {
                let seq = &self.timeline.folded[*idx];
                writeln!(
                    self.xml,
                    r#"<clipitem id="clip-{id}"><name>{}</name><enabled>{}</enabled><duration>{}</duration>{}
<start>{start_field}</start><end>{end_field}</end><in>{}</in><out>{}</out>"#,
                    escape(&seq.name),
                    xml_bool(clip.enabled),
                    seq.duration,
                    self.rate,
                    cut.source_in,
                    cut.source_out
                )
                .unwrap();
                self.emit_sequence(&seq.name, seq.duration, &seq.tracks, &[]);
                self.emit_clip_tail(clip, is_video, group_members);
                self.xml.push_str("</clipitem>\n");
            }
        }
    }

    fn emit_param<T: Copy>(
        &mut self,
        pid: &str,
        anim: &AnimExport<T>,
        base: i64,
        fmt: impl Fn(T) -> String,
    ) {
        write!(
            self.xml,
            "<parameter><parameterid>{pid}</parameterid><value>{}</value>",
            fmt(anim.first())
        )
        .unwrap();
        if let AnimExport::Keyframes(kfs) = anim
            && kfs.len() > 1
        {
            for &(frame, val, _) in kfs {
                write!(
                    self.xml,
                    "<keyframe><when>{}</when><value>{}</value></keyframe>",
                    base + frame,
                    fmt(val)
                )
                .unwrap();
            }
        }
        self.xml.push_str("</parameter>");
    }

    fn emit_clip_filters(&mut self, clip: &Clip, is_video: bool) {
        let size = self.timeline.project.canvas_size;
        let base = clip.cut.source_in;
        if is_video {
            if let Some(tr) = &clip.transform {
                self.xml.push_str(
                    "<filter><effect><name>Basic Motion</name><effectid>basic</effectid><effectcategory>motion</effectcategory><effecttype>motion</effecttype>",
                );
                self.emit_param("scale", &tr.scale_ratio, base, |s| {
                    format!("{:.3}", (s.x + s.y) * 50.0)
                });
                self.emit_param("rotation", &tr.rotation_delta, base, |r| format!("{r:.3}"));
                let (w, h) = (size.width.max(1) as f32, size.height.max(1) as f32);
                self.emit_param("center", &tr.position_delta, base, |p| {
                    format!("<horiz>{:.5}</horiz><vert>{:.5}</vert>", p.x / w, p.y / h)
                });
                if tr.anchor_delta.is_animated() || tr.anchor_delta.first().length() >= EXPORT_EPS {
                    let (sw, sh) = (tr.source_width.max(1.0), tr.source_height.max(1.0));
                    self.emit_param("anchorpoint", &tr.anchor_delta, base, |a| {
                        format!("<horiz>{:.5}</horiz><vert>{:.5}</vert>", a.x / sw, a.y / sh)
                    });
                }
                self.xml.push_str("</effect></filter>\n");
            }
            if clip.opacity.is_animated() || (clip.opacity.first() - 1.0).abs() > EXPORT_EPS {
                self.xml.push_str(
                    "<filter><effect><name>Opacity</name><effectid>opacity</effectid><effectcategory>motion</effectcategory><effecttype>motion</effecttype>",
                );
                self.emit_param("opacity", &clip.opacity, base, |v| {
                    format!("{:.3}", v * 100.0)
                });
                self.xml.push_str("</effect></filter>\n");
            }
            if let Some([top, right, bottom, left]) = &clip.crop {
                self.xml.push_str(
                    "<filter><effect><name>Crop</name><effectid>crop</effectid><effectcategory>motion</effectcategory><effecttype>motion</effecttype>",
                );
                self.emit_param("left", left, base, |v| format!("{v:.3}"));
                self.emit_param("right", right, base, |v| format!("{v:.3}"));
                self.emit_param("top", top, base, |v| format!("{v:.3}"));
                self.emit_param("bottom", bottom, base, |v| format!("{v:.3}"));
                self.xml.push_str("</effect></filter>\n");
            }
            for m in &clip.visual_modifiers {
                self.emit_xmeml_visual_modifier(&m.kind, base);
            }
        } else {
            if clip.effective_gain_db.is_animated()
                || clip.effective_gain_db.first().abs() > EXPORT_EPS
            {
                self.xml.push_str(
                    "<filter><effect><name>Audio Levels</name><effectid>audiolevels</effectid><effectcategory>audiolevels</effectcategory><effecttype>audiolevels</effecttype>",
                );
                self.emit_param("level", &clip.effective_gain_db, base, |db| {
                    format!("{:.5}", math::db_to_linear(db))
                });
                self.xml.push_str("</effect></filter>\n");
            }
            if let Some(pan) = &clip.pan
                && (pan.is_animated() || pan.first().abs() > EXPORT_EPS)
            {
                self.xml.push_str(
                    "<filter><effect><name>Audio Pan</name><effectid>audiopan</effectid><effectcategory>audiopan</effectcategory><effecttype>audiopan</effecttype>",
                );
                self.emit_param("pan", pan, base, |v| format!("{v:.4}"));
                self.xml.push_str("</effect></filter>\n");
            }
            for m in &clip.audio_modifiers {
                self.emit_xmeml_audio_modifier(m, base);
            }
        }
    }

    fn emit_xmeml_visual_modifier(&mut self, kind: &VisualModKind, base: i64) {
        let (slug, name, _) = visual_mod_meta(kind);
        write!(
            self.xml,
            "<filter><effect><name>{name}</name><effectid>{slug}</effectid><effectcategory>video</effectcategory><effecttype>filter</effecttype>"
        )
        .unwrap();
        match kind {
            VisualModKind::GaussianBlur { radius, .. } => {
                self.emit_param("radius", radius, base, |r| {
                    format!("{:.3}", (r.x + r.y) * 0.5)
                });
            }
            VisualModKind::DirectionalBlur {
                radius,
                angle_degrees,
            } => {
                self.emit_param("radius", radius, base, |v| format!("{v:.3}"));
                self.emit_param("angle", angle_degrees, base, |v| format!("{v:.3}"));
            }
            VisualModKind::Sharpen { amount, .. } => {
                self.emit_param("amount", amount, base, |v| format!("{:.3}", v * 100.0));
            }
            VisualModKind::Vignette {
                amount,
                midpoint,
                softness,
            } => {
                self.emit_param("amount", amount, base, |v| format!("{v:.3}"));
                self.emit_param("midpoint", midpoint, base, |v| format!("{v:.3}"));
                self.emit_param("softness", softness, base, |v| format!("{v:.3}"));
            }
            VisualModKind::ColorCorrection {
                brightness,
                contrast,
                saturation,
                hue_degrees,
                ..
            } => {
                self.emit_param("brightness", brightness, base, |v| format!("{v:.3}"));
                self.emit_param("contrast", contrast, base, |v| format!("{v:.3}"));
                self.emit_param("saturation", saturation, base, |v| format!("{v:.3}"));
                self.emit_param("hue", hue_degrees, base, |v| format!("{v:.3}"));
            }
            VisualModKind::Lut(path) => {
                write!(
                    self.xml,
                    "<parameter><parameterid>lut</parameterid><value>{}</value></parameter>",
                    escape(path)
                )
                .unwrap();
            }
            VisualModKind::Glow(radius) => {
                self.emit_param("radius", radius, base, |v| format!("{v:.3}"));
            }
            VisualModKind::Posterize(levels) => {
                self.emit_param("levels", levels, base, |v| format!("{v:.1}"));
            }
            VisualModKind::Threshold(threshold) => {
                self.emit_param("threshold", threshold, base, |v| format!("{v:.3}"));
            }
            VisualModKind::LensDistortion(dist) => {
                self.emit_param("distortion", dist, base, |v| format!("{v:.3}"));
            }
            VisualModKind::FilmGrain(amount) => {
                self.emit_param("amount", amount, base, |v| format!("{v:.3}"));
            }
            _ => {}
        }
        self.xml.push_str("</effect></filter>\n");
    }

    fn emit_xmeml_audio_modifier(&mut self, kind: &AudioModKind, base: i64) {
        let (slug, name, _) = audio_mod_meta(kind);
        write!(
            self.xml,
            "<filter><effect><name>{name}</name><effectid>{slug}</effectid><effectcategory>audio</effectcategory><effecttype>filter</effecttype>"
        )
        .unwrap();
        match kind {
            AudioModKind::Filter { cutoff_hz, .. } => {
                self.emit_param("cutoff", cutoff_hz, base, |v| format!("{v:.1}"));
            }
            AudioModKind::Pitch(semitones) => {
                self.emit_param("pitch", semitones, base, |v| format!("{v:.2}"));
            }
            AudioModKind::Equalizer {
                low_db,
                mid_db,
                high_db,
            } => {
                self.emit_param("low", low_db, base, |v| format!("{v:.2}"));
                self.emit_param("mid", mid_db, base, |v| format!("{v:.2}"));
                self.emit_param("high", high_db, base, |v| format!("{v:.2}"));
            }
            AudioModKind::Compressor {
                threshold_db,
                ratio,
                ..
            } => {
                self.emit_param("threshold", threshold_db, base, |v| format!("{v:.2}"));
                self.emit_param("ratio", ratio, base, |v| format!("{v:.2}"));
            }
            AudioModKind::Limiter { ceiling_db, .. } => {
                self.emit_param("ceiling", ceiling_db, base, |v| format!("{v:.2}"));
            }
            AudioModKind::NoiseGate { threshold_db, .. } => {
                self.emit_param("threshold", threshold_db, base, |v| format!("{v:.2}"));
            }
            AudioModKind::Echo { delay_ms, feedback } => {
                self.emit_param("delay", delay_ms, base, |v| format!("{v:.1}"));
                self.emit_param("feedback", feedback, base, |v| format!("{v:.3}"));
            }
            AudioModKind::Tremolo { rate_hz, depth } => {
                self.emit_param("rate", rate_hz, base, |v| format!("{v:.2}"));
                self.emit_param("depth", depth, base, |v| format!("{v:.3}"));
            }
            AudioModKind::LoudnessNormalize(lufs) => {
                self.emit_param("target", lufs, base, |v| format!("{v:.1}"));
            }
            _ => {}
        }
        self.xml.push_str("</effect></filter>\n");
    }

    fn emit_transition(
        &mut self,
        start: i64,
        end: i64,
        alignment: &str,
        name: &str,
        is_video: bool,
    ) {
        let media_type = if is_video { "video" } else { "audio" };
        let esc = escape(name);
        writeln!(
            self.xml,
            "<transitionitem>{}<start>{start}</start><end>{end}</end><alignment>{alignment}</alignment><effect><name>{esc}</name><effectid>{esc}</effectid><effecttype>transition</effecttype><mediatype>{media_type}</mediatype></effect></transitionitem>",
            self.rate
        )
        .unwrap();
    }
}

fn emit_xmeml_marker(marker: &MarkerExport, xml: &mut String) {
    let (r, g, b) = math::comment_color_rgb(marker.color);
    let out = if marker.duration > 0 {
        marker.at + marker.duration
    } else {
        -1
    };
    writeln!(
        xml,
        "<marker><name>{}</name><comment></comment><in>{}</in><out>{out}</out><color><alpha>0</alpha><red>{r}</red><green>{g}</green><blue>{b}</blue></color></marker>",
        escape(&marker.text),
        marker.at
    )
    .unwrap();
}
