use std::collections::BTreeMap;

use serde_value::Value;
use shrimply_paint_model::{DEFAULT_STROKE_WIDTH, DEFAULT_STROKE_WIDTH_SCALE};

use super::{PROJECT_FORMAT_VERSION, Project};

const FORMAT_VERSION_KEY: &str = "format_version";
const NANOS_PER_SECOND: f32 = 1_000_000_000.0;

pub(super) fn from_messagepack(bytes: &[u8]) -> Result<Project, String> {
    if let Ok(project) = rmp_serde::from_slice::<Project>(bytes)
        && project.format_version == PROJECT_FORMAT_VERSION
    {
        return finish_decode(project);
    }
    let value = rmp_serde::from_slice(bytes)
        .map_err(|error| format!("could not decode MessagePack project: {error}"))?;
    let value = to_latest(value)?;
    let bytes = rmp_serde::to_vec_named(&value)
        .map_err(|error| format!("could not encode converted MessagePack project: {error}"))?;
    let project = rmp_serde::from_slice(&bytes)
        .map_err(|error| format!("could not decode converted MessagePack project: {error}"))?;
    finish_decode(project)
}

pub fn from_shared_document(document: BTreeMap<String, Value>) -> Result<Project, String> {
    let fields = document
        .into_iter()
        .map(|(k, v)| (Value::String(k), v))
        .collect();
    // The RPC uses human-readable Serde types, including string UUIDs.
    let project = to_latest(Value::Map(fields))?
        .deserialize_into()
        .map_err(|error| format!("could not decode converted shared project: {error}"))?;
    finish_decode(project)
}

fn finish_decode(project: Project) -> Result<Project, String> {
    let mut project = project.upgrade_recorded_controls();
    project.index_assets()?;
    Ok(project)
}

fn to_latest(mut project: Value) -> Result<Value, String> {
    loop {
        let version = project_version(&project)?;
        if version == PROJECT_FORMAT_VERSION {
            return Ok(project);
        }
        match version {
            10 | 11 | 13 | 17 | 24 | 29 | 30 | 32 | 33 => {}
            12 => try_walk_maps(&mut project, &mut merge_font_families)?,
            14 => walk_maps(&mut project, &mut |map| {
                if let Some(Value::Map(g)) = map.get_mut(&key("generator")) {
                    migrate_v14_generator(g);
                }
            }),
            15 => walk_maps(&mut project, &mut |map| {
                if let Some(Value::Map(g)) = map.get_mut(&key("generator")) {
                    migrate_v15_grid(g);
                }
            }),
            16 => walk_kind(&mut project, "shape", &mut migrate_v16_shape),
            18 => walk_kind(&mut project, "paint", &mut migrate_v18_paint),
            19 => walk_kind(&mut project, "paint", &mut migrate_v19_paint),
            20 => walk_kind(&mut project, "paint", &mut migrate_v20_paint),
            21 => walk_kind(&mut project, "paint", &mut migrate_v21_paint),
            22 => walk_kind(&mut project, "gaussian_blur", &mut migrate_v22_blur),
            23 => walk_maps(&mut project, &mut migrate_v23_clip_transition),
            25 => walk_maps(&mut project, &mut migrate_v25_tts),
            26 => walk_kind(&mut project, "reverb", &mut |map| {
                if let Some(Value::Map(config)) = map.get_mut(&key("config")) {
                    config.entry(key("mode")).or_insert_with(|| key("classic"));
                }
            }),
            27 => walk_kind(&mut project, "crop", &mut |map| {
                if let Some(Value::Map(crop)) = map.get_mut(&key("config"))
                    && !crop.contains_key(&key("values"))
                {
                    let mode = crop
                        .remove(&key("mode"))
                        .unwrap_or_else(|| key("percentage"));
                    let edges = std::mem::take(crop);
                    crop.insert(key("mode"), mode);
                    crop.insert(key("values"), Value::Map(edges));
                }
            }),
            28 => walk_maps(&mut project, &mut |map| {
                map.remove(&key("source_index"));
            }),
            31 => migrate_v31_reverse_tracks(&mut project)?,
            34 => try_walk_maps(&mut project, &mut migrate_v34_audio_gain)?,
            _ => {
                return Err(format!(
                    "unsupported project format {version}; expected {PROJECT_FORMAT_VERSION}"
                ));
            }
        }
        set_project_version(&mut project, version + 1)?;
    }
}

