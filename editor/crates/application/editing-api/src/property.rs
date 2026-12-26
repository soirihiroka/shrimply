use panko::Vec2;
use panko_core::Time;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shrimply_project_document::project::{
    ItemAddress, ItemKind, Project, ResolvedTransform, Transform,
};
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, TimelineBase, TimelineBool, TimelineCurveKeyframe,
    TimelineExpression, TimelineFraction, TimelineScalar, TimelineValue, TimelineValueType,
    edit_curve_value, remove_keyframes,
};
use uuid::Uuid;

use crate::edit::{MutationResult, changed, frame};
use crate::inspector::InspectorDocument;
use crate::protocol::{EditOperation, KeyframeInput, KeyframeValue};
use crate::{text, to_json};

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum NumericProperty {
    Integer(TimelineValue<i64>),
    Scalar(TimelineValue<f32>),
    Vector(TimelineValue<Vec2>),
    Fraction(TimelineValue<TimelineFraction>),
}

fn is_fraction_property(path: &str, property: &Value) -> bool {
    path == "/playback_speed"
        || property.pointer("/base/const/numerator").is_some()
        || property
            .pointer("/base/keyframes/0/value/numerator")
            .is_some()
}

pub(crate) fn apply(
    project: &mut Project,
    operation: &EditOperation,
) -> Result<MutationResult, String> {
    fn strip_expr(p: &str) -> &str {
        p.strip_suffix("/expression").unwrap_or(p)
    }
    let item_id = match operation {
        EditOperation::UpsertKeyframes(req) => {
            let frames =
                keyframe_times(project, &req.address, req.keyframes.iter().map(|k| k.frame))?;
            let inputs = req.keyframes.iter().zip(frames.into_iter().map(|(_, t)| t));
            edit_property(project, &req.address, &req.property_path, |property| {
                let raw = property.take();
                let value = match req.keyframes[0].value {
                    KeyframeValue::Scalar(_) => {
                        if is_fraction_property(&req.property_path, &raw) {
                            upsert(raw, inputs, |v| match v {
                                KeyframeValue::Scalar(v) if v.is_finite() => {
                                    Some(TimelineFraction::from_f64(f64::from(v)))
                                }
                                _ => None,
                            })
                            .map(NumericProperty::Fraction)
                        } else {
                            upsert(raw, inputs, |v| match v {
                                KeyframeValue::Scalar(v) if v.is_finite() => Some(v),
                                _ => None,
                            })
                            .map(NumericProperty::Scalar)
                        }
                    }
                    KeyframeValue::Vec2(_) => upsert(raw, inputs, |v| match v {
                        KeyframeValue::Vec2(v) if v.x.is_finite() && v.y.is_finite() => {
                            Some(Vec2::new(v.x, v.y))
                        }
                        _ => None,
                    })
                    .map(NumericProperty::Vector),
                }?;
                *property = to_json(value)?;
                Ok(())
            })?
        }
        EditOperation::DeleteKeyframes(req) => {
            let frames = keyframe_times(project, &req.address, req.frames.iter().copied())?;
            edit_property(project, &req.address, &req.property_path, |property| {
                let raw = property.take();
                let mut value = if is_fraction_property(&req.property_path, &raw) {
                    NumericProperty::Fraction(
                        serde_json::from_value(raw)
                            .map_err(|_| "only numeric scalar and vec2 keyframes are supported")?,
                    )
                } else {
                    serde_json::from_value(raw)
                        .map_err(|_| "only numeric scalar and vec2 keyframes are supported")?
                };
                match &mut value {
                    NumericProperty::Fraction(v) => delete(v, &frames)?,
                    NumericProperty::Integer(v) => delete(v, &frames)?,
                    NumericProperty::Scalar(v) => delete(v, &frames)?,
                    NumericProperty::Vector(v) => delete(v, &frames)?,
                }
                *property = to_json(value)?;
                Ok(())
            })?
        }
        EditOperation::UpsertPropertyExpression(req) => {
            if strip_expr(&req.property_path) == "/playback_speed" {
                return Err("playback_speed does not support expressions".into());
            }
            if req.source.as_ref().is_some_and(|s| s.trim().is_empty())
                || (req.source.is_none() && req.enabled.is_none())
            {
                return Err("provide a nonempty source or an enabled state".into());
            }
            edit_property(
                project,
                &req.address,
                strip_expr(&req.property_path),
                |property| {
                    let slot = &mut property["expression"];
                    let current: Option<TimelineExpression> =
                        serde_json::from_value(slot.take()).map_err(text)?;
                    let expression = match current {
                        Some(mut expr) => {
                            expr.update(req.source.clone(), req.enabled);
                            expr
                        }
                        None => TimelineExpression::new(
                            req.source
                                .clone()
                                .ok_or("a new expression requires source")?,
                            req.enabled.unwrap_or(true),
                        ),
                    };
                    *slot = to_json(expression)?;
                    Ok(())
                },
            )?
        }
        EditOperation::DeletePropertyExpression(req) => edit_property(
            project,
            &req.address,
            strip_expr(&req.property_path),
            |property| {
                if property["expression"].take().is_null() {
                    return Err("property has no expression".into());
                }
                Ok(())
            },
        )?,
        _ => unreachable!("property operation"),
    };
    Ok(changed(item_id))
}

fn require_timeline_clip(address: &ItemAddress, msg: &str) -> Result<(), String> {
    if !matches!(address.kind(), ItemKind::Video | ItemKind::Audio) {
        return Err(msg.into());
    }
    Ok(())
}

