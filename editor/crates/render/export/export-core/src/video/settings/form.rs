use super::{
    DEFAULT_AUDIO_BITRATE_KBPS, DEFAULT_AUDIO_SAMPLE_RATE, DEFAULT_CONSTANT_QP,
    DEFAULT_VIDEO_BITRATE_KBPS, Encoders, ExportContainer, ExportRateControl, FormatOptions,
    MAX_CONSTANT_QP, ProResProfile, VideoEncoder, frame_rates, transparency,
};
use crate::{
    audio::{Bitrate as AudioBitrate, Codec as AudioCodec, Format as AudioFormat, OpusBitrateMode},
    video::extension_for_container,
};
use serde::Serialize;
use serde_json::{Value, json};
use shrimply_caption_export_core::CaptionFormat;
use shrimply_i18n::text;
use shrimply_project_document::project::Project;

fn file_types(
    encoders: &Encoders,
) -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)> {
    ExportContainer::ALL
        .into_iter()
        .filter(|container| {
            encoders
                .formats()
                .iter()
                .any(|encoder| container.accepts(encoder.codec()))
        })
        .map(|c| ("video", "container", extension_for_container(c), c.label()))
        .chain(
            AudioFormat::ALL
                .into_iter()
                .filter(|f| f.audio_codecs().iter().any(|c| c.available()))
                .map(|f| ("audio", "audio_format", f.extension(), f.label())),
        )
        .chain(
            CaptionFormat::ALL
                .into_iter()
                .map(|f| ("captions", "subtitle_format", f.extension(), f.label())),
        )
}

fn field(id: &str, label: &str, group: &str, mut widget: Value, value: Value) -> Value {
    widget["id"] = json!(id);
    widget["label"] = json!(text(label));
    widget["group"] = json!(text(group));
    widget["value"] = value;
    widget
}

fn choice(id: &str, label: &str, group: &str, choices: Option<Value>, value: Value) -> Value {
    let mut widget = json!({"widget": "choice", "type": "string"});
    if let Some(choices) = choices {
        widget["choices"] = choices;
    }
    field(id, label, group, widget, value)
}

fn opt_list<V: Serialize>(items: &[(V, &str)], translate: bool) -> Value {
    json!(
        items
            .iter()
            .map(|(v, l)| json!({"value": v, "label": if translate { text(l).into_owned() } else { (*l).to_owned() }}))
            .collect::<Vec<_>>()
    )
}

fn toggle(id: &str, label: &str, group: &str, value: bool) -> Value {
    field(
        id,
        label,
        group,
        json!({"widget": "toggle", "type": "boolean"}),
        json!(value),
    )
}

fn number(
    id: &str,
    label: &str,
    group: &str,
    range: [u32; 3],
    subtitle: Option<&str>,
    value: impl Serialize,
) -> Value {
    let mut widget = json!({"widget": "number", "type": "integer", "range": range});
    if let Some(subtitle) = subtitle {
        widget["subtitle"] = json!(text(subtitle));
    }
    field(id, label, group, widget, json!(value))
}

