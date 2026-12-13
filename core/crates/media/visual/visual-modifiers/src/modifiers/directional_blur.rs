use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectionalBlurModifier {
    pub radius: TimelineValue<f32>,
    pub angle_degrees: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl DirectionalBlurModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::ray_angle(
            self,
            target,
            builder,
            1.0,
            |m| (&m.radius, &m.angle_degrees),
            |m| (&mut m.radius, &mut m.angle_degrees),
        )
    }
}

impl Default for DirectionalBlurModifier {
    fn default() -> Self {
        Self {
            radius: TimelineValue::new_const(10.0),
            angle_degrees: TimelineValue::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    DirectionalBlurModifier,
    "Directional blur",
    number: [radius, angle_degrees],
);
