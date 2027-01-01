use super::{
    AlphaMaskExport, AudioModKind, Clip, ClipKind, MarkerExport, Sequence, TextExport, Timeline,
    VisualModKind, VisualModifierExport,
    math::{self, AnimExport, EXPORT_EPS, lerp_f32},
};
use crate::xml::Xml;
use panko::Vec2;
use panko_core::{FRACTION_ZERO, fraction_as_f64};
use serde_json::json;
use shrimply_audio_modifiers::FilterMode;
use shrimply_project_document::project::{
    AlphaMaskShape, Color, CommentColor, Interpolation, LayerBlendMode, TextHorizontalAlign,
    default_playback_speed,
};
use shrimply_visual_modifiers::gaussian_blur::GaussianBlurChannels;
use std::collections::BTreeSet;
use std::fmt::{Display, Write};
use uuid::Uuid;

pub(super) fn kdenlive(timeline: &Timeline) -> Result<String, String> {
    let (fps_num, fps_den) = math::frame_rate_ratio(timeline.fps)?;
    let size = timeline.canvas_size;
    let width = size.width.to_string();
    let height = size.height.to_string();
    let max_dur = timeline
        .sequences()
        .map(|seq| seq.duration)
        .max()
        .unwrap_or(1);
    let mut xml = Xml::document(None);
    xml.start(
        "mlt",
        &[
            ("LC_NUMERIC", "C"),
            ("producer", "main_bin"),
            ("version", "7.24.0"),
        ],
    );
    xml.empty(
        "profile",
        &[
            ("description", "Shrimply"),
            ("width", &width),
            ("height", &height),
            ("progressive", "1"),
            ("sample_aspect_num", "1"),
            ("sample_aspect_den", "1"),
            ("display_aspect_num", &width),
            ("display_aspect_den", &height),
            ("frame_rate_num", &fps_num.to_string()),
            ("frame_rate_den", &fps_den.to_string()),
            ("colorspace", "709"),
        ],
    );
    xml.start_producer("black_track", max_dur, "color");
    xml.property("resource", 0);
    xml.property("kdenlive:playlistid", "black_track");
    xml.end();

    let mut writer = KdenliveWriter {
        timeline,
        next_producer_id: 0,
        next_track_id: 0,
        producers: xml,
        sequences: Xml::default(),
        bin_entries: Vec::new(),
    };
    for (idx, src) in timeline.sources.iter().enumerate() {
        let path = src.path.to_string_lossy();
        writer.emit_producer(ProducerSpec {
            id: &format!("bin_src_{idx}"),
            len: src.duration,
            service: "avformat",
            props: &[("resource", &path), ("kdenlive:originalurl", &path)],
            stream: None,
            clip: None,
        });
    }

    for (idx, seq) in timeline.folded.iter().enumerate() {
        writer.emit_sequence(format!("seq_folded_{idx}"), seq);
    }
    writer.emit_sequence("seq_main".into(), &timeline.main);

    let categories = CommentColor::ALL.map(|c| {
        json!({
            "index": math::comment_color_index(c),
            "comment": c.label(),
            "color": math::comment_color_hex(c),
        })
    });
    let mut xml = writer.producers;
    xml.append(writer.sequences);
    xml.start("playlist", &[("id", "main_bin")]);
    xml.property(
        "kdenlive:docproperties.activetimeline",
        timeline.main.id.braced(),
    );
    xml.property(
        "kdenlive:docproperties.guidesCategories",
        serde_json::to_string(&categories).unwrap(),
    );
    for (entry, _) in writer.bin_entries {
        xml.empty("entry", &[("producer", &entry)]);
    }
    xml.end();
    xml.end();
    xml.finish()
}

impl Xml {
    fn property(&mut self, name: &str, value: impl Display) {
        self.start("property", &[("name", name)]);
        self.text(value);
        self.end();
    }

    fn properties(&mut self, props: &[(&str, &str)]) {
        for &(key, value) in props {
            self.property(key, value);
        }
    }

