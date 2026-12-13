use shrimply_property_model::{Color, timeline_value::TimelineValue};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    dithering::{DitheringColorMode, DitheringModifier},
};

use shrimply_project_document::project::Time;

use crate::{
    InspectorControlAction, InspectorController, InspectorRuntime, InspectorSection,
    InspectorTarget,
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
        b.add(crate::present::action_button(
            b.path("palette/add"),
            "",
            "Add color",
            "list-add-symbolic",
            InspectorControlAction::AddDitheringPaletteColor { modifier_id },
        ));
    }
    b.finish(Some(modifier_id))
}

fn extract_dithering(effect: &mut ModifierEffect) -> Option<&mut DitheringModifier> {
    match effect {
        ModifierEffect::Raster(e) => match &mut **e {
            RasterModifierEffect::Dithering(v) => Some(v),
            _ => None,
        },
        _ => None,
    }
}

impl InspectorController {
    pub fn add_dithering_palette_color(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            modifier_id,
            "add-dithering-palette-color",
            "dithering modifier is no longer available",
            extract_dithering,
            |m| {
                m.palette.push(TimelineValue::new_const(Color::<u8>::WHITE));
                Ok(true)
            },
        )
    }

    pub fn remove_dithering_palette_color(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        color_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            modifier_id,
            "remove-dithering-palette-color",
            "dithering modifier is no longer available",
            extract_dithering,
            |m| {
                let index = m
                    .palette
                    .iter()
                    .position(|color| color.id == color_id)
                    .ok_or_else(|| "dithering palette color is no longer available".to_string())?;
                m.palette.remove(index);
                Ok(true)
            },
        )
    }
}
