use super::{
    DEFAULT_AUDIO_BITRATE_KBPS, DEFAULT_AUDIO_SAMPLE_RATE, DEFAULT_CONSTANT_QP,
    DEFAULT_VIDEO_BITRATE_KBPS, EncoderKind, Encoders, ExportContainer, ExportRateControl,
    ExportVideoCodec, FormatOptions, MAX_CONSTANT_QP, ProResProfile, VideoEncoder, frame_rates,
    transparency,
};
use crate::captions::CaptionFormat;
use crate::{
    audio::{Bitrate as AudioBitrate, Codec as AudioCodec, Format as AudioFormat, OpusBitrateMode},
    video::extension_for_container,
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use shrimply_i18n::text;
use shrimply_project_document::project::Project;

const PRESETS: &[(&str, &str)] = &[
    ("p1", "P1: Fastest (Lowest Quality)"),
    ("p2", "P2: Faster (Lower Quality)"),
    ("p3", "P3: Fast (Low Quality)"),
    ("p4", "P4: Medium (Medium Quality)"),
    ("p5", "P5: Slow (Good Quality)"),
    ("p6", "P6: Slower (Better Quality)"),
    ("p7", "P7: Slowest (Best Quality)"),
];
const TUNINGS: &[(&str, &str)] = &[
    ("ultra_high_quality", "Ultra High Quality"),
    ("high_quality", "High Quality"),
    ("low_latency", "Low Latency"),
    ("ultra_low_latency", "Ultra Low Latency"),
];
const MULTIPASS: &[(&str, &str)] = &[
    ("single_pass", "Single Pass"),
    ("quarter_resolution", "Two Passes (Quarter Resolution)"),
    ("full_resolution", "Two Passes (Full Resolution)"),
];
const OPUS_MODES: &[(OpusBitrateMode, &str)] = &[
    (OpusBitrateMode::Variable, "Variable Bitrate (VBR)"),
    (OpusBitrateMode::Constrained, "Constrained VBR"),
    (OpusBitrateMode::Constant, "Constant Bitrate (CBR)"),
];
const PRORES: &[(ProResProfile, &str)] = &[
    (ProResProfile::Proxy, "422 Proxy"),
    (ProResProfile::Lt, "422 LT"),
    (ProResProfile::Standard, "422"),
    (ProResProfile::Hq, "422 HQ"),
    (ProResProfile::Rgba, "4444 (alpha)"),
    (ProResProfile::RgbaXq, "4444 XQ (alpha)"),
];
const SUB_TRACKS: &[(&str, &str)] = &[
    ("merge", "Merge into one file"),
    ("separate", "Export each track separately"),
];

#[derive(Serialize)]
struct Choice {
    value: Value,
    label: String,
}

enum Widget {
    Choice(Vec<Choice>),
    IntChoice(Vec<Choice>),
    Toggle,
    Num([u32; 3], Option<&'static str>),
}

#[derive(Serialize)]
struct Field {
    id: &'static str,
    label: String,
    group: String,
    widget: &'static str,
    #[serde(rename = "type")]
    kind: &'static str,
    value: Value,
    visible: bool,
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    choices: Option<Vec<Choice>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    range: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
}

fn file_types(
    encoders: &Encoders,
) -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)> {
    let vids = ExportContainer::ALL
        .into_iter()
        .filter(|c| encoders.formats().iter().any(|e| c.accepts(e.codec())))
        .map(|c| ("video", "container", extension_for_container(c), c.label()));
    let auds = AudioFormat::ALL
        .into_iter()
        .filter(|f| f.audio_codecs().iter().any(|c| c.available()))
        .map(|f| ("audio", "audio_format", f.extension(), f.label()));
    let subs = CaptionFormat::ALL
        .into_iter()
        .map(|f| ("captions", "subtitle_format", f.extension(), f.label()));
    let types = vids.chain(auds).chain(subs);
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    let types = types.chain(
        crate::timeline::Format::ALL
            .into_iter()
            .map(|f| ("timeline", "file_type", f.extension(), f.label())),
    );
    types
}

fn opts<V: Serialize>(items: &[(V, &str)], i18n: bool) -> Vec<Choice> {
    items
        .iter()
        .map(|(v, l)| {
            ch(
                v,
                if i18n {
                    text(l).into_owned()
                } else {
                    (*l).into()
                },
            )
        })
        .collect()
}

fn ch(value: impl Serialize, label: impl Into<String>) -> Choice {
    Choice {
        value: json!(value),
        label: label.into(),
    }
}

struct Form<'a> {
    input: Option<&'a Map<String, Value>>,
    defaults: Map<String, Value>,
    values: Map<String, Value>,
    group: &'static str,
    audio_enabled: bool,
    fields: Vec<Field>,
}

