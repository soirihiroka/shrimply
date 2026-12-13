use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmbossModifier {
    pub direction_degrees: TimelineValue<f32>,
    pub depth: TimelineValue<f32>,
    pub amount: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl EmbossModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        super::preview::ray_angle(
            self,
            target,
            builder,
            8.0,
            |m| (&m.depth, &m.direction_degrees),
            |m| (&mut m.depth, &mut m.direction_degrees),
        )
    }
}

impl Default for EmbossModifier {
    fn default() -> Self {
        Self {
            direction_degrees: TimelineValue::new_const(135.0),
            depth: TimelineValue::new_const(1.0),
            amount: TimelineValue::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    EmbossModifier,
    "Emboss",
    number: [direction_degrees, depth, amount],
);
