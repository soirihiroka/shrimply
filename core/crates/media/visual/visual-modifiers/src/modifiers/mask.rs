#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::deserialize_timeline_value;
use uuid::Uuid;

#[cfg(feature = "preview")]
use super::preview;

step_enum! {
    pub enum MaskMode {
        #[default]
        Alpha => ("alpha", "Alpha"),
        Luminance => ("luminance", "Luminance"),
    }
}

shrimply_property_model::define_modifier! {
    #[serde(default)]
    pub struct MaskModifier("Mask", ["matte", "cutout", "alpha", "clip"]) {
        plain item_id: Option<Uuid> = None,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        other mode: MaskMode = MaskMode::Alpha,
        plain invert: bool = false,
    }
}

impl MaskModifier {
    #[cfg(feature = "preview")]
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        if !preview::is_target(target) {
            return None;
        }
        let geometry = builder.item_geometry(self.item_id?)?;
        Some(preview::static_rect(
            builder.viewport().canvas_to_screen * geometry.local_to_canvas,
            geometry.source_size,
        ))
    }
}
