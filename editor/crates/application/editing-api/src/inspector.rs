use serde_json::{Value, json};
use shrimply_project_document::project::{
    AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AudioSource, CanvasSize, ClipFrameRate,
    Project, normalize_tags,
};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};
use shrimply_tts::{TtsSettings, TtsValue};
use uuid::Uuid;

use crate::edit::MutationResult;
use crate::protocol::{
    ClipAddress, GetInspectorRequest, ProjectSettingsRequest, SetClipPropertiesRequest,
    SetInspectorRequest, TrackAddress,
};

/// Document storage shared by the native inspector and the editing service.
pub trait InspectorDocument {
    fn read(&self, project: &Project) -> Result<Value, String>;
    fn replace(&self, project: &mut Project, value: Value) -> Result<(), String>;
}

pub struct ProjectTarget;

impl InspectorDocument for ProjectTarget {
    fn read(&self, project: &Project) -> Result<Value, String> {
        encode(project)
    }

    fn replace(&self, project: &mut Project, value: Value) -> Result<(), String> {
        project.replace_from_json(value).map_err(invalid_value)
    }
}

impl InspectorDocument for ClipAddress {
    fn read(&self, project: &Project) -> Result<Value, String> {
        encode(project.item(self).ok_or("inspector clip is unavailable")?)
    }

    fn replace(&self, project: &mut Project, value: Value) -> Result<(), String> {
        project
            .item_mut(self)
            .ok_or("inspector clip is unavailable")?
            .replace_from_json(value)
            .map_err(invalid_value)
    }
}

impl InspectorDocument for TrackAddress {
    fn read(&self, project: &Project) -> Result<Value, String> {
        encode(
            project
                .track(self)
                .ok_or("inspector track is unavailable")?,
        )
    }

    fn replace(&self, project: &mut Project, value: Value) -> Result<(), String> {
        project
            .track_mut(self)
            .ok_or("inspector track is unavailable")?
            .replace_from_json(value)
            .map_err(invalid_value)
    }
}

pub fn replace_field(root: &mut Value, path: &str, value: Value) -> Result<bool, String> {
    let current = root
        .pointer_mut(path)
        .ok_or_else(|| format!("inspector field is no longer available: {path}"))?;
    if *current == value {
        return Ok(false);
    }
    *current = value;
    Ok(true)
}

pub fn tts_settings_mut<'a>(
    project: &'a mut Project,
    address: &ClipAddress,
) -> Result<&'a mut TtsSettings, String> {
    let item = project
        .audio_item_mut(address)
        .ok_or("TTS clip is unavailable")?;
    let AudioSource::Tts(settings) = &mut item.source else {
        return Err("clip does not use text to speech".into());
    };
    Ok(settings)
}

enum Target {
    Project,
    Track(TrackAddress),
    Clip(ClipAddress),
}

impl Target {
    fn resolve(
        project: &Project,
        item_id: Option<Uuid>,
        track_id: Option<Uuid>,
    ) -> Result<Self, String> {
        match (item_id, track_id) {
            (None, None) => Ok(Self::Project),
            (Some(_), Some(_)) => Err("provide either item_id or track_id".into()),
            (None, Some(id)) => find_track(project, Some(id), None)
                .map(Self::Track)
                .ok_or_else(|| format!("inspector track {id} was not found")),
            (Some(id), None) => find_track(project, None, Some(id))
                .map(|addr| Self::Clip(addr.item(id)))
                .ok_or_else(|| format!("inspector clip {id} was not found")),
        }
    }

    fn read(&self, project: &Project) -> Result<Value, String> {
        match self {
            Self::Project => ProjectTarget.read(project),
            Self::Track(track) => track.read(project),
            Self::Clip(clip) => clip.read(project),
        }
    }

    fn summary(&self) -> Value {
        match self {
            Self::Project => json!({"kind":"project"}),
            Self::Track(addr) => json!({"kind":"track","address":addr}),
            Self::Clip(addr) => json!({"kind":"item","address":addr}),
        }
    }

    fn include(&self, id: &str) -> bool {
        match self {
            Self::Project => matches!(id, "/name" | "/fps" | "/canvas_size" | "/tags"),
            Self::Track(_) => id != "/items",
            Self::Clip(_) => true,
        }
    }

