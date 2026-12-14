use std::{
    any::Any,
    cell::{Ref, RefCell},
    rc::Rc,
};

use shrimply_project_document::project::{ItemAddress, Project, Time};
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, DiscreteEditPolicy, Interpolation, TimelineBase,
    TimelineCurveKeyframe, TimelineKeyframe, TimelineValue, TimelineValueType, edit_curve_value,
    edit_discrete_value,
};
use uuid::Uuid;

pub const KEYFRAME_CLIPBOARD_MARKER: &str = "shrimply keyframes";
pub use shrimply_editor_state::preferences::timeline_snapping as graph_snapping;
pub use shrimply_property_model::timeline_value::set_keyframes_enabled;

#[derive(Clone)]
pub struct KeyframeClipboard {
    values: Rc<dyn Any>,
    pub times: Vec<Time>,
    len: usize,
}

#[derive(Clone, Default)]
pub struct KeyframeClipboardCache(RefCell<Option<KeyframeClipboard>>);

impl KeyframeClipboardCache {
    pub fn replace(&self, clipboard: Option<KeyframeClipboard>) {
        self.0.replace(clipboard);
    }
    pub fn borrow(&self) -> Ref<'_, Option<KeyframeClipboard>> {
        self.0.borrow()
    }
}

impl KeyframeClipboard {
    pub(crate) fn len(&self) -> usize {
        self.len
    }
}

pub fn project_frame_step(project: &Project, item: Option<&ItemAddress>) -> Time {
    item.and_then(|i| project.keyframe_step(i))
        .filter(|s| *s > Time::ZERO)
        .unwrap_or_else(|| project.frame_step())
}

pub fn normalize_clipboard_times(
    project: &Project,
    item: &ItemAddress,
    clipboard: &mut KeyframeClipboard,
) -> bool {
    let step = project.frame_step();
    let times: Vec<_> = clipboard
        .times
        .iter()
        .map(|&t| {
            project
                .keyframe_timeline_time(item, t)
                .unwrap_or(t)
                .snapped(step)
        })
        .collect();
    let Some(&origin) = times.first() else {
        return false;
    };
    clipboard.times = times
        .into_iter()
        .map(|t| Time {
            seconds: t.seconds - origin.seconds,
        })
        .collect();
    true
}

pub fn clipboard_paste_times(
    project: &Project,
    item: &ItemAddress,
    clipboard: &KeyframeClipboard,
    time: Time,
) -> Option<Vec<Time>> {
    let anchor = project
        .keyframe_timeline_time(item, time)
        .unwrap_or(time)
        .snapped(project.frame_step());
    let times: Vec<_> = clipboard
        .times
        .iter()
        .filter_map(|o| {
            project.keyframe_time(
                item,
                Time {
                    seconds: anchor.seconds + o.seconds,
                },
            )
        })
        .collect();
    (times.len() == clipboard.len()).then_some(times)
}

pub fn interpolation(index: usize) -> Result<Interpolation, String> {
    Interpolation::KEYFRAME
        .get(index)
        .copied()
        .ok_or_else(|| "keyframe interpolation is invalid".into())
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
        .filter(|k| selected.contains(&k.time()))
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
    for (kf, &time) in pasted.iter_mut().zip(times) {
        *kf.id_mut() = Uuid::new_v4();
        *kf.time_mut() = time;
    }
    let (start, end) = (*times.iter().min()?, *times.iter().max()?);
    keyframes.retain(|k| {
        if start == end {
            k.time() != start
        } else {
            k.time() < start || k.time() > end
        }
    });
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
        |l, r| same_frame(l, r, frame_step),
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
    matches!(value.base, TimelineBase::Keyframes(_)) && {
        let current = value.value_at(time);
        set_discrete_value(value, time, current, frame_step)
    }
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
        |k| times.iter().any(|t| same_frame(k.time(), *t, frame_step)),
        fallback,
    )
}

