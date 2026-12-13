use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KaleidoscopeModifier {
    pub center: TimelineValue<panko::Vec2>,
    pub segments: TimelineValue<f32>,
    pub rotation_degrees: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl KaleidoscopeModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
    }
}

impl Default for KaleidoscopeModifier {
    fn default() -> Self {
        Self {
            center: TimelineValue::new_const(panko::Vec2::splat(0.5)),
            segments: TimelineValue::new_const(6.0),
            rotation_degrees: TimelineValue::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    KaleidoscopeModifier,
    "Kaleidoscope",
    keywords: ["symmetry", "mirror", "pattern"],
    number: [segments, rotation_degrees],
    number2: [center],
);