fn key(value: &str) -> Value {
    Value::String(value.to_string())
}

fn value_map_from<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Map(entries.into_iter().map(|(k, v)| (key(k), v)).collect())
}

fn value_as_u64(value: &Value) -> Option<u64> {
    match *value {
        Value::U8(v) => Some(v.into()),
        Value::U16(v) => Some(v.into()),
        Value::U32(v) => Some(v.into()),
        Value::U64(v) => Some(v),
        Value::I8(v) => u64::try_from(v).ok(),
        Value::I16(v) => u64::try_from(v).ok(),
        Value::I32(v) => u64::try_from(v).ok(),
        Value::I64(v) => u64::try_from(v).ok(),
        _ => None,
    }
}

fn project_version(project: &Value) -> Result<u32, String> {
    let Value::Map(map) = project else {
        return Err("project root must be a map".to_string());
    };
    let Some(value) = map.get(&key(FORMAT_VERSION_KEY)) else {
        return Ok(PROJECT_FORMAT_VERSION);
    };
    value_as_u64(value)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| "project format_version must be a valid non-negative integer".to_string())
}

fn set_project_version(project: &mut Value, version: u32) -> Result<(), String> {
    let Value::Map(map) = project else {
        return Err("project root must be a map".to_string());
    };
    map.insert(key(FORMAT_VERSION_KEY), Value::U32(version));
    Ok(())
}

fn walk_maps(value: &mut Value, f: &mut impl FnMut(&mut BTreeMap<Value, Value>)) {
    let _ = try_walk_maps(value, &mut |map| {
        f(map);
        Ok(())
    });
}

fn try_walk_maps(
    value: &mut Value,
    f: &mut impl FnMut(&mut BTreeMap<Value, Value>) -> Result<(), String>,
) -> Result<(), String> {
    match value {
        Value::Map(map) => {
            f(map)?;
            for v in map.values_mut() {
                try_walk_maps(v, f)?;
            }
        }
        Value::Seq(values) => {
            for v in values {
                try_walk_maps(v, f)?;
            }
        }
        Value::Option(Some(v)) | Value::Newtype(v) => try_walk_maps(v, f)?,
        _ => {}
    }
    Ok(())
}

fn walk_kind(value: &mut Value, kind: &str, f: &mut impl FnMut(&mut BTreeMap<Value, Value>)) {
    let expected = key(kind);
    walk_maps(value, &mut |map| {
        if map.get(&key("kind")) == Some(&expected) {
            f(map);
        }
    });
}

fn unwrap_value(mut value: &mut Value) -> &mut Value {
    while let Value::Option(Some(inner)) | Value::Newtype(inner) = value {
        value = inner;
    }
    value
}

fn value_map(value: &mut Value) -> Option<&mut BTreeMap<Value, Value>> {
    match unwrap_value(value) {
        Value::Map(map) => Some(map),
        _ => None,
    }
}

fn map_field<'a>(
    map: &'a mut BTreeMap<Value, Value>,
    field: &str,
) -> Option<&'a mut BTreeMap<Value, Value>> {
    value_map(map.get_mut(&key(field))?)
}

fn sequence_field<'a>(
    map: &'a mut BTreeMap<Value, Value>,
    field: &str,
) -> Option<&'a mut Vec<Value>> {
    match unwrap_value(map.get_mut(&key(field))?) {
        Value::Seq(values) => Some(values),
        _ => None,
    }
}

fn is_timeline_value(value: &Value) -> bool {
    matches!(value, Value::Map(map) if map.contains_key(&key("base")))
}