impl<'a> Form<'a> {
    fn seed(&mut self, id: &'static str, default: Value) -> Value {
        let val = self.input.and_then(|m| m.get(id)).map_or_else(
            || default.clone(),
            |v| match v
                .as_str()
                .filter(|_| default.is_u64())
                .and_then(|s| s.parse::<u64>().ok())
            {
                Some(n) => json!(n),
                None => v.clone(),
            },
        );
        self.defaults.insert(id.into(), default);
        self.values.insert(id.into(), val.clone());
        val
    }

    fn set(&mut self, id: &str, v: impl Serialize) {
        self.values.insert(id.into(), json!(v));
    }

    fn add(&mut self, id: &'static str, label: &str, def: Value, widget: Widget, visible: bool) {
        let value = if let Some(v) = self.values.get(id) {
            self.defaults.entry(id).or_insert(def);
            v.clone()
        } else {
            self.seed(id, def)
        };
        let (w, kind, choices, range, subtitle) = match widget {
            Widget::Choice(c) => ("choice", "string", Some(c), None, None),
            Widget::IntChoice(c) => ("choice", "integer", Some(c), None, None),
            Widget::Toggle => ("toggle", "boolean", None, None, None),
            Widget::Num(r, s) => (
                "number",
                "integer",
                None,
                Some(r),
                s.map(|s| text(s).into_owned()),
            ),
        };
        let subtitle = if id == "file_type" && self.values["kind"] == "timeline" {
            let hint = if value == "edl" {
                "Picture cuts only. Enable one video track. Audio and effects are omitted."
            } else {
                "Exports cuts and links to local media. Effects, titles, captions and nested sequences are omitted."
            };
            Some(text(hint).into_owned())
        } else {
            subtitle
        };
        let enabled = choices.as_ref().is_none_or(|c| c.len() > 1)
            && (self.audio_enabled || self.group != "Audio" || id == "include_audio");
        self.fields.push(Field {
            id,
            label: text(label).into_owned(),
            group: text(self.group).into_owned(),
            widget: w,
            kind,
            value,
            visible,
            enabled,
            choices,
            range,
            subtitle,
        });
    }
}

macro_rules! push_fields {
    ($f:expr; $( @group $g:literal; $( $id:literal, $lbl:literal, $def:expr, $w:expr, $vis:expr );* $(;)? )*) => {{
        $(
            $f.group = $g;
            $( $f.add($id, $lbl, json!($def), $w, $vis); )*
        )*
    }};
}

