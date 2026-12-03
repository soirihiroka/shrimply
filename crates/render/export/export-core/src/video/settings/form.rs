use super::{
    DEFAULT_AUDIO_BITRATE_KBPS, DEFAULT_AUDIO_SAMPLE_RATE, DEFAULT_CONSTANT_QP,
    DEFAULT_VIDEO_BITRATE_KBPS, Encoders, ExportContainer, ExportRateControl, MAX_CONSTANT_QP,
    VideoEncoder, frame_rates,
};
use crate::{audio::Format as AudioFormat, video::extension_for_container};
use serde_json::{Value, json};
use shrimply_caption_export_core::CaptionFormat;
use shrimply_i18n::text;
use shrimply_project_document::project::Project;

fn file_types() -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)> {
    ExportContainer::ALL
        .into_iter()
        .map(|container| {
            (
                "video",
                "container",
                extension_for_container(container),
                container.label(),
            )
        })
        .chain(
            AudioFormat::ALL
                .into_iter()
                .map(|format| ("audio", "audio_format", format.extension(), format.label())),
        )
        .chain(CaptionFormat::ALL.into_iter().map(|format| {
            (
                "captions",
                "subtitle_format",
                format.extension(),
                format.label(),
            )
        }))
}

fn field(id: &str, label: &str, group: &str, widget: Value, value: Value) -> Value {
    let mut field = widget;
    field["id"] = json!(id);
    field["label"] = json!(text(label));
    field["group"] = json!(text(group));
    field["value"] = value;
    field
}

