//! Shared declarative control & section builders for all inspector cards.
use serde::Serialize;
use shrimply_project_document::project::Time;
use shrimply_property_model::{
    Color, NumberRange, Param,
    timeline_value::{TimelineBool, TimelineStep, TimelineValue, TimelineVector},
};
use uuid::Uuid;

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorRuntime, InspectorSection,
    KeyframeCommits, LayeredState, NumberConstraint, NumberMapping, NumberSpec, keyframe_graph,
};

pub(crate) const UNIT: NumberSpec = num(0.0, 1.0, 0.01, 2, "");
pub(crate) const UNIT_X: NumberSpec = NumberSpec { unit: "x", ..UNIT };
pub(crate) const PX_INT: NumberSpec = num(-1_000_000.0, 1_000_000.0, 1.0, 0, "px");
pub(crate) const PX_F32: NumberSpec = num(-1_000_000.0, 1_000_000.0, 0.01, 2, "px");
pub(crate) const DEG: NumberSpec = num(-1_000_000.0, 1_000_000.0, 1.0, 2, "deg");
pub(crate) const DEG_SYM: NumberSpec = NumberSpec { unit: "°", ..DEG };
pub(crate) const POS_3D: NumberSpec = num(-1_000_000.0, 1_000_000.0, 0.1, 2, "");
pub(crate) const DEF_MAX: f64 = 1_000_000.0;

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

pub(crate) fn fraction_spec(
    min: panko_core::Fraction,
    max: panko_core::Fraction,
    step: panko_core::Fraction,
) -> NumberSpec {
    use panko_core::fraction_as_f64;
    num(
        fraction_as_f64(min),
        fraction_as_f64(max),
        fraction_as_f64(step),
        crate::tts::decimal_places(step) as i32,
        "",
    )
}

pub(crate) fn json(value: &impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).expect("inspector value must serialize")
}

pub(crate) fn from_json<T: serde::de::DeserializeOwned>(
    value: serde_json::Value,
) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("invalid inspector value: {error}"))
}

pub(crate) fn enum_text(value: impl Serialize) -> String {
    match json(&value) {
        serde_json::Value::String(s) => s,
        serde_json::Value::Bool(b) => b.to_string(),
        other => panic!("inspector selector value must serialize as string or bool: {other}"),
    }
}

pub(crate) fn parse_enum<T: serde::de::DeserializeOwned>(
    text: &str,
    label: &str,
) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(text.into()))
        .map_err(|error| format!("invalid {label} {text}: {error}"))
}

pub(crate) fn eval_time(runtime: InspectorRuntime) -> Time {
    runtime.local_time.unwrap_or(Time::ZERO)
}

pub(crate) fn number_spec(r: NumberRange) -> NumberSpec {
    num(r.min, r.max, r.step, r.digits, r.unit)
}

pub(crate) fn rgba_components(c: Color<u8>) -> Vec<String> {
    [c.r, c.g, c.b, c.a].map(|v| v.to_string()).to_vec()
}

pub(crate) fn color_control(
    path: impl Into<String>,
    label: impl Into<String>,
    color: Color<u8>,
) -> InspectorControl {
    InspectorControl::new(ControlKind::Color, path, label).components(rgba_components(color))
}

fn attach_timeline<T: shrimply_property_model::timeline_value::TimelineValueType>(
    control: InspectorControl,
    path: String,
    tl: &TimelineValue<T>,
    graph: Option<crate::ScalarGraph>,
    commit: &'static str,
) -> InspectorControl {
    let c = control
        .layered(path, LayeredState::from(tl))
        .timeline(tl.id, graph);
    if commit.is_empty() {
        c
    } else {
        c.live_commit(commit)
    }
}

pub(crate) fn layered_scalar(
    path: impl Into<String>,
    label: impl Into<String>,
    tl: &TimelineValue<f32>,
    rt: InspectorRuntime,
    spec: NumberSpec,
    width: i32,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let mut c = InspectorControl::new(ControlKind::LayeredNumber, &path, label)
        .value(tl.value_at(eval_time(rt)).to_string())
        .number(spec);
    if width > 0 {
        c = c.width_characters(width);
    }
    attach_timeline(
        c,
        path,
        tl,
        keyframe_graph::scalar_graph(tl, rt, f64::from),
        commit,
    )
}