fn timeline_constant(value: Value) -> Value {
    value_map_from([("base", value_map_from([("const", value)]))])
}

fn ensure_timeline(value: Value) -> Value {
    if is_timeline_value(&value) {
        value
    } else {
        timeline_constant(value)
    }
}

fn wrap_timeline_field(map: &mut BTreeMap<Value, Value>, field: &str) {
    if let Some(value) = map.get_mut(&key(field))
        && !is_timeline_value(value)
    {
        let constant = std::mem::replace(value, Value::Unit);
        *value = timeline_constant(constant);
    }
}

fn bool_to_str_value(value: Value) -> Value {
    match value {
        Value::Bool(b) => key(if b { "true" } else { "false" }),
        other => other,
    }
}

fn rename_field(map: &mut BTreeMap<Value, Value>, old: &str, new: &str) {
    if !map.contains_key(&key(new))
        && let Some(value) = map.remove(&key(old))
    {
        map.insert(key(new), value);
    }
}

fn merge_font_families(map: &mut BTreeMap<Value, Value>) -> Result<(), String> {
    let (font_key, google_key) = (key("font_families"), key("google_font_families"));
    if !map.contains_key(&font_key) && !map.contains_key(&google_key) {
        return Ok(());
    }
    let string_seq = |value: Value, field: &str| -> Result<Vec<String>, String> {
        let Value::Seq(values) = value else {
            return Err(format!("project {field} must be a sequence"));
        };
        values
            .into_iter()
            .map(|v| match v {
                Value::String(s) => Ok(s),
                _ => Err(format!("project {field} entries must be strings")),
            })
            .collect()
    };
    let entry = |source: &str, family: &str| {
        value_map_from([(source, value_map_from([("name", key(family))]))])
    };
    let families = string_seq(
        map.remove(&font_key)
            .unwrap_or_else(|| Value::Seq(Vec::new())),
        "font_families",
    )?;
    let google = string_seq(
        map.remove(&google_key)
            .unwrap_or_else(|| Value::Seq(Vec::new())),
        "google_font_families",
    )?;
    let mut merged: Vec<_> = families
        .iter()
        .map(|f| {
            entry(
                if google.iter().any(|g| g.eq_ignore_ascii_case(f)) {
                    "google_fonts"
                } else {
                    "local"
                },
                f,
            )
        })
        .collect();
    merged.extend(
        google
            .iter()
            .filter(|g| !families.iter().any(|f| f.eq_ignore_ascii_case(g)))
            .map(|f| entry("google_fonts", f)),
    );
    map.insert(font_key, Value::Seq(merged));
    Ok(())
}

