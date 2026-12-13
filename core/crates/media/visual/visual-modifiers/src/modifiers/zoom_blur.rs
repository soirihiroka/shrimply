use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ZoomBlurModifier {
    pub center: TimelineValue<panko::Vec2>,
    pub strength: TimelineValue<f32>,
    pub samples: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl ZoomBlurModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
    }
}

impl Default for ZoomBlurModifier {
    fn default() -> Self {
        Self {
            center: TimelineValue::new_const(panko::Vec2::splat(0.5)),
            strength: TimelineValue::new_const(0.2),
            samples: TimelineValue::new_const(16.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ZoomBlurModifier,
    "Zoom blur",
    number: [strength, samples],
    number2: [center],
);