pub(crate) fn layered_vec2(
    path: impl Into<String>,
    label: impl Into<String>,
    tl: &TimelineValue<panko::Vec2>,
    rt: InspectorRuntime,
    spec: NumberSpec,
    (prefixes, lock): ([&str; 2], bool),
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let v = tl.value_at(eval_time(rt));
    let c = InspectorControl::new(ControlKind::LayeredVector2, &path, label)
        .components(vec![v.x.to_string(), v.y.to_string()])
        .number(spec)
        .width_characters(7)
        .prefixes(prefixes);
    let c = attach_timeline(
        c,
        path,
        tl,
        keyframe_graph::speed_graph(tl, rt, <panko::Vec2 as TimelineVector>::distance),
        commit,
    );
    if lock { c.lock() } else { c }
}

pub(crate) fn layered_color(
    path: impl Into<String>,
    label: impl Into<String>,
    tl: &TimelineValue<Color<u8>>,
    rt: InspectorRuntime,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let c = InspectorControl::new(ControlKind::LayeredColor, &path, label)
        .components(rgba_components(tl.value_at(eval_time(rt))));
    attach_timeline(
        c,
        path,
        tl,
        keyframe_graph::speed_graph(tl, rt, |a, b| f64::from(a.oklaba_distance(*b))),
        commit,
    )
}

pub(crate) fn layered_bool(
    path: impl Into<String>,
    label: impl Into<String>,
    tl: &TimelineValue<TimelineBool>,
    rt: InspectorRuntime,
    commit: &'static str,
) -> InspectorControl {
    let path = path.into();
    let c = InspectorControl::new(ControlKind::LayeredBoolean, &path, label)
        .value(tl.value_at(eval_time(rt)).get().to_string());
    attach_timeline(c, path, tl, keyframe_graph::step_graph(tl, rt), commit)
}

pub(crate) fn layered_text(
    path: impl Into<String>,
    label: impl Into<String>,
    tl: &TimelineValue<String>,
    rt: InspectorRuntime,
    edit_commit: &'static str,
    expr_commit: &'static str,
    kf_commits: KeyframeCommits,
) -> InspectorControl {
    let path = path.into();
    let c = InspectorControl::new(ControlKind::LayeredText, &path, label)
        .value(tl.value_at(eval_time(rt)));
    let graph = keyframe_graph::speed_graph_kf(tl, rt, |a, b| {
        shrimply_property_model::timeline_value::text_edit_count(
            &a.value,
            &b.value,
            a.text_interpolation_to_next,
        ) as f64
    });
    attach_timeline(c, path, tl, graph, edit_commit)
        .timeline_commits(kf_commits.toggle, expr_commit)
        .keyframe_commits(kf_commits)
}

pub(crate) fn choice(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: impl Into<String>,
    options: &[(&str, &str)],
    commit: &'static str,
) -> InspectorControl {
    let c = crate::selector::selector(
        path,
        label,
        selected,
        options.iter().map(|&(v, l)| (v.into(), l.into())),
    );
    if commit.is_empty() {
        c
    } else {
        c.immediate_commit(commit)
    }
}

pub(crate) fn enum_choice<T: Copy + Serialize>(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: T,
    options: &[(T, &str)],
    commit: &'static str,
) -> InspectorControl {
    let c = crate::selector::selector(
        path,
        label,
        enum_text(selected),
        options.iter().map(|(v, l)| (enum_text(*v), (*l).into())),
    );
    if commit.is_empty() {
        c
    } else {
        c.immediate_commit(commit)
    }
}

pub(crate) fn toggle(
    path: impl Into<String>,
    label: impl Into<String>,
    value: bool,
    commit: &'static str,
) -> InspectorControl {
    let c = InspectorControl::new(ControlKind::Boolean, path, label).value(value.to_string());
    if commit.is_empty() {
        c
    } else {
        c.immediate_commit(commit)
    }
}

pub(crate) fn action_button(
    path: impl Into<String>,
    label: impl Into<String>,
    value: impl Into<String>,
    icon: &str,
    action: InspectorControlAction,
) -> InspectorControl {
    let mut c = InspectorControl::new(ControlKind::Action, path, label)
        .value(value)
        .action(action);
    if !icon.is_empty() {
        c.prefix_icon = icon.into();
    }
    c
}

/// Build `[(concat!(prefix, "/", field), json(&obj.field)), ...]` with zero path allocation.
macro_rules! json_fields {
    ($prefix:literal, $obj:expr; $($field:ident),* $(,)?) => {
        [ $((concat!($prefix, "/", stringify!($field)), $crate::present::json(&$obj.$field))),* ]
    };
}
pub(crate) use json_fields;

