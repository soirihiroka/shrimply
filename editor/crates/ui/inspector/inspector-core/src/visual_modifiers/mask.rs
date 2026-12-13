use shrimply_project_document::project::{ItemAddress, Project};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    mask::{MaskMode, MaskModifier},
};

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
    let base = format!("/modifiers/{index}/effect/effect/config");
    let mut section = InspectorSection::default();
    let mut source =
        InspectorControl::new(ControlKind::Action, format!("{base}/item_id"), "Source")
            .value(source_label(project, Some(address), value.item_id))
            .tooltip("Drag onto a visual clip in the timeline")
            .drag_payload(modifier_id.to_string())
            .action_icon("edit-clear-symbolic", "Clear mask source");
    if value.item_id.is_some() {
        source = source.action(InspectorControlAction::ClearMaskSource { modifier_id });
    }
    section.add(source);
    section.add(
        crate::selector::layered_step_selector(
            format!("{base}/mode"),
            "Mode",
            &value.mode,
            runtime,
        )
        .live_commit(MODE_COMMIT),
    );
    section.add(super::modifier_boolean_control(
        format!("{base}/invert"),
        "Invert",
        value.invert,
        "edit-mask",
    ));
    section.set_target(modifier_id);
    section
}

pub fn source_label(
    project: &Project,
    address: Option<&ItemAddress>,
    id: Option<uuid::Uuid>,
) -> String {
    let Some(id) = id else {
        return shrimply_i18n::text("Drag onto a visual clip…").into_owned();
    };
    let Some(address) = address else {
        return shrimply_i18n::text("Missing item").into_owned();
    };
    let Some(tracks) = project.video_tracks_for_path(address.sequence_path()) else {
        return shrimply_i18n::text("Missing item").into_owned();
    };
    tracks
        .iter()
        .enumerate()
        .find_map(|(track_index, track)| {
            track
                .items
                .iter()
                .position(|item| item.id == id)
                .map(|item_index| {
                    shrimply_i18n::text_args(
                        "Track %{track} · Item %{item}",
                        &[
                            ("track", (track_index + 1).to_string()),
                            ("item", (item_index + 1).to_string()),
                        ],
                    )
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
        let mut project = self.project.borrow_mut();
        let mask = mask_modifier_mut(&mut project, target, modifier_id)?;
        if mask.item_id.is_none() {
            return Ok(());
        }
        mask.item_id = None;
        shrimply_project_document::project::commit_edit(&project, "edit-mask");
        drop(project);
        super::refresh(&self.player_state);
        Ok(())
    }

    pub fn set_mask_inverted(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        inverted: bool,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let mask = mask_modifier_mut(&mut project, target, modifier_id)?;
        if mask.invert == inverted {
            return Ok(());
        }
        mask.invert = inverted;
        shrimply_project_document::project::commit_edit(&project, "edit-mask");
        drop(project);
        shrimply_editor_state::player_state::refresh_project(
            &self.player_state,
            shrimply_editor_state::player_state::ProjectChange {
                video: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}

fn mask_modifier_mut<'a>(
    project: &'a mut Project,
    target: &InspectorTarget,
    modifier_id: uuid::Uuid,
) -> Result<&'a mut MaskModifier, String> {
    project
        .video_item_mut(super::video_address(target)?)
        .and_then(|item| {
            item.modifiers
                .iter_mut()
                .find(|modifier| modifier.id == modifier_id)
        })
        .and_then(|modifier| match &mut modifier.effect {
            ModifierEffect::Raster(effect) => match &mut **effect {
                RasterModifierEffect::Mask(value) => Some(value),
                _ => None,
            },
            _ => None,
        })
        .ok_or_else(|| "mask modifier is no longer available".to_string())
}
