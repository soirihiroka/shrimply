use shrimply_property_model::{Color, timeline_value::TimelineValue};
use shrimply_visual_modifiers::dithering::{DitheringColorMode, DitheringModifier};

use crate::{
    InspectorControlAction, InspectorController, InspectorRuntime, InspectorSection,
    InspectorTarget,
    present::{SectionBuilder, UNIT, action_button, eval_time, fields, int_range, layered_color},
};

pub(super) fn presentation(
    value: &DitheringModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    fields!(b, value;
        step pattern => "Pattern", "edit-dithering-pattern";
        step color_mode => "Color mode", "edit-dithering-color-mode";
        int levels => "Levels", int_range(2.0, 256.0, "");
        f32 amount => "Amount", UNIT;
    );
    if value.color_mode.value_at(eval_time(runtime)) == DitheringColorMode::Palette {
        for (i, color) in value.palette.iter().enumerate() {
            let mut c = layered_color(
                b.path(&format!("palette/{i}")),
                "Color",
                color,
                runtime,
                "visual-modifier-color",
            )
            .tooltip("Remove color")
            .action(InspectorControlAction::RemoveDitheringPaletteColor {
                modifier_id,
                color_id: color.id,
            });
            c.prefix_icon = "user-trash-symbolic".into();
            b.add(c);
        }
        b.add(action_button(
            b.path("palette/add"),
            "",
            "Add color",
            "list-add-symbolic",
            InspectorControlAction::AddDitheringPaletteColor { modifier_id },
        ));
    }
    b.finish(Some(modifier_id))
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
            super::extract_raster!(Dithering),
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
            super::extract_raster!(Dithering),
            |m| {
                let i = m
                    .palette
                    .iter()
                    .position(|c| c.id == color_id)
                    .ok_or("dithering palette color is no longer available")?;
                m.palette.remove(i);
                Ok(true)
            },
        )
    }
}