    fn is_writable(&self, root: &Value, id: &str, value: &Value) -> bool {
        match self {
            Self::Project => self.include(id),
            Self::Track(_) => matches!(id, "/enabled" | "/language" | "/gain_db"),
            Self::Clip(_) => {
                tts_field(root, id)
                    || matches!(id, "/playback_speed" | "/frame_rate_limit")
                    || (id == "/repeat_strategy" && root["content"]["kind"] != "sanim")
                    || clip_field(root, id, value)
            }
        }
    }

    fn write(&self, project: &mut Project, path: &str, root: Value) -> Result<(), String> {
        let field = root.pointer(path).expect("edited inspector field");
        match self {
            Self::Project => match path {
                "/tags" => {
                    let tags: Vec<String> = decode_ref(field)?;
                    project.tags = normalize_tags(&tags);
                    Ok(())
                }
                _ => {
                    let mut req = ProjectSettingsRequest::default();
                    match path {
                        "/name" => req.name = Some(decode_ref(field)?),
                        "/fps" => req.fps = Some(decode_ref(field)?),
                        "/canvas_size" => {
                            let size: CanvasSize = decode_ref(field)?;
                            (req.width, req.height) = (Some(size.width), Some(size.height));
                        }
                        _ => unreachable!("validated project property"),
                    }
                    crate::extra::settings(project, &req).map(|_| ())
                }
            },
            Self::Track(track) => match path {
                "/enabled" => {
                    shrimply_timeline_edit::edit::set_track_enabled(
                        project,
                        track,
                        decode_ref(field)?,
                    )
                    .ok_or("inspector track is unavailable")?;
                    Ok(())
                }
                "/language" => {
                    let language: Option<String> = decode_ref(field)?;
                    shrimply_timeline_edit::edit::set_caption_track_language(
                        project,
                        track,
                        language.as_deref(),
                    )
                    .map(|_| ())
                }
                "/gain_db" => {
                    let gain: f32 = decode_ref(field)?;
                    if !(AUDIO_TRACK_GAIN_MIN_DB..=AUDIO_TRACK_GAIN_MAX_DB).contains(&gain) {
                        return Err("audio track gain is out of range".into());
                    }
                    track.replace(project, root)
                }
                _ => unreachable!("validated track property"),
            },
            Self::Clip(item) => {
                if tts_field(&root, path) {
                    set_tts_input(item, project, path, &root)
                } else if path == "/playback_speed" {
                    let mut speed: shrimply_project_document::project::PlaybackSpeed =
                        shrimply_property_model::timeline_value::deserialize_timeline_value(field)
                            .map_err(crate::text)?;
                    if speed.expression.as_ref().is_some_and(|e| e.enabled) {
                        return Err("playback_speed does not support expressions".into());
                    }
                    let valid = match &mut speed.base {
                        shrimply_property_model::timeline_value::TimelineBase::Const(v) => {
                            panko_core::fraction_is_finite(v.0)
                        }
                        shrimply_property_model::timeline_value::TimelineBase::Keyframes(kfs) => {
                            kfs.sort_by_key(|k| k.time);
                            kfs.iter()
                                .all(|k| panko_core::fraction_is_finite(k.value.0))
                        }
                    };
                    if !valid {
                        return Err("playback_speed must be finite".into());
                    }
                    let mut root = root;
                    *root.pointer_mut(path).expect("edited playback_speed") =
                        crate::to_json(speed)?;
                    item.replace(project, root)
                } else if path == "/repeat_strategy" {
                    let mut req = SetClipPropertiesRequest::for_address(item.clone());
                    req.repeat_strategy = Some(decode_ref(field)?);
                    crate::edit::set_properties(project, &req).map(|_| ())
                } else if path == "/frame_rate_limit" {
                    let limit: Option<ClipFrameRate> = decode_ref(field)?;
                    if limit.is_some_and(|l| l.0 < panko_core::FRACTION_ZERO) {
                        return Err("video frame rate must be nonnegative".into());
                    }
                    item.replace(project, root)
                } else {
                    if !numbers_in_range(field) {
                        return Err("inspector number is out of range".into());
                    }
                    item.replace(project, root)
                }
            }
        }
    }

    fn affected(&self, project: &Project) -> MutationResult {
        match self {
            Self::Project => MutationResult::default(),
            Self::Track(track) => crate::edit::changed_track(project, track.track_id()),
            Self::Clip(clip) => crate::edit::changed(clip.item_id()),
        }
    }
}

