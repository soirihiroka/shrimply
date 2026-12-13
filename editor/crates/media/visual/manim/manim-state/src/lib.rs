use hashbrown::HashMap;
use panko_core::Time;
use shrimply_project_document::project::{
    ManimParameter, ManimParameterValue, Project, VideoItem, VideoItemContent,
    clamp_item_end_to_next_start,
};
use std::sync::{LazyLock, Mutex};
use uuid::Uuid;

type StatusEntry<T> = (u64, String, HashMap<String, ManimParameterValue>, T);
static ERRORS: LazyLock<Mutex<HashMap<Uuid, StatusEntry<String>>>> = LazyLock::new(Mutex::default);
static PARAMETERS: LazyLock<Mutex<HashMap<Uuid, StatusEntry<Vec<ManimParameter>>>>> =
    LazyLock::new(Mutex::default);

fn upsert<T: PartialEq>(
    store: &LazyLock<Mutex<HashMap<Uuid, StatusEntry<T>>>>,
    item_id: Uuid,
    entry: StatusEntry<T>,
) -> bool {
    let mut map = store.lock().expect("Manim status lock is poisoned");
    if map.get(&item_id) == Some(&entry) {
        false
    } else {
        map.insert(item_id, entry);
        true
    }
}

#[derive(Clone)]
pub struct SourceIdentity {
    pub item_id: Uuid,
    pub source_revision: u64,
    pub scene: String,
    pub input_parameters: HashMap<String, ManimParameterValue>,
}

impl SourceIdentity {
    pub fn duration(&self, duration: Time) -> Update {
        Update::Duration {
            source: self.clone(),
            duration,
        }
    }

    pub fn parameters(&self, parameters: Vec<ManimParameter>, render_is_current: bool) -> Update {
        Update::Parameters {
            source: self.clone(),
            parameters,
            render_is_current,
        }
    }

    pub fn error(&self, error: Option<String>) -> Update {
        Update::Error {
            source: self.clone(),
            error,
        }
    }
}

#[derive(Clone)]
pub enum Update {
    Duration {
        source: SourceIdentity,
        duration: Time,
    },
    Parameters {
        source: SourceIdentity,
        parameters: Vec<ManimParameter>,
        render_is_current: bool,
    },
    Error {
        source: SourceIdentity,
        error: Option<String>,
    },
}

