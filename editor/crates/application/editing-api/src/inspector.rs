use serde_json::{Value, json};
use shrimply_project_document::project::{AudioSource, Project, normalize_tags};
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

fn resolve(
    project: &Project,
    item_id: Option<Uuid>,
    track_id: Option<Uuid>,
) -> Result<Target, String> {
    match (item_id, track_id) {
        (None, None) => Ok(Target::Project),
        (Some(_), Some(_)) => Err("provide either item_id or track_id".into()),
        (None, Some(id)) => find_track(project, Some(id), None)
            .map(Target::Track)
            .ok_or_else(|| format!("inspector track {id} was not found")),
        (Some(id), None) => find_track(project, None, Some(id))
            .map(|addr| Target::Clip(addr.item(id)))
            .ok_or_else(|| format!("inspector clip {id} was not found")),
    }
}

pub fn get(project: &Project, request: &GetInspectorRequest) -> Result<Value, String> {
    let id = request.property_id.as_deref();
    match resolve(project, request.item_id, request.track_id)? {
        Target::Project => get_target(&ProjectTarget, project, id),
        Target::Track(track) => get_target(&track, project, id),
        Target::Clip(clip) => get_target(&clip, project, id),
    }
}

pub fn set(project: &mut Project, request: &SetInspectorRequest) -> Result<MutationResult, String> {
    match resolve(project, request.item_id, request.track_id)? {
        Target::Project => set_target(&ProjectTarget, project, request),
        Target::Track(track) => set_target(&track, project, request),
        Target::Clip(clip) => set_target(&clip, project, request),
    }
}

fn find_track(
    project: &Project,
    track_id: Option<Uuid>,
    item_id: Option<Uuid>,
) -> Option<TrackAddress> {
    let matches = |tid: Uuid, mut items: &mut dyn Iterator<Item = Uuid>| {
        track_id.is_some_and(|id| tid == id)
            || item_id.is_some_and(|id| (&mut items).any(|i| i == id))
    };
    if let Some(t) = project
        .comment_tracks
        .iter()
        .find(|t| matches(t.id, &mut t.items.iter().map(|i| i.id)))
    {
        return Some(TrackAddress::Comment { track_id: t.id });
    }
    if let Some(t) = project
        .caption_tracks
        .iter()
        .find(|t| matches(t.id, &mut t.items.iter().map(|i| i.id)))
    {
        return Some(TrackAddress::Caption { track_id: t.id });
    }
    for path in crate::query::concrete_scope_paths(project) {
        if let Some(t) = project.video_tracks_for_path(&path).and_then(|ts| {
            ts.iter()
                .find(|t| matches(t.id, &mut t.items.iter().map(|i| i.id)))
        }) {
            return Some(TrackAddress::Video {
                sequence_path: path,
                track_id: t.id,
            });
        }
        if let Some(t) = project.audio_tracks_for_path(&path).and_then(|ts| {
            ts.iter()
                .find(|t| matches(t.id, &mut t.items.iter().map(|i| i.id)))
        }) {
            return Some(TrackAddress::Audio {
                sequence_path: path,
                track_id: t.id,
            });
        }
    }
    None
}

trait Catalog: InspectorDocument + Sized + 'static {
    const WRITERS: &'static [Field<Self>];
    fn summary(&self) -> Value;
    fn include(&self, _id: &str) -> bool {
        true
    }
    fn affected(&self, _project: &Project) -> Result<MutationResult, String> {
        Ok(MutationResult::default())
    }
}

fn get_target<T: Catalog>(
    target: &T,
    project: &Project,
    id: Option<&str>,
) -> Result<Value, String> {
    let root = target.read(project)?;
    let props = properties(target, &root, id);
    if let Some(id) = id {
        let prop = props
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("inspector property {id} was not found"))?;
        return Ok(json!({"target": target.summary(), "property": prop.describe()}));
    }
    let props: Vec<_> = props.iter().map(Property::describe).collect();
    Ok(json!({"target": target.summary(), "properties": props}))
}

fn set_target<T: Catalog>(
    target: &T,
    project: &mut Project,
    request: &SetInspectorRequest,
) -> Result<MutationResult, String> {
    let mut root = target.read(project)?;
    let id = &request.property_id;
    let prop = properties(target, &root, Some(id))
        .into_iter()
        .find(|p| p.id == *id)
        .ok_or_else(|| format!("inspector property {id} was not found"))?;
    let write = prop
        .write
        .ok_or_else(|| format!("inspector property {} is read-only", prop.id))?;
    let path = prop.pointer;
    if !replace_field(&mut root, &path, request.value.clone())? {
        return Ok(MutationResult::default());
    }
    write(target, project, Edit { path: &path, root })?;
    target.affected(project)
}

