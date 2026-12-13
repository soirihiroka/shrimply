use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{Cursor, PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DisplacementMapModifier {
    pub amount: TimelineValue<f32>,
    pub scale: TimelineValue<f32>,
    pub phase: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl DisplacementMapModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        use super::preview::{
            PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, TERTIARY_COLOR, scalar_handles,
        };
        scalar_handles(
            self,
            target,
            builder,
            [
                ScalarHandle {
                    color: PRIMARY_COLOR,
                    cursor: Cursor::ResizeHorizontal,
                    get: |m: &Self| &m.amount,
                    get_mut: |m: &mut Self| &mut m.amount,
                    offset: |v, _| panko::Vec2::X * v,
                    from_delta: |d, _| d.x,
                },
                ScalarHandle {
                    color: SECONDARY_COLOR,
                    cursor: Cursor::ResizeVertical,
                    get: |m: &Self| &m.scale,
                    get_mut: |m: &mut Self| &mut m.scale,
                    offset: |v, _| panko::Vec2::Y * v.max(1.0),
                    from_delta: |d, _| d.y.max(1.0),
                },
                ScalarHandle {
                    color: TERTIARY_COLOR,
                    cursor: Cursor::Grab,
                    get: |m: &Self| &m.phase,
                    get_mut: |m: &mut Self| &mut m.phase,
                    offset: |v, s| {
                        panko::Vec2::from_angle(v.to_radians()) * (s.min_element() * 0.18).max(48.0)
                    },
                    from_delta: |d, _| d.y.atan2(d.x).to_degrees(),
                },
            ],
        )
    }
}

impl Default for DisplacementMapModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::new_const(10.0),
            scale: TimelineValue::new_const(50.0),
            phase: TimelineValue::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    DisplacementMapModifier,
    "Displacement map",
    keywords: ["warp", "distortion", "height map", "texture displacement"],
    number: [amount, scale, phase],
);
