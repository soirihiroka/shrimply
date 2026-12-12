//! Control presentation and edits shared by the native inspector hosts.

use shrimply_components_core::{layered, selector::StringChoice};
use shrimply_i18n::text;
use shrimply_inspector_core::{
    ActionButtonStyle, ControlKind, InspectorControl, InspectorController, InspectorGraphKind,
    InspectorTarget,
};

/// Both hosts show paste as a separate action next to the add menu.
pub fn modifier_choices<'a>(
    control: &'a InspectorControl,
    query: &str,
) -> impl Iterator<Item = (&'a str, &'a str)> {
    shrimply_components_core::selector::ranked_matching_indices(
        &control.labels,
        &control.search_terms,
        query,
    )
    .into_iter()
    .filter_map(move |i| {
        let value = control.values[i].as_str();
        (value != "__paste__").then_some((value, control.labels[i].as_str()))
    })
}

pub fn choices(control: &InspectorControl) -> impl Iterator<Item = StringChoice> + '_ {
    assert_eq!(
        control.values.len(),
        control.labels.len(),
        "inspector choices need labels"
    );
    control
        .values
        .iter()
        .zip(&control.labels)
        .map(|(value, label)| StringChoice {
            value: value.clone(),
            label: text(label).into_owned(),
        })
}

pub fn tooltip(control: &InspectorControl) -> Option<&str> {
    [&control.tooltip, &control.subtitle]
        .into_iter()
        .find_map(|text| (!text.is_empty()).then_some(text.as_str()))
}

pub fn stacked_editor(control: &InspectorControl) -> bool {
    matches!(
        control.kind,
        ControlKind::MultilineText | ControlKind::LayeredText | ControlKind::LayeredDrawing
    )
}

pub struct ActionPresentation<'a> {
    pub label: &'a str,
    pub tooltip: &'a str,
    pub icon: Option<&'a str>,
    pub icon_only: bool,
    pub enabled: bool,
}

pub fn action(control: &InspectorControl) -> ActionPresentation<'_> {
    let file = control
        .action
        .is_some_and(|action| action.file_selection().is_some());
    let label = if control.value.is_empty() {
        &control.label
    } else {
        &control.value
    };
    ActionPresentation {
        label,
        tooltip: tooltip(control).unwrap_or(label),
        icon: (!control.prefix_icon.is_empty()).then_some(control.prefix_icon.as_str()),
        icon_only: !file
            && (label.is_empty() || control.action_style == ActionButtonStyle::Default),
        enabled: control.sensitive && control.action_sensitive,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum TimelineToggle {
    Keyframes,
    Expression,
    Automatic,
}

pub struct TogglePresentation {
    pub name: &'static str,
    pub icon: &'static str,
    pub selected: bool,
    pub enabled: bool,
}

impl TimelineToggle {
    pub const ANIMATION: [Self; 2] = [Self::Keyframes, Self::Expression];

    pub(super) fn from_action(action: &str) -> Option<Self> {
        [Self::Keyframes, Self::Expression, Self::Automatic]
            .into_iter()
            .find(|toggle| toggle.action() == action)
    }

    pub fn action(self) -> &'static str {
        match self {
            Self::Keyframes => "keyframes",
            Self::Expression => "expression",
            Self::Automatic => "automatic",
        }
    }

    pub fn presentation(self, control: &InspectorControl) -> Option<TogglePresentation> {
        if self != Self::Automatic
            && control.timeline_path.is_none()
            && InspectorGraphKind::for_control(control.kind).is_none()
        {
            return None;
        }
        let (name, icon, selected) = match self {
            Self::Keyframes => (
                "Keyframes",
                layered::KEYFRAMES_ICON,
                control.layered.keyframes,
            ),
            Self::Expression => (
                "Expression",
                layered::EXPRESSION_ICON,
                control.layered.expression,
            ),
            Self::Automatic => {
                let selected = control.automatic?;
                let icon = if selected {
                    "changes-allow-symbolic"
                } else {
                    "changes-prevent-symbolic"
                };
                ("Auto", icon, selected)
            }
        };
        Some(TogglePresentation {
            name,
            icon,
            selected,
            enabled: control.value_editable(),
        })
    }

    pub fn apply(
        self,
        controller: &InspectorController,
        target: &InspectorTarget,
        control: &InspectorControl,
        enabled: bool,
    ) -> Result<(), String> {
        if controller.target() != *target
            || !control.visible
            || !self
                .presentation(control)
                .is_some_and(|toggle| toggle.enabled)
        {
            return Err("Inspector timeline control is unavailable".into());
        }
        match self {
            Self::Keyframes => controller.set_control_keyframes(target, control, enabled),
            Self::Expression => controller.set_control_expression(target, control, enabled),
            Self::Automatic => controller.set_control_auto(target, control, enabled),
        }
    }
}
