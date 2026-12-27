use std::collections::{BTreeSet, HashMap};

use panko::Vec2;
use panko_core::{FRACTION_ZERO, Fraction, Time};
use shrimply_audio_modifiers::{AudioModifierEffect, PanModifier};
use shrimply_media_import::interchange::{
    apply_audio_fade, math as ic_math, push_audio_modifier, push_raster_modifier,
};
use shrimply_project_document::{
    AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AudioItem, CanvasSize, Color, FontFamily,
    Interpolation, PlaybackSpeed, ResolvedTransform, TextFontStyle, TextHorizontalAlign, TextItem,
    Transform, TransitionSide, VideoItem, VisualSource, default_playback_speed,
};
use shrimply_property_model::timeline_value::{TimelineFraction, TimelineValue};
use shrimply_visual_modifiers::{
    RasterModifierEffect, VisitTimelines,
    crop::{CropEdges, CropModifier},
};

use crate::math::{conform_rate_fps, parse_time, time_attribute};
use crate::{Element, child, children};

pub fn audio_enabled(node: Element<'_>) -> bool {
    let mut channels = node
        .children()
        .filter(|node| {
            node.has_tag_name("audio-channel-source") || node.has_tag_name("audio-role-source")
        })
        .peekable();
    channels.peek().is_none()
        || channels.any(|channel| {
            channel.attribute("enabled") != Some("0") && channel.attribute("active") != Some("0")
        })
}

fn enabled_child<'a>(node: Element<'a>, name: &str) -> Option<Element<'a>> {
    child(node, name).filter(|n| n.attribute("enabled") != Some("0"))
}

pub fn volume_static(node: Element<'_>) -> f32 {
    enabled_child(node, "adjust-volume")
        .and_then(|adjust| adjust.attribute("amount"))
        .and_then(parse_db)
        .unwrap_or_default()
}

pub fn audio_adjustments(
    node: Element<'_>,
    clip_start: Time,
    inherited_gain: f32,
    item: &mut AudioItem,
) {
    let adjust = enabled_child(node, "adjust-volume");
    let own_gain = adjust
        .and_then(|a| a.attribute("amount"))
        .and_then(parse_db)
        .unwrap_or(0.0);
    let container_gain = inherited_gain - own_gain;
    let clamp_db = |db: f32| db.clamp(AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB);
    let decibels = adjust
        .and_then(|a| param_keyframes(a, "amount", clip_start, parse_db))
        .map(|kfs| {
            ic_math::timeline_value(
                kfs.into_iter()
                    .map(|(t, db, i)| (t, clamp_db(db + container_gain), i))
                    .collect(),
            )
        })
        .unwrap_or_else(|| TimelineValue::new_const(clamp_db(inherited_gain)));
    item.gain_mut_or_insert().decibels = decibels;

    if let Some(adjust) = adjust {
        apply_audio_fade_children(adjust, item);
    }
    for source in node.children().filter(|n| {
        (n.has_tag_name("audio-channel-source") || n.has_tag_name("audio-role-source"))
            && n.attribute("enabled") != Some("0")
            && n.attribute("active") != Some("0")
    }) {
        apply_audio_fade_children(source, item);
        if let Some(sub_vol) = enabled_child(source, "adjust-volume") {
            apply_audio_fade_children(sub_vol, item);
        }
    }

    if let Some(panner) = enabled_child(node, "adjust-panner") {
        let pan = param_keyframes(panner, "amount", clip_start, scalar)
            .map(|kfs| {
                ic_math::timeline_value(
                    kfs.into_iter()
                        .map(|(t, v, i)| (t, (v / 100.0).clamp(-1.0, 1.0), i))
                        .collect(),
                )
            })
            .or_else(|| {
                panner
                    .attribute("amount")
                    .and_then(scalar)
                    .map(|v| TimelineValue::new_const((v / 100.0).clamp(-1.0, 1.0)))
            });
        if let Some(position) = pan {
            push_audio_modifier(item, AudioModifierEffect::Pan(PanModifier { position }));
        }
    }
}

fn apply_audio_fade_children(node: Element<'_>, item: &mut AudioItem) {
    if let Some(fade) = child(node, "fadeIn")
        && let Ok(Some(duration)) = time_attribute(fade, "duration")
    {
        apply_audio_fade(item, TransitionSide::Intro, duration);
    }
    if let Some(fade) = child(node, "fadeOut")
        && let Ok(Some(duration)) = time_attribute(fade, "duration")
    {
        apply_audio_fade(item, TransitionSide::Outro, duration);
    }
}

