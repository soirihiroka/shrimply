use shrimply_property_model::timeline_value::{TimelineStep, TimelineValue};

use crate::{ControlKind, InspectorControl, InspectorRuntime, LayeredState};

pub fn selector(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: impl Into<String>,
    choices: impl IntoIterator<Item = (String, String)>,
) -> InspectorControl {
    build_selector(ControlKind::Selector, path, label, selected.into(), choices)
}

pub fn optional_selector(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: Option<&str>,
    choices: impl IntoIterator<Item = (String, String)>,
) -> InspectorControl {
    build_optional(
        ControlKind::OptionalSelector,
        path,
        label,
        selected.unwrap_or_default().into(),
        choices,
    )
}

pub fn optional_number_selector(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: Option<u32>,
    choices: impl IntoIterator<Item = (String, String)>,
) -> InspectorControl {
    build_optional(
        ControlKind::OptionalNumberSelector,
        path,
        label,
        selected.map_or_else(String::new, |v| v.to_string()),
        choices,
    )
}

pub fn step_selector(
    path: impl Into<String>,
    label: impl Into<String>,
    selected: impl Into<String>,
    choices: impl IntoIterator<Item = (String, String, Option<String>)>,
) -> InspectorControl {
    build_step(ControlKind::Selector, path, label, selected.into(), choices)
}

pub fn layered_step_selector<T: TimelineStep>(
    path: impl Into<String>,
    label: impl Into<String>,
    value: &TimelineValue<T>,
    runtime: InspectorRuntime,
) -> InspectorControl {
    let path = path.into();
    let current = value.value_at(crate::present::eval_time(runtime));
    let selected = T::variants()
        .iter()
        .find(|v| v.value == current)
        .expect("timeline step value must be one of its declared variants")
        .key;
    build_step(
        ControlKind::LayeredSelector,
        path.clone(),
        label,
        selected.into(),
        T::variants()
            .iter()
            .map(|v| (v.key.into(), v.label.into(), v.icon.map(str::to_string))),
    )
    .layered(path, LayeredState::from(value))
    .timeline(value.id, crate::keyframe_graph::step_graph(value, runtime))
}

fn build_step(
    kind: ControlKind,
    path: impl Into<String>,
    label: impl Into<String>,
    selected: String,
    choices: impl IntoIterator<Item = (String, String, Option<String>)>,
) -> InspectorControl {
    let choices: Vec<_> = choices.into_iter().collect();
    let icons: Option<Vec<_>> = choices.iter().map(|(_, _, icon)| icon.clone()).collect();
    let c = build_selector(
        kind,
        path,
        label,
        selected,
        choices.into_iter().map(|(v, l, _)| (v, l)),
    );
    if let Some(icons) = icons {
        c.choice_icons(icons)
    } else {
        c
    }
}

fn build_optional(
    kind: ControlKind,
    path: impl Into<String>,
    label: impl Into<String>,
    selected: String,
    choices: impl IntoIterator<Item = (String, String)>,
) -> InspectorControl {
    let choices: Vec<_> = std::iter::once((String::new(), "None".into()))
        .chain(choices)
        .collect();
    let selected = if choices.iter().any(|(v, _)| v == &selected) {
        selected
    } else {
        String::new()
    };
    build_selector(kind, path, label, selected, choices)
}

fn build_selector(
    kind: ControlKind,
    path: impl Into<String>,
    label: impl Into<String>,
    selected: String,
    choices: impl IntoIterator<Item = (String, String)>,
) -> InspectorControl {
    let (values, labels): (Vec<_>, Vec<_>) = choices.into_iter().unzip();
    assert!(
        values.iter().any(|v| v == &selected),
        "selector value must be one of its choices"
    );
    InspectorControl::new(kind, path, label)
        .value(selected)
        .choices(values, labels)
}
