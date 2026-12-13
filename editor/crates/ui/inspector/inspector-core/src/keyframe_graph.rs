use crate::{InspectorController, InspectorRuntime, InspectorTarget, section::ControlKind};
use shrimply_project_document::project::Time;
use shrimply_property_model::timeline_value::{
    Interpolation, TimelineBase, TimelineCurveKeyframe, TimelineStep, TimelineValue,
    TimelineValueType,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphPoint {
    pub time: Time,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphSegment {
    pub owner_id: uuid::Uuid,
    pub start: Time,
    pub end: Time,
    pub start_value: f64,
    pub end_value: f64,
    pub interpolation: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScalarGraph {
    pub points: Vec<GraphPoint>,
    pub segments: Vec<GraphSegment>,
    pub range: (Time, Time),
    pub frame_step: Time,
    pub playhead: Time,
}

pub(crate) fn interpolation_index(interpolation: Interpolation) -> usize {
    Interpolation::KEYFRAME
        .iter()
        .position(|candidate| *candidate == interpolation)
        .expect("keyframe interpolation must be available")
}

pub(crate) fn graph_shell(
    runtime: InspectorRuntime,
    points: Vec<GraphPoint>,
    segments: Vec<GraphSegment>,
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
            .map(|k| GraphPoint {
                time: k.time,
                value: display(&k.value),
            })
            .collect(),
        keyframes
            .windows(2)
            .map(|p| GraphSegment {
                owner_id: p[0].id,
                start: p[0].time,
                end: p[1].time,
                start_value: display(&p[0].value),
                end_value: display(&p[1].value),
                interpolation: interpolation_index(p[0].interpolation_to_next),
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
    use crate::keyframe_model::CurveKeyframe;
    let TimelineBase::Keyframes(keyframes) = &timeline.base else {
        return None;
    };
    Some(graph_shell(
        runtime,
        keyframes
            .iter()
            .map(|k| GraphPoint {
                time: k.kf_time(),
                value: 0.0,
            })
            .collect(),
        keyframes
            .windows(2)
            .filter_map(|p| {
                let seconds = p[1].kf_time().signed_sub(p[0].kf_time()).as_secs_f64();
                (seconds > f64::EPSILON).then(|| {
                    let speed = distance(p[0].kf_value(), p[1].kf_value()) / seconds;
                    GraphSegment {
                        owner_id: p[0].kf_id(),
                        start: p[0].kf_time(),
                        end: p[1].kf_time(),
                        start_value: speed,
                        end_value: speed,
                        interpolation: interpolation_index(p[0].kf_interpolation()),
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
            .map(|k| GraphPoint {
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
            .ok_or_else(|| "inspector target is no longer available".to_string())?
            .1;
        let runtime = crate::model::target_runtime(&project, &self.player_state, target);
        Ok((value, runtime))
    }
}
