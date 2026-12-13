use crate::{InspectorController, InspectorRuntime, InspectorTarget, section::ControlKind};
use shrimply_project_document::project::Time;
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineCurveKeyframe, TimelineStep, TimelineValue, TimelineValueType,
};

pub use shrimply_keyframe_graph_nori::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectorGraphKind {
    Raw,
    Step,
    Speed,
}

impl InspectorGraphKind {
    pub fn for_control(kind: ControlKind) -> Option<Self> {
        match kind {
            ControlKind::LayeredNumber => Some(Self::Raw),
            ControlKind::LayeredBoolean | ControlKind::LayeredSelector => Some(Self::Step),
            ControlKind::LayeredColor
            | ControlKind::LayeredDrawing
            | ControlKind::LayeredText
            | ControlKind::LayeredVector2
            | ControlKind::LayeredVector3 => Some(Self::Speed),
            _ => None,
        }
    }

    pub fn uses_discrete_seek(kind: ControlKind) -> bool {
        matches!(
            kind,
            ControlKind::LayeredBoolean
                | ControlKind::LayeredDrawing
                | ControlKind::LayeredSelector
                | ControlKind::LayeredText
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScalarGraph {
    pub points: Vec<KeyframePoint>,
    pub segments: Vec<RawSegment>,
    pub range: (Time, Time),
    pub frame_step: Time,
    pub playhead: Time,
}

pub(crate) fn graph_shell(
    runtime: InspectorRuntime,
    points: Vec<KeyframePoint>,
    segments: Vec<RawSegment>,
) -> ScalarGraph {
    ScalarGraph {
        points,
        segments,
        range: runtime.keyframe_range.unwrap_or((Time::ZERO, Time::ZERO)),
        frame_step: runtime.frame_step,
        playhead: runtime.keyframe_playhead.unwrap_or(Time::ZERO),
    }
}

pub(crate) fn raw_graph<T>(
    timeline: &TimelineValue<T>,
    runtime: InspectorRuntime,
    display: impl Fn(&T) -> f64,
) -> Option<ScalarGraph>
where
    T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>>,
{
    let TimelineBase::Keyframes(keyframes) = &timeline.base else {
        return None;
    };
    Some(graph_shell(
        runtime,
        keyframes
            .iter()
            .map(|k| KeyframePoint {
                time: k.time,
                value: display(&k.value),
            })
            .collect(),
        keyframes
            .windows(2)
            .map(|p| RawSegment {
                owner_id: p[0].id,
                start: p[0].time,
                end: p[1].time,
                start_value: display(&p[0].value),
                end_value: display(&p[1].value),
                interpolation: p[0].interpolation_to_next,
            })
            .collect(),
    ))
}

pub fn scalar_graph(
    timeline: &TimelineValue<f32>,
    runtime: InspectorRuntime,
    display: impl Fn(f32) -> f64,
) -> Option<ScalarGraph> {
    raw_graph(timeline, runtime, |v| display(*v))
}

pub(crate) fn speed_graph<T>(
    timeline: &TimelineValue<T>,
    runtime: InspectorRuntime,
    distance: impl Fn(&T, &T) -> f64,
) -> Option<ScalarGraph>
where
    T: TimelineValueType,
    T::Keyframe: crate::keyframe_model::CurveKeyframe<T>,
{
    speed_graph_kf(timeline, runtime, |a, b| {
        use crate::keyframe_model::CurveKeyframe;
        distance(a.kf_value(), b.kf_value())
    })
}

pub(crate) fn speed_graph_kf<T>(
    timeline: &TimelineValue<T>,
    runtime: InspectorRuntime,
    distance: impl Fn(&T::Keyframe, &T::Keyframe) -> f64,
) -> Option<ScalarGraph>
where
    T: TimelineValueType,
    T::Keyframe: crate::keyframe_model::CurveKeyframe<T>,
{
    use crate::keyframe_model::CurveKeyframe;
    let TimelineBase::Keyframes(keyframes) = &timeline.base else {
        return None;
    };
    Some(graph_shell(
        runtime,
        keyframes
            .iter()
            .map(|k| KeyframePoint {
                time: k.kf_time(),
                value: 0.0,
            })
            .collect(),
        keyframes
            .windows(2)
            .filter_map(|p| {
                let seconds = p[1].kf_time().signed_sub(p[0].kf_time()).as_secs_f64();
                (seconds > f64::EPSILON).then(|| {
                    let speed = distance(&p[0], &p[1]) / seconds;
                    RawSegment {
                        owner_id: p[0].kf_id(),
                        start: p[0].kf_time(),
                        end: p[1].kf_time(),
                        start_value: speed,
                        end_value: speed,
                        interpolation: p[0].kf_interpolation(),
                    }
                })
            })
            .collect(),
    ))
}

pub(crate) fn step_graph<T: TimelineStep>(
    value: &TimelineValue<T>,
    runtime: InspectorRuntime,
) -> Option<ScalarGraph> {
    let TimelineBase::Keyframes(keyframes) = &value.base else {
        return None;
    };
    Some(graph_shell(
        runtime,
        keyframes
            .iter()
            .map(|k| KeyframePoint {
                time: k.time,
                value: T::variants()
                    .iter()
                    .position(|v| v.value == k.value)
                    .expect("timeline step value must be one of its declared variants")
                    as f64,
            })
            .collect(),
        Vec::new(),
    ))
}

impl InspectorController {
    pub fn control_graph_source(
        &self,
        target: &InspectorTarget,
    ) -> Result<(serde_json::Value, InspectorRuntime), String> {
        let project = self.project.borrow();
        let value = crate::model::target_value(&project, target)
            .ok_or_else(|| "inspector target is no longer available".to_string())?;
        let runtime = crate::model::target_runtime(&project, &self.player_state, target);
        Ok((value, runtime))
    }
}
