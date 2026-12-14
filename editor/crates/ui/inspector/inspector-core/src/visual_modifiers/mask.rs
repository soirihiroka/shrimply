use shrimply_project_document::project::{ItemAddress, Project};
use shrimply_visual_modifiers::mask::MaskModifier;

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget,
};

pub const MODE_COMMIT: &str = "edit-mask-mode";

pub(super) fn presentation(
    project: &Project,
    address: &ItemAddress,
    value: &MaskModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = crate::present::SectionBuilder::new(
        format!("/modifiers/{index}/effect/effect/config"),
        runtime,
    );
    let mut source = InspectorControl::new(ControlKind::Action, b.path("item_id"), "Source")
        .value(source_label(project, Some(address), value.item_id))
        .tooltip("Drag onto a visual clip in the timeline")
        .drag_payload(modifier_id.to_string());
    if value.item_id.is_some() {
        source = source.action(InspectorControlAction::ClearMaskSource { modifier_id });
    }
    b.add(source)
        .step("mode", "Mode", &value.mode, MODE_COMMIT, false)
        .toggle("invert", "Invert", value.invert, "edit-mask");
    b.finish(Some(modifier_id))
}

pub fn source_label(
    project: &Project,
    address: Option<&ItemAddress>,
    id: Option<uuid::Uuid>,
) -> String {
    let Some(id) = id else {
        return shrimply_i18n::text("Drag onto a visual clip…").into_owned();
    };
    address
        .and_then(|a| project.video_tracks_for_path(a.sequence_path()))
        .and_then(|tracks| {
            tracks.iter().enumerate().find_map(|(ti, track)| {
                track.items.iter().position(|item| item.id == id).map(|ii| {
                    shrimply_i18n::text_args(
                        "Track %{track} · Item %{item}",
                        &[
                            ("track", (ti + 1).to_string()),
                            ("item", (ii + 1).to_string()),
                        ],
                    )
                })
            })
        })
        .unwrap_or_else(|| shrimply_i18n::text("Missing item").into_owned())
}

impl InspectorController {
    pub fn clear_mask_source(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            modifier_id,
            "edit-mask",
            "mask modifier is no longer available",
            super::extract_raster!(Mask),
            |mask| Ok(mask.item_id.take().is_some()),
        )
    }
}