pub(crate) fn get(project: &Project, request: &GetInspectorRequest) -> Result<Value, String> {
    let target = Target::resolve(project, request.item_id, request.track_id)?;
    let root = target.read(project)?;
    let id = request.property_id.as_deref();
    if let Some(id) = id {
        let prop = find_property(&target, &root, id)?;
        return Ok(json!({"target": target.summary(), "property": prop.describe()}));
    }
    let props: Vec<_> = properties(&target, &root, None)
        .iter()
        .map(Property::describe)
        .collect();
    Ok(json!({"target": target.summary(), "properties": props}))
}

pub(crate) fn set(
    project: &mut Project,
    request: &SetInspectorRequest,
) -> Result<MutationResult, String> {
    let target = Target::resolve(project, request.item_id, request.track_id)?;
    let mut root = target.read(project)?;
    let prop = find_property(&target, &root, &request.property_id)?;
    if !prop.writable {
        return Err(format!("inspector property {} is read-only", prop.id));
    }
    let path = prop.pointer;
    let value = if is_null_layer_visibility(&root, &prop.id, prop.value) {
        let visible = match &request.value {
            Value::Bool(v) => *v,
            Value::String(s) if s == "true" => true,
            Value::String(s) if s == "false" => false,
            _ => return Err("layer visibility requires true or false".into()),
        };
        encode(TimelineValue::new_const(TimelineBool::from(visible)))?
    } else {
        request.value.clone()
    };
    if !replace_field(&mut root, &path, value)? {
        return Ok(MutationResult::default());
    }
    target.write(project, &path, root)?;
    Ok(target.affected(project))
}

fn find_property<'a>(target: &Target, root: &'a Value, id: &str) -> Result<Property<'a>, String> {
    properties(target, root, Some(id))
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("inspector property {id} was not found"))
}

fn find_track(
    project: &Project,
    track_id: Option<Uuid>,
    item_id: Option<Uuid>,
) -> Option<TrackAddress> {
    crate::query::all_track_addresses(project)
        .into_iter()
        .find(|addr| {
            track_id.is_some_and(|id| addr.track_id() == id)
                || item_id.is_some_and(|id| {
                    project
                        .track(addr)
                        .is_some_and(|t| t.items().any(|i| i.id() == id))
                })
        })
}

fn tts_field(root: &Value, id: &str) -> bool {
    if root["source"]["kind"] != "tts" {
        return false;
    }
    let Some((input_path, field)) = id.rsplit_once('/') else {
        return false;
    };
    let kind = input_path
        .starts_with("/source/inputs/")
        .then(|| root.pointer(input_path).and_then(|i| i["kind"].as_str()))
        .flatten();
    matches!(
        (kind, field),
        (Some("table"), "rows") | (Some("text" | "select" | "toggle" | "number"), "value")
    )
}

fn set_tts_input(
    item: &ClipAddress,
    project: &mut Project,
    path: &str,
    root: &Value,
) -> Result<(), String> {
    let (input_path, _) = path.rsplit_once('/').expect("TTS input path");
    let key = input_path
        .strip_prefix("/source/inputs/")
        .expect("TTS input key");
    let value: TtsValue = decode_ref(root.pointer(input_path).expect("edited TTS input"))?;
    if let TtsValue::Number { value } = &value
        && !panko_core::fraction_is_finite(*value)
    {
        return Err("TTS input number must be finite".into());
    }
    tts_settings_mut(project, item)?
        .inputs
        .insert(key.replace("~1", "/").replace("~0", "~"), value);
    Ok(())
}