pub fn visual(
    node: Element<'_>,
    canvas: CanvasSize,
    size: Option<CanvasSize>,
    clip_start: Time,
    item: &mut VideoItem,
    warnings: &mut BTreeSet<String>,
) {
    let (base, conformed_height, source_height) = if matches!(item.content, VisualSource::Text(_)) {
        let base = item.transform.fallback();
        (
            base,
            canvas.height.max(1) as f32,
            canvas.height.max(1) as f32,
        )
    } else {
        let size = if item.source_width > 0 && item.source_height > 0 {
            CanvasSize {
                width: item.source_width,
                height: item.source_height,
            }
        } else {
            size.unwrap_or(canvas)
        };
        item.source_width = size.width;
        item.source_height = size.height;
        let base = match child(node, "adjust-conform").and_then(|a| a.attribute("type")) {
            Some("fill") => ResolvedTransform::cover(canvas, size.width, size.height),
            Some("none") => ResolvedTransform::natural_size(canvas, size.width, size.height),
            _ => ResolvedTransform::contain(canvas, size.width, size.height),
        };
        item.default_transform = Some(Transform::from_resolved(base));
        (base, size.height as f32 * base.scale.y, size.height as f32)
    };

    let mut transform = Transform::from_resolved(base);
    if let Some(adjust) = enabled_child(node, "adjust-transform") {
        if let Some(kfs) = param_keyframes(adjust, "scale", clip_start, vector) {
            transform.scale = ic_math::timeline_value(
                kfs.into_iter()
                    .map(|(t, s, i)| (t, base.scale * s, i))
                    .collect(),
            );
        } else if let Some(scale) = adjust.attribute("scale").and_then(vector) {
            transform.scale = TimelineValue::new_const(base.scale * scale);
        }

        if let Some(kfs) = param_keyframes(adjust, "position", clip_start, vector) {
            transform.position = ic_math::timeline_value(
                kfs.into_iter()
                    .map(|(t, p, i)| {
                        (
                            t,
                            base.position + Vec2::new(p.x, -p.y) * (conformed_height / 100.0),
                            i,
                        )
                    })
                    .collect(),
            );
        } else if let Some(pos) = adjust.attribute("position").and_then(vector) {
            transform.position = TimelineValue::new_const(
                base.position + Vec2::new(pos.x, -pos.y) * (conformed_height / 100.0),
            );
        }

        if let Some(kfs) = param_keyframes(adjust, "anchor", clip_start, vector) {
            transform.anchor = ic_math::timeline_value(
                kfs.into_iter()
                    .map(|(t, a, i)| {
                        (
                            t,
                            base.anchor + Vec2::new(a.x, -a.y) * (source_height / 100.0),
                            i,
                        )
                    })
                    .collect(),
            );
        } else if let Some(anchor) = adjust.attribute("anchor").and_then(vector) {
            transform.anchor = TimelineValue::new_const(
                base.anchor + Vec2::new(anchor.x, -anchor.y) * (source_height / 100.0),
            );
        }

        if let Some(kfs) = param_keyframes(adjust, "rotation", clip_start, scalar) {
            transform.rotation_degrees =
                ic_math::timeline_value(kfs.into_iter().map(|(t, r, i)| (t, -r, i)).collect());
        } else if let Some(rotation) = adjust.attribute("rotation").and_then(scalar) {
            transform.rotation_degrees = TimelineValue::new_const(-rotation);
        }
    }
    item.transform = transform;

    if let Some(adjust) = enabled_child(node, "adjust-blend") {
        if let Some(kfs) = param_keyframes(adjust, "amount", clip_start, scalar) {
            item.compositing.opacity = ic_math::timeline_value(
                kfs.into_iter()
                    .map(|(t, v, i)| (t, v.clamp(0.0, 1.0), i))
                    .collect(),
            );
        } else if let Some(opacity) = adjust.attribute("amount").and_then(scalar) {
            item.compositing.opacity = TimelineValue::new_const(opacity.clamp(0.0, 1.0));
        }
        if let Some(mode_name) = adjust.attribute("mode") {
            if let Some(mode) = ic_math::blend_mode_by_name(mode_name) {
                item.compositing.blend_mode = TimelineValue::new_const(mode);
            } else {
                warnings.insert(format!(
                    "Final Cut Pro blend mode '{mode_name}' is unsupported and was imported as Normal."
                ));
            }
        }
    }

    if let Some(adjust) = enabled_child(node, "adjust-crop")
        && let Some(rect) = child(adjust, "trim-rect").or_else(|| child(adjust, "crop-rect"))
    {
        let edge = |name: &str| {
            param_keyframes(rect, name, clip_start, scalar)
                .map(|kfs| {
                    ic_math::timeline_value(
                        kfs.into_iter()
                            .map(|(t, v, i)| (t, v.clamp(0.0, 99.9), i))
                            .collect(),
                    )
                })
                .unwrap_or_else(|| {
                    TimelineValue::new_const(
                        rect.attribute(name)
                            .and_then(scalar)
                            .unwrap_or(0.0)
                            .clamp(0.0, 99.9),
                    )
                })
        };
        let edges = CropEdges {
            top: edge("top"),
            right: edge("right"),
            bottom: edge("bottom"),
            left: edge("left"),
        };
        if [&edges.top, &edges.right, &edges.bottom, &edges.left]
            .iter()
            .any(|v| v.has_keyframes() || v.fallback() > 0.0)
        {
            push_raster_modifier(
                item,
                RasterModifierEffect::Crop(CropModifier::Percentage(edges)),
            );
        }
    }
}