fn fields(project: &Project, encoders: &Encoders) -> Vec<Value> {
    let backend = encoders.default_encoder();
    let nvenc = encoders.formats().iter().any(|e| e.is_nvenc());
    let media = backend.is_mediacodec();
    let rates: Vec<_> = frame_rates(project.fps)
        .into_iter()
        .map(|(v, l)| json!({"value": v.to_string(), "label": l}))
        .collect();
    let file_choices: Vec<_> = file_types(encoders)
        .map(|(_, _, ext, label)| json!({"value": ext, "label": text(label)}))
        .collect();
    let codec_choices: Vec<_> = encoders
        .formats()
        .iter()
        .map(|e| {
            let f = e.format();
            json!({"value": f.value, "label": text(f.label)})
        })
        .collect();
    let mut fields = vec![
        choice(
            "file_type",
            "File type",
            "Export",
            Some(json!(file_choices)),
            json!(extension_for_container(ExportContainer::Mp4)),
        ),
        choice(
            "subtitle_tracks",
            "Tracks",
            "Subtitles",
            Some(opt_list(
                &[
                    ("merge", "Merge into one file"),
                    ("separate", "Export each track separately"),
                ],
                true,
            )),
            json!("merge"),
        ),
        choice(
            "video_codec",
            "Video codec",
            "Export",
            Some(json!(codec_choices)),
            json!(backend.format().value),
        ),
        toggle("include_audio", "Include audio", "Audio", true),
        toggle("include_subtitles", "Include subtitles", "Subtitles", false),
        choice(
            "rate_control",
            "Rate Control",
            "Encoder settings",
            None,
            json!(if media {
                "variable_bitrate"
            } else {
                "constant_qp"
            }),
        ),
        number(
            "bitrate_kbps",
            "Video Bitrate",
            "Encoder settings",
            [50, 250000, 50],
            Some("Target bitrate in kbps"),
            DEFAULT_VIDEO_BITRATE_KBPS,
        ),
        number(
            "constant_qp",
            "Constant QP",
            "Encoder settings",
            [0, MAX_CONSTANT_QP, 1],
            Some("Lower values are higher quality"),
            DEFAULT_CONSTANT_QP,
        ),
        number(
            "keyframe_interval_seconds",
            "Keyframe Interval",
            "Encoder settings",
            [0, 10, 1],
            Some("Seconds; 0 lets the encoder choose"),
            0,
        ),
        number(
            "b_frames",
            "B Frames",
            "Encoder settings",
            [0, 16, 1],
            None,
            if media { 0 } else { 2 },
        ),
        choice(
            "fps",
            "Frame rate",
            "Output",
            Some(json!(rates)),
            json!(project.fps.to_string()),
        ),
        number(
            "background_alpha",
            "Background Alpha",
            "Output",
            [0, 255, 1],
            Some("Values below 128 are transparent in GIF output"),
            0,
        ),
        toggle(
            "transparent_background",
            "Transparent background",
            "Output",
            false,
        ),
        choice(
            "prores_profile",
            "ProRes profile",
            "Encoder settings",
            Some(json!([
                {"value": ProResProfile::Proxy, "label": "422 Proxy"},
                {"value": ProResProfile::Lt, "label": "422 LT"},
                {"value": ProResProfile::Standard, "label": "422"},
                {"value": ProResProfile::Hq, "label": "422 HQ"},
                {"value": ProResProfile::Rgba, "label": text("4444 (alpha)")},
                {"value": ProResProfile::RgbaXq, "label": text("4444 XQ (alpha)")}
            ])),
            json!(ProResProfile::default()),
        ),
        number(
            "gif_palette_colors",
            "Palette colors",
            "Encoder settings",
            [2, 256, 1],
            None,
            FormatOptions::default().gif_palette_colors,
        ),
        toggle(
            "loop_animation",
            "Loop animation",
            "Output",
            FormatOptions::default().loop_animation,
        ),
        choice(
            "audio_encoder",
            "Audio Encoder",
            "Audio",
            None,
            json!(super::ExportAudioEncoder::default()),
        ),
        field(
            "audio_sample_rate",
            "Audio Sample Rate",
            "Audio",
            json!({"widget": "choice", "type": "integer"}),
            json!(DEFAULT_AUDIO_SAMPLE_RATE),
        ),
        number(
            "audio_bitrate_kbps",
            "Audio Bitrate",
            "Audio",
            [32, 512, 8],
            Some("Kbps"),
            DEFAULT_AUDIO_BITRATE_KBPS,
        ),
        field(
            "audio_bitrate_choice",
            "Audio Bitrate",
            "Audio",
            json!({"widget": "choice", "type": "integer", "choices": []}),
            json!(DEFAULT_AUDIO_BITRATE_KBPS),
        ),
        choice(
            "opus_bitrate_mode",
            "Audio Rate Control",
            "Audio",
            Some(opt_list(
                &[
                    (OpusBitrateMode::Variable, "Variable Bitrate (VBR)"),
                    (OpusBitrateMode::Constrained, "Constrained VBR"),
                    (OpusBitrateMode::Constant, "Constant Bitrate (CBR)"),
                ],
                true,
            )),
            json!(OpusBitrateMode::default()),
        ),
        number(
            "max_bitrate_kbps",
            "Max Video Bitrate",
            "Encoder settings",
            [50, 250000, 50],
            Some("Maximum bitrate in kbps"),
            0,
        ),
        number(
            "crf",
            "CRF",
            "Encoder settings",
            [0, 63, 1],
            Some("Lower values are higher quality"),
            DEFAULT_CONSTANT_QP,
        ),
        number(
            "target_quality",
            "Target Quality",
            "Encoder settings",
            [1, MAX_CONSTANT_QP, 1],
            Some("Lower values are higher quality"),
            DEFAULT_CONSTANT_QP,
        ),
    ];
    if encoders.formats().iter().any(|e| e.format().hardware) {
        fields.push(choice(
            "profile",
            "Profile",
            "Encoder settings",
            Some(opt_list(&[("main", "Main"), ("main10", "Main10")], false)),
            json!("main"),
        ));
    }
    if nvenc {
        fields.extend([
            choice(
                "preset",
                "Preset",
                "Encoder settings",
                Some(opt_list(
                    &[
                        ("p1", "P1: Fastest (Lowest Quality)"),
                        ("p2", "P2: Faster (Lower Quality)"),
                        ("p3", "P3: Fast (Low Quality)"),
                        ("p4", "P4: Medium (Medium Quality)"),
                        ("p5", "P5: Slow (Good Quality)"),
                        ("p6", "P6: Slower (Better Quality)"),
                        ("p7", "P7: Slowest (Best Quality)"),
                    ],
                    true,
                )),
                json!("p6"),
            ),
            choice(
                "tuning",
                "Tuning",
                "Encoder settings",
                Some(opt_list(
                    &[
                        ("ultra_high_quality", "Ultra High Quality"),
                        ("high_quality", "High Quality"),
                        ("low_latency", "Low Latency"),
                        ("ultra_low_latency", "Ultra Low Latency"),
                    ],
                    true,
                )),
                json!("high_quality"),
            ),
            choice(
                "multipass",
                "Multi Pass",
                "Encoder settings",
                Some(opt_list(
                    &[
                        ("single_pass", "Single Pass"),
                        ("quarter_resolution", "Two Passes (Quarter Resolution)"),
                        ("full_resolution", "Two Passes (Full Resolution)"),
                    ],
                    true,
                )),
                json!("quarter_resolution"),
            ),
            toggle("look_ahead", "Look-ahead", "Encoder settings", true),
            toggle(
                "adaptive_quantization",
                "Adaptive Quantization",
                "Encoder settings",
                true,
            ),
            toggle(
                "b_frame_as_reference",
                "B Frame as Reference",
                "Encoder settings",
                false,
            ),
        ]);
    }
    #[cfg(target_os = "macos")]
    fields.extend([
        choice(
            "videotoolbox_h264_profile",
            "Profile",
            "Encoder settings",
            Some(opt_list(
                &[("baseline", "Baseline"), ("main", "Main"), ("high", "High")],
                false,
            )),
            json!("high"),
        ),
        toggle("videotoolbox_cabac", "Use CABAC", "Encoder settings", true),
        toggle(
            "prioritize_speed",
            "Prioritize speed",
            "Encoder settings",
            false,
        ),
        toggle(
            "power_efficient",
            "Power efficiency",
            "Encoder settings",
            false,
        ),
        toggle("spatial_aq", "Spatial AQ", "Encoder settings", false),
        number(
            "max_reference_frames",
            "Max refs (0 = auto)",
            "Encoder settings",
            [0, 16, 1],
            None,
            0,
        ),
    ]);
    const ORDER: &[&str] = &[
        "file_type",
        "video_codec",
        "prores_profile",
        "gif_palette_colors",
        "rate_control",
        "bitrate_kbps",
        "max_bitrate_kbps",
        "target_quality",
        "crf",
        "constant_qp",
        "keyframe_interval_seconds",
        "preset",
        "tuning",
        "multipass",
        "profile",
        "videotoolbox_h264_profile",
        "videotoolbox_cabac",
        "prioritize_speed",
        "power_efficient",
        "spatial_aq",
        "max_reference_frames",
        "look_ahead",
        "adaptive_quantization",
        "b_frames",
        "b_frame_as_reference",
        "include_audio",
        "audio_encoder",
        "audio_sample_rate",
        "opus_bitrate_mode",
        "audio_bitrate_kbps",
        "audio_bitrate_choice",
        "fps",
        "background_alpha",
        "transparent_background",
        "loop_animation",
        "subtitle_tracks",
        "include_subtitles",
    ];
    fields.sort_by_key(|f| {
        ORDER
            .iter()
            .position(|id| f["id"] == *id)
            .expect("ordered export field")
    });
    fields
}