fn fields(project: &Project, encoders: &Encoders) -> Vec<Value> {
    let backend = encoders.default_encoder();
    let nvenc = encoders.formats().iter().any(|encoder| encoder.is_nvenc());
    let media = backend.is_mediacodec();
    let rates: Vec<_> = frame_rates(project.fps)
        .into_iter()
        .map(|(value, label)| json!({"value":value.to_string(),"label":label}))
        .collect();
    let mut fields = vec![
        field(
            "file_type",
            "File type",
            "Export",
            json!({"widget":"choice","type":"string","choices":file_types()
                .map(|(_, _, extension, label)| json!({"value":extension,"label":text(label)}))
                .collect::<Vec<_>>()}),
            json!(extension_for_container(ExportContainer::Mp4)),
        ),
        field(
            "subtitle_tracks",
            "Tracks",
            "Subtitles",
            json!({"widget":"choice","type":"string","choices":[
                {"value":"merge","label":text("Merge into one file")},
                {"value":"separate","label":text("Export each track separately")}
            ]}),
            json!("merge"),
        ),
        field(
            "video_codec",
            "Video codec",
            "Encoder settings",
            json!({"widget":"choice","type":"string","choices":encoders.formats().iter().map(|encoder| { let format = encoder.format(); json!({"value":format.value,"label":text(format.label)}) }).collect::<Vec<_>>()}),
            json!(backend.format().value),
        ),
        field(
            "include_audio",
            "Include audio",
            "Audio",
            json!({"widget":"toggle","type":"boolean"}),
            json!(true),
        ),
        field(
            "include_subtitles",
            "Include subtitles",
            "Subtitles",
            json!({"widget":"toggle","type":"boolean"}),
            json!(false),
        ),
        field(
            "rate_control",
            "Rate Control",
            "Encoder settings",
            json!({"widget":"choice","type":"string"}),
            json!(if media {
                "variable_bitrate"
            } else {
                "constant_qp"
            }),
        ),
        field(
            "bitrate_kbps",
            "Video Bitrate",
            "Encoder settings",
            json!({"widget":"number","type":"integer","range":[50,250000,50],"subtitle":text("Target bitrate in kbps")}),
            json!(DEFAULT_VIDEO_BITRATE_KBPS),
        ),
        field(
            "constant_qp",
            "Constant QP",
            "Encoder settings",
            json!({"widget":"number","type":"integer","range":[0,MAX_CONSTANT_QP,1],"subtitle":text("Lower values are higher quality")}),
            json!(DEFAULT_CONSTANT_QP),
        ),
        field(
            "keyframe_interval_seconds",
            "Keyframe Interval",
            "Encoder settings",
            json!({"widget":"number","type":"integer","range":[0,10,1],"subtitle":text("Seconds; 0 lets the encoder choose")}),
            json!(0),
        ),
        field(
            "b_frames",
            "B Frames",
            "Encoder settings",
            json!({"widget":"number","type":"integer","range":[0,16,1]}),
            json!(if media { 0 } else { 2 }),
        ),
        field(
            "fps",
            "Frame rate",
            "Output",
            json!({"widget":"choice","type":"string","choices":rates}),
            json!(project.fps.to_string()),
        ),
        field(
            "background_alpha",
            "Background Alpha",
            "Output",
            json!({"widget":"number","type":"integer","range":[0,255,1],"subtitle":text("Values below 128 are transparent in GIF output")}),
            json!(0),
        ),
        field(
            "audio_encoder",
            "Audio Encoder",
            "Audio",
            json!({"widget":"choice","type":"string"}),
            json!(super::ExportAudioEncoder::default()),
        ),
        field(
            "audio_sample_rate",
            "Audio Sample Rate",
            "Audio",
            json!({"widget":"choice","type":"integer","choices":[{"value":"44100","label":"44100"},{"value":"48000","label":"48000"},{"value":"96000","label":"96000"}]}),
            json!(DEFAULT_AUDIO_SAMPLE_RATE),
        ),
        field(
            "audio_bitrate_kbps",
            "Audio Bitrate",
            "Audio",
            json!({"widget":"number","type":"integer","range":[32,512,8],"subtitle":text("Kbps")}),
            json!(DEFAULT_AUDIO_BITRATE_KBPS),
        ),
    ];
    fields.push(field("max_bitrate_kbps", "Max Video Bitrate", "Encoder settings", json!({"widget":"number","type":"integer","range":[50,250000,50],"subtitle":text("Maximum bitrate in kbps")}), json!(0)));
    if encoders
        .formats()
        .iter()
        .any(|encoder| encoder.format().hardware)
    {
        fields.push(field("profile", "Profile", "Encoder settings", json!({"widget":"choice","type":"string","choices":[{"value":"main","label":"Main"},{"value":"main10","label":"Main10"}]}), json!("main")));
    }
    fields.push(field("target_quality", "Target Quality", "Encoder settings", json!({"widget":"number","type":"integer","range":[1,MAX_CONSTANT_QP,1],"subtitle":text("Lower values are higher quality")}), json!(DEFAULT_CONSTANT_QP)));
    if nvenc {
        fields.extend([
            field("preset", "Preset", "Encoder settings", json!({"widget":"choice","type":"string","choices":[
                {"value":"p1","label":text("P1: Fastest (Lowest Quality)")},{"value":"p2","label":text("P2: Faster (Lower Quality)")},{"value":"p3","label":text("P3: Fast (Low Quality)")},{"value":"p4","label":text("P4: Medium (Medium Quality)")},{"value":"p5","label":text("P5: Slow (Good Quality)")},{"value":"p6","label":text("P6: Slower (Better Quality)")},{"value":"p7","label":text("P7: Slowest (Best Quality)")}
            ]}), json!("p6")),
            field("tuning", "Tuning", "Encoder settings", json!({"widget":"choice","type":"string","choices":[{"value":"ultra_high_quality","label":text("Ultra High Quality")},{"value":"high_quality","label":text("High Quality")},{"value":"low_latency","label":text("Low Latency")},{"value":"ultra_low_latency","label":text("Ultra Low Latency")}]}), json!("high_quality")),
            field("multipass", "Multi Pass", "Encoder settings", json!({"widget":"choice","type":"string","choices":[{"value":"single_pass","label":text("Single Pass")},{"value":"quarter_resolution","label":text("Two Passes (Quarter Resolution)")},{"value":"full_resolution","label":text("Two Passes (Full Resolution)")}]}), json!("quarter_resolution")),
            field("look_ahead", "Look-ahead", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(true)),
            field("adaptive_quantization", "Adaptive Quantization", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(true)),
            field("b_frame_as_reference", "B Frame as Reference", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(false)),
        ]);
    }
    #[cfg(target_os = "macos")]
    fields.extend([
        field("videotoolbox_h264_profile", "Profile", "Encoder settings", json!({"widget":"choice","type":"string","choices":[
            {"value":"baseline","label":"Baseline"},{"value":"main","label":"Main"},{"value":"high","label":"High"}
        ]}), json!("high")),
        field("videotoolbox_cabac", "Use CABAC", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(true)),
        field("prioritize_speed", "Prioritize speed", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(false)),
        field("power_efficient", "Power efficiency", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(false)),
        field("spatial_aq", "Spatial AQ", "Encoder settings", json!({"widget":"toggle","type":"boolean"}), json!(false)),
        field("max_reference_frames", "Max refs (0 = auto)", "Encoder settings", json!({"widget":"number","type":"integer","range":[0,16,1]}), json!(0)),
    ]);
    const ORDER: &[&str] = &[
        "file_type",
        "video_codec",
        "rate_control",
        "bitrate_kbps",
        "max_bitrate_kbps",
        "target_quality",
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
        "fps",
        "background_alpha",
        "include_audio",
        "audio_encoder",
        "audio_sample_rate",
        "audio_bitrate_kbps",
        "subtitle_tracks",
        "include_subtitles",
    ];
    fields.sort_by_key(|field| {
        ORDER
            .iter()
            .position(|id| field["id"] == *id)
            .expect("ordered export field")
    });
    fields
}