fn migrate_v14_generator(generator: &mut BTreeMap<Value, Value>) {
    let Some(Value::String(kind)) = generator.get(&key("kind")) else {
        return;
    };
    let kind = kind.clone();
    let (renames, fields): (&[(&str, &str)], &[&str]) = match kind.as_str() {
        "color_gradient" => (
            &[("drift", "position"), ("cycle_speed", "cycle_position")],
            &[
                "color_a",
                "color_b",
                "center",
                "angle_degrees",
                "scale",
                "position",
                "cycle_position",
            ],
        ),
        "grid" => (
            &[
                ("speed", "position"),
                ("dash_speed", "dash_position"),
                ("wobble_speed", "wobble_position"),
            ],
            &[
                "background_color",
                "horizontal_color",
                "vertical_color",
                "spacing",
                "line_width",
                "position",
                "rotation_degrees",
                "dash_length",
                "dash_gap",
                "dash_position",
                "wobble_amount",
                "wobble_scale",
                "wobble_position",
                "middle_gap",
                "gap_min_size",
                "gap_max_size",
                "gap_interval",
                "seed",
            ],
        ),
        "white_noise" => (
            &[],
            &[
                "color_a",
                "color_b",
                "pixel_size",
                "brightness",
                "contrast",
                "animated",
                "refresh_interval",
                "seed",
            ],
        ),
        "perlin_noise" => (
            &[("drift", "position"), ("evolution_speed", "evolution")],
            &[
                "color_a",
                "color_b",
                "scale",
                "octaves",
                "lacunarity",
                "persistence",
                "contrast",
                "position",
                "evolution",
                "warp_amount",
                "warp_scale",
                "seed",
            ],
        ),
        "rainbow" => (
            &[("drift", "position"), ("hue_speed", "hue_position")],
            &[
                "band_count",
                "center",
                "angle_degrees",
                "scale",
                "saturation",
                "brightness",
                "alpha",
                "position",
                "hue_position",
            ],
        ),
        "checkerboard" => (
            &[("speed", "position")],
            &[
                "color_a",
                "color_b",
                "cell_size",
                "edge_softness",
                "position",
                "rotation_degrees",
            ],
        ),
        "voronoi" => (
            &[("drift", "position"), ("motion_speed", "motion_position")],
            &[
                "color_a",
                "color_b",
                "edge_color",
                "cell_size",
                "jitter",
                "edge_width",
                "position",
                "motion_amount",
                "motion_position",
                "seed",
            ],
        ),
        _ => return,
    };
    for &(old, new) in renames {
        rename_field(generator, old, new);
    }
    for field in ["middle_gap", "animated"] {
        if let Some(value) = generator.get_mut(&key(field)) {
            let current = std::mem::replace(value, Value::Unit);
            *value = bool_to_str_value(current);
        }
    }
    for field in ["gap_interval", "refresh_interval"] {
        if let Some(value) = generator.get_mut(&key(field))
            && let Value::Map(duration) = value
            && !duration.contains_key(&key("base"))
            && let Some(secs) = duration.get(&key("secs")).and_then(number_as_f32)
        {
            let nanos = duration
                .get(&key("nanos"))
                .and_then(number_as_f32)
                .unwrap_or(0.0);
            *value = Value::F32(secs + nanos / NANOS_PER_SECOND);
        }
    }
    for field in fields {
        wrap_timeline_field(generator, field);
    }
}

fn number_as_f32(value: &Value) -> Option<f32> {
    match *value {
        Value::U8(v) => Some(f32::from(v)),
        Value::U16(v) => Some(f32::from(v)),
        Value::U32(v) => Some(v as f32),
        Value::U64(v) => Some(v as f32),
        Value::I8(v) => Some(f32::from(v)),
        Value::I16(v) => Some(f32::from(v)),
        Value::I32(v) => Some(v as f32),
        Value::I64(v) => Some(v as f32),
        Value::F32(v) => Some(v),
        Value::F64(v) => Some(v as f32),
        _ => None,
    }
}

fn migrate_v15_grid(generator: &mut BTreeMap<Value, Value>) {
    if generator.get(&key("kind")) != Some(&key("grid")) {
        return;
    }
    let enabled = generator.get(&key("middle_gap")).is_some_and(|v| {
        if v == &Value::Bool(true) || v == &key("true") {
            return true;
        }
        let Value::Map(m) = v else { return false };
        let Some(Value::Map(base)) = m.get(&key("base")) else {
            return false;
        };
        matches!(base.get(&key("const")), Some(Value::Bool(true)))
            || base.get(&key("const")) == Some(&key("true"))
    });
    let padding = generator.remove(&key("gap_min_size"));
    for field in ["middle_gap", "gap_max_size", "gap_interval", "gap_curve"] {
        generator.remove(&key(field));
    }
    if enabled
        && !generator.contains_key(&key("middle_padding"))
        && let Some(padding) = padding
    {
        generator.insert(key("middle_padding"), padding);
    }
}

fn migrate_v16_shape(shape: &mut BTreeMap<Value, Value>) {
    if let Some(inner) = shape.remove(&key("fan_inner_radius_percent")) {
        shape
            .entry(key("ellipse_inner_radius_percent"))
            .or_insert(inner);
    }
    let completion = match shape.get(&key("shape")) {
        Some(Value::String(k)) if k == "semicircle" => 180.0,
        Some(Value::String(k)) if k == "fan" => 90.0,
        Some(Value::String(k)) if k == "ellipse" => 360.0,
        _ => return,
    };
    shape.insert(key("shape"), key("ellipse"));
    shape
        .entry(key("ellipse_completion_degrees"))
        .or_insert_with(|| timeline_constant(Value::F32(completion)));
}