struct Edit<'a> {
    path: &'a str,
    root: Value,
}

impl Edit<'_> {
    fn value<T: serde::de::DeserializeOwned>(&mut self) -> Result<T, String> {
        decode(
            self.root
                .pointer_mut(self.path)
                .expect("edited field")
                .take(),
        )
    }
}

type Setter<T> = fn(&T, &mut Project, Edit<'_>) -> Result<(), String>;

enum Selector {
    Exact(&'static str),
    Predicate(fn(&Value, &str, &Value) -> bool),
}

struct Field<T> {
    selector: Selector,
    write: Setter<T>,
}

impl<T> Field<T> {
    const fn exact(id: &'static str, write: Setter<T>) -> Self {
        Self {
            selector: Selector::Exact(id),
            write,
        }
    }
    const fn pattern(predicate: fn(&Value, &str, &Value) -> bool, write: Setter<T>) -> Self {
        Self {
            selector: Selector::Predicate(predicate),
            write,
        }
    }
    fn applies(&self, root: &Value, id: &str, value: &Value) -> bool {
        match self.selector {
            Selector::Exact(expected) => id == expected,
            Selector::Predicate(pred) => pred(root, id, value),
        }
    }
}

impl Catalog for ProjectTarget {
    const WRITERS: &'static [Field<Self>] = &[
        Field::exact("/name", |_, project, mut edit| {
            crate::extra::settings(
                project,
                &ProjectSettingsRequest {
                    name: Some(edit.value()?),
                    ..Default::default()
                },
            )
            .map(|_| ())
        }),
        Field::exact("/fps", |_, project, mut edit| {
            crate::extra::settings(
                project,
                &ProjectSettingsRequest {
                    fps: Some(edit.value()?),
                    ..Default::default()
                },
            )
            .map(|_| ())
        }),
        Field::exact("/canvas_size", |_, project, mut edit| {
            let size: shrimply_project_document::project::CanvasSize = edit.value()?;
            crate::extra::settings(
                project,
                &ProjectSettingsRequest {
                    width: Some(size.width),
                    height: Some(size.height),
                    ..Default::default()
                },
            )
            .map(|_| ())
        }),
        Field::exact("/tags", |_, project, mut edit| {
            let tags: Vec<String> = edit.value()?;
            project.tags = normalize_tags(&tags);
            Ok(())
        }),
    ];

    fn summary(&self) -> Value {
        json!({"kind":"project"})
    }

    fn include(&self, id: &str) -> bool {
        Self::WRITERS
            .iter()
            .any(|f| matches!(f.selector, Selector::Exact(path) if path == id))
    }
}

impl Catalog for TrackAddress {
    const WRITERS: &'static [Field<Self>] = &[
        Field::exact("/enabled", |track, project, mut edit| {
            shrimply_timeline_edit::edit::set_track_enabled(project, track, edit.value()?)
                .ok_or("inspector track is unavailable")?;
            Ok(())
        }),
        Field::exact("/language", |track, project, mut edit| {
            let language: Option<String> = edit.value()?;
            shrimply_timeline_edit::edit::set_caption_track_language(
                project,
                track,
                language.as_deref(),
            )
            .map(|_| ())
        }),
        Field::exact("/gain_db", |track, project, edit| {
            use shrimply_project_document::project::{
                AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB,
            };
            let gain: f32 = decode(edit.root["gain_db"].clone())?;
            if !(AUDIO_TRACK_GAIN_MIN_DB..=AUDIO_TRACK_GAIN_MAX_DB).contains(&gain) {
                return Err("audio track gain is out of range".into());
            }
            track.replace(project, edit.root)
        }),
    ];

    fn summary(&self) -> Value {
        json!({"kind":"track", "address":self})
    }

    fn include(&self, id: &str) -> bool {
        id != "/items"
    }

    fn affected(&self, project: &Project) -> Result<MutationResult, String> {
        crate::edit::changed_track(project, self.track_id())
    }
}