fn clip_field(root: &Value, id: &str, value: &Value) -> bool {
    const FIELDS: &[&str] = &[
        "/text",
        "/color",
        "/enabled",
        "/beat_detection",
        "/role",
        "/speed_method",
        "/styling_enabled",
        "/layout_enabled",
        "/h_align",
        "/v_align",
        "/position_x",
        "/position_y",
        "/font",
        "/font_scale",
        "/writing_direction",
        "/edge_style",
        "/text_color",
        "/background_color",
        "/edge_color",
    ];
    const GROUPS: &[&str] = &[
        "transform",
        "compositing",
        "modifiers",
        "visibility",
        "motion_blur",
        "sample_method",
        "transitions",
        "color",
    ];
    const CONTENT: &[&str] = &[
        "text",
        "shape",
        "background",
        "pdf",
        "asciinema",
        "blender",
        "web_animation",
        "browser",
        "layered_image",
        "obj",
        "gaussian",
    ];
    const READ_ONLY: &[&str] = &[
        "id",
        "kind",
        "type",
        "file",
        "path",
        "project_path",
        "project_file",
        "image_path",
        "environment_file",
        "target_item_id",
        "keyframes",
        "cache",
        "cache_key",
        "analysis",
        "analysis_generation",
        "track_id",
        "expression",
    ];
    let Some((group, _)) = id.strip_prefix('/').and_then(|s| s.split_once('/')) else {
        return FIELDS.contains(&id);
    };
    let content = group == "content"
        && root["content"]["kind"]
            .as_str()
            .is_some_and(|k| CONTENT.contains(&k));
    let generator = group == "source" && root["source"]["kind"] == "generator";
    is_null_layer_visibility(root, id, value)
        || ((GROUPS.contains(&group) || content || generator)
            && !id.split('/').any(|seg| READ_ONLY.contains(&seg))
            && (matches!(value, Value::Bool(_) | Value::Number(_) | Value::String(_))
                || value
                    .as_array()
                    .is_some_and(|vs| !vs.is_empty() && vs.iter().all(Value::is_number))))
}

fn is_null_layer_visibility(root: &Value, id: &str, value: &Value) -> bool {
    value.is_null()
        && root.pointer("/content/kind").and_then(Value::as_str) == Some("layered_image")
        && matches!(
            id.strip_prefix('/')
                .unwrap_or("")
                .split('/')
                .collect::<Vec<_>>()
                .as_slice(),
            ["content", "layers", _, "visibility"]
        )
}

fn numbers_in_range(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.as_f64().is_some_and(|v| v.abs() <= f64::from(f32::MAX)),
        Value::Array(vs) => vs.iter().all(numbers_in_range),
        Value::Object(fs) => fs.values().all(numbers_in_range),
        _ => true,
    }
}

struct Property<'a> {
    id: String,
    pointer: String,
    value: &'a Value,
    writable: bool,
}

impl Property<'_> {
    fn describe(&self) -> Value {
        json!({"id": self.id, "value": self.value, "writable": self.writable})
    }
}

fn properties<'a>(target: &Target, root: &'a Value, requested: Option<&str>) -> Vec<Property<'a>> {
    fn visit<'a>(
        target: &Target,
        root: &Value,
        requested: Option<&str>,
        mut prop: Property<'a>,
        output: &mut Vec<Property<'a>>,
    ) {
        if !prop.id.is_empty()
            && (!target.include(&prop.id)
                || requested.is_some_and(|id| {
                    id != prop.id
                        && !id
                            .strip_prefix(prop.id.as_str())
                            .is_some_and(|s| s.starts_with('/'))
                }))
        {
            return;
        }
        prop.writable = target.is_writable(root, &prop.id, prop.value);
        if prop.writable {
            output.push(prop);
            return;
        }
        let mut child = |id: &str, pointer: &str, value| {
            visit(
                target,
                root,
                requested,
                Property {
                    id: format!("{}/{id}", prop.id),
                    pointer: format!("{}/{pointer}", prop.pointer),
                    value,
                    writable: false,
                },
                output,
            );
        };
        if let Some(fields) = prop.value.as_object().filter(|f| !f.is_empty()) {
            for (key, value) in fields {
                let key = crate::preview::escape_json_pointer(key);
                child(&key, &key, value);
            }
        } else if let Some(entries) = prop
            .value
            .as_array()
            .filter(|es| !es.is_empty() && es.iter().all(|e| entry_id(e).is_some()))
        {
            for (index, value) in entries.iter().enumerate() {
                let id = entry_id(value).expect("inspector entry UUID");
                child(&format!("@{id}"), &index.to_string(), value);
            }
        } else {
            output.push(prop);
        }
    }

    let mut output = Vec::new();
    visit(
        target,
        root,
        requested,
        Property {
            id: String::new(),
            pointer: String::new(),
            value: root,
            writable: false,
        },
        &mut output,
    );
    output
}

fn entry_id(entry: &Value) -> Option<Uuid> {
    entry.get("id")?.as_str()?.parse().ok()
}

fn encode(value: impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(invalid_value)
}

fn decode_ref<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, String> {
    T::deserialize(value).map_err(invalid_value)
}

fn invalid_value(error: serde_json::Error) -> String {
    format!("invalid inspector value: {error}")
}