fn migrate_v18_paint(paint: &mut BTreeMap<Value, Value>) {
    let wrap_texture = |texture: &mut BTreeMap<Value, Value>| {
        wrap_timeline_field(texture, "repeat_scale");
        wrap_timeline_field(texture, "rotation_degrees");
    };
    if let Some(stroke) = map_field(paint, "stroke") {
        for field in [
            "width",
            "thinning",
            "smoothing",
            "streamline",
            "simplification_tolerance",
            "maximum_subdivision_spacing",
        ] {
            wrap_timeline_field(stroke, field);
        }
        for field in ["start", "end"] {
            if let Some(end) = map_field(stroke, field) {
                if let Some(cap) = end.remove(&key("cap")) {
                    end.insert(key("cap"), ensure_timeline(bool_to_str_value(cap)));
                }
                let (taper, distance) = match end.remove(&key("taper")) {
                    Some(Value::Map(mut taper)) if !taper.contains_key(&key("base")) => {
                        let d = taper
                            .remove(&key("distance"))
                            .unwrap_or(Value::F32(DEFAULT_STROKE_WIDTH));
                        (key("distance"), d)
                    }
                    Some(taper) => (taper, Value::F32(DEFAULT_STROKE_WIDTH)),
                    None => (key("none"), Value::F32(DEFAULT_STROKE_WIDTH)),
                };
                end.insert(key("taper"), ensure_timeline(taper));
                end.entry(key("taper_distance"))
                    .or_insert_with(|| timeline_constant(distance));
            }
        }
        if let Some(texture) = map_field(stroke, "texture") {
            wrap_texture(texture);
        }
    }
    if let Some(fill) = map_field(paint, "fill") {
        wrap_timeline_field(fill, "closure_tolerance");
        if let Some(texture) = map_field(fill, "texture") {
            wrap_texture(texture);
        }
    }
}

fn migrate_v19_paint(paint: &mut BTreeMap<Value, Value>) {
    let stroke_color = map_field(paint, "stroke").and_then(|s| s.remove(&key("color")));
    let fill_color = map_field(paint, "fill").and_then(|f| f.remove(&key("color")));
    if let (Some(stroke_color), Some(fill_color)) = (stroke_color, fill_color) {
        paint.insert(key("palette"), Value::Seq(vec![stroke_color, fill_color]));
    }
    if let Some(strokes) = sequence_field(paint, "strokes") {
        for stroke in strokes.iter_mut().filter_map(value_map) {
            stroke
                .entry(key("width_scale"))
                .or_insert(Value::F32(DEFAULT_STROKE_WIDTH_SCALE));
            stroke.entry(key("color_index")).or_insert(Value::U64(0));
        }
    }
    if let Some(fills) = sequence_field(paint, "fills") {
        for fill in fills.iter_mut().filter_map(value_map) {
            fill.entry(key("color_index")).or_insert(Value::U64(1));
        }
    }
}

fn migrate_v20_paint(paint: &mut BTreeMap<Value, Value>) {
    let take_texture = |paint: &mut BTreeMap<Value, Value>, field: &str| {
        map_field(paint, field)
            .and_then(|o| o.remove(&key("texture")))
            .unwrap_or(Value::Option(None))
    };
    let entry =
        |color: Value, texture: Value| value_map_from([("color", color), ("texture", texture)]);
    let stroke_texture = take_texture(paint, "stroke");
    let fill_texture = take_texture(paint, "fill");
    let Some(Value::Seq(colors)) = paint.remove(&key("palette")) else {
        return;
    };
    let color_count = colors.len() as u64;
    let mut entries: Vec<_> = colors
        .iter()
        .cloned()
        .map(|c| entry(c, stroke_texture.clone()))
        .collect();
    if stroke_texture != fill_texture {
        entries.extend(colors.into_iter().map(|c| entry(c, fill_texture.clone())));
        if let Some(fills) = sequence_field(paint, "fills") {
            for fill in fills.iter_mut().filter_map(value_map) {
                if let Some(index) = fill.remove(&key("color_index")) {
                    let next = match index {
                        Value::U8(_) | Value::U16(_) | Value::U32(_) | Value::U64(_) => {
                            Value::U64(value_as_u64(&index).unwrap() + color_count)
                        }
                        other => other,
                    };
                    fill.insert(key("color_index"), next);
                }
            }
        }
    }
    paint.insert(key("palette"), Value::Seq(entries));
}