pub struct Retiming {
    pub speed: PlaybackSpeed,
    pub source_offset_override: Option<Time>,
}

pub fn retiming(
    node: Element<'_>,
    project_fps: Fraction,
    asset_start: Time,
    warnings: &mut BTreeSet<String>,
) -> Result<Option<Retiming>, String> {
    if let Some(time_map) = child(node, "timeMap") {
        let mut pts = Vec::new();
        for pt in children(time_map, "timept") {
            if let (Some(time), Some(value)) =
                (time_attribute(pt, "time")?, time_attribute(pt, "value")?)
            {
                pts.push((time, value));
            }
        }
        pts.sort_by_key(|(time, _)| *time);
        let mut segments = Vec::new();
        let mut first_source = None;
        for pair in pts.windows(2) {
            let dt = pair[1].0.signed_sub(pair[0].0);
            if dt <= Time::ZERO {
                continue;
            }
            let dv = pair[1].1.signed_sub(pair[0].1);
            let rate = dv.seconds / dt.seconds;
            if panko_core::fraction_is_finite(rate) {
                first_source
                    .get_or_insert_with(|| pair[0].1.signed_sub(asset_start).max(Time::ZERO));
                segments.push((pair[0].0, rate));
            }
        }
        if segments.len() == 1 {
            return Ok(Some(Retiming {
                speed: TimelineValue::new_const(TimelineFraction(segments[0].1)),
                source_offset_override: first_source,
            }));
        } else if segments.len() > 1 {
            let first_t = segments[0].0;
            let kfs = segments
                .into_iter()
                .map(|(t, rate)| {
                    (
                        t.signed_sub(first_t).max(Time::ZERO),
                        TimelineFraction(rate),
                        Interpolation::Jump,
                    )
                })
                .collect();
            warnings.insert(
                "Variable Final Cut Pro time maps were approximated with stepped playback speed keyframes."
                    .into(),
            );
            return Ok(Some(Retiming {
                speed: ic_math::timeline_value(kfs),
                source_offset_override: first_source,
            }));
        }
    }
    if let Some(conform) = child(node, "conform-rate")
        && conform.attribute("scaleEnabled") != Some("0")
        && let Some(src_fps) = conform.attribute("srcFrameRate").and_then(conform_rate_fps)
        && src_fps > FRACTION_ZERO
    {
        let rate = project_fps / src_fps;
        if rate != default_playback_speed() && panko_core::fraction_is_finite(rate) {
            return Ok(Some(Retiming {
                speed: TimelineValue::new_const(TimelineFraction(rate)),
                source_offset_override: None,
            }));
        }
    }
    Ok(None)
}

pub fn apply_video_filters(
    node: Element<'_>,
    resources: &HashMap<&str, Element<'_>>,
    item: &mut VideoItem,
    warnings: &mut BTreeSet<String>,
) {
    for filter in node.children().filter(|n| {
        n.is_element()
            && n.attribute("enabled") != Some("0")
            && matches!(n.tag_name().name(), "filter-video" | "filter-video-mask")
    }) {
        let name = filter_display_name(filter, resources);
        let param_f32 = |key: &str| {
            children(filter, "param")
                .find(|p| {
                    p.attribute("name")
                        .is_some_and(|n| n.eq_ignore_ascii_case(key))
                })
                .and_then(|p| p.attribute("value"))
                .and_then(scalar)
        };
        let amount = param_f32("Amount");
        let angle = param_f32("Angle");
        if let Some(effect) =
            ic_math::classify_video_filter_by_name(name, amount, angle, amount.map(|a| a * 0.2))
        {
            push_raster_modifier(item, effect);
            warnings.insert(
                "Supported Final Cut Pro video filters were approximated with Shrimply modifiers."
                    .into(),
            );
        } else {
            warnings
                .insert("Unsupported Final Cut Pro effects and color grades were omitted.".into());
        }
    }
}

