//! Shared declarative control & section builders for all inspector cards.
use serde::Serialize;
use shrimply_project_document::project::Time;
use shrimply_property_model::{
    Color,
    timeline_value::{TimelineBool, TimelineStep, TimelineValue, TimelineVector},
};
use uuid::Uuid;

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorRuntime, InspectorSection,
    LayeredState, NumberSpec, TextKeyframeCommits, keyframe_graph,
};

pub(crate) const UNIT: NumberSpec = NumberSpec {
    minimum: 0.0,
    maximum: 1.0,
    drag_step: 0.01,
    digits: 2,
    unit: "",
};
pub(crate) const UNIT_X: NumberSpec = NumberSpec { unit: "x", ..UNIT };
pub(crate) const SIGNED_UNIT: NumberSpec = NumberSpec {
    minimum: -1.0,
    ..UNIT
};
pub(crate) const PX_INT: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 1.0,
    digits: 0,
    unit: "px",
};
pub(crate) const PX_F32: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 0.01,
    digits: 2,
    unit: "px",
};
pub(crate) const DEG: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 1.0,
    digits: 2,
    unit: "deg",
};
pub(crate) const DEG_SYM: NumberSpec = NumberSpec { unit: "°", ..DEG };
pub(crate) const POS_3D: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 0.1,
    digits: 2,
    unit: "",
};

pub(crate) const fn num(
    minimum: f64,
    maximum: f64,
    drag_step: f64,
    digits: i32,
    unit: &'static str,
) -> NumberSpec {
    NumberSpec {
        minimum,
        maximum,
        drag_step,
        digits,
        unit,
    }
}

pub(crate) const fn range(minimum: f64, maximum: f64, unit: &'static str) -> NumberSpec {
    num(minimum, maximum, 0.01, 2, unit)
}

pub(crate) const fn int_range(minimum: f64, maximum: f64, unit: &'static str) -> NumberSpec {
    num(minimum, maximum, 1.0, 0, unit)
}

pub(crate) const fn min_px(minimum: f64) -> NumberSpec {
    NumberSpec { minimum, ..PX_INT }
}

pub(crate) fn json(value: &impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).expect("inspector value must serialize")
}

pub(crate) fn enum_text(value: impl Serialize) -> String {
    match json(&value) {
        serde_json::Value::String(s) => s,
        serde_json::Value::Bool(b) => b.to_string(),
        other => panic!("inspector selector value must serialize as string or bool: {other}"),
    }
}

pub(crate) fn eval_time(runtime: InspectorRuntime) -> Time {
    runtime.local_time.unwrap_or(Time::ZERO)
}

pub(crate) fn layered_scalar(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<f32>,
    runtime: InspectorRuntime,
    spec: NumberSpec,
    width: i32,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let value = timeline.value_at(eval_time(runtime));
    InspectorControl::new(ControlKind::LayeredNumber, &path, label)
        .value(value.to_string())
        .number(spec)
        .width_characters(width)
        .layered(path, LayeredState::from(timeline))
        .timeline(timeline.id, keyframe_graph::scalar_graph(timeline, runtime, f64::from))
        .live_commit(commit)
}

pub(crate) fn layered_u32(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<u32>,
    runtime: InspectorRuntime,
    minimum: u32,
    maximum: u32,
    width: i32,
    (edit_commit, kf_commit, expr_commit): (&'static str, &'static str, &'static str),
) -> InspectorControl {
    let path = path.into();
    InspectorControl::new(ControlKind::LayeredNumber, &path, label)
        .value(timeline.value_at(eval_time(runtime)).to_string())
        .number(int_range(f64::from(minimum), f64::from(maximum), ""))
        .unsigned_integer_timeline()
        .width_characters(width)
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            keyframe_graph::raw_graph(timeline, runtime, |v| f64::from(*v)),
        )
        .live_commit(edit_commit)
        .timeline_commits(kf_commit, expr_commit)
}

pub(crate) fn layered_vec2(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<panko::Vec2>,
    runtime: InspectorRuntime,
    spec: NumberSpec,
    prefixes: [&str; 2],
    lock: bool,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let v = timeline.value_at(eval_time(runtime));
    let control = InspectorControl::new(ControlKind::LayeredVector2, &path, label)
        .components(vec![v.x.to_string(), v.y.to_string()])
        .number(spec)
        .width_characters(7)
        .prefixes(prefixes)
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            keyframe_graph::speed_graph(timeline, runtime, <panko::Vec2 as TimelineVector>::distance),
        )
        .live_commit(commit);
    if lock { control.lock() } else { control }
}

