use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use super::{Project, Time};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectChanges {
    changes: Vec<Change>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Change {
    path: Box<[Segment<Box<str>>]>,
    before: Field,
    after: Field,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Segment<T> {
    Field(T),
    Item(T),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Field {
    Missing,
    Present(Value),
}

#[derive(Debug)]
pub enum ChangeError {
    Conflict(String),
    Invalid(String),
}

impl std::fmt::Display for ChangeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Conflict(path) => write!(formatter, "project changed at {path}"),
            Self::Invalid(error) => formatter.write_str(error),
        }
    }
}

impl std::error::Error for ChangeError {}

impl ProjectChanges {
    /// Capture document changes with prior values as merge preconditions.
    pub fn between(before: &Project, after: &Project) -> Result<Self, serde_json::Error> {
        let mut changes = Vec::new();
        let before = shared_value(before)?;
        let after = shared_value(after)?;
        collect(&mut Vec::new(), Some(&before), Some(&after), &mut changes);
        Ok(Self { changes })
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// A missing value distinguishes additions and removals from edits.
    pub fn previews(&self) -> impl Iterator<Item = (String, Option<String>, Option<String>)> {
        self.changes.iter().map(|change| {
            (
                change.location(),
                change.before.preview(),
                change.after.preview(),
            )
        })
    }

    /// Apply the changes atomically if their prior values still match.
    pub fn apply(&self, project: &Project) -> Result<Project, ChangeError> {
        self.apply_inner(project, false)
    }

    /// Check that an unacknowledged submission is already reflected in the document.
    pub fn confirm(&self, project: &Project) -> Result<Project, ChangeError> {
        self.apply_inner(project, true)
    }

    fn apply_inner(&self, project: &Project, retry: bool) -> Result<Project, ChangeError> {
        let apply = |mut value: Value| {
            for change in &self.changes {
                change.apply(&mut value, retry)?;
            }
            Ok(value)
        };
        let candidate =
            shared_value(project).map_err(|error| ChangeError::Invalid(error.to_string()))?;
        let candidate = match apply(candidate) {
            Err(error @ ChangeError::Conflict(_)) if !project.asset_files.is_empty() => {
                // A queued pre-manifest edit may still compare backing paths in the timeline.
                let mut legacy = project.clone();
                legacy.clear_view_state();
                legacy.visit_timeline_assets_mut(|asset| {
                    if asset.project_path().is_some() {
                        *asset = super::Asset::new(asset.path());
                    }
                });
                let legacy = serde_json::to_value(legacy)
                    .map_err(|error| ChangeError::Invalid(error.to_string()))?;
                apply(legacy).map_err(|_| error)?
            }
            result => result?,
        };
        let mut candidate: Project = serde_json::from_value(candidate)
            .map_err(|error| ChangeError::Invalid(error.to_string()))?;
        candidate.shared_revision = project.shared_revision.clone();
        candidate.copy_view_state_from(project);
        candidate.inherit_asset_readers(project);
        candidate.index_assets().map_err(ChangeError::Invalid)?;
        candidate.validate().map_err(ChangeError::Invalid)?;
        Ok(candidate)
    }
}

fn shared_value(project: &Project) -> Result<Value, serde_json::Error> {
    let mut project = project.clone();
    project.clear_view_state();
    project
        .index_assets()
        .map_err(|error| serde_json::Error::io(std::io::Error::other(error)))?;
    serde_json::to_value(project)
}

impl Change {
    fn location(&self) -> String {
        self.path
            .iter()
            .map(|part| match part {
                Segment::Field(name) | Segment::Item(name) => name.as_ref(),
            })
            .collect::<Vec<_>>()
            .join("/")
    }
    fn apply(&self, project: &mut Value, retry: bool) -> Result<(), ChangeError> {
        let (last, parents) = self
            .path
            .split_last()
            .ok_or_else(|| ChangeError::Invalid("change must address a document field".into()))?;
        let conflict = || ChangeError::Conflict(self.location());
        let parent = parents
            .iter()
            .try_fold(project, |parent, segment| match segment {
                Segment::Field(key) => parent.as_object_mut()?.get_mut(key.as_ref()),
                Segment::Item(id) => parent
                    .as_array_mut()?
                    .iter_mut()
                    .find(|item| item_id(item) == Some(id)),
            })
            .ok_or_else(conflict)?;
        let check = |current: Option<&Value>| {
            let expected = if retry { &self.after } else { &self.before };
            expected.matches(current).then_some(()).ok_or_else(conflict)
        };
        match last {
            Segment::Field(key) => {
                let fields = parent.as_object_mut().ok_or_else(conflict)?;
                check(fields.get(key.as_ref()))?;
                if !retry {
                    match &self.after {
                        Field::Present(value) => {
                            fields.insert(key.to_string(), value.clone());
                        }
                        Field::Missing => {
                            fields.remove(key.as_ref());
                        }
                    }
                }
            }
            Segment::Item(id) => {
                let items = parent.as_array_mut().ok_or_else(conflict)?;
                let index = items.iter().position(|item| item_id(item) == Some(id));
                check(index.map(|i| &items[i]))?;
                if !retry {
                    match (&self.after, index) {
                        (Field::Present(item), Some(index)) if item_id(item) == Some(id) => {
                            items[index] = item.clone();
                        }
                        (Field::Missing, Some(index)) => {
                            items.remove(index);
                        }
                        (Field::Missing, None) => {}
                        (Field::Present(item), None) if item_id(item) == Some(id) => {
                            let start = item_start(item).ok_or_else(conflict)?;
                            let index = items
                                .iter()
                                .position(|existing| {
                                    item_start(existing).is_none_or(|time| time >= start)
                                })
                                .unwrap_or(items.len());
                            items.insert(index, item.clone());
                        }
                        _ => {
                            return Err(ChangeError::Invalid(
                                "an item change must preserve its ID".into(),
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl Field {
    fn preview(&self) -> Option<String> {
        Some(match self {
            Self::Missing => return None,
            Self::Present(Value::Array(a)) => format!("[{}]", a.len()),
            Self::Present(Value::Object(o)) => format!("{{{}}}", o.len()),
            Self::Present(Value::String(s)) if !s.is_empty() => {
                let mut chars = s.chars();
                let mut preview = chars.by_ref().take(96).collect::<String>();
                if chars.next().is_some() {
                    preview.push('…');
                }
                preview.replace(['\r', '\n', '\u{2028}', '\u{2029}'], "↵")
            }
            Self::Present(v) => v.to_string(),
        })
    }
    fn matches(&self, value: Option<&Value>) -> bool {
        match self {
            Self::Missing => value.is_none(),
            Self::Present(expected) => value == Some(expected),
        }
    }
}

fn item_id(value: &Value) -> Option<&str> {
    value.get("id")?.as_str()
}

fn item_start(value: &Value) -> Option<Time> {
    Time::deserialize(value.get("start")?).ok()
}

fn collect<'a>(
    path: &mut Vec<Segment<&'a str>>,
    before: Option<&'a Value>,
    after: Option<&'a Value>,
    changes: &mut Vec<Change>,
) {
    if before == after {
        return;
    }
    match (before, after) {
        (Some(Value::Object(before)), Some(Value::Object(after))) => {
            let keys: BTreeSet<_> = before.keys().chain(after.keys()).collect();
            for key in keys {
                path.push(Segment::Field(key));
                collect(path, before.get(key), after.get(key), changes);
                path.pop();
            }
        }
        (Some(Value::Array(before)), Some(Value::Array(after))) if same_items(before, after) => {
            for (before, after) in before.iter().zip(after) {
                path.push(Segment::Item(
                    item_id(before).expect("validated item array"),
                ));
                collect(path, Some(before), Some(after), changes);
                path.pop();
            }
        }
        (Some(Value::Array(before_items)), Some(Value::Array(after_items)))
            if collect_timed_items(path, before_items, after_items, changes) => {}
        _ => changes.push(change(path, before, after)),
    }
}

fn change(path: &[Segment<&str>], before: Option<&Value>, after: Option<&Value>) -> Change {
    Change {
        path: path
            .iter()
            .map(|part| match *part {
                Segment::Field(name) => Segment::Field(name.into()),
                Segment::Item(id) => Segment::Item(id.into()),
            })
            .collect(),
        before: before.map_or(Field::Missing, |value| Field::Present(value.clone())),
        after: after.map_or(Field::Missing, |value| Field::Present(value.clone())),
    }
}

fn timed_items(items: &[Value]) -> Option<BTreeMap<&str, &Value>> {
    let by_id: BTreeMap<_, _> = items
        .iter()
        .map(|item| Some((item_id(item)?, item_start(item).map(|_| item)?)))
        .collect::<Option<_>>()?;
    (by_id.len() == items.len()).then_some(by_id)
}

fn collect_timed_items<'a>(
    path: &mut Vec<Segment<&'a str>>,
    before: &'a [Value],
    after: &'a [Value],
    changes: &mut Vec<Change>,
) -> bool {
    let (Some(old), Some(new)) = (timed_items(before), timed_items(after)) else {
        return false;
    };
    let ordered = |items: &[Value]| items.iter().map(item_start).is_sorted();
    let retained_before = before
        .iter()
        .filter_map(item_id)
        .filter(|id| new.contains_key(id));
    let retained_after = after
        .iter()
        .filter_map(item_id)
        .filter(|id| old.contains_key(id));
    if !ordered(before) || !ordered(after) || !retained_before.eq(retained_after) {
        return false;
    }
    for (&id, item) in &old {
        path.push(Segment::Item(id));
        match new.get(id).copied() {
            Some(next) => collect(path, Some(item), Some(next), changes),
            None => changes.push(change(path, Some(item), None)),
        }
        path.pop();
    }
    for (&id, item) in &new {
        if !old.contains_key(id) {
            path.push(Segment::Item(id));
            changes.push(change(path, None, Some(item)));
            path.pop();
        }
    }
    true
}

fn same_items(before: &[Value], after: &[Value]) -> bool {
    let mut ids = BTreeSet::new();
    before.len() == after.len()
        && before.iter().zip(after).all(|(before, after)| {
            item_id(before).is_some_and(|id| item_id(after) == Some(id) && ids.insert(id))
        })
}

#[cfg(test)]
mod text_file_tests {
    use super::*;
    use crate::project::{AudioItem, AudioTrack, text_digest};

    #[test]
    fn project_text_rebases_over_a_recording_and_checks_the_same_file() {
        let mut base = Project::default();
        base.audio_tracks.push(AudioTrack::default());
        let path = "scenes/title.ebi";
        let initial = "wait(1s)";
        base.text_files
            .write(path.into(), initial.into(), None)
            .unwrap();
        let mut local = base.clone();
        local
            .text_files
            .write(path.into(), "wait(2s)".into(), Some(&text_digest(initial)))
            .unwrap();
        let changes = ProjectChanges::between(&base, &local).unwrap();

        let mut remote = base;
        let recorded = AudioItem::builder(Time::ZERO, Time::from_seconds(1))
            .file(crate::project::Asset::new("blobs/recording.wav"))
            .build();
        remote.audio_tracks[0].items.push(recorded.clone());
        let merged = changes.apply(&remote).unwrap();
        assert_eq!(merged.audio_tracks[0].items[0].id, recorded.id);
        assert_eq!(merged.text_files.get(path), Some("wait(2s)"));

        remote
            .text_files
            .write(path.into(), "wait(3s)".into(), Some(&text_digest(initial)))
            .unwrap();
        assert!(matches!(
            changes.apply(&remote),
            Err(ChangeError::Conflict(_))
        ));
    }
}