fn migrate_v21_paint(paint: &mut BTreeMap<Value, Value>) {
    let strokes = paint
        .remove(&key("strokes"))
        .unwrap_or_else(|| Value::Seq(Vec::new()));
    let fills = paint
        .remove(&key("fills"))
        .unwrap_or_else(|| Value::Seq(Vec::new()));
    paint.insert(
        key("drawing"),
        timeline_constant(value_map_from([("strokes", strokes), ("fills", fills)])),
    );
}

fn migrate_v22_blur(effect: &mut BTreeMap<Value, Value>) {
    let dup = |value: &mut Value| {
        if number_as_f32(value).is_some() {
            let s = value.clone();
            *value = Value::Seq(vec![s.clone(), s]);
        }
    };
    let Some(radius) = map_field(effect, "config").and_then(|c| c.get_mut(&key("radius"))) else {
        return;
    };
    let Value::Map(timeline) = radius else {
        dup(radius);
        return;
    };
    let Some(Value::Map(base)) = timeline.get_mut(&key("base")) else {
        return;
    };
    if let Some(v) = base.get_mut(&key("const")) {
        dup(v);
    }
    if let Some(Value::Seq(keyframes)) = base.get_mut(&key("keyframes")) {
        for kf in keyframes {
            if let Value::Map(kf) = kf
                && let Some(v) = kf.get_mut(&key("value"))
            {
                dup(v);
            }
        }
    }
}

fn migrate_v23_clip_transition(map: &mut BTreeMap<Value, Value>) {
    if !map.contains_key(&key("target_item_id"))
        || !map.contains_key(&key("duration"))
        || !matches!(
            map.get(&key("kind")),
            Some(Value::String(k)) if matches!(k.as_str(), "cross_fade" | "fade_through_white" | "wipe" | "morph")
        )
    {
        return;
    }
    let Some(Value::String(kind)) = map.get_mut(&key("kind")) else {
        return;
    };
    if kind == "fade_through_white" {
        *kind = "fade_through_color".to_string();
    }
    let is_morph = kind == "morph";
    let defaults = [
        (
            "interpolation",
            key(if is_morph { "manim_smooth" } else { "linear" }),
        ),
        ("direction_degrees", Value::F32(0.0)),
        ("softness", Value::F32(0.05)),
        ("center", Value::Seq(vec![Value::F32(0.5), Value::F32(0.5)])),
        ("iris_from_inside", Value::Bool(true)),
        ("clockwise", Value::Bool(true)),
        (
            "fade_color",
            value_map_from([
                ("r", Value::U8(u8::MAX)),
                ("g", Value::U8(u8::MAX)),
                ("b", Value::U8(u8::MAX)),
                ("a", Value::U8(u8::MAX)),
            ]),
        ),
        ("dissolve_grain_size", Value::U32(4)),
        ("zoom_start_scale", Value::F32(0.0)),
        ("fade_opacity", Value::Bool(false)),
    ];
    for (name, value) in defaults {
        map.insert(key(name), value);
    }
}