/// Declaratively populate a `SectionBuilder` from fields of a struct.
macro_rules! fields {
    ($b:expr, $obj:expr; $( $kind:ident $field:ident => $label:expr $(, $arg:expr)* ; )*) => {{
        $( $crate::present::fields!(@one $b, $obj, stringify!($field), $kind, $field, $label $(, $arg)*); )*
    }};
    ($b:expr, $obj:expr, $pre:literal; $( $kind:ident $field:ident => $label:expr $(, $arg:expr)* ; )*) => {{
        $( $crate::present::fields!(@one $b, $obj, concat!($pre, stringify!($field)), $kind, $field, $label $(, $arg)*); )*
    }};
    (@one $b:expr, $obj:expr, $p:expr, f32, $f:ident, $l:expr, $s:expr) => { $b.f32($p, $l, &$obj.$f, $s); };
    (@one $b:expr, $obj:expr, $p:expr, f32_c, $f:ident, $l:expr, $s:expr) => { $b.f32_c($p, $l, &$obj.$f, $s); };
    (@one $b:expr, $obj:expr, $p:expr, int, $f:ident, $l:expr, $s:expr) => { $b.int($p, $l, &$obj.$f, $s); };
    (@one $b:expr, $obj:expr, $p:expr, int_c, $f:ident, $l:expr, $lo:expr, $hi:expr, $u:expr) => { $b.int_c($p, $l, &$obj.$f, $lo, $hi, $u); };
    (@one $b:expr, $obj:expr, $p:expr, u32, $f:ident, $l:expr, $lo:expr, $hi:expr, $c:expr) => { $b.u32($p, $l, &$obj.$f, $lo, $hi, $c); };
    (@one $b:expr, $obj:expr, $p:expr, vec2, $f:ident, $l:expr, $s:expr) => { $b.vec2($p, $l, &$obj.$f, $s, false); };
    (@one $b:expr, $obj:expr, $p:expr, vec2_lock, $f:ident, $l:expr, $s:expr) => { $b.vec2($p, $l, &$obj.$f, $s, true); };
    (@one $b:expr, $obj:expr, $p:expr, vec3, $f:ident, $l:expr, $s:expr) => { $b.vec3($p, $l, &$obj.$f, $s); };
    (@one $b:expr, $obj:expr, $p:expr, vec3_lock, $f:ident, $l:expr, $s:expr) => { $b.vec3_locked($p, $l, &$obj.$f, $s, true); };
    (@one $b:expr, $obj:expr, $p:expr, color, $f:ident, $l:expr) => { $b.color($p, $l, &$obj.$f); };
    (@one $b:expr, $obj:expr, $p:expr, bool_tl, $f:ident, $l:expr) => { $b.bool_tl($p, $l, &$obj.$f); };
    (@one $b:expr, $obj:expr, $p:expr, step, $f:ident, $l:expr, $c:expr) => { $b.step($p, $l, &$obj.$f, $c, false); };
    (@one $b:expr, $obj:expr, $p:expr, choice, $f:ident, $l:expr, $o:expr, $c:expr) => { $b.choice($p, $l, $crate::present::enum_text($obj.$f), $o, $c); };
}
pub(crate) use fields;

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
        (
            self.scalar_commit,
            self.vector_commit,
            self.color_commit,
            self.bool_commit,
        ) = (scalar, vector, color, scalar);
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
            field.into()
        } else {
            format!("{}/{field}", self.base)
        }
    }

    pub(crate) fn add(&mut self, control: InspectorControl) -> &mut Self {
        self.section.add(control);
        self
    }

    pub(crate) fn f32_mapped(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
        (mapping, constrained): (NumberMapping, bool),
        integer: bool,
    ) -> &mut Self {
        let mut c = layered_scalar(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            self.scalar_width,
            self.scalar_commit,
        );
        if mapping != NumberMapping::Linear {
            let stored = f64::from(tl.value_at(eval_time(self.runtime)));
            c = c
                .value(mapping.display(stored, 1.0).to_string())
                .number_mapping(mapping)
                .timeline(
                    tl.id,
                    keyframe_graph::scalar_graph(tl, self.runtime, |v| {
                        mapping.display(f64::from(v), 1.0)
                    }),
                );
        }
        if constrained {
            let def = NumberSpec::default();
            c = c.number_constraint(NumberConstraint {
                minimum: (spec.minimum != def.minimum).then_some(spec.minimum),
                maximum: if mapping == NumberMapping::FocalLengthMillimeters {
                    Some(179.0)
                } else {
                    (spec.maximum != def.maximum).then_some(spec.maximum)
                },
                integer,
            });
        }
        self.add(if integer { c.integer() } else { c })
    }

    pub(crate) fn f32(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
    ) -> &mut Self {
        self.f32_mapped(
            field,
            label,
            tl,
            spec,
            (NumberMapping::Linear, false),
            false,
        )
    }

    pub(crate) fn f32_c(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
    ) -> &mut Self {
        self.f32_mapped(field, label, tl, spec, (NumberMapping::Linear, true), false)
    }

    pub(crate) fn int(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
    ) -> &mut Self {
        self.f32_mapped(field, label, tl, spec, (NumberMapping::Linear, false), true)
    }

    pub(crate) fn int_c(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        min: f64,
        max: f64,
        unit: &'static str,
    ) -> &mut Self {
        self.f32_mapped(
            field,
            label,
            tl,
            int_range(min, max, unit),
            (NumberMapping::Linear, true),
            true,
        )
    }

    pub(crate) fn pct_f32(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<f32>,
        spec: NumberSpec,
        constraint: Option<(f64, f64)>,
    ) -> &mut Self {
        let mut c = layered_scalar(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            self.scalar_width,
            self.scalar_commit,
        )
        .scale_number_display(100.0);
        if let Some((min, max)) = constraint {
            c = c.number_constraint(NumberConstraint {
                minimum: Some(min),
                maximum: Some(max),
                integer: false,
            });
        }
        self.add(c)
    }

    pub(crate) fn u32(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<u32>,
        min: u32,
        max: u32,
        (ec, kc, xc): (&'static str, &'static str, &'static str),
    ) -> &mut Self {
        let path = self.path(field);
        let c = InspectorControl::new(ControlKind::LayeredNumber, &path, label)
            .value(tl.value_at(eval_time(self.runtime)).to_string())
            .number(int_range(f64::from(min), f64::from(max), ""))
            .unsigned_integer_timeline()
            .width_characters(self.scalar_width);
        self.add(
            attach_timeline(
                c,
                path,
                tl,
                keyframe_graph::raw_graph(tl, self.runtime, |v| f64::from(*v)),
                ec,
            )
            .timeline_commits(kc, xc),
        )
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
            (prefixes, lock),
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
    ) -> &mut Self {
        self.vec3_locked(field, label, tl, spec, false)
    }

    pub(crate) fn vec3_locked(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec3>,
        spec: NumberSpec,
        lock: bool,
    ) -> &mut Self {
        let path = self.path(field);
        let v = tl.value_at(eval_time(self.runtime));
        let c = InspectorControl::new(ControlKind::LayeredVector3, &path, label)
            .components(vec![v.x.to_string(), v.y.to_string(), v.z.to_string()])
            .number(spec)
            .width_characters(5)
            .prefixes(["X", "Y", "Z"]);
        let mut c = attach_timeline(
            c,
            path,
            tl,
            keyframe_graph::speed_graph(
                tl,
                self.runtime,
                <panko::Vec3 as TimelineVector>::distance,
            ),
            self.vector_commit,
        );
        if lock {
            c = c.lock();
        }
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
        let c = crate::selector::layered_step_selector(self.path(field), label, tl, self.runtime);
        self.add(if immediate {
            c.immediate_commit(commit)
        } else {
            c.live_commit(commit)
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

    pub(crate) fn params(&mut self, params: &[Param<'_>]) -> &mut Self {
        for param in params {
            match param {
                Param::Scalar {
                    field,
                    label,
                    value,
                    range,
                    integer,
                    ..
                } => {
                    if range.unit == "%" && range.min >= 0.0 && range.max <= 1.0 {
                        self.pct_f32(
                            field,
                            label,
                            value,
                            int_range(range.min * 100.0, range.max * 100.0, "%"),
                            None,
                        );
                    } else {
                        self.f32_mapped(
                            field,
                            label,
                            value,
                            number_spec(*range),
                            (NumberMapping::Linear, false),
                            *integer,
                        );
                    }
                }
                Param::Vec2 {
                    field,
                    label,
                    value,
                    range,
                    lock,
                } => {
                    self.vec2(field, label, value, number_spec(*range), *lock);
                }
                Param::Vec3 {
                    field,
                    label,
                    value,
                    range,
                    ..
                } => {
                    self.vec3(field, label, value, number_spec(*range));
                }
                Param::Color {
                    field,
                    label,
                    value,
                } => {
                    self.color(field, label, value);
                }
                Param::Boolean {
                    field,
                    label,
                    value,
                    commit,
                } => {
                    self.toggle(field, label, *value, commit);
                }
                Param::Selector {
                    field,
                    label,
                    value,
                    options,
                    commit,
                } => {
                    self.choice(field, label, *value, options, commit);
                }
                Param::Number {
                    field,
                    label,
                    value,
                    range,
                } => {
                    self.add(
                        InspectorControl::new(ControlKind::Number, self.path(field), *label)
                            .value(value.to_string())
                            .number(number_spec(*range)),
                    );
                }
                Param::Resource {
                    field,
                    label,
                    value,
                    ..
                } => {
                    self.add(
                        InspectorControl::new(ControlKind::VoiceModel, self.path(field), *label)
                            .value(*value),
                    );
                }
            }
        }
        self
    }

    pub(crate) fn finish(mut self, target: Option<Uuid>) -> InspectorSection {
        if let Some(id) = target {
            self.section.set_target(id);
        }
        self.section
    }
}

pub(crate) fn dynamic_control(
    path: String,
    label: &str,
    control: &shrimply_property_model::DynamicControl,
    value: &shrimply_property_model::DynamicValue,
    commit: &'static str,
) -> Option<InspectorControl> {
    use shrimply_property_model::{DynamicControl as C, DynamicValue as V};
    let def = NumberSpec::default();
    let mut ctrl = match (control, value) {
        (
            C::Number {
                minimum,
                maximum,
                step,
                integer,
                ..
            },
            V::Integer(_) | V::Float(_),
        ) if *integer == matches!(value, V::Integer(_)) => {
            let (text, digits) = match value {
                V::Integer(v) => (v.to_string(), 0),
                V::Float(v) => (v.to_string(), decimal_digits(*step)),
                _ => unreachable!(),
            };
            let c = InspectorControl::new(ControlKind::Number, path, label)
                .value(text)
                .number(NumberSpec {
                    minimum: minimum.unwrap_or(def.minimum),
                    maximum: maximum.unwrap_or(def.maximum),
                    drag_step: *step,
                    digits,
                    ..def
                });
            if *integer { c.integer() } else { c }
        }
        (
            C::Fraction,
            V::Fraction {
                numerator,
                denominator,
            },
        ) => InspectorControl::new(ControlKind::Fraction, path, label)
            .components(vec![numerator.to_string(), denominator.to_string()])
            .number(NumberSpec {
                drag_step: 0.05,
                digits: 2,
                ..def
            }),
        (C::Color { alpha }, V::Color(c)) => {
            let mut c = *c;
            if !*alpha {
                c.a = u8::MAX;
            }
            let ctrl = color_control(path, label, c);
            if *alpha { ctrl } else { ctrl.without_alpha() }
        }
        (C::Selector { options }, V::Option(v)) => {
            crate::selector::selector(path, label, v, options.iter().cloned())
        }
        (C::Selector { options }, V::Integer(v)) => {
            crate::selector::selector(path, label, v.to_string(), options.iter().cloned())
        }
        (C::Boolean, V::Boolean(v)) => toggle(path, label, *v, ""),
        (C::Text, V::String(v)) => InspectorControl::new(ControlKind::Text, path, label).value(v),
        _ => return None,
    };
    if !commit.is_empty() {
        ctrl = ctrl.immediate_commit(commit);
    }
    Some(ctrl)
}

fn decimal_digits(step: f64) -> i32 {
    format!("{step:.8}")
        .trim_end_matches('0')
        .split_once('.')
        .map_or(0, |(_, f)| f.len() as i32)
}

pub(crate) fn transform_section(
    prefix: String,
    transform: &shrimply_project_document::project::Transform,
    runtime: InspectorRuntime,
    target: Option<Uuid>,
) -> InspectorSection {
    let mut b = SectionBuilder::new(prefix, runtime);
    b.vec2("position", "Position", &transform.position, PX_INT, false)
        .vec2("anchor", "Anchor", &transform.anchor, PX_INT, false)
        .vec2(
            "scale",
            "Scale",
            &transform.scale,
            NumberSpec {
                minimum: 0.0,
                unit: "x",
                ..PX_F32
            },
            true,
        )
        .vec2(
            "shear",
            "Shear",
            &transform.shear,
            NumberSpec { unit: "", ..PX_F32 },
            false,
        )
        .f32(
            "rotation_degrees",
            "Rotation",
            &transform.rotation_degrees,
            DEG_SYM,
        );
    b.finish(target)
}
