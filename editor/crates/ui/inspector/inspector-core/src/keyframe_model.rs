use std::{any::Any, cell::Ref, cell::RefCell, rc::Rc};

use shrimply_project_document::project::{ItemAddress, Project, Time};
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, DiscreteEditPolicy, Interpolation, TimelineBase,
    TimelineCurveKeyframe, TimelineKeyframe, TimelineValue, TimelineValueType, edit_curve_value,
    edit_discrete_value,
};
use uuid::Uuid;

pub const KEYFRAME_CLIPBOARD_MARKER: &str = "shrimply keyframes";

pub use shrimply_editor_state::preferences::timeline_snapping as graph_snapping;
pub use shrimply_property_model::timeline_value::{set_expression_enabled, set_keyframes_enabled};

#[derive(Clone)]
pub struct KeyframeClipboard {
    values: Rc<dyn Any>,
    pub times: Vec<Time>,
    len: usize,
}

#[derive(Clone, Default)]
pub struct KeyframeClipboardCache(RefCell<Option<KeyframeClipboard>>);

impl KeyframeClipboardCache {
    pub const fn new() -> Self {
        Self(RefCell::new(None))
    }

    pub fn replace(&self, clipboard: Option<KeyframeClipboard>) {
        self.0.replace(clipboard);
    }

    pub fn borrow(&self) -> Ref<'_, Option<KeyframeClipboard>> {
        self.0.borrow()
    }
}

impl KeyframeClipboard {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

pub fn project_frame_step(project: &Project, item: Option<&ItemAddress>) -> Time {
    item.and_then(|item| project.keyframe_step(item))
        .filter(|step| *step > Time::ZERO)
        .unwrap_or_else(|| project.frame_step())
}

pub fn canonical_keyframe_time(
    project: &Project,
    item: Option<&ItemAddress>,
    time: Time,
) -> Option<Time> {
    let Some(item) = item else {
        return Some(time.snapped(project.frame_step()));
    };
    project
        .keyframe_timeline_time(item, time)
        .and_then(|timeline_time| project.keyframe_time(item, timeline_time))
}

pub fn normalize_clipboard_times(
    project: &Project,
    item: Option<&ItemAddress>,
    clipboard: &mut KeyframeClipboard,
) -> bool {
    let timeline_times = clipboard
        .times
        .iter()
        .map(|time| {
            item.and_then(|item| project.keyframe_timeline_time(item, *time))
                .unwrap_or(*time)
                .snapped(project.frame_step())
        })
        .collect::<Vec<_>>();
    let Some(origin) = timeline_times.first().copied() else {
        return false;
    };
    clipboard.times = timeline_times
        .into_iter()
        .map(|time| Time {
            seconds: time.seconds - origin.seconds,
        })
        .collect();
    true
}

pub fn clipboard_paste_times(
    project: &Project,
    item: Option<&ItemAddress>,
    clipboard: &KeyframeClipboard,
    time: Time,
) -> Option<Vec<Time>> {
    let anchor = item
        .and_then(|item| project.keyframe_timeline_time(item, time))
        .unwrap_or(time)
        .snapped(project.frame_step());
    let times = clipboard
        .times
        .iter()
        .filter_map(|offset| {
            let timeline_time = Time {
                seconds: anchor.seconds + offset.seconds,
            };
            item.map(|item| project.keyframe_time(item, timeline_time))
                .unwrap_or(Some(timeline_time))
        })
        .collect::<Vec<_>>();
    (times.len() == clipboard.len()).then_some(times)
}

pub fn interpolation(index: usize) -> Result<Interpolation, String> {
    Interpolation::KEYFRAME
        .get(index)
        .copied()
        .ok_or_else(|| "keyframe interpolation is invalid".to_string())
}

pub fn copy_keyframes<T: TimelineValueType>(
    value: &TimelineValue<T>,
    selected: &[Time],
) -> Option<KeyframeClipboard> {
    let TimelineBase::Keyframes(keyframes) = &value.base else {
        return None;
    };
    let copied: Vec<T::Keyframe> = keyframes
        .iter()
        .filter(|keyframe| selected.contains(&keyframe.time()))
        .cloned()
        .collect();
    (!copied.is_empty()).then(|| KeyframeClipboard {
        len: copied.len(),
        times: copied.iter().map(TimelineKeyframe::time).collect(),
        values: Rc::new(copied),
    })
}

pub fn paste_keyframes<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    clipboard: &KeyframeClipboard,
    times: &[Time],
) -> Option<Vec<Time>> {
    let source = clipboard.values.downcast_ref::<Vec<T::Keyframe>>()?;
    if source.len() != times.len() {
        return None;
    }
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return None;
    };
    let mut pasted = source.clone();
    for (keyframe, time) in pasted.iter_mut().zip(times) {
        *keyframe.id_mut() = Uuid::new_v4();
        *keyframe.time_mut() = *time;
    }
    let paste_start = *times.iter().min()?;
    let paste_end = *times.iter().max()?;
    if paste_start == paste_end {
        keyframes.retain(|keyframe| keyframe.time() != paste_start);
    } else {
        keyframes.retain(|keyframe| keyframe.time() < paste_start || keyframe.time() > paste_end);
    }
    let pasted_times = pasted.iter().map(TimelineKeyframe::time).collect();
    keyframes.extend(pasted);
    keyframes.sort_by_key(TimelineKeyframe::time);
    Some(pasted_times)
}