pub fn delete_discrete_keyframes<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    times: &[Time],
    frame_step: Time,
    fallback: Option<T>,
) -> bool {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return false;
    };
    let mut removed = None;
    for &time in times {
        if let Some(i) = keyframes
            .iter()
            .position(|k| same_frame(k.time(), time, frame_step))
        {
            removed = Some(keyframes.remove(i).value().clone());
        }
    }
    let Some(last) = removed else { return false };
    if keyframes.is_empty() {
        value.base = TimelineBase::Const(fallback.unwrap_or(last));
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
    for (i, &(old, _)) in moves.iter().enumerate() {
        if moves[..i].iter().any(|(p, _)| p.approx_eq(old)) {
            return false;
        }
        let Some(kf) = keyframes.iter().find(|k| k.time().approx_eq(old)).cloned() else {
            return false;
        };
        moved.push(kf);
    }
    keyframes.retain(|k| !moves.iter().any(|(old, _)| k.time().approx_eq(*old)));
    let mut dests = Vec::with_capacity(moved.len());
    for (mut kf, &(_, time)) in moved.into_iter().zip(moves) {
        keyframes.retain(|o| !o.time().approx_eq(time));
        dests.retain(|o: &T::Keyframe| !o.time().approx_eq(time));
        *kf.time_mut() = time;
        dests.push(kf);
    }
    keyframes.extend(dests);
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
    for (old, _, stored) in changes {
        let Some(kf) = keyframes.iter_mut().find(|k| k.time().approx_eq(*old)) else {
            return false;
        };
        *kf.value_mut() = stored.clone();
    }
    let moves: Vec<_> = changes.iter().map(|(o, t, _)| (*o, *t)).collect();
    if !move_discrete_keyframes(&mut next, &moves) {
        return false;
    }
    *value = next;
    true
}

pub fn sort_json_keyframes(keyframes: &mut [serde_json::Value]) -> Result<(), String> {
    let mut keyed = Vec::with_capacity(keyframes.len());
    for (i, kf) in keyframes.iter().enumerate() {
        let t: Time =
            serde_json::from_value(kf.get("time").cloned().ok_or("keyframe time is missing")?)
                .map_err(|e| format!("invalid keyframe time: {e}"))?;
        keyed.push((t, i));
    }
    keyed.sort_by_key(|&(t, _)| t);
    let snapshot = keyframes.to_vec();
    for (slot, (_, i)) in keyframes.iter_mut().zip(keyed) {
        *slot = snapshot[i].clone();
    }
    Ok(())
}

pub fn set_scalar_value(value: &mut TimelineValue<f32>, time: Time, next: f32) -> bool {
    next.is_finite()
        && edit_curve_value(
            value,
            time,
            next,
            |a, b| (*a - *b).abs() <= 0.000_001,
            CurveEditPolicy {
                unchanged_keyframe_is_noop: true,
                insert: CurveKeyframeInsert::InheritPreviousInterpolation,
            },
        )
}

pub(crate) trait CurveKeyframe<T: TimelineValueType> {
    fn kf_id(&self) -> Uuid;
    fn kf_time(&self) -> Time;
    fn kf_value(&self) -> &T;
    fn kf_interpolation(&self) -> Interpolation;
    fn kf_interpolation_mut(&mut self) -> &mut Interpolation;
}

macro_rules! curve_keyframe_methods {
    ($ty:ty) => {
        fn kf_id(&self) -> Uuid {
            self.id
        }
        fn kf_time(&self) -> Time {
            self.time
        }
        fn kf_value(&self) -> &$ty {
            &self.value
        }
        fn kf_interpolation(&self) -> Interpolation {
            self.interpolation_to_next
        }
        fn kf_interpolation_mut(&mut self) -> &mut Interpolation {
            &mut self.interpolation_to_next
        }
    };
}

impl<T: TimelineValueType> CurveKeyframe<T> for TimelineCurveKeyframe<T> {
    curve_keyframe_methods!(T);
}
impl CurveKeyframe<String> for shrimply_property_model::timeline_value::TimelineTextKeyframe {
    curve_keyframe_methods!(String);
}
impl CurveKeyframe<shrimply_project_document::project::PaintDrawing>
    for shrimply_project_document::project::PaintDrawingKeyframe
{
    curve_keyframe_methods!(shrimply_project_document::project::PaintDrawing);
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
    let TimelineBase::Keyframes(kfs) = &mut value.base else {
        return false;
    };
    let Some(kf) = kfs.iter_mut().find(|k| k.kf_id() == owner_id) else {
        return false;
    };
    let changed = kf.kf_interpolation() != interpolation;
    *kf.kf_interpolation_mut() = interpolation;
    changed
}