pub fn schema(project: &Project, encoders: &Encoders, input: Option<&Value>) -> Value {
    let mut fields = fields(project, encoders);
    let mut defaults: serde_json::Map<String, Value> = fields
        .iter()
        .map(|field| {
            (
                field["id"].as_str().expect("field id").to_owned(),
                field["value"].clone(),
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
                    && let Some(number) = value.as_str().and_then(|value| value.parse::<u64>().ok())
                {
                    json!(number)
                } else {
                    value.clone()
                };
            }
        }
    }
    if let Some(selected) = values["fps"].as_str()
        && let Some(field) = fields.iter_mut().find(|field| field["id"] == "fps")
    {
        let choices = field["choices"].as_array_mut().expect("frame rate choices");
        if !choices.iter().any(|choice| choice["value"] == selected) {
            let label = selected
                .parse::<shrimply_math_core::Fraction>()
                .ok()
                .filter(|rate| {
                    shrimply_math_core::fraction_is_finite(*rate)
                        && *rate > shrimply_math_core::Fraction::from(0u8)
                })
                .map(|rate| {
                    frame_rates(rate)
                        .into_iter()
                        .find(|(value, _)| *value == rate)
                        .expect("selected exact frame rate")
                        .1
                })
                .unwrap_or_else(|| selected.to_owned());
            choices.push(json!({"value":selected,"label":label}));
        }
    }
    let requested = values["video_codec"]
        .as_str()
        .and_then(|value| encoders.resolve(value));
    let file_type = input
        .and_then(|input| input.get("file_type"))
        .and_then(Value::as_str)
        .and_then(|selected| file_types().find(|(_, _, extension, _)| *extension == selected));
    if let Some((kind, setting, extension, _)) = file_type {
        values["kind"] = json!(kind);
        values[setting] = json!(extension);
    }
    let container = (file_type.is_some_and(|(_, setting, _, _)| setting == "container")
        || input.and_then(|input| input.get("container")).is_some())
    .then(|| &values["container"])
    .and_then(|value| serde_json::from_value(value.clone()).ok())
    .unwrap_or_else(|| match requested.map(VideoEncoder::codec) {
        Some(super::ExportVideoCodec::Gif) => ExportContainer::Gif,
        Some(super::ExportVideoCodec::Vp9) => ExportContainer::Webm,
        _ => ExportContainer::Mp4,
    });
    let selected = requested
        .filter(|encoder| container.accepts(encoder.codec()))
        .unwrap_or_else(|| match container {
            ExportContainer::Mp4 | ExportContainer::Mkv => encoders.default_encoder(),
            ExportContainer::Webm => VideoEncoder::Vp9,
            ExportContainer::Gif => VideoEncoder::Gif,
        });
    let format = selected.format();
    values["container"] = json!(container);
    values["video_codec"] = json!(format.value);
    let gif = container == ExportContainer::Gif;
    let rate_controls = super::rate_controls(selected);
    let rate = rate_controls
        .iter()
        .find(|(value, _)| values["rate_control"] == json!(value))
        .map_or(ExportRateControl::VariableBitrate, |(value, _)| *value);
    values["rate_control"] = json!(rate);
    let (target_bitrate, peak_bitrate) = super::bitrate_fields(selected, rate);
    let optional_peak = matches!(selected, VideoEncoder::X264 | VideoEncoder::X265)
        || (selected.is_nvenc() && rate == ExportRateControl::VariableBitrateTargetQuality);
    if peak_bitrate && !optional_peak && values["max_bitrate_kbps"] == 0 {
        values["max_bitrate_kbps"] = json!(
            values["bitrate_kbps"]
                .as_u64()
                .unwrap_or(u64::from(DEFAULT_VIDEO_BITRATE_KBPS))
        );
    }
    let audio: Vec<_> = crate::video::available_audio_encoders()
        .filter(|(encoder, _)| {
            container != ExportContainer::Webm || *encoder == super::ExportAudioEncoder::Opus
        })
        .map(|(value, label)| json!({"value":value,"label":text(label)}))
        .collect();
    if !audio
        .iter()
        .any(|choice| choice["value"] == values["audio_encoder"])
    {
        values["audio_encoder"] = audio
            .first()
            .map_or(Value::Null, |choice| choice["value"].clone());
    }
    if audio.is_empty() {
        values["include_audio"] = json!(false);
    }
    let opus = values["audio_encoder"] == json!(super::ExportAudioEncoder::Opus);
    if opus {
        values["audio_sample_rate"] = json!(DEFAULT_AUDIO_SAMPLE_RATE);
    }
    if format.codec == super::ExportVideoCodec::H264 && values.get("profile").is_some() {
        values["profile"] = json!("main");
    }
    if selected == VideoEncoder::Vp9 || selected.is_mediacodec() {
        values["b_frames"] = json!(0);
    } else if selected.is_vaapi() && values["b_frames"].as_u64().is_some_and(|value| value > 2) {
        values["b_frames"] = json!(2);
    }
    let subtitle_tracks = shrimply_caption_export_core::exportable_tracks(project)
        .take(2)
        .count();
    if subtitle_tracks == 0 {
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
    let include_audio = video && !gif && values["include_audio"] == true;
    for field in &mut fields {
        let id = field["id"].as_str().expect("field id").to_owned();
        field["value"] = values[&id].clone();
        match id.as_str() {
            "video_codec" => field["choices"]
                .as_array_mut()
                .expect("codec choices")
                .retain(|choice| {
                    encoders
                        .resolve(choice["value"].as_str().expect("codec"))
                        .is_some_and(|encoder| container.accepts(encoder.codec()))
                }),
            "rate_control" => {
                field["choices"] = json!(
                    rate_controls
                        .iter()
                        .map(|(value, label)| json!({"value":value,"label":text(label)}))
                        .collect::<Vec<_>>()
                )
            }
            "audio_encoder" => field["choices"] = json!(audio),
            "b_frames" if selected.is_vaapi() => field["range"][1] = json!(2),
            "max_bitrate_kbps" if optional_peak => {
                field["range"][0] = json!(0);
                field["subtitle"] = json!(text("Kbps (0 for no maximum)"));
            }
            _ => {}
        }
        field["visible"] = json!(match id.as_str() {
            "file_type" => true,
            "subtitle_tracks" => values["kind"] == "captions" && subtitle_tracks > 1,
            "fps" => video,
            "video_codec" => video && field["choices"].as_array().expect("codec choices").len() > 1,
            "background_alpha" => video && gif,
            "include_audio" => video && !gif && !audio.is_empty(),
            "include_subtitles" => video && !gif && subtitle_tracks != 0,
            "audio_encoder" => include_audio && audio.len() > 1,
            "audio_sample_rate" => include_audio && !opus,
            "audio_bitrate_kbps" => include_audio,
            "bitrate_kbps" => video && !gif && target_bitrate,
            "max_bitrate_kbps" => video && !gif && peak_bitrate,
            "target_quality" =>
                video && !gif && rate == ExportRateControl::VariableBitrateTargetQuality,
            "constant_qp" => video && !gif && rate == ExportRateControl::ConstantQp,
            "tuning" | "adaptive_quantization" =>
                video && selected.is_nvenc() && rate != ExportRateControl::Lossless,
            "multipass" => video && selected.is_nvenc() && (target_bitrate || peak_bitrate),
            "b_frame_as_reference" =>
                video
                    && selected.is_nvenc()
                    && values["b_frames"].as_u64().is_some_and(|value| value > 0),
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
                video && !gif && !selected.is_mediacodec() && selected != VideoEncoder::Vp9,
            _ => video && !gif,
        });
    }
    let groups: Vec<_> = ["Export","Encoder settings","Output","Audio","Subtitles"].into_iter().map(|group| {
        let label = text(group);
        json!({"label":label,"visible":fields.iter().any(|field|field["group"] == label.as_ref() && field["visible"] == true)})
    }).collect();
    json!({"title":text("Export"),"submit_label":text("Export"),"cancel_label":text("Cancel"),
        "filename":crate::output::default_filename(project,&extension),"defaults":defaults,"values":values,"groups":groups,"fields":fields})
}

pub(super) fn normalize(
    project: &Project,
    encoders: &Encoders,
    input: &Value,
) -> Result<(VideoEncoder, Value), String> {
    let request = input.get("values").unwrap_or(input);
    let input = request
        .as_object()
        .ok_or("Export settings must be an object")?;
    let schema = schema(project, encoders, Some(request));
    let fields = schema["fields"].as_array().expect("export fields");
    let mut values = schema["values"].as_object().expect("export values").clone();
    if values["kind"] != "video" {
        return Err("Expected a video file type".into());
    }
    if let Some(container) = input.get("container") {
        serde_json::from_value::<ExportContainer>(container.clone())
            .map_err(|_| "Unknown video container")?;
    }
    let video_encoder = values["video_codec"]
        .as_str()
        .and_then(|value| encoders.resolve(value))
        .expect("selected export encoder");
    if let Some(requested) = input.get("video_codec") {
        let requested = requested
            .as_str()
            .and_then(|value| encoders.resolve(value))
            .ok_or("Selected video codec is unavailable")?;
        if requested != video_encoder {
            return Err("The video codec is incompatible with this container".into());
        }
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
            .find(|field| field["id"] == id.as_str())
            .ok_or_else(|| format!("This encoder does not support export field {id}"))?;
        if field["visible"] == false {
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
                    .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
                    .ok_or_else(|| format!("{label} must be a whole number"))?
            ),
            "boolean" => json!(
                value
                    .as_bool()
                    .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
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
            if !choices.iter().any(|choice| choice["value"] == selected) {
                return Err(format!("{label} is unavailable"));
            }
        }
        values.insert(id.clone(), value);
    }
    Ok((video_encoder, Value::Object(values)))
}
