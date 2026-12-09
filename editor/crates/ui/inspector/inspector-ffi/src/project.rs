use shrimply_inspector_core::{
    ControlKind, InspectorControl, InspectorSection, ProjectPresentation,
    project::{INFO_PAGE, SETTINGS_PAGE},
};

use super::{CategoryIcon, InspectorCategory, InspectorListItem, detail_item};

pub(super) fn categories(project: &ProjectPresentation) -> Vec<InspectorCategory> {
    let settings = InspectorControl::new(ControlKind::ProjectSettings, "", "Project Settings")
        .components(vec![
            project.canvas_size.width.to_string(),
            project.canvas_size.height.to_string(),
            panko_core::fraction_numerator(project.frame_rate).to_string(),
            panko_core::fraction_denominator(project.frame_rate).to_string(),
        ]);
    let mut tags = InspectorControl::new(ControlKind::Tags, "/tags", "Tags");
    tags.values.clone_from(&project.tags);
    vec![
        InspectorCategory {
            key: SETTINGS_PAGE.0,
            label: SETTINGS_PAGE.1,
            icon: CategoryIcon::Project,
            items: vec![InspectorListItem::Flat(InspectorSection {
                controls: vec![settings, tags],
            })],
        },
        InspectorCategory {
            key: INFO_PAGE.0,
            label: INFO_PAGE.1,
            icon: CategoryIcon::Info,
            items: vec![detail_item(&project.details())],
        },
    ]
}
