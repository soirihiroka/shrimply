use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{Cursor, PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VignetteModifier {
    pub amount: TimelineValue<f32>,
    pub midpoint: TimelineValue<f32>,
    pub softness: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl VignetteModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        use super::preview::{PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, scalar_handles};
        scalar_handles(
            self,
            target,
            builder,
            [
                ScalarHandle {
                    color: PRIMARY_COLOR,
                    cursor: Cursor::ResizeHorizontal,
                    get: |m: &Self| &m.midpoint,
                    get_mut: |m: &mut Self| &mut m.midpoint,
                    offset: |v, s| {
                        panko::Vec2::X * v.clamp(0.0, 1.0) * s.x * 0.5 * core::f32::consts::SQRT_2
                    },
                    from_delta: |d, s| {
                        (d.x / (s.x * 0.5).max(1.0) / core::f32::consts::SQRT_2).clamp(0.0, 1.0)
                    },
                },
                ScalarHandle {
                    color: SECONDARY_COLOR,
                    cursor: Cursor::ResizeVertical,
                    get: |m: &Self| &m.softness,
                    get_mut: |m: &mut Self| &mut m.softness,
                    offset: |v, s| panko::Vec2::Y * v.clamp(0.0, 1.0) * s.y * 0.5,
                    from_delta: |d, s| (d.y / (s.y * 0.5).max(1.0)).clamp(0.0, 1.0),
                },
            ],
        )
    }
}

impl Default for VignetteModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::new_const(0.5),
            midpoint: TimelineValue::new_const(0.5),
            softness: TimelineValue::new_const(0.5),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    VignetteModifier,
    "Vignette",
    keywords: ["edge darkening", "dark corners", "spotlight"],
    number: [amount, midpoint, softness],
);