pub fn apply_audio_filters(
    node: Element<'_>,
    resources: &HashMap<&str, Element<'_>>,
    item: &mut AudioItem,
    warnings: &mut BTreeSet<String>,
) {
    for filter in children(node, "filter-audio").filter(|n| n.attribute("enabled") != Some("0")) {
        let name = filter_display_name(filter, resources);
        if let Some(effect) = ic_math::classify_audio_filter_by_name(name) {
            push_audio_modifier(item, effect);
            warnings.insert(
                "Supported Final Cut Pro audio filters were approximated with Shrimply audio modifiers."
                    .into(),
            );
        } else {
            warnings.insert("Unsupported Final Cut Pro audio effects were omitted.".into());
        }
    }
}

pub fn apply_title_style(node: Element<'_>, text: &mut TextItem) {
    let style = children(node, "text-style-def")
        .find_map(|def| child(def, "text-style"))
        .or_else(|| children(node, "text").find_map(|t| child(t, "text-style")));
    let Some(style) = style else { return };
    if let Some(font) = style.attribute("font").filter(|s| !s.is_empty()) {
        text.font_families = vec![FontFamily::Local {
            name: font.to_owned(),
        }];
    }
    if let Some(size) = style
        .attribute("fontSize")
        .and_then(scalar)
        .filter(|v| *v > 0.0)
    {
        text.font_size = TimelineValue::new_const(size);
    }
    if style.attribute("bold") == Some("1") {
        text.font_weight = TimelineValue::new_const(700.0);
    }
    if style.attribute("italic") == Some("1") {
        text.font_style = TimelineValue::new_const(TextFontStyle::Italic);
    }
    if let Some(align) = style.attribute("alignment") {
        text.h_align = TimelineValue::new_const(match align {
            "left" => TextHorizontalAlign::Left,
            "right" => TextHorizontalAlign::Right,
            "justified" => TextHorizontalAlign::Fill,
            _ => TextHorizontalAlign::Center,
        });
    }
    if let Some(color) = style.attribute("fontColor").and_then(parse_rgba_color) {
        text.color = TimelineValue::new_const(color);
    }
}

pub fn parse_rgba_color(value: &str) -> Option<Color<u8>> {
    let parts: Vec<f32> = value.split_whitespace().filter_map(scalar).collect();
    if parts.len() < 3 {
        return None;
    }
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(Color::<u8>::from_rgba(
        to_u8(parts[0]),
        to_u8(parts[1]),
        to_u8(parts[2]),
        to_u8(parts.get(3).copied().unwrap_or(1.0)),
    ))
}

pub fn filter_display_name<'a>(
    node: Element<'a>,
    resources: &HashMap<&str, Element<'a>>,
) -> &'a str {
    node.attribute("name")
        .or_else(|| {
            node.attribute("ref")
                .and_then(|id| resources.get(id))
                .and_then(|res| res.attribute("name"))
        })
        .unwrap_or("")
}

fn param_keyframes<T>(
    parent: Element<'_>,
    param_name: &str,
    clip_start: Time,
    parse: fn(&str) -> Option<T>,
) -> Option<Vec<(Time, T, Interpolation)>> {
    let param = children(parent, "param").find(|p| {
        p.attribute("name")
            .is_some_and(|name| name.eq_ignore_ascii_case(param_name))
    })?;
    let anim = child(param, "keyframeAnimation")?;
    let mut kfs = Vec::new();
    for kf in children(anim, "keyframe") {
        let time = kf.attribute("time").and_then(parse_time)?;
        let value = kf.attribute("value").and_then(parse)?;
        let interp = match kf.attribute("interp") {
            Some("easeIn") => Interpolation::SineIn,
            Some("easeOut") => Interpolation::SineOut,
            Some("ease") => Interpolation::SineInOut,
            _ => Interpolation::Linear,
        };
        kfs.push((time.signed_sub(clip_start).max(Time::ZERO), value, interp));
    }
    (!kfs.is_empty()).then_some(kfs)
}

fn parse_db(value: &str) -> Option<f32> {
    scalar(value.trim().strip_suffix("dB").unwrap_or(value.trim()))
}

pub fn scalar(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn vector(value: &str) -> Option<Vec2> {
    let mut components = value.split_whitespace();
    let x = scalar(components.next()?)?;
    let y = scalar(components.next()?)?;
    Some(Vec2::new(x, y))
}