pub fn same_frame(left: Time, right: Time, frame_step: Time) -> bool {
    if frame_step > Time::ZERO {
        left.snapped(frame_step) == right.snapped(frame_step)
    } else {
        left.approx_eq(right)
    }
}

pub fn set_discrete_value<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    time: Time,
    next: T,
    frame_step: Time,
) -> bool {
    edit_discrete_value(
        value,
        time,
        next,
        |left, right| same_frame(left, right, frame_step),
        DiscreteEditPolicy {
            unchanged_is_noop: false,
            sort_updated_keyframe: false,
        },
    )
}

pub fn add_discrete_keyframe<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    time: Time,
    frame_step: Time,
) -> bool {
    if !matches!(value.base, TimelineBase::Keyframes(_)) {
        return false;
    }
    let current = value.value_at(time);
    set_discrete_value(value, time, current, frame_step)
}

pub fn edit_keyframe_selection<T: Clone>(
    value: &mut T,
    times: &[Time],
    mut edit: impl FnMut(&mut T, Time) -> Result<bool, String>,
) -> Result<bool, String> {
    if times.is_empty() {
        return Ok(false);
    }
    let mut next = value.clone();
    let mut changed = false;
    for &time in times {
        changed |= edit(&mut next, time)?;
    }
    if changed {
        *value = next;
    }
    Ok(changed)
}

pub fn delete_keyframes<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    times: &[Time],
    evaluation_time: Time,
    frame_step: Time,
) -> bool {
    let fallback = value.value_at(evaluation_time);
    shrimply_property_model::timeline_value::remove_keyframes(
        value,
        |keyframe| {
            times
                .iter()
                .any(|time| same_frame(keyframe.time(), *time, frame_step))
        },
        fallback,
    )
}

pub fn delete_discrete_keyframe<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    time: Time,
    frame_step: Time,
) -> bool {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return false;
    };
    let Some(index) = keyframes
        .iter()
        .position(|keyframe| same_frame(keyframe.time(), time, frame_step))
    else {
        return false;
    };
    let removed = keyframes.remove(index).value().clone();
    if keyframes.is_empty() {
        value.base = TimelineBase::Const(removed);
    }
    true
}

pub fn move_discrete_keyframes<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    moves: &[(Time, Time)],
) -> bool {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return false;
    };
    let mut moved = Vec::with_capacity(moves.len());
    for (index, &(old_time, _)) in moves.iter().enumerate() {
        if moves[..index]
            .iter()
            .any(|(previous, _)| previous.approx_eq(old_time))
        {
            return false;
        }
        let Some(keyframe) = keyframes
            .iter()
            .find(|keyframe| keyframe.time().approx_eq(old_time))
            .cloned()
        else {
            return false;
        };
        moved.push(keyframe);
    }
    keyframes.retain(|keyframe| {
        !moves
            .iter()
            .any(|(old_time, _)| keyframe.time().approx_eq(*old_time))
    });
    let mut destinations = Vec::with_capacity(moved.len());
    for (mut keyframe, &(_, time)) in moved.into_iter().zip(moves) {
        keyframes.retain(|other| !other.time().approx_eq(time));
        destinations.retain(|other: &T::Keyframe| !other.time().approx_eq(time));
        *keyframe.time_mut() = time;
        destinations.push(keyframe);
    }
    keyframes.extend(destinations);
    keyframes.sort_by_key(TimelineKeyframe::time);
    true
}

