use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LensDistortionModifier {
    pub distortion: TimelineValue<f32>,
    pub center: TimelineValue<panko::Vec2>,
}

#[cfg(feature = "preview")]
impl LensDistortionModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
    }
}

impl Default for LensDistortionModifier {
    fn default() -> Self {
        Self {
            distortion: TimelineValue::new_const(0.2),
            center: TimelineValue::new_const(panko::Vec2::splat(0.5)),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    LensDistortionModifier,
    "Lens distortion",
    keywords: ["barrel", "pincushion", "warp", "optics"],
    number: [distortion],
    number2: [center],
);
