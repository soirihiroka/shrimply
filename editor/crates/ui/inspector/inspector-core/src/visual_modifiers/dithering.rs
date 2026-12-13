use shrimply_property_model::{Color, timeline_value::TimelineValue};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    dithering::{DitheringColorMode, DitheringModifier},
};

use shrimply_project_document::project::Time;

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget,
    present::{SectionBuilder, UNIT, int_range},
};

pub(super) fn presentation(
    value: &DitheringModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    b.step(
        "pattern",
        "Pattern",
        &value.pattern,
        "edit-dithering-pattern",
        false,
    )
    .step(
        "color_mode",
        "Color mode",
        &value.color_mode,
        "edit-dithering-color-mode",
        false,
    )
    .int("levels", "Levels", &value.levels, int_range(2.0, 256.0, ""))
    .f32("amount", "Amount", &value.amount, UNIT);
    if value
        .color_mode
        .value_at(runtime.local_time.unwrap_or(Time::ZERO))
        == DitheringColorMode::Palette
    {
        for (palette_index, color) in value.palette.iter().enumerate() {
            let mut control = crate::present::layered_color(
                b.path(&format!("palette/{palette_index}")),
                "Color",
                color,
                runtime,
                "visual-modifier-color",
            );
            control.prefix_icon = "user-trash-symbolic".to_string();
            control.tooltip = "Remove color".to_string();
            control.action = Some(InspectorControlAction::RemoveDitheringPaletteColor {
                modifier_id,
                color_id: color.id,
            });
            b.add(control);
        }
        let mut add = InspectorControl::new(ControlKind::Action, b.path("palette/add"), "")
            .value("Add color")
            .action(InspectorControlAction::AddDitheringPaletteColor { modifier_id });
        add.prefix_icon = "list-add-symbolic".to_string();
        b.add(add);
    }
    b.finish(Some(modifier_id))
}

impl InspectorController {
    pub fn add_dithering_palette_color(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        dithering_modifier_mut(&mut project, target, modifier_id)?
            .palette
            .push(TimelineValue::new_const(Color::<u8>::WHITE));
        shrimply_project_document::project::commit_edit(&project, "add-dithering-palette-color");
        drop(project);
        super::refresh(&self.player_state);
        Ok(())
    }

    pub fn remove_dithering_palette_color(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        color_id: uuid::Uuid,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let modifier = dithering_modifier_mut(&mut project, target, modifier_id)?;
        let index = modifier
            .palette
            .iter()
            .position(|color| color.id == color_id)
            .ok_or_else(|| "dithering palette color is no longer available".to_string())?;
        modifier.palette.remove(index);
        shrimply_project_document::project::commit_edit(&project, "remove-dithering-palette-color");
        drop(project);
        super::refresh(&self.player_state);
        Ok(())
    }
}

fn dithering_modifier_mut<'a>(
    project: &'a mut shrimply_project_document::project::Project,
    target: &InspectorTarget,
    modifier_id: uuid::Uuid,
) -> Result<&'a mut DitheringModifier, String> {
    project
        .video_item_mut(super::video_address(target)?)
        .and_then(|item| {
            item.modifiers
                .iter_mut()
                .find(|modifier| modifier.id == modifier_id)
        })
        .and_then(|modifier| match &mut modifier.effect {
            ModifierEffect::Raster(effect) => match &mut **effect {
                RasterModifierEffect::Dithering(value) => Some(value),
                _ => None,
            },
            _ => None,
        })
        .ok_or_else(|| "dithering modifier is no longer available".to_string())
}
