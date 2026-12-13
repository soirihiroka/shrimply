use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadialBlurModifier {
    pub center: TimelineValue<panko::Vec2>,
    pub angle_degrees: TimelineValue<f32>,
    pub samples: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl RadialBlurModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
    }
}

impl Default for RadialBlurModifier {
    fn default() -> Self {
        Self {
            center: TimelineValue::new_const(panko::Vec2::splat(0.5)),
            angle_degrees: TimelineValue::new_const(10.0),
            samples: TimelineValue::new_const(16.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    RadialBlurModifier,
    "Radial blur",
    number: [angle_degrees, samples],
    number2: [center],
);