pub(crate) fn layered_vec3(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<panko::Vec3>,
    runtime: InspectorRuntime,
    spec: NumberSpec,
    lock: bool,
    rotating: bool,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let v = timeline.value_at(eval_time(runtime));
    let control = InspectorControl::new(ControlKind::LayeredVector3, &path, label)
        .components(vec![v.x.to_string(), v.y.to_string(), v.z.to_string()])
        .number(spec)
        .width_characters(5)
        .prefixes(["X", "Y", "Z"])
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            keyframe_graph::speed_graph(timeline, runtime, <panko::Vec3 as TimelineVector>::distance),
        )
        .live_commit(commit);
    let control = if lock { control.lock() } else { control };
    if rotating {
        control.rotating_icon("go-up-symbolic", 0.0)
    } else {
        control
    }
}

pub(crate) fn layered_color(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<Color<u8>>,
    runtime: InspectorRuntime,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let c = timeline.value_at(eval_time(runtime));
    InspectorControl::new(ControlKind::LayeredColor, &path, label)
        .components([c.r, c.g, c.b, c.a].map(|v| v.to_string()).to_vec())
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            keyframe_graph::speed_graph(timeline, runtime, |a, b| f64::from(a.oklaba_distance(*b))),
        )
        .live_commit(commit)
}

pub(crate) fn layered_bool(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<TimelineBool>,
    runtime: InspectorRuntime,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    InspectorControl::new(ControlKind::LayeredBoolean, &path, label)
        .value(timeline.value_at(eval_time(runtime)).get().to_string())
        .layered(path, LayeredState::from(timeline))
        .timeline(timeline.id, keyframe_graph::step_graph(timeline, runtime))
        .live_commit(commit)
}

pub(crate) fn layered_text(
    path: impl Into<String>,
    label: impl Into<String>,
    timeline: &TimelineValue<String>,
    runtime: InspectorRuntime,
    edit_commit: &'static str,
    expr_commit: &'static str,
    kf_commits: TextKeyframeCommits,
) -> InspectorControl {
    let path = path.into();
    InspectorControl::new(ControlKind::LayeredText, &path, label)
        .value(timeline.value_at(eval_time(runtime)))
        .layered(path, LayeredState::from(timeline))
        .timeline(timeline.id, crate::timeline_text::speed_graph(timeline, runtime))
        .live_commit(edit_commit)
        .timeline_commits(kf_commits.toggle, expr_commit)
        .text_keyframe_commits(kf_commits)
}

pub(crate) fn choice(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: impl Into<String>,
    options: &[(&str, &str)],
    commit: &'static str,
) -> InspectorControl {
    let control = crate::selector::selector(
        path,
        label,
        selected,
        options.iter().map(|&(v, l)| (v.to_string(), l.to_string())),
    );
    if commit.is_empty() {
        control
    } else {
        control.immediate_commit(commit)
    }
}

pub(crate) fn enum_choice<T: Copy + Serialize>(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: T,
    options: &[(T, &str)],
    commit: &'static str,
) -> InspectorControl {
    crate::selector::selector(
        path,
        label,
        enum_text(selected),
        options
            .iter()
            .map(|(v, l)| (enum_text(*v), (*l).to_string())),
    )
    .immediate_commit(commit)
}

pub(crate) fn toggle(
    path: impl Into<String>,
    label: impl Into<String>,
    value: bool,
    commit: &'static str,
) -> InspectorControl {
    let control = InspectorControl::new(ControlKind::Boolean, path, label).value(value.to_string());
    if commit.is_empty() {
        control
    } else {
        control.immediate_commit(commit)
    }
}

pub(crate) fn action_button(
    path: impl Into<String>,
    label: impl Into<String>,
    value: impl Into<String>,
    icon: &str,
    action: InspectorControlAction,
) -> InspectorControl {
    let mut control = InspectorControl::new(ControlKind::Action, path, label)
        .value(value)
        .action(action);
    if !icon.is_empty() {
        control.prefix_icon = icon.to_string();
    }
    control
}

pub(crate) struct SectionBuilder {
    base: String,
    runtime: InspectorRuntime,
    pub(crate) section: InspectorSection,
    scalar_commit: &'static str,
    vector_commit: &'static str,
    vector_expr_commit: Option<&'static str>,
    color_commit: &'static str,
    bool_commit: &'static str,
    step_commit: &'static str,
    scalar_width: i32,
}

impl SectionBuilder {
    pub(crate) fn new(base: impl Into<String>, runtime: InspectorRuntime) -> Self {
        Self {
            base: base.into(),
            runtime,
            section: InspectorSection::default(),
            scalar_commit: "visual-modifier-value",
            vector_commit: "visual-modifier-vector",
            vector_expr_commit: None,
            color_commit: "visual-modifier-color",
            bool_commit: "visual-modifier-value",
            step_commit: "",
            scalar_width: 8,
        }
    }

    pub(crate) fn commits(
        mut self,
        scalar: &'static str,
        vector: &'static str,
        color: &'static str,
    ) -> Self {
        self.scalar_commit = scalar;
        self.vector_commit = vector;
        self.color_commit = color;
        self.bool_commit = scalar;
        self
    }

    pub(crate) fn step_commit(mut self, commit: &'static str) -> Self {
        self.step_commit = commit;
        self
    }