pub fn schema(project: &Project, encoders: &Encoders, input: Option<&Value>) -> Value {
    let mut fields = fields(project, encoders);
    let mut defaults: serde_json::Map<String, Value> = fields
        .iter()
        .map(|f| {
            (
                f["id"].as_str().expect("field id").to_owned(),
                f["value"].clone(),
            )
        })
        .collect();
    defaults.extend([
        ("kind".into(), json!("video")),
        ("container".into(), json!(ExportContainer::Mp4)),
        (
            "audio_format".into(),
            json!(AudioFormat::default().extension()),
        ),
        (
            "subtitle_format".into(),
            json!(CaptionFormat::Srt.extension()),
        ),
    ]);
    let mut values = Value::Object(defaults.clone());
    if let Some(input) = input.and_then(Value::as_object) {
        for (key, value) in input {
            if let Some(field) = values.get_mut(key) {
                *field = if field.is_u64()
                    && let Some(number) = value.as_str().and_then(|v| v.parse::<u64>().ok())
                {
                    json!(number)
                } else {
                    value.clone()
                };
            }
        }
    }
    if let Some(selected) = values["fps"].as_str()
        && let Some(field) = fields.iter_mut().find(|f| f["id"] == "fps")
    {
        let choices = field["choices"].as_array_mut().expect("frame rate choices");
        if !choices.iter().any(|c| c["value"] == selected) {
            let label = selected
                .parse::<panko_core::Fraction>()
                .ok()
                .filter(|r| {
                    panko_core::fraction_is_finite(*r) && *r > panko_core::Fraction::from(0u8)
                })
                .map(|r| {
                    frame_rates(r)
                        .into_iter()
                        .find(|(v, _)| *v == r)
                        .expect("exact rate")
                        .1
                })
                .unwrap_or_else(|| selected.to_owned());
            choices.push(json!({"value": selected, "label": label}));
        }
    }
    let requested = values["video_codec"]
        .as_str()
        .and_then(|v| encoders.resolve(v));
    let file_type = input
        .and_then(|i| i.get("file_type"))
        .and_then(Value::as_str)
        .and_then(|sel| file_types(encoders).find(|(_, _, ext, _)| *ext == sel));
    if let Some((kind, setting, extension, _)) = file_type {
        values["kind"] = json!(kind);
        values[setting] = json!(extension);
    }
    let container = (file_type.is_some_and(|(_, setting, _, _)| setting == "container")
        || input.and_then(|i| i.get("container")).is_some())
    .then(|| &values["container"])
    .and_then(|v| serde_json::from_value(v.clone()).ok())
    .unwrap_or_else(|| match requested.map(VideoEncoder::codec) {
        Some(super::ExportVideoCodec::Gif) => ExportContainer::Gif,
        Some(super::ExportVideoCodec::Apng) => ExportContainer::Apng,
        Some(super::ExportVideoCodec::Vp8 | super::ExportVideoCodec::Vp9) => ExportContainer::Webm,
        Some(
            super::ExportVideoCodec::ProRes
            | super::ExportVideoCodec::Png
            | super::ExportVideoCodec::Animation,
        ) => ExportContainer::Mov,
        _ => ExportContainer::Mp4,
    });
    let selected = requested
        .filter(|e| container.accepts(e.codec()))
        .unwrap_or_else(|| match container {
            ExportContainer::Mp4 | ExportContainer::Mkv => encoders.default_encoder(),
            ExportContainer::Mov => encoders
                .resolve("prores")
                .unwrap_or_else(|| encoders.default_encoder()),
            ExportContainer::Webm => ["vp9", "vp8", "av1"]
                .into_iter()
                .find_map(|c| encoders.resolve(c))
                .unwrap_or(VideoEncoder::Vp9),
            ExportContainer::Avi => VideoEncoder::Ffv1,
            ExportContainer::Apng => VideoEncoder::Apng,
            ExportContainer::Gif => VideoEncoder::Gif,
        });
    let format = selected.format();
    values["container"] = json!(container);
    values["video_codec"] = json!(format.value);
    let gif = container == ExportContainer::Gif;
    let profile = serde_json::from_value(values["prores_profile"].clone()).unwrap_or_default();
    let rate_controls = super::rate_controls(selected);
    let control = rate_controls
        .iter()
        .find(|m| values["rate_control"] == json!(m.id))
        .or_else(|| rate_controls.first());
    let rate = control.map_or(ExportRateControl::VariableBitrate, |m| m.id);
    values["rate_control"] = json!(rate);
    let target_bitrate = control.is_some_and(|m| m.target_bitrate);
    let peak_bitrate_min = control.and_then(|m| m.peak_bitrate_min);
    let quality = control.and_then(|m| m.quality);
    if peak_bitrate_min.is_some_and(|min| min > 0) && values["max_bitrate_kbps"] == 0 {
        values["max_bitrate_kbps"] = json!(DEFAULT_VIDEO_BITRATE_KBPS);
    }
    let audio_only = values["kind"] == "audio";
    let audio_codecs = if audio_only {
        AudioFormat::ALL
            .into_iter()
            .find(|f| values["audio_format"] == f.extension())
            .unwrap_or_default()
            .audio_codecs()
    } else {
        container.audio_codecs()
    };
    let available: Vec<_> = audio_codecs
        .iter()
        .copied()
        .filter(|c| c.available())
        .collect();
    let codec = available
        .iter()
        .copied()
        .find(|c| values["audio_encoder"] == json!(c))
        .or_else(|| available.first().copied());
    let audio: Vec<_> = available
        .iter()
        .map(|c| json!({"value": c, "label": text(c.label())}))
        .collect();
    values["audio_encoder"] = json!(codec);
    if codec.is_none() {
        values["include_audio"] = json!(false);
    }
    let rates = codec.map_or_else(Vec::new, AudioCodec::sample_rates);
    if !rates.iter().any(|r| values["audio_sample_rate"] == *r) {
        values["audio_sample_rate"] = json!(
            rates
                .iter()
                .find(|r| **r == DEFAULT_AUDIO_SAMPLE_RATE)
                .or_else(|| rates.first())
                .copied()
                .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE)
        );
    }
    let audio_bitrate = codec.and_then(AudioCodec::bitrate);
    if let Some(AudioBitrate::Range([min, max, _])) = audio_bitrate
        && !values["audio_bitrate_kbps"]
            .as_u64()
            .is_some_and(|v| (u64::from(min)..=u64::from(max)).contains(&v))
    {
        values["audio_bitrate_kbps"] = json!(DEFAULT_AUDIO_BITRATE_KBPS);
    }
    if format.codec == super::ExportVideoCodec::H264 && values.get("profile").is_some() {
        values["profile"] = json!("main");
    }
    let h264_nvenc = selected.is_nvenc() && format.codec == super::ExportVideoCodec::H264;
    if h264_nvenc && values["tuning"] == "ultra_high_quality" {
        values["tuning"] = json!("high_quality");
    }
    if rate_controls.is_empty()
        || matches!(
            selected,
            VideoEncoder::Vp8 | VideoEncoder::Vp9 | VideoEncoder::Av1
        )
        || selected.is_mediacodec()
    {
        values["b_frames"] = json!(0);
    } else if selected.is_vaapi() && values["b_frames"].as_u64().is_some_and(|v| v > 2) {
        values["b_frames"] = json!(2);
    }
    let subtitle_tracks = shrimply_caption_export_core::exportable_tracks(project)
        .take(2)
        .count();
    if subtitle_tracks == 0 || container.subtitle_codec().is_none() {
        values["include_subtitles"] = json!(false);
    }
    if subtitle_tracks < 2 {
        values["subtitle_tracks"] = json!("merge");
    }
    let extension = match values["kind"].as_str() {
        Some("audio") => values["audio_format"]
            .as_str()
            .unwrap_or(AudioFormat::default().extension()),
        Some("captions") => values["subtitle_format"]
            .as_str()
            .unwrap_or(CaptionFormat::Srt.extension()),
        _ => extension_for_container(container),
    }
    .to_owned();
    values["file_type"] = json!(extension);
    let video = values["kind"] == "video";
    let video_audio = video && codec.is_some();
    let audio_settings = (audio_only || video_audio) && codec.is_some();
    let audio_enabled = audio_only || values["include_audio"] == true;
    for field in &mut fields {
        let id = field["id"].as_str().expect("field id").to_owned();
        field["value"] = values[&id].clone();
        match id.as_str() {
            "video_codec" => field["choices"]
                .as_array_mut()
                .expect("codec choices")
                .retain(|c| {
                    encoders
                        .resolve(c["value"].as_str().expect("codec"))
                        .is_some_and(|e| container.accepts(e.codec()))
                }),
            "rate_control" => {
                field["choices"] = json!(
                    rate_controls
                        .iter()
                        .map(|m| json!({"value": m.id, "label": text(m.label)}))
                        .collect::<Vec<_>>()
                );
            }
            "tuning" if h264_nvenc => field["choices"]
                .as_array_mut()
                .expect("NVENC tuning choices")
                .retain(|c| c["value"] != "ultra_high_quality"),
            "audio_encoder" => field["choices"] = json!(audio),
            "audio_sample_rate" => {
                field["choices"] = json!(
                    rates
                        .iter()
                        .map(|r| json!({"value": r.to_string(), "label": format!("{r} Hz")}))
                        .collect::<Vec<_>>()
                );
            }
            "audio_bitrate_kbps" => {
                if let Some(AudioBitrate::Range(range)) = audio_bitrate {
                    field["range"] = json!(range);
                }
            }
            "audio_bitrate_choice" => {
                if let Some(AudioBitrate::Choices(choices)) = audio_bitrate {
                    field["choices"] = json!(
                        choices
                            .iter()
                            .map(|r| json!({"value": r.to_string(), "label": format!("{r} kbps")}))
                            .collect::<Vec<_>>()
                    );
                }
            }
            "b_frames" if selected.is_vaapi() => field["range"][1] = json!(2),
            "max_bitrate_kbps" => {
                if let Some(min) = peak_bitrate_min {
                    field["range"][0] = json!(min);
                    if min == 0 {
                        field["subtitle"] = json!(text("Kbps (0 for no maximum)"));
                    }
                }
            }
            "constant_qp" | "crf" | "target_quality" => {
                if let Some((name, [min, max])) = quality
                    && id == name
                {
                    field["range"] = json!([min, max, 1]);
                }
            }
            _ => {}
        }
        field["visible"] = json!(match id.as_str() {
            "file_type" => true,
            "subtitle_tracks" => values["kind"] == "captions" && subtitle_tracks > 1,
            "fps" | "video_codec" => video,
            "background_alpha" | "gif_palette_colors" => video && gif,
            "loop_animation" =>
                video && matches!(container, ExportContainer::Gif | ExportContainer::Apng),
            "transparent_background" =>
                video && !gif && transparency(container, format.codec, profile),
            "prores_profile" => video && selected == VideoEncoder::ProRes,
            "rate_control" | "keyframe_interval_seconds" => video && !rate_controls.is_empty(),
            "include_audio" => video_audio,
            "include_subtitles" =>
                video && container.subtitle_codec().is_some() && subtitle_tracks != 0,
            "audio_encoder" | "audio_sample_rate" => audio_settings,
            "opus_bitrate_mode" => audio_settings && codec == Some(AudioCodec::Opus),
            "audio_bitrate_kbps" =>
                audio_settings && matches!(audio_bitrate, Some(AudioBitrate::Range(_))),
            "audio_bitrate_choice" =>
                audio_settings && matches!(audio_bitrate, Some(AudioBitrate::Choices(_))),
            "bitrate_kbps" => video && !gif && target_bitrate,
            "max_bitrate_kbps" => video && peak_bitrate_min.is_some(),
            "target_quality" | "constant_qp" | "crf" =>
                video && quality.is_some_and(|(name, _)| id == name),
            "tuning" | "adaptive_quantization" =>
                video && selected.is_nvenc() && rate != ExportRateControl::Lossless,
            "multipass" =>
                video && selected.is_nvenc() && (target_bitrate || peak_bitrate_min.is_some()),
            "b_frame_as_reference" =>
                video && selected.is_nvenc() && values["b_frames"].as_u64().is_some_and(|v| v > 0),
            "preset" | "look_ahead" => video && selected.is_nvenc(),
            "profile" =>
                video
                    && format.hardware
                    && !selected.is_mediacodec()
                    && format.codec != super::ExportVideoCodec::H264,
            "videotoolbox_h264_profile" | "videotoolbox_cabac" =>
                video && format.hardware && format.codec == super::ExportVideoCodec::H264,
            "prioritize_speed" | "power_efficient" | "spatial_aq" | "max_reference_frames" =>
                video && format.hardware,
            "b_frames" =>
                video
                    && !rate_controls.is_empty()
                    && !selected.is_mediacodec()
                    && !matches!(
                        selected,
                        VideoEncoder::Vp8 | VideoEncoder::Vp9 | VideoEncoder::Av1
                    ),
            _ => video && !gif,
        });
        field["enabled"] = json!(
            field["choices"].as_array().is_none_or(|c| c.len() > 1)
                && (audio_enabled
                    || !matches!(
                        id.as_str(),
                        "audio_encoder"
                            | "audio_sample_rate"
                            | "opus_bitrate_mode"
                            | "audio_bitrate_kbps"
                            | "audio_bitrate_choice"
                    ))
        );
    }
    let groups: Vec<_> = ["Export", "Encoder settings", "Audio", "Output", "Subtitles"]
        .into_iter()
        .map(|group| {
            let label = text(group);
            json!({"label": label, "visible": fields.iter().any(|f| f["group"] == label.as_ref() && f["visible"] == true)})
        })
        .collect();
    json!({
        "title": text("Export"),
        "submit_label": text("Export"),
        "cancel_label": text("Cancel"),
        "filename": crate::output::default_filename(project, &extension),
        "defaults": defaults,
        "values": values,
        "groups": groups,
        "fields": fields,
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
    let schema = schema(project, encoders, Some(request));
    let fields = schema["fields"].as_array().expect("export fields");
    let mut values = schema["values"].as_object().expect("export values").clone();
    if values["kind"] == "video" {
        if let Some(container) = input.get("container") {
            serde_json::from_value::<ExportContainer>(container.clone())
                .map_err(|_| "Unknown video container")?;
        }
        if let Some(requested) = input.get("video_codec") {
            let requested = requested
                .as_str()
                .and_then(|v| encoders.resolve(v))
                .ok_or("Selected video codec is unavailable")?;
            if values["video_codec"] != requested.format().value {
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
            .find(|f| f["id"] == id.as_str())
            .ok_or_else(|| format!("This encoder does not support export field {id}"))?;
        if field["visible"] == false || field["enabled"] == false {
            if field["type"] == "integer" && !values[id].is_u64() {
                values.insert(id.clone(), schema["defaults"][id].clone());
            }
            continue;
        }
        let label = field["label"].as_str().expect("field label");
        let value = match field["type"].as_str().expect("field type") {
            "integer" => json!(
                value
                    .as_u64()
                    .or_else(|| value.as_str().and_then(|v| v.parse().ok()))
                    .ok_or_else(|| format!("{label} must be a whole number"))?
            ),
            "boolean" => json!(
                value
                    .as_bool()
                    .or_else(|| value.as_str().and_then(|v| v.parse().ok()))
                    .ok_or_else(|| format!("{label} requires a boolean"))?
            ),
            "string" => json!(
                value
                    .as_str()
                    .ok_or_else(|| format!("{label} requires text"))?
            ),
            _ => unreachable!("export field type"),
        };
        if let Some(range) = field.get("range") {
            let number = value.as_u64().expect("integer field");
            if number < range[0].as_u64().expect("minimum")
                || number > range[1].as_u64().expect("maximum")
            {
                return Err(format!("{label} is outside its supported range"));
            }
        }
        if id != "fps"
            && let Some(choices) = field.get("choices").and_then(Value::as_array)
        {
            let selected = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            if !choices.iter().any(|c| c["value"] == selected) {
                return Err(format!("{label} is unavailable"));
            }
        }
        values.insert(id.clone(), value);
    }
    if let Some(field) = fields
        .iter()
        .find(|f| f["id"] == "audio_bitrate_choice" && f["visible"] == true && f["enabled"] == true)
    {
        let key = if input.contains_key("audio_bitrate_choice") {
            "audio_bitrate_choice"
        } else {
            "audio_bitrate_kbps"
        };
        let bitrate = values[key].as_u64().ok_or("Invalid audio bitrate")?;
        let selected = bitrate.to_string();
        if !field["choices"]
            .as_array()
            .expect("audio bitrate choices")
            .iter()
            .any(|c| c["value"] == selected)
        {
            return Err("The selected audio bitrate is unavailable".into());
        }
        values.insert("audio_bitrate_kbps".into(), json!(bitrate));
    }
    Ok(Value::Object(values))
}