    fn start_producer(&mut self, id: &str, len: i64, service: &str) {
        let len = len.max(1);
        self.start(
            "producer",
            &[("id", id), ("in", "0"), ("out", &(len - 1).to_string())],
        );
        self.property("length", len);
        self.property("mlt_service", service);
    }

    fn bin_identity(&mut self, index: usize, uuid: Uuid) {
        self.property("kdenlive:id", index + 1);
        self.property("kdenlive:control_uuid", uuid.braced());
    }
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
    next_producer_id: usize,
    next_track_id: usize,
    producers: Xml,
    sequences: Xml,
    bin_entries: Vec<(String, Uuid)>,
}

impl KdenliveWriter<'_> {
    fn emit_producer(&mut self, spec: ProducerSpec<'_>) {
        let xml = &mut self.producers;
        xml.start_producer(spec.id, spec.len, spec.service);
        xml.properties(spec.props);
        // A timeline producer (including timewarp) must identify the same
        // bin clip as its original, even when it selects a different stream.
        let bin = match spec.clip.map(|clip| &clip.kind) {
            Some(ClipKind::Media { source, .. }) => *source,
            _ => {
                self.bin_entries.push((spec.id.to_owned(), Uuid::new_v4()));
                self.bin_entries.len() - 1
            }
        };
        xml.bin_identity(bin, self.bin_entries[bin].1);
        if let Some((key, index)) = spec.stream
            && index != 0
        {
            xml.property(key, index);
        }
        if let Some(clip) = spec.clip {
            if !clip.enabled {
                xml.property("set.test_image", 1);
                xml.property("set.test_audio", 1);
            }
            if !clip.markers.is_empty() {
                xml.property("kdenlive:markers", markers_json(&clip.markers));
            }
        }
        xml.end();
    }

    fn emit_filter(&mut self, service: &str, props: &[(&str, &str)]) {
        self.sequences.group("filter", |xml| {
            xml.property("mlt_service", service);
            xml.properties(props);
        });
    }

    fn emit_sequence(&mut self, tractor_id: String, sequence: &Sequence) {
        let mut outer_tracks = Vec::new();
        for is_video in [false, true] {
            for track in sequence.tracks.iter().filter(|t| t.video == is_video) {
                let tid = self.next_track_id;
                self.next_track_id += 1;
                let pl_id = format!("playlist_{tid}");
                let tr_id = format!("tractor_{tid}");

                self.sequences.start("playlist", &[("id", &pl_id)]);
                let mut cursor = 0_i64;
                for clip in &track.clips {
                    let gap = clip.cut.start - cursor;
                    if gap > 0 {
                        self.sequences
                            .empty("blank", &[("length", &gap.to_string())]);
                    }
                    let (producer_id, entry_in, entry_out, freeze_frame) =
                        self.register_clip_producer(clip, track.video);
                    self.sequences.start(
                        "entry",
                        &[
                            ("producer", &producer_id),
                            ("in", &entry_in.to_string()),
                            ("out", &entry_out.to_string()),
                        ],
                    );
                    if track.video
                        && let Some(frame) = freeze_frame
                    {
                        self.emit_filter("freeze", &[("frame", &frame.to_string())]);
                    }
                    self.emit_clip_filters(clip, track.video, entry_in, entry_out);
                    self.sequences.end();
                    cursor = clip.cut.end;
                }
                self.sequences.end();

                self.sequences.start("tractor", &[("id", &tr_id)]);
                if !track.video {
                    self.sequences.property("kdenlive:audio_track", 1);
                }
                self.sequences.empty("track", &[("producer", &pl_id)]);
                if !track.video && track.gain_db.abs() > EXPORT_EPS {
                    let level = static_key(0, format_args!("{:.2}", track.gain_db));
                    self.emit_filter("volume", &[("level", &level)]);
                }
                self.sequences.end();

                let hide = match (track.video, track.enabled) {
                    (true, true) => "audio",
                    (false, true) => "video",
                    (_, false) => "both",
                };
                outer_tracks.push((tr_id, hide));
            }
        }

        let dur = sequence.duration.max(1);
        let xml = &mut self.sequences;
        xml.start(
            "tractor",
            &[
                ("id", &tractor_id),
                ("in", "0"),
                ("out", &(dur - 1).to_string()),
            ],
        );
        xml.property("kdenlive:uuid", sequence.id.braced());
        xml.property("kdenlive:clipname", &sequence.name);
        xml.property("kdenlive:maxduration", dur);
        xml.bin_identity(self.bin_entries.len(), sequence.id);
        self.bin_entries.push((tractor_id, sequence.id));
        if !sequence.comments.is_empty() {
            xml.property(
                "kdenlive:sequenceproperties.guides",
                markers_json(&sequence.comments),
            );
        }
        xml.empty("track", &[("producer", "black_track")]);
        for (tr_id, hide) in outer_tracks {
            xml.empty("track", &[("producer", &tr_id), ("hide", hide)]);
        }
        xml.end();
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
        }
        for (intro, duration) in [(true, clip.intro_fade), (false, clip.outro_fade)] {
            let Some(duration) = duration else { continue };
            let span = (duration - 1).min(entry_out - entry_in);
            let (start, end, from, to) = if intro {
                (entry_in, entry_in + span, 0, 1)
            } else {
                (entry_out - span, entry_out, 1, 0)
            };
            let xml = &mut self.sequences;
            xml.start(
                "filter",
                &[("in", &start.to_string()), ("out", &end.to_string())],
            );
            if is_video {
                xml.property("mlt_service", "brightness");
                xml.property(
                    "kdenlive_id",
                    if intro {
                        "fade_from_black"
                    } else {
                        "fade_to_black"
                    },
                );
                let mut alpha = String::new();
                if span > 0 {
                    push_key(&mut alpha, 0, Interpolation::Linear, from);
                }
                push_key(&mut alpha, span, Interpolation::Linear, to);
                xml.property("alpha", alpha);
            } else {
                xml.property("mlt_service", "volume");
                xml.property("kdenlive_id", if intro { "fadein" } else { "fadeout" });
                xml.property("gain", from);
                xml.property("end", to);
            }
            xml.end();
        }
        if is_video {
            for m in &clip.visual_modifiers {
                self.emit_visual_modifier(m, entry_in);
            }
        } else {
            if clip.gain_db.is_animated() || clip.gain_db.first().abs() > EXPORT_EPS {
                let level = format_anim_scalar(&clip.gain_db, entry_in, |db| format!("{db:.2}"));
                self.emit_filter("volume", &[("level", &level)]);
            }
            if let Some(pan) = &clip.pan
                && (pan.is_animated() || pan.first().abs() > EXPORT_EPS)
            {
                let start = format_anim_scalar(pan, entry_in, |p| {
                    format!("{:.4}", (p * 0.5 + 0.5).clamp(0.0, 1.0))
                });
                self.emit_filter("panner", &[("start", &start)]);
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
        for f in frames {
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
            push_key(
                &mut rect_prop,
                entry_in + f,
                interp,
                format_args!("{x:.2} {y:.2} {w:.2} {h:.2} {op:.4}"),
            );
        }

        let rot_prop = clip.transform.as_ref().map_or_else(
            || static_key(entry_in, 0),
            |tr| format_anim_scalar(&tr.rotation_delta, entry_in, |r| format!("{r:.3}")),
        );
        let distort = if clip.transform.is_some() { "1" } else { "0" };
        let comp = math::blend_mode_kdenlive(clip.blend_mode).to_string();
        self.emit_filter(
            "qtblend",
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
        for f in frames {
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
            push_key(
                &mut rect_prop,
                entry_in + f,
                interp,
                format_args!("{x:.2} {y:.2} {w:.2} {h:.2}"),
            );
        }
        self.emit_filter(
            "qtcrop",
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
        let fmin = static_key(entry_in, min_v);
        let fmax = static_key(entry_in, max_v);
        self.emit_filter(
            "mask_start",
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
                    &[("av.sigma", &sx), ("av.sigmaV", &sy), ("av.planes", planes)],
                );
            }
            VisualModKind::DirectionalBlur {
                radius,
                angle_degrees,
            } => {
                let r = format_anim_scalar(radius, entry_in, |v| format!("{v:.3}"));
                let a = format_anim_scalar(angle_degrees, entry_in, |v| format!("{v:.3}"));
                self.emit_filter("avfilter.dblur", &[("av.radius", &r), ("av.angle", &a)]);
            }
            VisualModKind::ChromaKey {
                key_color,
                similarity,
            } => {
                let key = mlt_color(*key_color);
                let sim = format_anim_scalar(similarity, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("chroma", &[("key", &key), ("variance", &sim)]);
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
                    self.emit_filter("frei0r.hueshift0r", &[("Hue", &hue)]);
                }
                if value.is_animated() || (value.first() - 1.0).abs() > EXPORT_EPS {
                    let lv = format_anim_scalar(value, entry_in, |v| format!("{v:.4}"));
                    self.emit_filter("brightness", &[("level", &lv)]);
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
                    self.emit_filter("frei0r.colgate", &[("Color Temperature", &k)]);
                }
            }
            VisualModKind::Lut(path) => {
                self.emit_filter("avfilter.lut3d", &[("av.file", path)]);
            }
            VisualModKind::Invert => self.emit_filter("frei0r.invert0r", &[]),
            VisualModKind::Mirror {
                horizontal,
                vertical,
            } => {
                let x = if *horizontal { "1" } else { "0" };
                let y = if *vertical { "1" } else { "0" };
                self.emit_filter("frei0r.flippo", &[("X axis", x), ("Y axis", y)]);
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
                self.emit_filter("frei0r.sharpness", &[("Amount", &a), ("Size", &s)]);
            }
            VisualModKind::Duotone { shadow, highlight } => {
                let b = mlt_color(*shadow);
                let w = mlt_color(*highlight);
                self.emit_filter(
                    "frei0r.tint0r",
                    &[("Map black to", &b), ("Map white to", &w)],
                );
            }
            VisualModKind::Posterize(levels) => {
                let lv = format_anim_scalar(levels, entry_in, |v| {
                    format!("{:.4}", ((v - 2.0) / 48.0).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.posterize", &[("posterize_levels", &lv)]);
            }
            VisualModKind::Threshold(threshold) => {
                let th = format_anim_scalar(threshold, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("frei0r.threshold0r", &[("Threshold", &th)]);
            }
            VisualModKind::Glow(radius) => {
                let b = format_anim_scalar(radius, entry_in, |v| {
                    format!("{:.4}", (v / 40.0).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.glow", &[("Blur", &b)]);
            }
            VisualModKind::Emboss { direction, depth } => {
                let az = format_anim_scalar(direction, entry_in, |v| {
                    format!("{:.4}", v.rem_euclid(360.0) / 360.0)
                });
                let d = format_anim_scalar(depth, entry_in, |v| {
                    format!("{:.4}", (v / 8.0).clamp(0.0, 1.0))
                });
                self.emit_filter("frei0r.emboss", &[("azimuth", &az), ("width45", &d)]);
            }
            VisualModKind::EdgeDetection => self.emit_filter("frei0r.sobel", &[]),
            VisualModKind::Kaleidoscope => self.emit_filter("frei0r.kaleid0sc0pe", &[]),
            VisualModKind::LensDistortion(dist) => {
                let k1 = format_anim_scalar(dist, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("avfilter.lenscorrection", &[("av.k1", &k1)]);
            }
            VisualModKind::ChromaticAberration => self.emit_filter("frei0r.rgbshift0r", &[]),
            VisualModKind::Glitch(strength) => {
                let f = format_anim_scalar(strength, entry_in, |v| format!("{v:.4}"));
                self.emit_filter("frei0r.glitch0r", &[("Glitch frequency", &f)]);
            }
            VisualModKind::FilmGrain(amount) => {
                let a = format_anim_scalar(amount, entry_in, |v| format!("{:.2}", v * 100.0));
                self.emit_filter("avfilter.noise", &[("av.alls", &a)]);
            }
            VisualModKind::Dithering => self.emit_filter("frei0r.dither", &[]),
            VisualModKind::RadialBlur | VisualModKind::ZoomBlur | VisualModKind::DropShadow => {}
        }
        if modifier.mask.is_some() {
            self.emit_filter("mask_apply", &[]);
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
                self.emit_filter(service, &[("av.f", &f)]);
            }
            AudioModKind::Pitch(semitones) => {
                let scale = format_anim_scalar(semitones, entry_in, |s| {
                    format!("{:.5}", math::semitones_to_pitch_scale(s))
                });
                self.emit_filter("rbpitch", &[("pitchscale", &scale)]);
            }
            AudioModKind::Equalizer {
                low_db,
                mid_db,
                high_db,
            } => {
                let l = format_anim_scalar(low_db, entry_in, |v| format!("{v:.2}"));
                let m = format_anim_scalar(mid_db, entry_in, |v| format!("{v:.2}"));
                let h = format_anim_scalar(high_db, entry_in, |v| format!("{v:.2}"));
                self.emit_filter("ladspa.1197", &[("0", &l), ("1", &m), ("2", &h)]);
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
                self.emit_filter("avfilter.aecho", &[("av.delays", &d), ("av.decays", &f)]);
            }
            AudioModKind::Chorus => self.emit_filter("avfilter.chorus", &[]),
            AudioModKind::Tremolo { rate_hz, depth } => {
                let r = format_anim_scalar(rate_hz, entry_in, |v| format!("{v:.2}"));
                let d = format_anim_scalar(depth, entry_in, |v| format!("{v:.3}"));
                self.emit_filter("avfilter.tremolo", &[("av.f", &r), ("av.d", &d)]);
            }
            AudioModKind::LoudnessNormalize(lufs) => {
                let t = format_anim_scalar(lufs, entry_in, |v| format!("{v:.1}"));
                self.emit_filter("loudness", &[("target_loudness", &t)]);
            }
            AudioModKind::Reverb | AudioModKind::Distortion => {}
        }
    }
}

// MLT encodes all animated properties as a semicolon-separated key list.
fn push_key(out: &mut String, frame: i64, interp: Interpolation, value: impl Display) {
    if !out.is_empty() {
        out.push(';');
    }
    write!(out, "{frame}{}{value}", math::kdenlive_interp_sep(interp)).unwrap();
}

fn static_key(frame: i64, value: impl Display) -> String {
    let mut out = String::new();
    push_key(&mut out, frame, Interpolation::Linear, value);
    out
}

fn format_anim_scalar<T: Copy>(
    anim: &AnimExport<T>,
    entry_in: i64,
    fmt: impl Fn(T) -> String,
) -> String {
    match anim {
        AnimExport::Static(v) => static_key(entry_in, fmt(*v)),
        AnimExport::Keyframes(kfs) => {
            let mut out = String::new();
            for &(f, v, interp) in kfs {
                push_key(&mut out, entry_in + f, interp, fmt(v));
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
        TextHorizontalAlign::Left => "1",
        TextHorizontalAlign::Right => "2",
        TextHorizontalAlign::Center | TextHorizontalAlign::Fill => "4",
    };
    let font = t.font.as_deref().unwrap_or("Sans Serif");
    let color = t.color;
    let dur = clip_len.max(1);
    let mut xml = Xml::default();
    xml.start(
        "kdenlivetitle",
        &[
            ("duration", &dur.to_string()),
            ("LC_NUMERIC", "C"),
            ("width", &width.to_string()),
            ("height", &height.to_string()),
            ("out", &(dur - 1).to_string()),
        ],
    );
    xml.start("item", &[("type", "QGraphicsTextItem"), ("z-index", "0")]);
    xml.start("position", &[("x", "0"), ("y", "0")]);
    xml.element("transform", "1,0,0,0,1,0,0,0,1");
    xml.end();
    xml.start(
        "content",
        &[
            ("font", font),
            ("font-size", &format!("{:.1}", t.font_size)),
            ("font-weight", if t.bold { "75" } else { "50" }),
            ("font-italic", if t.italic { "1" } else { "0" }),
            (
                "font-color",
                &format!("{},{},{},{}", color.r, color.g, color.b, color.a),
            ),
            ("alignment", align),
        ],
    );
    xml.text(&t.text);
    xml.end();
    xml.end();
    xml.end();
    xml.fragment()
}
