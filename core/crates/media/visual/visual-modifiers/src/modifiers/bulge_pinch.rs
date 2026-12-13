use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BulgePinchModifier {
    pub center: TimelineValue<panko::Vec2>,
    pub radius: TimelineValue<f32>,
    pub strength: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl BulgePinchModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
    }
}

impl Default for BulgePinchModifier {
    fn default() -> Self {
        Self {
            center: TimelineValue::new_const(panko::Vec2::splat(0.5)),
            radius: TimelineValue::new_const(0.5),
            strength: TimelineValue::new_const(0.5),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    BulgePinchModifier,
    "Bulge",
    keywords: ["pinch", "warp", "distortion", "inflate", "squeeze"],
    number: [radius, strength],
    number2: [center],
);