pub fn update_keyframes<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    changes: &[(Time, Time, T)],
) -> bool {
    if changes.is_empty() {
        return false;
    }
    let mut next = value.clone();
    let TimelineBase::Keyframes(keyframes) = &mut next.base else {
        return false;
    };
    for (old_time, _, stored) in changes {
        let Some(keyframe) = keyframes
            .iter_mut()
            .find(|keyframe| keyframe.time().approx_eq(*old_time))
        else {
            return false;
        };
        *keyframe.value_mut() = stored.clone();
    }
    let moves = changes
        .iter()
        .map(|(old, time, _)| (*old, *time))
        .collect::<Vec<_>>();
    if !move_discrete_keyframes(&mut next, &moves) {
        return false;
    }
    *value = next;
    true
}

pub fn sort_json_keyframes(keyframes: &mut [serde_json::Value]) -> Result<(), String> {
    let mut keyed = Vec::with_capacity(keyframes.len());
    for (i, kf) in keyframes.iter().enumerate() {
        let time: Time = kf
            .get("time")
            .cloned()
            .ok_or("keyframe time is missing")
            .and_then(|t| serde_json::from_value(t).map_err(|e| format!("invalid keyframe time: {e}")))?;
        keyed.push((time, i));
    }
    keyed.sort_by_key(|&(t, _)| t);
    let snapshot: Vec<_> = keyframes.to_vec();
    for (slot, (_, i)) in keyframes.iter_mut().zip(keyed) {
        *slot = snapshot[i].clone();
    }
    Ok(())
}

pub fn set_scalar_value(value: &mut TimelineValue<f32>, time: Time, next: f32) -> bool {
    if !next.is_finite() {
        return false;
    }
    edit_curve_value(
        value,
        time,
        next,
        |current, next| (*current - *next).abs() <= 0.000_001,
        CurveEditPolicy {
            unchanged_keyframe_is_noop: true,
            insert: CurveKeyframeInsert::InheritPreviousInterpolation,
        },
    )
}

pub fn delete_scalar_keyframe(value: &mut TimelineValue<f32>, time: Time) -> bool {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return false;
    };
    let Some(index) = keyframes
        .iter()
        .position(|keyframe| keyframe.time.approx_eq(time))
    else {
        return false;
    };
    keyframes.remove(index);
    if keyframes.is_empty() {
        value.base = TimelineBase::Const(0.0);
    }
    true
}

pub(crate) trait CurveKeyframe<T: TimelineValueType> {
    fn kf_id(&self) -> Uuid;
    fn kf_time(&self) -> Time;
    fn kf_value(&self) -> &T;
    fn kf_interpolation(&self) -> Interpolation;
    fn kf_interpolation_mut(&mut self) -> &mut Interpolation;
}

impl<T: TimelineValueType> CurveKeyframe<T> for TimelineCurveKeyframe<T> {
    fn kf_id(&self) -> Uuid {
        self.id
    }
    fn kf_time(&self) -> Time {
        self.time
    }
    fn kf_value(&self) -> &T {
        &self.value
    }
    fn kf_interpolation(&self) -> Interpolation {
        self.interpolation_to_next
    }
    fn kf_interpolation_mut(&mut self) -> &mut Interpolation {
        &mut self.interpolation_to_next
    }
}

impl CurveKeyframe<shrimply_project_document::project::PaintDrawing>
    for shrimply_project_document::project::PaintDrawingKeyframe
{
    fn kf_id(&self) -> Uuid {
        self.id
    }
    fn kf_time(&self) -> Time {
        self.time
    }
    fn kf_value(&self) -> &shrimply_project_document::project::PaintDrawing {
        &self.value
    }
    fn kf_interpolation(&self) -> Interpolation {
        self.interpolation_to_next
    }
    fn kf_interpolation_mut(&mut self) -> &mut Interpolation {
        &mut self.interpolation_to_next
    }
}

pub(crate) fn set_interpolation<T>(
    value: &mut TimelineValue<T>,
    owner_id: Uuid,
    interpolation: Interpolation,
) -> bool
where
    T: TimelineValueType,
    T::Keyframe: CurveKeyframe<T>,
{
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return false;
    };
    let Some(keyframe) = keyframes
        .iter_mut()
        .find(|keyframe| keyframe.kf_id() == owner_id)
    else {
        return false;
    };
    if keyframe.kf_interpolation() == interpolation {
        return false;
    }
    *keyframe.kf_interpolation_mut() = interpolation;
    true
}
