use super::{
    AlphaMaskExport, AudioModKind, Clip, ClipKind, MarkerExport, Sequence, TextExport, Timeline,
    VisualModKind, VisualModifierExport,
    math::{self, AnimExport, EXPORT_EPS, lerp_f32},
    xml::{HEADER, escape},
};
use crate::project::{
    AlphaMaskShape, Color, CommentColor, Interpolation, LayerBlendMode, TextHorizontalAlign,
    default_playback_speed,
};
use panko::Vec2;
use panko_core::{FRACTION_ZERO, fraction_as_f64};
use serde_json::json;
use shrimply_audio_modifiers::FilterMode;
use shrimply_visual_modifiers::gaussian_blur::GaussianBlurChannels;
use std::collections::BTreeSet;
use std::fmt::Write;
use uuid::Uuid;

pub(super) fn kdenlive(timeline: &Timeline) -> Result<String, String> {
    let (fps_num, fps_den) = math::frame_rate_ratio(timeline.fps)?;
    KdenliveWriter {
        timeline,
        fps_num,
        fps_den,
        next_producer_id: 0,
        next_track_id: 0,
        producers_xml: String::new(),
        sequences_xml: String::new(),
        bin_entries: Vec::new(),
    }
    .write()
}

struct ProducerSpec<'a> {
    id: &'a str,
    len: i64,
    service: &'a str,
    props: &'a [(&'a str, &'a str)],
    clip: Option<&'a Clip>,
    stream: Option<(&'static str, u32)>,
}

struct KdenliveWriter<'a> {
    timeline: &'a Timeline,
    fps_num: i128,
    fps_den: i128,
    next_producer_id: usize,
    next_track_id: usize,
    producers_xml: String,
    sequences_xml: String,
    bin_entries: Vec<(String, Uuid)>,
}