fn keyframe_times(
    project: &Project,
    address: &ItemAddress,
    frames: impl Iterator<Item = u64>,
) -> Result<Vec<(u64, Time)>, String> {
    require_timeline_clip(address, "this clip does not support keyframes")?;
    let (start, end) = project.item(address).ok_or("clip was not found")?.times();
    let track = address.track();
    let times = frames
        .map(|f| {
            let timeline_time = frame(project, f)?;
            let sequence_time = project
                .timeline_time_to_sequence(&track, timeline_time)
                .ok_or("clip scope does not resolve in the project")?;
            if sequence_time < start || sequence_time > end {
                return Err(format!("projected frame {f} is outside the addressed clip"));
            }
            let local = project
                .keyframe_time(address, timeline_time)
                .ok_or("clip keyframe time could not be resolved")?;
            Ok((f, local))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if times.is_empty() {
        return Err("provide at least one keyframe".into());
    }
    let mut sorted: Vec<_> = times.iter().map(|(_, t)| *t).collect();
    sorted.sort_unstable();
    if sorted.windows(2).any(|pair| pair[0].approx_eq(pair[1])) {
        return Err("request contains duplicate projected frames".into());
    }
    Ok(times)
}

fn upsert<'a, T>(
    property: Value,
    inputs: impl Iterator<Item = (&'a KeyframeInput, Time)>,
    parse: impl Fn(KeyframeValue) -> Option<T>,
) -> Result<TimelineValue<T>, String>
where
    T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>>,
    TimelineValue<T>: serde::de::DeserializeOwned,
{
    let mismatch = "keyframe values must be finite and match the addressed property type";
    let mut value: TimelineValue<T> = serde_json::from_value(property).map_err(|_| mismatch)?;
    if matches!(value.base, TimelineBase::Const(_)) {
        value.base = TimelineBase::Keyframes(Vec::new());
    }
    for (input, time) in inputs {
        edit_curve_value(
            &mut value,
            time,
            parse(input.value).ok_or(mismatch)?,
            |_, _| false,
            CurveEditPolicy {
                unchanged_keyframe_is_noop: false,
                insert: CurveKeyframeInsert::Default,
            },
        );
        if let TimelineBase::Keyframes(kfs) = &mut value.base {
            kfs.iter_mut()
                .find(|kf| kf.time == time)
                .expect("edited keyframe must exist")
                .interpolation_to_next = input.interpolation;
        }
    }
    Ok(value)
}

fn delete<T>(value: &mut TimelineValue<T>, frames: &[(u64, Time)]) -> Result<(), String>
where
    T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>>,
{
    let TimelineBase::Keyframes(kfs) = &value.base else {
        return Err("property is not keyframed".into());
    };
    let fallback = kfs
        .first()
        .ok_or("property has no keyframes")?
        .value
        .clone();
    for (frame, time) in frames {
        if !kfs.iter().any(|kf| kf.time.approx_eq(*time)) {
            return Err(format!("no keyframe exists at projected frame {frame}"));
        }
    }
    remove_keyframes(
        value,
        |kf| frames.iter().any(|(_, t)| kf.time.approx_eq(*t)),
        fallback,
    );
    Ok(())
}

fn resolve_property_mut<'a>(
    item: &'a mut Value,
    path: &str,
) -> Result<Option<&'a mut Value>, String> {
    let Some(rest) = path.strip_prefix('/') else {
        return Ok(None);
    };
    let is_layered_image =
        item.pointer("/content/kind").and_then(Value::as_str) == Some("layered_image");
    let segments: Vec<&str> = rest.split('/').collect();
    let mut current = item;
    for (depth, &segment) in segments.iter().enumerate() {
        let next = match (current, segment.strip_prefix('@')) {
            (Value::Array(entries), Some(id)) => {
                let Some(index) = entries
                    .iter()
                    .position(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
                else {
                    return Ok(None);
                };
                &mut entries[index]
            }
            (Value::Array(entries), None) => {
                let Ok(index) = segment.parse::<usize>() else {
                    return Ok(None);
                };
                let Some(entry) = entries.get_mut(index) else {
                    return Ok(None);
                };
                entry
            }
            (Value::Object(map), _) => {
                let key = segment.replace("~1", "/").replace("~0", "~");
                let Some(entry) = map.get_mut(&key) else {
                    return Ok(None);
                };
                entry
            }
            _ => return Ok(None),
        };
        if is_layered_image
            && depth == 3
            && segments[0] == "content"
            && segments[1] == "layers"
            && next.is_null()
        {
            match segment {
                "visibility" if segments.len() == 4 => {
                    *next = to_json(TimelineValue::new_const(TimelineBool::True))?;
                }
                "transform" if segments.len() > 4 => {
                    *next = to_json(Transform::from_resolved(ResolvedTransform::IDENTITY))?;
                }
                _ => {}
            }
        }
        current = next;
    }
    Ok(Some(current))
}

fn edit_property(
    project: &mut Project,
    address: &ItemAddress,
    path: &str,
    edit: impl FnOnce(&mut Value) -> Result<(), String>,
) -> Result<Uuid, String> {
    if !path.starts_with('/') {
        return Err("property_path must be a JSON Pointer beginning with /".into());
    }
    require_timeline_clip(address, "this clip does not contain timeline properties")?;
    let mut item = address.read(project)?;
    let property = resolve_property_mut(&mut item, path)?
        .filter(|p| {
            p.get("id").is_some_and(Value::is_string) && p.get("base").is_some_and(Value::is_object)
        })
        .ok_or_else(|| format!("timeline property {path} was not found"))?;
    edit(property)?;
    address.replace(project, item)?;
    Ok(address.item_id())
}