fn migrate_v25_tts(settings: &mut BTreeMap<Value, Value>) {
    const OLD_FIELDS: [&str; 8] = [
        "model",
        "text",
        "language",
        "speaker",
        "instruction",
        "reference_audio",
        "reference_text",
        "audio_only",
    ];
    if !OLD_FIELDS.iter().all(|f| settings.contains_key(&key(f))) {
        return;
    }
    let mut inputs = BTreeMap::new();
    for (field, kind, is_optional) in [
        ("text", "text", false),
        ("language", "select", true),
        ("speaker", "select", true),
        ("instruction", "text", false),
        ("reference_audio", "audio", true),
        ("reference_text", "text", false),
        ("audio_only", "toggle", false),
    ] {
        let value = settings
            .remove(&key(field))
            .expect("detected legacy TTS settings must contain every legacy field");
        let value = if is_optional {
            match value {
                Value::Option(Some(v)) | Value::Newtype(v) => Some(*v),
                Value::Option(None) | Value::Unit => None,
                v => Some(v),
            }
        } else {
            Some(value)
        };
        if let Some(v) = value {
            inputs.insert(
                key(field),
                value_map_from([("kind", key(kind)), ("value", v)]),
            );
        }
    }
    settings.insert(key("inputs"), Value::Map(inputs));
}

// The former clip gain ran after all modifiers. Preserve its timeline ID,
// keyframes and expression by moving the entire configuration to the end.
pub(super) fn legacy_id(key: &str) -> uuid::Uuid {
    let digest = shrimply_resource_pipeline::fingerprint::digest_bytes(key.as_bytes());
    uuid::Uuid::from_bytes(digest[..16].try_into().expect("SHA-256 contains 32 bytes"))
}

fn migrate_v34_audio_gain(map: &mut BTreeMap<Value, Value>) -> Result<(), String> {
    let Some(tracks) = sequence_field(map, "audio_tracks") else {
        return Ok(());
    };
    for item in tracks
        .iter_mut()
        .filter_map(value_map)
        .filter_map(|track| sequence_field(track, "items"))
        .flatten()
        .filter_map(value_map)
    {
        let Some(gain) = item.remove(&key("gain")) else {
            continue;
        };
        // Reopening the same project must produce the same modifier IDs and revision.
        let id = match item.get(&key("id")) {
            Some(Value::String(id)) => Value::String(legacy_id(&format!("gain:{id}")).to_string()),
            Some(Value::Bytes(bytes)) => {
                let id = uuid::Uuid::from_slice(bytes).map_err(|error| error.to_string())?;
                Value::Bytes(legacy_id(&format!("gain:{id}")).as_bytes().to_vec())
            }
            _ => return Err("audio clip has no valid ID".into()),
        };
        let modifiers = item
            .entry(key("modifiers"))
            .or_insert_with(|| Value::Seq(Vec::new()));
        let Value::Seq(modifiers) = unwrap_value(modifiers) else {
            return Err("audio modifiers must be a sequence".into());
        };
        let effect = value_map_from([("kind", key("gain")), ("config", gain)]);
        modifiers.push(value_map_from([("id", id), ("effect", effect)]));
    }
    Ok(())
}

fn migrate_v31_reverse_tracks(project: &mut Value) -> Result<(), String> {
    let Value::Map(project) = project else {
        return Err("project root must be a map".to_string());
    };
    let reverse = |value: Option<&mut Value>, field: &str| -> Result<(), String> {
        let Some(value) = value else {
            return Ok(());
        };
        let Value::Seq(values) = value else {
            return Err(format!("project {field} must be a sequence"));
        };
        values.reverse();
        Ok(())
    };
    reverse(project.get_mut(&key("caption_tracks")), "caption_tracks")?;
    reverse(project.get_mut(&key("visual_tracks")), "visual_tracks")?;
    let Some(folded) = project.get_mut(&key("folded_sequences")) else {
        return Ok(());
    };
    let Value::Seq(folded) = folded else {
        return Err("project folded_sequences must be a sequence".to_string());
    };
    for seq in folded {
        let Value::Map(seq) = seq else {
            return Err("project folded_sequences entries must be maps".to_string());
        };
        reverse(
            seq.get_mut(&key("video_tracks")),
            "folded sequence video_tracks",
        )?;
    }
    Ok(())
}