    pub(crate) fn vector_expr_commit(mut self, commit: &'static str) -> Self {
        self.vector_expr_commit = Some(commit);
        self
    }

    pub(crate) fn scalar_width(mut self, width: i32) -> Self {
        self.scalar_width = width;
        self
    }

    pub(crate) fn path(&self, field: &str) -> String {
        if self.base.is_empty() || field.starts_with('/') {
            field.to_string()
        } else {
            format!("{}/{field}", self.base)
        }
    }

    pub(crate) fn add(&mut self, control: InspectorControl) -> &mut Self {
        self.section.add(control);
        self
    }

    pub(crate) fn f32(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
    ) -> &mut Self {
        self.add(layered_scalar(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            self.scalar_width,
            self.scalar_commit,
        ))
    }

    pub(crate) fn rot(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
    ) -> &mut Self {
        self.rot_offset(field, label, tl, spec, 0.0)
    }

    pub(crate) fn rot_offset(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
        offset: f64,
    ) -> &mut Self {
        self.add(
            layered_scalar(
                self.path(field),
                label,
                tl,
                self.runtime,
                spec,
                self.scalar_width,
                self.scalar_commit,
            )
            .rotating_icon("go-up-symbolic", offset),
        )
    }

    pub(crate) fn int(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
    ) -> &mut Self {
        self.add(
            layered_scalar(
                self.path(field),
                label,
                tl,
                self.runtime,
                spec,
                self.scalar_width,
                self.scalar_commit,
            )
            .integer(),
        )
    }

    pub(crate) fn u32(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<u32>,
        minimum: u32,
        maximum: u32,
        commits: (&'static str, &'static str, &'static str),
    ) -> &mut Self {
        self.add(layered_u32(
            self.path(field),
            label,
            tl,
            self.runtime,
            minimum,
            maximum,
            self.scalar_width,
            commits,
        ))
    }

    pub(crate) fn vec2(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec2>,
        spec: NumberSpec,
        lock: bool,
    ) -> &mut Self {
        self.vec2_prefixes(field, label, tl, spec, ["X", "Y"], lock)
    }

    pub(crate) fn vec2_prefixes(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec2>,
        spec: NumberSpec,
        prefixes: [&str; 2],
        lock: bool,
    ) -> &mut Self {
        let mut c = layered_vec2(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            prefixes,
            lock,
            self.vector_commit,
        );
        if let Some(expr) = self.vector_expr_commit {
            c = c.timeline_commits(self.vector_commit, expr);
        }
        self.add(c)
    }

    pub(crate) fn vec3(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec3>,
        spec: NumberSpec,
        rotating: bool,
    ) -> &mut Self {
        self.vec3_locked(field, label, tl, spec, false, rotating)
    }

    pub(crate) fn vec3_locked(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec3>,
        spec: NumberSpec,
        lock: bool,
        rotating: bool,
    ) -> &mut Self {
        let mut c = layered_vec3(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            lock,
            rotating,
            self.vector_commit,
        );
        if let Some(expr) = self.vector_expr_commit {
            c = c.timeline_commits(self.vector_commit, expr);
        }
        self.add(c)
    }

    pub(crate) fn color(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<Color<u8>>,
    ) -> &mut Self {
        self.add(layered_color(
            self.path(field),
            label,
            tl,
            self.runtime,
            self.color_commit,
        ))
    }

    pub(crate) fn bool_tl(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<TimelineBool>,
    ) -> &mut Self {
        self.add(layered_bool(
            self.path(field),
            label,
            tl,
            self.runtime,
            self.bool_commit,
        ))
    }

    pub(crate) fn toggle(
        &mut self,
        field: &str,
        label: &str,
        value: bool,
        commit: &'static str,
    ) -> &mut Self {
        self.add(toggle(self.path(field), label, value, commit))
    }

    pub(crate) fn step<T: TimelineStep>(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<T>,
        commit: &'static str,
        immediate: bool,
    ) -> &mut Self {
        let commit = if commit.is_empty() {
            self.step_commit
        } else {
            commit
        };
        let control =
            crate::selector::layered_step_selector(self.path(field), label, tl, self.runtime);
        self.add(if immediate {
            control.immediate_commit(commit)
        } else {
            control.live_commit(commit)
        })
    }

    pub(crate) fn choice(
        &mut self,
        field: &str,
        label: &str,
        value: impl Into<String>,
        options: &[(&str, &str)],
        commit: &'static str,
    ) -> &mut Self {
        self.add(choice(self.path(field), label, value, options, commit))
    }

    pub(crate) fn enum_choice<T: Copy + Serialize>(
        &mut self,
        field: &str,
        label: &str,
        value: T,
        options: &[(T, &str)],
        commit: &'static str,
    ) -> &mut Self {
        self.add(enum_choice(self.path(field), label, value, options, commit))
    }

    pub(crate) fn finish(mut self, target: Option<Uuid>) -> InspectorSection {
        if let Some(id) = target {
            self.section.set_target(id);
        }
        self.section
    }
}