impl KdenliveWriter<'_> {
    fn write(mut self) -> Result<String, String> {
        let size = self.timeline.canvas_size;
        let max_dur = self
            .timeline
            .sequences()
            .map(|seq| seq.duration)
            .max()
            .unwrap_or(1)
            .max(1);

        for (idx, src) in self.timeline.sources.iter().enumerate() {
            let pid = format!("bin_src_{idx}");
            let path = src.path.to_string_lossy();
            self.emit_producer(ProducerSpec {
                id: &pid,
                len: src.duration,
                service: "avformat",
                props: &[
                    ("resource", path.as_ref()),
                    ("kdenlive:originalurl", path.as_ref()),
                ],
                stream: None,
                clip: None,
            });
        }

        for (idx, seq) in self.timeline.folded.iter().enumerate() {
            self.emit_sequence(format!("seq_folded_{idx}"), seq);
        }
        let main_uuid = self.timeline.main.id;
        self.emit_sequence("seq_main".into(), &self.timeline.main);

        let categories_json = serde_json::to_string(
            &CommentColor::ALL
                .iter()
                .map(|&c| {
                    json!({
                        "index": math::comment_color_index(c),
                        "comment": c.label(),
                        "color": math::comment_color_hex(c),
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap();

        let mut xml = String::new();
        writeln!(
            xml,
            r#"{HEADER}
<mlt LC_NUMERIC="C" producer="main_bin" version="7.24.0">
<profile description="Shrimply" width="{}" height="{}" progressive="1" sample_aspect_num="1" sample_aspect_den="1" display_aspect_num="{}" display_aspect_den="{}" frame_rate_num="{}" frame_rate_den="{}" colorspace="709"/>
<producer id="black_track" in="0" out="{}"><property name="length">{max_dur}</property><property name="mlt_service">color</property><property name="resource">0</property><property name="kdenlive:playlistid">black_track</property></producer>"#,
            size.width,
            size.height,
            size.width,
            size.height,
            self.fps_num,
            self.fps_den,
            max_dur - 1
        )
        .unwrap();

        xml.push_str(&self.producers_xml);
        xml.push_str(&self.sequences_xml);

        writeln!(
            xml,
            r#"<playlist id="main_bin">
<property name="kdenlive:docproperties.activetimeline">{{{main_uuid}}}</property>
<property name="kdenlive:docproperties.guidesCategories">{}</property>"#,
            escape(&categories_json)
        )
        .unwrap();
        for (entry, _) in &self.bin_entries {
            writeln!(xml, r#"<entry producer="{entry}"/>"#).unwrap();
        }
        xml.push_str("</playlist>\n</mlt>\n");
        Ok(xml)
    }

    fn emit_producer(&mut self, spec: ProducerSpec<'_>) {
        let len = spec.len.max(1);
        write!(
            self.producers_xml,
            r#"<producer id="{}" in="0" out="{}"><property name="length">{len}</property><property name="mlt_service">{}</property>"#,
            spec.id,
            len - 1,
            spec.service
        )
        .unwrap();
        emit_properties(&mut self.producers_xml, spec.props);
        // A timeline producer (including timewarp) must identify the same
        // bin clip as its original, even when it selects a different stream.
        let bin = match spec.clip.map(|clip| &clip.kind) {
            Some(ClipKind::Media { source, .. }) => *source,
            _ => {
                self.bin_entries.push((spec.id.to_owned(), Uuid::new_v4()));
                self.bin_entries.len() - 1
            }
        };
        emit_bin_identity(&mut self.producers_xml, bin, self.bin_entries[bin].1);
        if let Some((key, index)) = spec.stream
            && index != 0
        {
            write!(
                self.producers_xml,
                r#"<property name="{key}">{index}</property>"#
            )
            .unwrap();
        }
        if let Some(clip) = spec.clip {
            if !clip.enabled {
                self.producers_xml.push_str(r#"<property name="set.test_image">1</property><property name="set.test_audio">1</property>"#);
            }
            if !clip.markers.is_empty() {
                write!(
                    self.producers_xml,
                    r#"<property name="kdenlive:markers">{}</property>"#,
                    escape(&markers_json(&clip.markers))
                )
                .unwrap();
            }
        }
        self.producers_xml.push_str("</producer>\n");
    }

    fn emit_filter(&mut self, service: &str, range: Option<(i64, i64)>, props: &[(&str, &str)]) {
        if let Some((in_f, out_f)) = range {
            write!(self.sequences_xml, r#"<filter in="{in_f}" out="{out_f}">"#).unwrap();
        } else {
            self.sequences_xml.push_str("<filter>");
        }
        write!(
            self.sequences_xml,
            r#"<property name="mlt_service">{service}</property>"#
        )
        .unwrap();
        emit_properties(&mut self.sequences_xml, props);
        self.sequences_xml.push_str("</filter>\n");
    }

    fn emit_sequence(&mut self, tractor_id: String, sequence: &Sequence) {
        let Sequence {
            id: uuid,
            name,
            tracks,
            comments,
            ..
        } = sequence;
        let mut outer_tracks = Vec::new();
        for is_video in [false, true] {
            for track in tracks.iter().filter(|t| t.video == is_video) {
                let tid = self.next_track_id;
                self.next_track_id += 1;
                let pl_id = format!("playlist_{tid}");
                let tr_id = format!("tractor_{tid}");

                writeln!(self.sequences_xml, r#"<playlist id="{pl_id}">"#).unwrap();
                let mut cursor = 0_i64;
                for clip in &track.clips {
                    let gap = clip.cut.start - cursor;
                    if gap > 0 {
                        writeln!(self.sequences_xml, r#"<blank length="{gap}"/>"#).unwrap();
                    }
                    let (producer_id, entry_in, entry_out, freeze_frame) =
                        self.register_clip_producer(clip, track.video);
                    writeln!(
                        self.sequences_xml,
                        r#"<entry producer="{producer_id}" in="{entry_in}" out="{entry_out}">"#
                    )
                    .unwrap();
                    if track.video
                        && let Some(frame) = freeze_frame
                    {
                        let f = frame.to_string();
                        self.emit_filter("freeze", None, &[("frame", &f)]);
                    }
                    self.emit_clip_filters(clip, track.video, entry_in, entry_out);
                    self.sequences_xml.push_str("</entry>\n");
                    cursor = clip.cut.end;
                }
                self.sequences_xml.push_str("</playlist>\n");

                writeln!(self.sequences_xml, r#"<tractor id="{tr_id}">"#).unwrap();
                if !track.video {
                    self.sequences_xml
                        .push_str("<property name=\"kdenlive:audio_track\">1</property>\n");
                }
                writeln!(self.sequences_xml, r#"<track producer="{pl_id}"/>"#).unwrap();
                if !track.video && track.gain_db.abs() > EXPORT_EPS {
                    let level = format!("0={:.2}", track.gain_db);
                    self.emit_filter("volume", None, &[("level", &level)]);
                }
                self.sequences_xml.push_str("</tractor>\n");

                let hide = match (track.video, track.enabled) {
                    (true, true) => "audio",
                    (false, true) => "video",
                    (_, false) => "both",
                };
                outer_tracks.push((tr_id, hide));
            }
        }

        let dur = sequence.duration.max(1);
        writeln!(
            self.sequences_xml,
            r#"<tractor id="{tractor_id}" in="0" out="{}">
<property name="kdenlive:uuid">{{{uuid}}}</property>
<property name="kdenlive:clipname">{}</property>
<property name="kdenlive:maxduration">{dur}</property>"#,
            dur - 1,
            escape(name)
        )
        .unwrap();
        emit_bin_identity(&mut self.sequences_xml, self.bin_entries.len(), *uuid);
        self.bin_entries.push((tractor_id, *uuid));
        if !comments.is_empty() {
            writeln!(
                self.sequences_xml,
                r#"<property name="kdenlive:sequenceproperties.guides">{}</property>"#,
                escape(&markers_json(comments))
            )
            .unwrap();
        }
        self.sequences_xml
            .push_str("<track producer=\"black_track\"/>\n");
        for (tr_id, hide) in outer_tracks {
            writeln!(
                self.sequences_xml,
                r#"<track producer="{tr_id}" hide="{hide}"/>"#
            )
            .unwrap();
        }
        self.sequences_xml.push_str("</tractor>\n");
    }

    fn register_clip_producer(
        &mut self,
        clip: &Clip,
        is_video: bool,
    ) -> (String, i64, i64, Option<i64>) {
        let cut = &clip.cut;
        let clip_len = (cut.end - cut.start).max(1);
        let (service, props) = match &clip.kind {
            ClipKind::Media {
                source,
                stream,
                speed,
                preserve_pitch,
                ..
            } => {
                let src = &self.timeline.sources[*source];
                let path = src.path.to_string_lossy();
                let speed = speed.unwrap_or_else(default_playback_speed);
                let stream_key = if is_video { "vstream" } else { "astream" };
                if speed != FRACTION_ZERO && speed != default_playback_speed() {
                    let pid = self.next_producer("warp");
                    let (entry_in, len) = math::timewarp_range(
                        src.duration,
                        cut.source_in,
                        cut.source_out,
                        clip_len,
                        speed,
                    );
                    let speed_str = format!("{:.6}", fraction_as_f64(speed));
                    let warp_res = format!("{speed_str}:{path}");
                    let pitch = if *preserve_pitch { "1" } else { "0" };
                    self.emit_producer(ProducerSpec {
                        id: &pid,
                        len,
                        service: "timewarp",
                        props: &[
                            ("resource", &warp_res),
                            ("warp_speed", &speed_str),
                            ("warp_resource", path.as_ref()),
                            ("warp_pitch", pitch),
                            ("kdenlive:originalurl", path.as_ref()),
                        ],
                        stream: Some((stream_key, *stream)),
                        clip: Some(clip),
                    });
                    return (pid, entry_in, entry_in + clip_len - 1, None);
                }

                let freeze = (speed == FRACTION_ZERO).then_some(cut.source_in);
                let end = cut.source_in + clip_len;
                let pid = if *stream == 0
                    && clip.enabled
                    && clip.markers.is_empty()
                    && end <= src.duration
                {
                    self.bin_entries[*source].0.clone()
                } else {
                    let pid = self.next_producer("media");
                    self.emit_producer(ProducerSpec {
                        id: &pid,
                        len: src.duration.max(end),
                        service: "avformat",
                        props: &[
                            ("resource", path.as_ref()),
                            ("kdenlive:originalurl", path.as_ref()),
                        ],
                        stream: Some((stream_key, *stream)),
                        clip: Some(clip),
                    });
                    pid
                };
                return (pid, cut.source_in, end - 1, freeze);
            }
            ClipKind::FoldedSequence(idx) => {
                return (
                    format!("seq_folded_{idx}"),
                    cut.source_in,
                    cut.source_in + clip_len - 1,
                    None,
                );
            }
            ClipKind::SolidColor(color) => ("color", Some(("resource", mlt_color(*color)))),
            ClipKind::TestPattern => ("frei0r.test_pat_B", None),
            ClipKind::WhiteNoise => ("noise", None),
            ClipKind::Text(t) => {
                let size = self.timeline.canvas_size;
                (
                    "kdenlivetitle",
                    Some((
                        "xmldata",
                        kdenlive_title_xml(t, size.width, size.height, clip_len),
                    )),
                )
            }
        };
        let pid = self.next_producer("generator");
        let property = props.as_ref().map(|(k, v)| (*k, v.as_str()));
        self.emit_producer(ProducerSpec {
            id: &pid,
            len: clip_len,
            service,
            props: property.as_slice(),
            stream: None,
            clip: Some(clip),
        });
        (pid, 0, clip_len - 1, None)
    }

    fn next_producer(&mut self, prefix: &str) -> String {
        let id = self.next_producer_id;
        self.next_producer_id += 1;
        format!("{prefix}_{id}")
    }

    fn emit_clip_filters(&mut self, clip: &Clip, is_video: bool, entry_in: i64, entry_out: i64) {
        if is_video {
            if let Some(crop) = &clip.crop {
                self.emit_qtcrop(crop, entry_in);
            }
            self.emit_qtblend(clip, entry_in);
            if let Some(intro) = clip.intro_fade {
                let out = (entry_in + intro - 1).min(entry_out);
                let span = out - entry_in;
                let alpha = if span > 0 {
                    format!("0=0;{span}=1")
                } else {
                    "0=1".into()
                };
                self.emit_filter(
                    "brightness",
                    Some((entry_in, out)),
                    &[("kdenlive_id", "fade_from_black"), ("alpha", &alpha)],
                );
            }
            if let Some(outro) = clip.outro_fade {
                let start = (entry_out - outro + 1).max(entry_in);
                let span = entry_out - start;
                let alpha = if span > 0 {
                    format!("0=1;{span}=0")
                } else {
                    "0=0".into()
                };
                self.emit_filter(
                    "brightness",
                    Some((start, entry_out)),
                    &[("kdenlive_id", "fade_to_black"), ("alpha", &alpha)],
                );
            }
            for m in &clip.visual_modifiers {
                self.emit_visual_modifier(m, entry_in);
            }
        } else {
            if let Some(intro) = clip.intro_fade {
                let out = (entry_in + intro - 1).min(entry_out);
                self.emit_filter(
                    "volume",
                    Some((entry_in, out)),
                    &[("kdenlive_id", "fadein"), ("gain", "0"), ("end", "1")],
                );
            }
            if let Some(outro) = clip.outro_fade {
                let start = (entry_out - outro + 1).max(entry_in);
                self.emit_filter(
                    "volume",
                    Some((start, entry_out)),
                    &[("kdenlive_id", "fadeout"), ("gain", "1"), ("end", "0")],
                );
            }
            if clip.clip_gain_db.is_animated() || clip.clip_gain_db.first().abs() > EXPORT_EPS {
                let level =
                    format_anim_scalar(&clip.clip_gain_db, entry_in, |db| format!("{db:.2}"));
                self.emit_filter("volume", None, &[("level", &level)]);
            }
            if let Some(pan) = &clip.pan
                && (pan.is_animated() || pan.first().abs() > EXPORT_EPS)
            {
                let start = format_anim_scalar(pan, entry_in, |p| {
                    format!("{:.4}", (p * 0.5 + 0.5).clamp(0.0, 1.0))
                });
                self.emit_filter("panner", None, &[("start", &start)]);
            }
            for m in &clip.audio_modifiers {
                self.emit_audio_modifier(m, entry_in);
            }
        }
    }

    fn emit_qtblend(&mut self, clip: &Clip, entry_in: i64) {
        let needs_qtblend = clip.transform.is_some()
            || clip.opacity.is_animated()
            || (clip.opacity.first() - 1.0).abs() > EXPORT_EPS
            || clip.blend_mode != LayerBlendMode::Normal;
        if !needs_qtblend {
            return;
        }
        let size = self.timeline.canvas_size;
        let cw = size.width.max(1) as f32;
        let ch = size.height.max(1) as f32;
        let mut frames = BTreeSet::new();
        clip.opacity.extend_frames(&mut frames);
        if let Some(tr) = &clip.transform {
            tr.position_delta.extend_frames(&mut frames);
            tr.scale_ratio.extend_frames(&mut frames);
        }

        let mut rect_prop = String::new();
        for (idx, &f) in frames.iter().enumerate() {
            if idx > 0 {
                rect_prop.push(';');
            }
            let op = clip.opacity.sample(f, lerp_f32).clamp(0.0, 1.0);
            let (x, y, w, h, interp) = if let Some(tr) = &clip.transform {
                let pos = tr.base.position + tr.position_delta.sample(f, Vec2::lerp);
                let ratio = tr.scale_ratio.sample(f, Vec2::lerp);
                let w = (tr.source_width * tr.base.scale.x * ratio.x).max(1.0);
                let h = (tr.source_height * tr.base.scale.y * ratio.y).max(1.0);
                let interp = tr
                    .position_delta
                    .interp_at(f)
                    .or_else(|| tr.scale_ratio.interp_at(f))
                    .or_else(|| clip.opacity.interp_at(f))
                    .unwrap_or(Interpolation::Linear);
                (pos.x - w * 0.5, pos.y - h * 0.5, w, h, interp)
            } else {
                (
                    0.0,
                    0.0,
                    cw,
                    ch,
                    clip.opacity.interp_at(f).unwrap_or(Interpolation::Linear),
                )
            };
            write!(
                rect_prop,
                "{}{}{x:.2} {y:.2} {w:.2} {h:.2} {op:.4}",
                entry_in + f,
                math::kdenlive_interp_sep(interp)
            )
            .unwrap();
        }

        let rot_prop = clip.transform.as_ref().map_or_else(
            || format!("{entry_in}=0"),
            |tr| format_anim_scalar(&tr.rotation_delta, entry_in, |r| format!("{r:.3}")),
        );
        let distort = if clip.transform.is_some() { "1" } else { "0" };
        let comp = math::blend_mode_kdenlive(clip.blend_mode).to_string();
        self.emit_filter(
            "qtblend",
            None,
            &[
                ("rect", &rect_prop),
                ("rotation", &rot_prop),
                ("rotate_center", "1"),
                ("distort", distort),
                ("compositing", &comp),
            ],
        );
    }

    fn emit_qtcrop(&mut self, crop: &[AnimExport<f32>; 4], entry_in: i64) {
        let size = self.timeline.canvas_size;
        let cw = size.width.max(1) as f32;
        let ch = size.height.max(1) as f32;
        let mut frames = BTreeSet::new();
        for edge in crop {
            edge.extend_frames(&mut frames);
        }
        let mut rect_prop = String::new();
        for (idx, &f) in frames.iter().enumerate() {
            if idx > 0 {
                rect_prop.push(';');
            }
            let top = crop[0].sample(f, lerp_f32) / 100.0;
            let right = crop[1].sample(f, lerp_f32) / 100.0;
            let bottom = crop[2].sample(f, lerp_f32) / 100.0;
            let left = crop[3].sample(f, lerp_f32) / 100.0;
            let x = left * cw;
            let y = top * ch;
            let w = ((1.0 - left - right) * cw).max(1.0);
            let h = ((1.0 - top - bottom) * ch).max(1.0);
            let interp = crop
                .iter()
                .find_map(|e| e.interp_at(f))
                .unwrap_or(Interpolation::Linear);
            write!(
                rect_prop,
                "{}{}{x:.2} {y:.2} {w:.2} {h:.2}",
                entry_in + f,
                math::kdenlive_interp_sep(interp)
            )
            .unwrap();
        }
        self.emit_filter(
            "qtcrop",
            None,
            &[
                ("rect", &rect_prop),
                ("radius", "0"),
                ("color", "0x00000000"),
            ],
        );
    }

    fn emit_alpha_mask_start(&mut self, mask: &AlphaMaskExport, entry_in: i64) {
        let shape = match mask.shape {
            AlphaMaskShape::Ellipse => "0.25",
            _ => "0",
        };
        let (min_v, max_v) = if mask.invert { ("1", "0") } else { ("0", "1") };
        let px = format_anim_vec2_axis(&mask.center, entry_in, |v| v.x);
        let py = format_anim_vec2_axis(&mask.center, entry_in, |v| v.y);
        let sx = format_anim_vec2_axis(&mask.size, entry_in, |v| v.x * 0.5);
        let sy = format_anim_vec2_axis(&mask.size, entry_in, |v| v.y * 0.5);
        let tilt = format_anim_scalar(&mask.rotation_degrees, entry_in, |d| {
            format!("{:.4}", math::wrap_unit_angle(d))
        });
        let feather = format_anim_scalar(&mask.feather, entry_in, |v| format!("{v:.4}"));
        let fmin = format!("{entry_in}={min_v}");
        let fmax = format!("{entry_in}={max_v}");
        self.emit_filter(
            "mask_start",
            None,
            &[
                ("kdenlive_id", "mask_start-frei0r.alphaspot"),
                ("filter", "frei0r.alphaspot"),
                ("filter.Shape", shape),
                ("filter.Position X", &px),
                ("filter.Position Y", &py),
                ("filter.Size X", &sx),
                ("filter.Size Y", &sy),
                ("filter.Tilt", &tilt),
                ("filter.Transition width", &feather),
                ("filter.Min", &fmin),
                ("filter.Max", &fmax),
                ("filter.Operation", "0"),
            ],
        );
    }

    fn emit_visual_modifier(&mut self, modifier: &VisualModifierExport, entry_in: i64) {
        if matches!(
            modifier.kind,
            VisualModKind::RadialBlur | VisualModKind::ZoomBlur | VisualModKind::DropShadow
        ) {
            return;
        }
        if let Some(mask) = &modifier.mask {
            self.emit_alpha_mask_start(mask, entry_in);
        }
        let cw = self.timeline.canvas_size.width.max(1) as f32;
        let ch = self.timeline.canvas_size.height.max(1) as f32;
        match &modifier.kind {
            VisualModKind::GaussianBlur { radius, channels } => {
                let sx = format_anim_vec2_axis(radius, entry_in, |v| v.x);
                let sy = format_anim_vec2_axis(radius, entry_in, |v| v.y);
                let planes = match channels {
                    GaussianBlurChannels::Rgb => "7",
                    GaussianBlurChannels::Alpha => "8",
                    GaussianBlurChannels::Rgba => "15",
                };
                self.emit_filter(
                    "avfilter.gblur",
                    None,
                    &[("av.sigma", &sx), ("av.sigmaV", &sy), ("av.planes", planes)],
                );
            }
            VisualModKind::DirectionalBlur {
                radius,
                angle_degrees,
            } => {
                let r = format_anim_scalar(radius, entry_in, |v| format!("{v:.3}"));
                let a = format_anim_scalar(angle_degrees, entry_in, |v| format!("{v:.3}"));
                self.emit_filter(
                    "avfilter.dblur",
                    None,
                    &[("av.radius", &r), ("av.angle", &a)],
                );
            }
            VisualModKind::ChromaKey {
                key_color,
                similarity,
            } => {
                let key = mlt_color(*key_color);
                let sim = format_anim_scalar(similarity, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("chroma", None, &[("key", &key), ("variance", &sim)]);
            }
            VisualModKind::LumaKey {
                threshold,
                softness,
                invert,
            } => {
                let th = format_anim_scalar(threshold, entry_in, |v| format!("{v:.4}"));
                let sl = format_anim_scalar(softness, entry_in, |v| format!("{v:.4}"));
                let pre = if *invert { "1" } else { "0" };
                self.emit_filter(
                    "frei0r.lumakey",
                    None,
                    &[("threshold", &th), ("slope", &sl), ("prelevel", pre)],
                );
            }
            VisualModKind::ColorCorrection {
                brightness,
                contrast,
                saturation,
                gamma,
                hue_degrees,
                value,
            } => {
                let br = format_anim_scalar(brightness, entry_in, |v| format!("{v:.4}"));
                let co = format_anim_scalar(contrast, entry_in, |v| format!("{:.4}", v + 1.0));
                let sa = format_anim_scalar(saturation, entry_in, |v| format!("{v:.4}"));
                let ga = format_anim_scalar(gamma, entry_in, |v| format!("{v:.4}"));
                self.emit_filter(
                    "avfilter.eq",
                    None,
                    &[
                        ("av.brightness", &br),
                        ("av.contrast", &co),
                        ("av.saturation", &sa),
                        ("av.gamma", &ga),
                    ],
                );
                if hue_degrees.is_animated() || hue_degrees.first().abs() > EXPORT_EPS {
                    let hue =
                        format_anim_scalar(hue_degrees, entry_in, |v| format!("{:.4}", v / 360.0));
                    self.emit_filter("frei0r.hueshift0r", None, &[("Hue", &hue)]);
                }
                if value.is_animated() || (value.first() - 1.0).abs() > EXPORT_EPS {
                    let lv = format_anim_scalar(value, entry_in, |v| format!("{v:.4}"));
                    self.emit_filter("brightness", None, &[("level", &lv)]);
                }
            }
            VisualModKind::ColorGrading {
                lift,
                gamma,
                gain,
                kelvin,
            } => {
                let fmt =
                    |a: &AnimExport<f32>| format_anim_scalar(a, entry_in, |v| format!("{v:.4}"));
                let (lr, lg, lb) = (fmt(&lift[0]), fmt(&lift[1]), fmt(&lift[2]));
                let (gr, gg, gb) = (fmt(&gamma[0]), fmt(&gamma[1]), fmt(&gamma[2]));
                let (nr, ng, nb) = (fmt(&gain[0]), fmt(&gain[1]), fmt(&gain[2]));
                self.emit_filter(
                    "lift_gamma_gain",
                    None,
                    &[
                        ("lift_r", &lr),
                        ("lift_g", &lg),
                        ("lift_b", &lb),
                        ("gamma_r", &gr),
                        ("gamma_g", &gg),
                        ("gamma_b", &gb),
                        ("gain_r", &nr),
                        ("gain_g", &ng),
                        ("gain_b", &nb),
                    ],
                );
                if kelvin.is_animated() || (kelvin.first() - 6500.0).abs() > 1.0 {
                    let k = format_anim_scalar(kelvin, entry_in, |v| {
                        format!("{:.4}", (v / 15000.0).clamp(0.0, 1.0))
                    });
                    self.emit_filter("frei0r.colgate", None, &[("Color Temperature", &k)]);
                }
            }
            VisualModKind::Lut(path) => {
                self.emit_filter("avfilter.lut3d", None, &[("av.file", path)]);
            }
            VisualModKind::Invert => self.emit_filter("frei0r.invert0r", None, &[]),
            VisualModKind::Mirror {
                horizontal,
                vertical,
            } => {
                let x = if *horizontal { "1" } else { "0" };
                let y = if *vertical { "1" } else { "0" };
                self.emit_filter("frei0r.flippo", None, &[("X axis", x), ("Y axis", y)]);
            }
            VisualModKind::Pixelate {
                block_width,
                block_height,
            } => {
                let bx = format_anim_scalar(block_width, entry_in, |v| {
                    format!("{:.5}", (v / cw).clamp(0.0, 1.0))
                });
                let by = format_anim_scalar(block_height, entry_in, |v| {
                    format!("{:.5}", (v / ch).clamp(0.0, 1.0))
                });
                self.emit_filter(
                    "frei0r.pixeliz0r",
                    None,
                    &[("Block Size X", &bx), ("Block Size Y", &by)],
                );
            }
            VisualModKind::Vignette {
                amount,
                midpoint,
                softness,
            } => {
                let r = format_anim_scalar(midpoint, entry_in, |v| format!("{v:.4}"));
                let s = format_anim_scalar(softness, entry_in, |v| format!("{v:.4}"));
                let o = format_anim_scalar(amount, entry_in, |v| format!("{v:.4}"));
                self.emit_filter(
                    "vignette",
                    None,
                    &[("radius", &r), ("smooth", &s), ("opacity", &o)],
                );
            }
            VisualModKind::Sharpen { amount, radius } => {
                let a = format_anim_scalar(amount, entry_in, |v| {
                    format!("{:.4}", (v * 0.5).clamp(0.0, 1.0))
                });
                let s = format_anim_scalar(radius, entry_in, |v| {
                    format!("{:.4}", (v * 0.1).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.sharpness", None, &[("Amount", &a), ("Size", &s)]);
            }
            VisualModKind::Duotone { shadow, highlight } => {
                let b = mlt_color(*shadow);
                let w = mlt_color(*highlight);
                self.emit_filter(
                    "frei0r.tint0r",
                    None,
                    &[("Map black to", &b), ("Map white to", &w)],
                );
            }
            VisualModKind::Posterize(levels) => {
                let lv = format_anim_scalar(levels, entry_in, |v| {
                    format!("{:.4}", ((v - 2.0) / 48.0).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.posterize", None, &[("posterize_levels", &lv)]);
            }
            VisualModKind::Threshold(threshold) => {
                let th = format_anim_scalar(threshold, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("frei0r.threshold0r", None, &[("Threshold", &th)]);
            }
            VisualModKind::Glow(radius) => {
                let b = format_anim_scalar(radius, entry_in, |v| {
                    format!("{:.4}", (v / 40.0).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.glow", None, &[("Blur", &b)]);
            }
            VisualModKind::Emboss { direction, depth } => {
                let az = format_anim_scalar(direction, entry_in, |v| {
                    format!("{:.4}", v.rem_euclid(360.0) / 360.0)
                });
                let d = format_anim_scalar(depth, entry_in, |v| {
                    format!("{:.4}", (v / 8.0).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.emboss", None, &[("azimuth", &az), ("width45", &d)]);
            }
            VisualModKind::EdgeDetection => self.emit_filter("frei0r.sobel", None, &[]),
            VisualModKind::Kaleidoscope => self.emit_filter("frei0r.kaleid0sc0pe", None, &[]),
            VisualModKind::LensDistortion(dist) => {
                let k1 = format_anim_scalar(dist, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("avfilter.lenscorrection", None, &[("av.k1", &k1)]);
            }
            VisualModKind::ChromaticAberration => self.emit_filter("frei0r.rgbshift0r", None, &[]),
            VisualModKind::Glitch(strength) => {
                let f = format_anim_scalar(strength, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("frei0r.glitch0r", None, &[("Glitch frequency", &f)]);
            }
            VisualModKind::FilmGrain(amount) => {
                let a = format_anim_scalar(amount, entry_in, |v| format!("{:.2}", v * 100.0));
                self.emit_filter("avfilter.noise", None, &[("av.alls", &a)]);
            }
            VisualModKind::Dithering => self.emit_filter("frei0r.dither", None, &[]),
            VisualModKind::RadialBlur | VisualModKind::ZoomBlur | VisualModKind::DropShadow => {}
        }
        if modifier.mask.is_some() {
            self.emit_filter("mask_apply", None, &[]);
        }
    }

    fn emit_audio_modifier(&mut self, kind: &AudioModKind, entry_in: i64) {
        match kind {
            AudioModKind::Filter { mode, cutoff_hz } => {
                let service = match mode {
                    FilterMode::LowPass => "avfilter.lowpass",
                    FilterMode::HighPass => "avfilter.highpass",
                };
                let f = format_anim_scalar(cutoff_hz, entry_in, |v| format!("{v:.1}"));
                self.emit_filter(service, None, &[("av.f", &f)]);
            }
            AudioModKind::Pitch(semitones) => {
                let scale = format_anim_scalar(semitones, entry_in, |s| {
                    format!("{:.5}", math::semitones_to_pitch_scale(s))
                });
                self.emit_filter("rbpitch", None, &[("pitchscale", &scale)]);
            }
            AudioModKind::Equalizer {
                low_db,
                mid_db,
                high_db,
            } => {
                let l = format_anim_scalar(low_db, entry_in, |v| format!("{v:.2}"));
                let m = format_anim_scalar(mid_db, entry_in, |v| format!("{v:.2}"));
                let h = format_anim_scalar(high_db, entry_in, |v| format!("{v:.2}"));
                self.emit_filter("ladspa.1197", None, &[("0", &l), ("1", &m), ("2", &h)]);
            }
            AudioModKind::Compressor {
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
                makeup_db,
            } => {
                let th = format_anim_scalar(threshold_db, entry_in, |db| {
                    format!("{:.5}", math::db_to_linear(db))
                });
                let ra = format_anim_scalar(ratio, entry_in, |v| format!("{v:.3}"));
                let at = format_anim_scalar(attack_ms, entry_in, |v| format!("{v:.2}"));
                let re = format_anim_scalar(release_ms, entry_in, |v| format!("{v:.2}"));
                let mk = format_anim_scalar(makeup_db, entry_in, |db| {
                    format!("{:.5}", math::db_to_linear(db))
                });
                self.emit_filter(
                    "avfilter.acompressor",
                    None,
                    &[
                        ("av.threshold", &th),
                        ("av.ratio", &ra),
                        ("av.attack", &at),
                        ("av.release", &re),
                        ("av.makeup", &mk),
                    ],
                );
            }
            AudioModKind::Limiter {
                ceiling_db,
                release_ms,
            } => {
                let lim = format_anim_scalar(ceiling_db, entry_in, |db| {
                    format!("{:.5}", math::db_to_linear(db))
                });
                let rel = format_anim_scalar(release_ms, entry_in, |v| format!("{v:.2}"));
                self.emit_filter(
                    "avfilter.alimiter",
                    None,
                    &[("av.limit", &lim), ("av.release", &rel)],
                );
            }
            AudioModKind::NoiseGate {
                threshold_db,
                attack_ms,
                release_ms,
            } => {
                let th = format_anim_scalar(threshold_db, entry_in, |db| {
                    format!("{:.5}", math::db_to_linear_clamped(db, -80.0, 0.0))
                });
                let at = format_anim_scalar(attack_ms, entry_in, |v| format!("{v:.2}"));
                let re = format_anim_scalar(release_ms, entry_in, |v| format!("{v:.2}"));
                self.emit_filter(
                    "avfilter.agate",
                    None,
                    &[
                        ("av.threshold", &th),
                        ("av.attack", &at),
                        ("av.release", &re),
                    ],
                );
            }
            AudioModKind::Echo { delay_ms, feedback } => {
                let d = format_anim_scalar(delay_ms, entry_in, |v| format!("{v:.1}"));
                let f = format_anim_scalar(feedback, entry_in, |v| format!("{v:.3}"));
                self.emit_filter(
                    "avfilter.aecho",
                    None,
                    &[("av.delays", &d), ("av.decays", &f)],
                );
            }
            AudioModKind::Chorus => self.emit_filter("avfilter.chorus", None, &[]),
            AudioModKind::Tremolo { rate_hz, depth } => {
                let r = format_anim_scalar(rate_hz, entry_in, |v| format!("{v:.2}"));
                let d = format_anim_scalar(depth, entry_in, |v| format!("{v:.3}"));
                self.emit_filter("avfilter.tremolo", None, &[("av.f", &r), ("av.d", &d)]);
            }
            AudioModKind::LoudnessNormalize(lufs) => {
                let t = format_anim_scalar(lufs, entry_in, |v| format!("{v:.1}"));
                self.emit_filter("loudness", None, &[("target_loudness", &t)]);
            }
            AudioModKind::Reverb | AudioModKind::Distortion => {}
        }
    }
}

fn emit_properties(xml: &mut String, props: &[(&str, &str)]) {
    for &(key, value) in props {
        write!(
            xml,
            r#"<property name="{key}">{}</property>"#,
            escape(value)
        )
        .unwrap();
    }
}

fn emit_bin_identity(xml: &mut String, index: usize, uuid: Uuid) {
    write!(
        xml,
        r#"<property name="kdenlive:id">{}</property><property name="kdenlive:control_uuid">{{{uuid}}}</property>"#,
        index + 1
    ).unwrap();
}

fn format_anim_scalar<T: Copy>(
    anim: &AnimExport<T>,
    entry_in: i64,
    fmt: impl Fn(T) -> String,
) -> String {
    match anim {
        AnimExport::Static(v) => format!("{entry_in}={}", fmt(*v)),
        AnimExport::Keyframes(kfs) => {
            let mut out = String::new();
            for (idx, &(f, v, interp)) in kfs.iter().enumerate() {
                if idx > 0 {
                    out.push(';');
                }
                write!(
                    out,
                    "{}{}{}",
                    entry_in + f,
                    math::kdenlive_interp_sep(interp),
                    fmt(v)
                )
                .unwrap();
            }
            out
        }
    }
}

fn format_anim_vec2_axis(
    anim: &AnimExport<Vec2>,
    entry_in: i64,
    axis: impl Fn(Vec2) -> f32,
) -> String {
    format_anim_scalar(anim, entry_in, |v| format!("{:.4}", axis(v)))
}

fn mlt_color(c: Color<u8>) -> String {
    format!("0x{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a)
}

fn markers_json(markers: &[MarkerExport]) -> String {
    serde_json::to_string(
        &markers
            .iter()
            .map(|m| {
                json!({
                    "pos": m.at,
                    "duration": m.duration,
                    "type": math::comment_color_index(m.color),
                    "comment": m.text,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn kdenlive_title_xml(t: &TextExport, width: u32, height: u32, clip_len: i64) -> String {
    let align = match t.align {
        TextHorizontalAlign::Left => 1,
        TextHorizontalAlign::Right => 2,
        TextHorizontalAlign::Center | TextHorizontalAlign::Fill => 4,
    };
    let font = t.font.as_deref().unwrap_or("Sans Serif");
    let weight = if t.bold { 75 } else { 50 };
    let italic = u8::from(t.italic);
    let dur = clip_len.max(1);
    format!(
        r#"<kdenlivetitle duration="{dur}" LC_NUMERIC="C" width="{width}" height="{height}" out="{}"><item type="QGraphicsTextItem" z-index="0"><position x="0" y="0"><transform>1,0,0,0,1,0,0,0,1</transform></position><content font="{}" font-size="{:.1}" font-weight="{weight}" font-italic="{italic}" font-color="{},{},{},{}" alignment="{align}">{}</content></item></kdenlivetitle>"#,
        dur - 1,
        escape(font),
        t.font_size,
        t.color.r,
        t.color.g,
        t.color.b,
        t.color.a,
        escape(&t.text)
    )
}