/// Accurate captures use an immutable project snapshot: parameter reconciliation
/// requires an updated project, so waiting for it here cannot make progress.
pub fn validate_render_updates(updates: Vec<Update>) -> Result<(), String> {
    for update in updates {
        match update {
            Update::Parameters {
                render_is_current: false,
                ..
            } => {
                return Err("Manim parameters changed while preparing the frame; wait for the preview to update and try again".into());
            }
            Update::Error {
                error: Some(error), ..
            } => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ApplyResult {
    pub duration: Option<Time>,
    pub video: bool,
    pub inspector: bool,
}

pub fn apply(project: &mut Project, update: Update) -> Option<ApplyResult> {
    match update {
        Update::Duration { source, duration } => apply_duration(project, &source, duration),
        Update::Parameters {
            source,
            parameters,
            render_is_current,
        } => apply_parameters(project, source, parameters, render_is_current),
        Update::Error { source, error } => apply_error(project, source, error),
    }
}

fn apply_duration(
    project: &mut Project,
    source: &SourceIdentity,
    duration: Time,
) -> Option<ApplyResult> {
    let next_start = project
        .video_tracks
        .iter()
        .chain(
            project
                .folded_sequences
                .iter()
                .flat_map(|sequence| &sequence.video_tracks),
        )
        .find_map(|track| {
            track
                .items
                .iter()
                .position(|item| item.id == source.item_id)
                .and_then(|index| track.items.get(index + 1))
                .map(|item| item.start)
        });
    let item = project.video_item_by_id_mut(source.item_id)?;
    if !source_matches(item, source, true) || item.source_duration == duration {
        return None;
    }
    let natural_end = |item: &VideoItem, dur| {
        shrimply_project_document::project::media_item_natural_end_position(
            item.start,
            item.animation_time_offset,
            dur,
            item.playback_speed,
            item.repeat_strategy,
        )
    };
    let followed_natural_end = follows_natural_end(
        item.end,
        natural_end(item, item.source_duration),
        next_start,
    );
    item.source_duration = duration;
    if followed_natural_end && let Some(end) = natural_end(item, duration) {
        item.end = clamp_item_end_to_next_start(end, next_start);
    }
    shrimply_project_document::project::commit_edit(project, "manim-source-duration");
    Some(ApplyResult {
        duration: Some(project.duration()),
        video: true,
        inspector: true,
    })
}

fn follows_natural_end(
    item_end: Time,
    natural_end: Option<Time>,
    next_start: Option<Time>,
) -> bool {
    natural_end.map(|end| clamp_item_end_to_next_start(end, next_start)) == Some(item_end)
}

fn apply_parameters(
    project: &mut Project,
    source: SourceIdentity,
    parameters: Vec<ManimParameter>,
    render_is_current: bool,
) -> Option<ApplyResult> {
    let item = project.video_item_by_id_mut(source.item_id)?;
    if !source_matches(item, &source, true) {
        return None;
    }
    let VideoItemContent::Manim(manim) = &mut item.content else {
        return None;
    };
    let reflected_values = parameters
        .iter()
        .map(|parameter| (parameter.key.clone(), parameter.value.clone()))
        .collect();
    let changed = set_parameters(
        source.item_id,
        source.source_revision,
        source.scene,
        source.input_parameters,
        parameters,
    );
    let reconciled = !render_is_current && manim.parameters != reflected_values;
    if reconciled {
        manim.parameters = reflected_values;
        shrimply_project_document::project::commit_edit(project, "reconcile-manim-parameters");
    }
    (changed || reconciled).then_some(ApplyResult {
        video: reconciled,
        inspector: true,
        ..Default::default()
    })
}

fn apply_error(
    project: &Project,
    source: SourceIdentity,
    error: Option<String>,
) -> Option<ApplyResult> {
    let current = project
        .video_item_by_id(source.item_id)
        .is_some_and(|item| source_matches(item, &source, false));
    if !current {
        return None;
    }
    let changed = match error {
        Some(error) => upsert(
            &ERRORS,
            source.item_id,
            (
                source.source_revision,
                source.scene,
                source.input_parameters,
                error,
            ),
        ),
        None => ERRORS
            .lock()
            .expect("Manim status lock is poisoned")
            .remove(&source.item_id)
            .is_some(),
    };
    changed.then_some(ApplyResult {
        inspector: true,
        ..Default::default()
    })
}

fn source_matches(item: &VideoItem, source: &SourceIdentity, require_snapshot: bool) -> bool {
    let VideoItemContent::Manim(manim) = &item.content else {
        return false;
    };
    manim.scene == source.scene
        && manim.parameters == source.input_parameters
        && item.file.snapshot().map_or(!require_snapshot, |s| {
            s.revision() == source.source_revision
        })
}

pub fn set_parameters(
    item_id: Uuid,
    source_revision: u64,
    scene: String,
    input_parameters: HashMap<String, ManimParameterValue>,
    parameters: Vec<ManimParameter>,
) -> bool {
    upsert(
        &PARAMETERS,
        item_id,
        (source_revision, scene, input_parameters, parameters),
    )
}

pub fn parameters(
    item_id: Uuid,
    source_revision: u64,
    scene: &str,
    input_parameters: &HashMap<String, ManimParameterValue>,
) -> Option<Vec<ManimParameter>> {
    PARAMETERS
        .lock()
        .expect("Manim parameters lock is poisoned")
        .get(&item_id)
        .filter(|(revision, stored_scene, _, _)| {
            *revision == source_revision && stored_scene == scene
        })
        .map(|(_, _, stored_parameters, parameters)| {
            let mut parameters = parameters.clone();
            if stored_parameters != input_parameters {
                for parameter in &mut parameters {
                    parameter.value.clone_from(
                        input_parameters
                            .get(&parameter.key)
                            .unwrap_or(&parameter.default),
                    );
                }
            }
            parameters
        })
}

pub fn error(
    item_id: Uuid,
    source_revision: u64,
    scene: &str,
    input_parameters: &HashMap<String, ManimParameterValue>,
) -> Option<String> {
    ERRORS
        .lock()
        .expect("Manim status lock is poisoned")
        .get(&item_id)
        .filter(|(revision, stored_scene, stored_parameters, _)| {
            *revision == source_revision
                && stored_scene == scene
                && stored_parameters == input_parameters
        })
        .map(|(_, _, _, error)| error.clone())
}

#[cfg(test)]
mod tests {
    use super::follows_natural_end;
    use panko_core::Time;

    #[test]
    fn clamped_clip_still_follows_its_natural_end() {
        assert!(follows_natural_end(
            Time::from_seconds(8),
            Some(Time::from_seconds(12)),
            Some(Time::from_seconds(8)),
        ));
    }

    #[test]
    fn manually_trimmed_clip_does_not_follow_its_natural_end() {
        assert!(!follows_natural_end(
            Time::from_seconds(7),
            Some(Time::from_seconds(12)),
            Some(Time::from_seconds(8)),
        ));
    }
}
