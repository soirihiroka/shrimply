use shrimply_inspector_core::{
    ControlKind, InspectorControl, InspectorSection, ProjectPresentation,
    project::{INFO_PAGE, SETTINGS_PAGE},
};

use super::{CategoryIcon, InspectorCategory, InspectorListItem, detail_item};

pub(super) fn categories(
    project: &ProjectPresentation,
    flat: Option<shrimply_inspector_core::project::SettingsPresentation>,
) -> Vec<InspectorCategory> {
    let mut controls = if let Some(model) = flat {
        vec![model.frame_rate, model.resolution]
    } else {
        vec![
            InspectorControl::new(ControlKind::ProjectSettings, "", "Project Settings").components(
                vec![
                    project.canvas_size.width.to_string(),
                    project.canvas_size.height.to_string(),
                    panko_core::fraction_numerator(project.frame_rate).to_string(),
                    panko_core::fraction_denominator(project.frame_rate).to_string(),
                ],
            ),
        ]
    };
    let mut tags = InspectorControl::new(ControlKind::Tags, "/tags", "Tags");
    tags.values.clone_from(&project.tags);
    controls.push(tags);
    vec![
        InspectorCategory {
            key: SETTINGS_PAGE.0,
            label: SETTINGS_PAGE.1,
            icon: CategoryIcon::Project,
            items: vec![InspectorListItem::Flat(InspectorSection { controls })],
        },
        InspectorCategory {
            key: INFO_PAGE.0,
            label: INFO_PAGE.1,
            icon: CategoryIcon::Info,
            items: vec![detail_item(&project.details())],
        },
    ]
}
