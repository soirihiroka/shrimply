use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WaveRippleModifier {
    pub amplitude: TimelineValue<f32>,
    pub wavelength: TimelineValue<f32>,
    pub angle_degrees: TimelineValue<f32>,
    pub phase: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl WaveRippleModifier {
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
            |m| (&m.amplitude, &m.angle_degrees),
            |m| (&mut m.amplitude, &mut m.angle_degrees),
        )
    }
}

impl Default for WaveRippleModifier {
    fn default() -> Self {
        Self {
            amplitude: TimelineValue::new_const(10.0),
            wavelength: TimelineValue::new_const(50.0),
            angle_degrees: TimelineValue::new_const(0.0),
            phase: TimelineValue::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    WaveRippleModifier,
    "Wave",
    keywords: ["ripple", "distortion", "warp", "displacement", "water"],
    number: [amplitude, wavelength, angle_degrees, phase],
);
