use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FisheyeModifier {
    pub intensity: TimelineValue<f32>,
    pub center: TimelineValue<panko::Vec2>,
}

#[cfg(feature = "preview")]
impl FisheyeModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
    }
}

impl Default for FisheyeModifier {
    fn default() -> Self {
        Self {
            intensity: TimelineValue::new_const(0.5),
            center: TimelineValue::new_const(panko::Vec2::splat(0.5)),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    FisheyeModifier,
    "Fisheye",
    keywords: ["lens", "wide angle", "distortion", "warp"],
    number: [intensity],
    number2: [center],
);