fn build_schema(
    project: &Project,
    encoders: &Encoders,
    input: Option<&Value>,
) -> (Map<String, Value>, Map<String, Value>, Vec<Field>, String) {
    let backend = encoders.default_encoder();
    let has_nv = encoders
        .formats()
        .iter()
        .any(|e| e.kind() == EncoderKind::Nvenc);
    let has_hw = encoders.formats().iter().any(|e| e.format().hardware);
    let media = backend.is_mediacodec();
    let fo = FormatOptions::default();

    let mut f = Form {
        input: input.and_then(Value::as_object),
        defaults: Map::new(),
        values: Map::new(),
        group: "Export",
        audio_enabled: true,
        fields: Vec::new(),
    };
    for (id, def) in [
        ("kind", json!("video")),
        ("container", json!(ExportContainer::Mp4)),
        ("audio_format", json!(AudioFormat::default().extension())),
        ("subtitle_format", json!(CaptionFormat::Srt.extension())),
        ("video_codec", json!(backend.format().value)),
        (
            "prores_profile",
            json!(FormatOptions::default().prores_profile),
        ),
        (
            "rate_control",
            json!(if media {
                "variable_bitrate"
            } else {
                "constant_qp"
            }),
        ),
        ("max_bitrate_kbps", json!(0)),
        ("b_frames", json!(if media { 0 } else { 2 })),
        ("include_audio", json!(true)),
        ("audio_encoder", json!(super::ExportAudioEncoder::default())),
        ("audio_sample_rate", json!(DEFAULT_AUDIO_SAMPLE_RATE)),
        ("audio_bitrate_kbps", json!(DEFAULT_AUDIO_BITRATE_KBPS)),
        ("fps", json!(project.fps.to_string())),
        ("subtitle_tracks", json!("merge")),
        ("include_subtitles", json!(false)),
    ] {
        f.seed(id, def);
    }
    if has_nv {
        f.seed("tuning", json!("high_quality"));
    }

    let req = f.values["video_codec"]
        .as_str()
        .and_then(|v| encoders.resolve(v));
    let ft = f
        .input
        .and_then(|i| i.get("file_type"))
        .and_then(Value::as_str)
        .and_then(|sel| file_types(encoders).find(|(_, _, ext, _)| *ext == sel));
    if let Some((kind, setting, ext, _)) = ft {
        f.set("kind", kind);
        f.set(setting, ext);
    }
    let has_c = ft.is_some_and(|(_, s, _, _)| s == "container")
        || f.input.and_then(|i| i.get("container")).is_some();
    let container = has_c
        .then(|| serde_json::from_value(f.values["container"].clone()).ok())
        .flatten()
        .unwrap_or_else(|| match req.map(VideoEncoder::codec) {
            Some(ExportVideoCodec::Gif) => ExportContainer::Gif,
            Some(ExportVideoCodec::Apng) => ExportContainer::Apng,
            Some(ExportVideoCodec::Vp8 | ExportVideoCodec::Vp9) => ExportContainer::Webm,
            Some(
                ExportVideoCodec::ProRes | ExportVideoCodec::Png | ExportVideoCodec::Animation,
            ) => ExportContainer::Mov,
            _ => ExportContainer::Mp4,
        });
    let selected =
        req.filter(|e| container.accepts(e.codec()))
            .unwrap_or_else(|| match container {
                ExportContainer::Mp4 | ExportContainer::Mkv => backend,
                ExportContainer::Mov => encoders.resolve("prores").unwrap_or(backend),
                ExportContainer::Webm => ["vp9", "vp8", "av1"]
                    .into_iter()
                    .find_map(|c| encoders.resolve(c))
                    .unwrap_or(VideoEncoder::Vp9),
                ExportContainer::Avi => VideoEncoder::Ffv1,
                ExportContainer::Apng => VideoEncoder::Apng,
                ExportContainer::Gif => VideoEncoder::Gif,
            });
    let (fmt, kind) = (selected.format(), selected.kind());
    let (nv, gif, h264) = (
        kind == EncoderKind::Nvenc,
        container == ExportContainer::Gif,
        fmt.codec == ExportVideoCodec::H264,
    );
    f.set("container", container);
    f.set("video_codec", fmt.value);

    let prores: ProResProfile = serde_json::from_value(f.values["prores_profile"].clone())
        .unwrap_or(FormatOptions::default().prores_profile);
    let web = kind == EncoderKind::WebCodecs;
    let rcs = super::rate_controls(selected);
    #[cfg(target_arch = "wasm32")]
    let mut configs: Vec<_> = encoders.1[fmt.ffmpeg]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    #[cfg(target_arch = "wasm32")]
    let rcs = if web && !configs.iter().any(|v| v["bitrateMode"] == "constant") {
        &rcs[..1]
    } else if web && !configs.iter().any(|v| v["bitrateMode"] == "variable") {
        &rcs[1..]
    } else {
        rcs
    };
    let ctrl = rcs
        .iter()
        .find(|m| f.values["rate_control"] == json!(m.id))
        .or_else(|| rcs.first());
    let rate = ctrl.map_or(ExportRateControl::VariableBitrate, |m| m.id);
    f.set("rate_control", rate);
    let (target_br, peak_min, quality) = (
        ctrl.is_some_and(|m| m.target_bitrate),
        ctrl.and_then(|m| m.peak_bitrate_min),
        ctrl.and_then(|m| m.quality),
    );
    if peak_min.is_some_and(|m| m > 0) && f.values["max_bitrate_kbps"] == 0 {
        f.set("max_bitrate_kbps", DEFAULT_VIDEO_BITRATE_KBPS);
    }

    let audio_only = f.values["kind"] == "audio";
    let audio_codecs = if audio_only {
        AudioFormat::ALL
            .into_iter()
            .find(|af| f.values["audio_format"] == af.extension())
            .unwrap_or_default()
            .audio_codecs()
    } else {
        container.audio_codecs()
    };
    let avail: Vec<_> = audio_codecs
        .iter()
        .copied()
        .filter(|c| c.available())
        .collect();
    let codec = avail
        .iter()
        .copied()
        .find(|c| f.values["audio_encoder"] == json!(c))
        .or_else(|| avail.first().copied());
    f.set("audio_encoder", codec);
    if codec.is_none() {
        f.set("include_audio", false);
    }
    let srates = codec.map_or_else(Vec::new, AudioCodec::sample_rates);
    if !srates.iter().any(|r| f.values["audio_sample_rate"] == *r) {
        let fb = srates
            .iter()
            .find(|&&r| r == DEFAULT_AUDIO_SAMPLE_RATE)
            .or(srates.first())
            .copied()
            .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE);
        f.set("audio_sample_rate", fb);
    }
    let abr = codec.and_then(AudioCodec::bitrate);
    if let Some(AudioBitrate::Range([min, max, _])) = abr
        && !f.values["audio_bitrate_kbps"]
            .as_u64()
            .is_some_and(|v| (u64::from(min)..=u64::from(max)).contains(&v))
    {
        f.set("audio_bitrate_kbps", DEFAULT_AUDIO_BITRATE_KBPS);
    }
    if has_hw {
        f.seed("profile", json!("main"));
        if h264 {
            f.set("profile", "main");
        }
    }
    let h264_nv = nv && h264;
    if h264_nv && f.values["tuning"] == "ultra_high_quality" {
        f.set("tuning", "high_quality");
    }
    let no_b = web
        || rcs.is_empty()
        || matches!(
            selected,
            VideoEncoder::Vp8 | VideoEncoder::Vp9 | VideoEncoder::Av1
        )
        || selected.is_mediacodec();
    if no_b {
        f.set("b_frames", 0);
    } else if kind == EncoderKind::Vaapi && f.values["b_frames"].as_u64().is_some_and(|v| v > 2) {
        f.set("b_frames", 2);
    }
    let subs = crate::captions::exportable_tracks(project).take(2).count();
    if subs == 0 || container.subtitle_codec().is_none() {
        f.set("include_subtitles", false);
    }
    if subs < 2 {
        f.set("subtitle_tracks", "merge");
    }
    let ext = match f.values["kind"].as_str() {
        Some("timeline") => ft.map_or("", |(_, _, ext, _)| ext),
        Some("audio") => f.values["audio_format"]
            .as_str()
            .unwrap_or(AudioFormat::default().extension()),
        Some("captions") => f.values["subtitle_format"]
            .as_str()
            .unwrap_or(CaptionFormat::Srt.extension()),
        _ => extension_for_container(container),
    }
    .to_owned();
    f.defaults.insert(
        "file_type".into(),
        json!(extension_for_container(ExportContainer::Mp4)),
    );
    f.set("file_type", &ext);

    let video = f.values["kind"] == "video";
    let video_audio = video && codec.is_some();
    let audio_vis = (audio_only || video_audio) && codec.is_some();
    f.audio_enabled = audio_only || f.values["include_audio"] == true;
    let low_q = Some("Lower values are higher quality");
    let qr = |n, lo, hi| match quality {
        Some((k, [a, b])) if k == n => [a, b, 1],
        _ => [lo, hi, 1],
    };
    let qv = |n| video && quality.is_some_and(|(k, _)| k == n);
    let ft_c = file_types(encoders)
        .map(|(_, _, e, l)| ch(e, text(l)))
        .collect();
    let vc_c = encoders
        .formats()
        .iter()
        .filter(|e| container.accepts(e.codec()))
        .map(|e| {
            let x = e.format();
            ch(x.value, text(x.label))
        })
        .collect();
    let rc_c = rcs.iter().map(|m| ch(m.id, text(m.label))).collect();
    let pk_sub = Some(if peak_min == Some(0) {
        "Kbps (0 for no maximum)"
    } else {
        "Maximum bitrate in kbps"
    });
    let (v_nv, v_nv_nl) = (
        video && nv,
        video && nv && rate != ExportRateControl::Lossless,
    );

    use Widget::*;
    push_fields!(f;
        @group "Export";
        "file_type", "File type", &ext, Choice(ft_c), true;
        "video_codec", "Video codec", backend.format().value, Choice(vc_c), video;
        @group "Encoder settings";
        "prores_profile", "ProRes profile", ProResProfile::Hq, Choice(opts(PRORES, true)), video && selected == VideoEncoder::ProRes;
        "gif_palette_colors", "Palette colors", fo.gif_palette_colors, Num([2, 256, 1], None), video && gif;
        "rate_control", "Rate Control", "constant_qp", Choice(rc_c), video && !rcs.is_empty();
        "bitrate_kbps", "Video Bitrate", DEFAULT_VIDEO_BITRATE_KBPS, Num([50, 250_000, 50], Some("Target bitrate in kbps")), video && !gif && target_br;
        "max_bitrate_kbps", "Max Video Bitrate", 0, Num([peak_min.unwrap_or(50), 250_000, 50], pk_sub), video && peak_min.is_some();
        "target_quality", "Target Quality", DEFAULT_CONSTANT_QP, Num(qr("target_quality", 1, MAX_CONSTANT_QP), low_q), qv("target_quality");
        "crf", "CRF", DEFAULT_CONSTANT_QP, Num(qr("crf", 0, 63), low_q), qv("crf");
        "constant_qp", "Constant QP", DEFAULT_CONSTANT_QP, Num(qr("constant_qp", 0, MAX_CONSTANT_QP), low_q), qv("constant_qp");
        "keyframe_interval_seconds", "Keyframe Interval", 0, Num([0, 10, 1], Some("Seconds; 0 lets the encoder choose")), video && !rcs.is_empty();
    );
    #[cfg(target_arch = "wasm32")]
    if web {
        let mode = if rate == ExportRateControl::ConstantBitrate {
            "constant"
        } else {
            "variable"
        };
        configs.retain(|v| v["bitrateMode"] == mode);
        for (key, label, options) in [
            (
                "hardwareAcceleration",
                "Acceleration",
                &[
                    ("no-preference", "Browser default"),
                    ("prefer-hardware", "Prefer hardware"),
                    ("prefer-software", "Prefer software"),
                ][..],
            ),
            (
                "latencyMode",
                "Latency mode",
                &[("quality", "Quality"), ("realtime", "Realtime")],
            ),
            (
                "webProfile",
                "H.264 profile",
                &[("high", "High"), ("main", "Main"), ("baseline", "Baseline")],
            ),
        ] {
            let mut choices = opts(options, true);
            choices.retain(|option| configs.iter().any(|v| v[key] == option.value));
            let Some(first) = choices.first() else {
                continue;
            };
            let default = json!(first.value);
            let value = f.seed(key, default.clone());
            if !configs.iter().any(|v| v[key] == value) {
                f.set(key, &default);
            }
            configs.retain(|v| v[key] == f.values[key]);
            f.add(key, label, default, Choice(choices), video);
        }
    }
    if has_nv {
        let mut t = opts(TUNINGS, true);
        if h264_nv {
            t.retain(|c| c.value != "ultra_high_quality");
        }
        push_fields!(f;
            @group "Encoder settings";
            "preset", "Preset", "p6", Choice(opts(PRESETS, true)), v_nv;
            "tuning", "Tuning", "high_quality", Choice(t), v_nv_nl;
            "multipass", "Multi Pass", "quarter_resolution", Choice(opts(MULTIPASS, true)), v_nv && (target_br || peak_min.is_some());
        );
    }
    if has_hw {
        push_fields!(f;
            @group "Encoder settings";
            "profile", "Profile", "main", Choice(opts(&[("main", "Main"), ("main10", "Main10")], false)), video && fmt.hardware && !selected.is_mediacodec() && !h264;
        );
    }
    #[cfg(target_os = "macos")]
    {
        let vt_h264 = video && fmt.hardware && h264;
        push_fields!(f;
            @group "Encoder settings";
            "videotoolbox_h264_profile", "Profile", "high", Choice(opts(&[("baseline", "Baseline"), ("main", "Main"), ("high", "High")], false)), vt_h264;
            "videotoolbox_cabac", "Use CABAC", true, Toggle, vt_h264;
            "prioritize_speed", "Prioritize speed", false, Toggle, video && fmt.hardware;
            "power_efficient", "Power efficiency", false, Toggle, video && fmt.hardware;
            "spatial_aq", "Spatial AQ", false, Toggle, video && fmt.hardware;
            "max_reference_frames", "Max refs (0 = auto)", 0, Num([0, 16, 1], None), video && fmt.hardware;
        );
    }
    if has_nv {
        push_fields!(f;
            @group "Encoder settings";
            "look_ahead", "Look-ahead", true, Toggle, v_nv;
            "adaptive_quantization", "Adaptive Quantization", true, Toggle, v_nv_nl;
        );
    }
    let b_max = if kind == EncoderKind::Vaapi { 2 } else { 16 };
    let has_b = f.values["b_frames"].as_u64().is_some_and(|v| v > 0);
    f.add(
        "b_frames",
        "B Frames",
        json!(2),
        Num([0, b_max, 1], None),
        video && !no_b,
    );
    if has_nv {
        f.add(
            "b_frame_as_reference",
            "B Frame as Reference",
            json!(false),
            Toggle,
            v_nv && has_b,
        );
    }

    let ac_c = avail.iter().map(|c| ch(c, text(c.label()))).collect();
    let sr_c = srates
        .iter()
        .map(|r| ch(r.to_string(), format!("{r} Hz")))
        .collect();
    let ab_r = match abr {
        Some(AudioBitrate::Range(r)) => r,
        _ => [32, 512, 8],
    };
    let ab_c = match abr {
        Some(AudioBitrate::Choices(cs)) => cs
            .iter()
            .map(|r| ch(r.to_string(), format!("{r} kbps")))
            .collect(),
        _ => Vec::new(),
    };
    let mut fps_c: Vec<_> = frame_rates(project.fps)
        .into_iter()
        .map(|(v, l)| ch(v.to_string(), l))
        .collect();
    if let Some(sel) = f.values["fps"].as_str()
        && !fps_c.iter().any(|c| c.value == sel)
    {
        let label = sel
            .parse::<panko_core::Fraction>()
            .ok()
            .filter(|r| panko_core::fraction_is_finite(*r) && *r > panko_core::Fraction::from(0u8))
            .map(|r| {
                frame_rates(r)
                    .into_iter()
                    .find(|(v, _)| *v == r)
                    .expect("exact rate")
                    .1
            })
            .unwrap_or_else(|| sel.to_owned());
        fps_c.push(ch(sel, label));
    }
    push_fields!(f;
        @group "Audio";
        "include_audio", "Include audio", true, Toggle, video_audio;
        "audio_encoder", "Audio Encoder", super::ExportAudioEncoder::default(), Choice(ac_c), audio_vis;
        "audio_sample_rate", "Audio Sample Rate", DEFAULT_AUDIO_SAMPLE_RATE, IntChoice(sr_c), audio_vis;
        "opus_bitrate_mode", "Audio Rate Control", OpusBitrateMode::default(), Choice(opts(OPUS_MODES, true)), audio_vis && codec == Some(AudioCodec::Opus);
        "audio_bitrate_kbps", "Audio Bitrate", DEFAULT_AUDIO_BITRATE_KBPS, Num(ab_r, Some("Kbps")), audio_vis && matches!(abr, Some(AudioBitrate::Range(_)));
        "audio_bitrate_choice", "Audio Bitrate", DEFAULT_AUDIO_BITRATE_KBPS, IntChoice(ab_c), audio_vis && matches!(abr, Some(AudioBitrate::Choices(_)));
        @group "Output";
        "fps", "Frame rate", project.fps.to_string(), Choice(fps_c), video;
        "background_alpha", "Background Alpha", 0, Num([0, 255, 1], Some("Values below 128 are transparent in GIF output")), video && gif;
        "transparent_background", "Transparent background", false, Toggle, video && !gif && !web && transparency(container, fmt.codec, prores);
        "loop_animation", "Loop animation", fo.loop_animation, Toggle, video && matches!(container, ExportContainer::Gif | ExportContainer::Apng);
        @group "Subtitles";
        "subtitle_tracks", "Tracks", "merge", Choice(opts(SUB_TRACKS, true)), f.values["kind"] == "captions" && subs > 1;
        "include_subtitles", "Include subtitles", false, Toggle, video && container.subtitle_codec().is_some() && subs != 0;
    );

    (f.defaults, f.values, f.fields, ext)
}

