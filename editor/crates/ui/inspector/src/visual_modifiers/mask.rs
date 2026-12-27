use shrimply_project_document::project::{ItemAddress, Project, VideoItem, VisualModifier};
use shrimply_visual_modifiers::mask::MaskModifier;
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
use uuid::Uuid;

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
    modifier_id: Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = crate::present::SectionBuilder::new(
        format!("/modifiers/{index}/effect/effect/config"),
        runtime,
    );
    source_control(&mut b, project, address, value.item_id, modifier_id);
    b.step("mode", "Mode", &value.mode, MODE_COMMIT, false)
        .toggle("invert", "Invert", value.invert, "edit-mask");
    b.finish(Some(modifier_id))
}

pub(super) fn source_control(
    b: &mut crate::present::SectionBuilder,
    project: &Project,
    address: &ItemAddress,
    item_id: Option<Uuid>,
    modifier_id: Uuid,
) {
    let mut source = InspectorControl::new(ControlKind::Action, b.path("item_id"), "Source")
        .value(source_label(project, address, item_id))
        .tooltip("Drag onto a visual clip in the timeline")
        .mask_source(modifier_id);
    if item_id.is_some() {
        source = source.action(InspectorControlAction::ClearMaskSource { modifier_id });
    }
    b.add(source);
}

fn source_label(project: &Project, address: &ItemAddress, id: Option<Uuid>) -> String {
    let Some(id) = id else {
        return shrimply_i18n::text("Drag onto a visual clip…").into_owned();
    };
    project
        .video_tracks_for_path(address.sequence_path())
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

fn source_slot(modifier: &VisualModifier) -> Option<&Option<Uuid>> {
    let ModifierEffect::Raster(effect) = &modifier.effect else {
        return None;
    };
    match &**effect {
        RasterModifierEffect::Mask(m) => Some(&m.item_id),
        RasterModifierEffect::DisplacementMap(m) => Some(&m.item_id),
        _ => None,
    }
}

fn dependencies(item: &VideoItem) -> impl Iterator<Item = Uuid> + '_ {
    item.modifiers
        .iter()
        .filter_map(source_slot)
        .flatten()
        .copied()
}

impl InspectorController {
    pub fn can_set_mask_source(
        &self,
        target: &InspectorTarget,
        modifier_id: Uuid,
        source: &ItemAddress,
    ) -> bool {
        let Ok(address) = crate::timeline::video_item_address(target) else {
            return false;
        };
        if address.sequence_path() != source.sequence_path()
            || address.item_id() == source.item_id()
        {
            return false;
        }
        let project = self.project.borrow();
        let Some(owner) = project.video_item(address) else {
            return false;
        };
        if !owner
            .modifiers
            .iter()
            .any(|m| m.id == modifier_id && source_slot(m).is_some())
        {
            return false;
        }
        let Some(source) = project.video_item(source) else {
            return false;
        };
        if dependencies(source).next().is_none() {
            return true;
        }

        // Even a disabled modifier can be re-enabled later. Visit every source in this sequence.
        let Some(tracks) = project.video_tracks_for_path(address.sequence_path()) else {
            return false;
        };
        let mut visited = hashbrown::HashMap::new();
        let mut stack = vec![(source, false)];
        while let Some((item, leaving)) = stack.pop() {
            if leaving {
                visited.insert(item.id, true);
                continue;
            }
            match visited.get(&item.id) {
                Some(true) => continue,
                Some(false) => return false,
                None => {}
            }
            visited.insert(item.id, false);
            stack.push((item, true));
            for id in dependencies(item) {
                if id == owner.id {
                    return false;
                }
                if let Some(next) = tracks.iter().flat_map(|t| &t.items).find(|v| v.id == id) {
                    stack.push((next, false));
                }
            }
        }
        true
    }

    pub fn set_mask_source(
        &self,
        target: &InspectorTarget,
        modifier_id: Uuid,
        source: &ItemAddress,
    ) -> Result<(), String> {
        if !self.can_set_mask_source(target, modifier_id, source) {
            return Err("Invalid mask source".into());
        }
        self.edit_mask_source(target, modifier_id, Some(source.item_id()))
    }

    pub fn clear_mask_source(
        &self,
        target: &InspectorTarget,
        modifier_id: Uuid,
    ) -> Result<(), String> {
        self.edit_mask_source(target, modifier_id, None)
    }

    fn edit_mask_source(
        &self,
        target: &InspectorTarget,
        modifier_id: Uuid,
        source: Option<Uuid>,
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            modifier_id,
            "edit-mask",
            "Source modifier is no longer available",
            |effect| {
                let ModifierEffect::Raster(effect) = effect else {
                    return None;
                };
                match &mut **effect {
                    RasterModifierEffect::Mask(m) => Some(&mut m.item_id),
                    RasterModifierEffect::DisplacementMap(m) => Some(&mut m.item_id),
                    _ => None,
                }
            },
            |slot| Ok(std::mem::replace(slot, source) != source),
        )
    }
}