impl Catalog for ClipAddress {
    const WRITERS: &'static [Field<Self>] = &[
        Field::pattern(tts_field, set_tts_input),
        Field::exact("/playback_speed", |item, project, mut edit| {
            crate::edit::set_properties(
                project,
                &SetClipPropertiesRequest {
                    address: item.clone(),
                    playback_speed: Some(edit.value()?),
                    text: None,
                    enabled: None,
                    gain_db: None,
                    repeat_strategy: None,
                },
            )
            .map(|_| ())
        }),
        Field::exact("/frame_rate_limit", |item, project, edit| {
            let limit: Option<shrimply_project_document::project::ClipFrameRate> =
                decode(edit.root["frame_rate_limit"].clone())?;
            if limit.is_some_and(|l| l.0 < panko_core::FRACTION_ZERO) {
                return Err("video frame rate must be nonnegative".into());
            }
            item.replace(project, edit.root)
        }),
        Field::pattern(
            |root, id, _| id == "/repeat_strategy" && root["content"]["kind"] != "sanim",
            |item, project, mut edit| {
                crate::edit::set_properties(
                    project,
                    &SetClipPropertiesRequest {
                        address: item.clone(),
                        repeat_strategy: Some(edit.value()?),
                        text: None,
                        enabled: None,
                        gain_db: None,
                        playback_speed: None,
                    },
                )
                .map(|_| ())
            },
        ),
        Field::pattern(clip_field, set_clip_field),
    ];

    fn summary(&self) -> Value {
        json!({"kind":"item", "address":self})
    }

    fn affected(&self, _project: &Project) -> Result<MutationResult, String> {
        Ok(crate::edit::changed(self.item_id()))
    }
}

fn tts_field(root: &Value, id: &str, _: &Value) -> bool {
    if root["source"]["kind"] != "tts" {
        return false;
    }
    let Some((input_path, field)) = id.rsplit_once('/') else {
        return false;
    };
    if !input_path.starts_with("/source/inputs/") {
        return false;
    }
    let kind = root.pointer(input_path).and_then(|i| i["kind"].as_str());
    matches!(
        (kind, field),
        (Some("table"), "rows") | (Some("text" | "select" | "toggle" | "number"), "value")
    )
}

fn set_tts_input(
    item: &ClipAddress,
    project: &mut Project,
    mut edit: Edit<'_>,
) -> Result<(), String> {
    let (input_path, _) = edit.path.rsplit_once('/').expect("TTS input path");
    let key = input_path
        .strip_prefix("/source/inputs/")
        .expect("TTS input key");
    let value: TtsValue = decode(
        edit.root
            .pointer_mut(input_path)
            .expect("edited TTS input")
            .take(),
    )?;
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
        "gain",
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
        "blender",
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
    (GROUPS.contains(&group) || content || generator)
        && !id.split('/').any(|seg| READ_ONLY.contains(&seg))
        && (matches!(value, Value::Bool(_) | Value::Number(_) | Value::String(_))
            || value
                .as_array()
                .is_some_and(|vs| !vs.is_empty() && vs.iter().all(Value::is_number)))
}

fn set_clip_field(item: &ClipAddress, project: &mut Project, edit: Edit<'_>) -> Result<(), String> {
    fn numbers_in_range(value: &Value) -> bool {
        match value {
            Value::Number(n) => n.as_f64().is_some_and(|v| v.abs() <= f64::from(f32::MAX)),
            Value::Array(vs) => vs.iter().all(numbers_in_range),
            Value::Object(fs) => fs.values().all(numbers_in_range),
            _ => true,
        }
    }
    let value = edit
        .root
        .pointer(edit.path)
        .expect("edited inspector field");
    if !numbers_in_range(value) {
        return Err("inspector number is out of range".into());
    }
    item.replace(project, edit.root)
}

struct Property<'a, T> {
    id: String,
    pointer: String,
    value: &'a Value,
    write: Option<Setter<T>>,
}

impl<T> Property<'_, T> {
    fn describe(&self) -> Value {
        json!({"id": self.id, "value": self.value, "writable": self.write.is_some()})
    }
}

fn properties<'a, T: Catalog>(
    catalog: &T,
    root: &'a Value,
    requested: Option<&str>,
) -> Vec<Property<'a, T>> {
    fn visit<'a, T: Catalog>(
        catalog: &T,
        root: &Value,
        requested: Option<&str>,
        mut prop: Property<'a, T>,
        output: &mut Vec<Property<'a, T>>,
    ) {
        if !prop.id.is_empty()
            && (!catalog.include(&prop.id)
                || requested.is_some_and(|id| {
                    id != prop.id
                        && !id
                            .strip_prefix(prop.id.as_str())
                            .is_some_and(|s| s.starts_with('/'))
                }))
        {
            return;
        }
        prop.write = T::WRITERS
            .iter()
            .find(|f| f.applies(root, &prop.id, prop.value))
            .map(|f| f.write);
        if prop.write.is_some() {
            output.push(prop);
            return;
        }
        let mut child = |id: &str, pointer: &str, value| {
            visit(
                catalog,
                root,
                requested,
                Property {
                    id: format!("{}/{id}", prop.id),
                    pointer: format!("{}/{pointer}", prop.pointer),
                    value,
                    write: None,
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
        catalog,
        root,
        requested,
        Property {
            id: String::new(),
            pointer: String::new(),
            value: root,
            write: None,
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

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(invalid_value)
}

fn invalid_value(error: serde_json::Error) -> String {
    format!("invalid inspector value: {error}")
}