pub fn schema(project: &Project, encoders: &Encoders, input: Option<&Value>) -> Value {
    let (defaults, values, fields, ext) = build_schema(project, encoders, input);
    let groups: Vec<_> = ["Export", "Encoder settings", "Audio", "Output", "Subtitles"]
        .into_iter()
        .map(|g| {
            let label = text(g);
            let visible = fields
                .iter()
                .any(|x| x.group == label.as_ref() && x.visible);
            json!({"label": label, "visible": visible})
        })
        .collect();
    json!({
        "title": text("Export"),
        "submit_label": text("Export"),
        "cancel_label": text("Cancel"),
        "filename": crate::output::default_filename(project, &ext),
        "defaults": defaults,
        "values": values,
        "groups": groups,
        "fields": fields,
    })
}

fn parse_field_value(kind: &str, label: &str, v: &Value) -> Result<Value, String> {
    Ok(match kind {
        "integer" => json!(
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .ok_or_else(|| format!("{label} must be a whole number"))?
        ),
        "boolean" => json!(
            v.as_bool()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .ok_or_else(|| format!("{label} requires a boolean"))?
        ),
        "string" => json!(v.as_str().ok_or_else(|| format!("{label} requires text"))?),
        _ => unreachable!("export field type"),
    })
}

pub(crate) fn normalize(
    project: &Project,
    encoders: &Encoders,
    input: &Value,
) -> Result<Value, String> {
    let request = input.get("values").unwrap_or(input);
    let input = request
        .as_object()
        .ok_or("Export settings must be an object")?;
    let (defaults, mut values, fields, _) = build_schema(project, encoders, Some(request));
    if values["kind"] == "video" {
        if let Some(c) = input.get("container") {
            serde_json::from_value::<ExportContainer>(c.clone())
                .map_err(|_| "Unknown video container")?;
        }
        if let Some(req) = input.get("video_codec") {
            let req = req
                .as_str()
                .and_then(|v| encoders.resolve(v))
                .ok_or("Selected video codec is unavailable")?;
            if values["video_codec"] != req.format().value {
                return Err("The video codec is incompatible with this container".into());
            }
        }
    }
    if (values["kind"] == "audio" || (values["kind"] == "video" && values["include_audio"] == true))
        && let Some(codec) = input.get("audio_encoder")
        && *codec != values["audio_encoder"]
    {
        return Err("The selected audio codec is unavailable for this container".into());
    }
    for (id, value) in input {
        if matches!(
            id.as_str(),
            "op" | "project_path"
                | "video_codec"
                | "kind"
                | "container"
                | "audio_format"
                | "subtitle_format"
        ) {
            continue;
        }
        let field = fields
            .iter()
            .find(|f| f.id == id.as_str())
            .ok_or_else(|| format!("This encoder does not support export field {id}"))?;
        if !field.visible || !field.enabled {
            if field.kind == "integer" && !values[id].is_u64() {
                values.insert(id.clone(), defaults[id].clone());
            }
            continue;
        }
        let value = parse_field_value(field.kind, &field.label, value)?;
        if let Some([min, max, _]) = field.range {
            let n = value.as_u64().expect("integer field");
            if n < u64::from(min) || n > u64::from(max) {
                return Err(format!("{} is outside its supported range", field.label));
            }
        }
        if id != "fps"
            && let Some(choices) = &field.choices
        {
            let sel = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            if !choices.iter().any(|c| c.value == sel) {
                return Err(format!("{} is unavailable", field.label));
            }
        }
        values.insert(id.clone(), value);
    }
    if let Some(field) = fields
        .iter()
        .find(|f| f.id == "audio_bitrate_choice" && f.visible && f.enabled)
    {
        let key = if input.contains_key("audio_bitrate_choice") {
            "audio_bitrate_choice"
        } else {
            "audio_bitrate_kbps"
        };
        let bitrate = values[key].as_u64().ok_or("Invalid audio bitrate")?;
        let selected = bitrate.to_string();
        if !field
            .choices
            .as_ref()
            .expect("choices")
            .iter()
            .any(|c| c.value == selected)
        {
            return Err("The selected audio bitrate is unavailable".into());
        }
        values.insert("audio_bitrate_kbps".into(), json!(bitrate));
    }
    Ok(Value::Object(values))
}
