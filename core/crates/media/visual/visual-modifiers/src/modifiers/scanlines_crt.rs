use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{Cursor, PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanlinesCrtModifier {
    pub spacing: TimelineValue<f32>,
    pub intensity: TimelineValue<f32>,
    pub curvature: TimelineValue<f32>,
    pub mask_strength: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl ScanlinesCrtModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        use super::preview::{PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, scalar_handles};
        const CURVATURE_SCALE: f32 = 0.25;
        scalar_handles(
            self,
            target,
            builder,
            [
                ScalarHandle {
                    color: PRIMARY_COLOR,
                    cursor: Cursor::ResizeHorizontal,
                    get: |m: &Self| &m.spacing,
                    get_mut: |m: &mut Self| &mut m.spacing,
                    offset: |v, _| panko::Vec2::X * v.max(1.0),
                    from_delta: |d, _| d.x.max(1.0),
                },
                ScalarHandle {
                    color: SECONDARY_COLOR,
                    cursor: Cursor::ResizeVertical,
                    get: |m: &Self| &m.curvature,
                    get_mut: |m: &mut Self| &mut m.curvature,
                    offset: |v, s| panko::Vec2::Y * v * s.y * CURVATURE_SCALE,
                    from_delta: |d, s| d.y / (s.y * CURVATURE_SCALE).max(1.0),
                },
            ],
        )
    }
}

impl Default for ScanlinesCrtModifier {
    fn default() -> Self {
        Self {
            spacing: TimelineValue::new_const(4.0),
            intensity: TimelineValue::new_const(0.3),
            curvature: TimelineValue::new_const(0.0),
            mask_strength: TimelineValue::new_const(0.25),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ScanlinesCrtModifier,
    "CRT",
    keywords: ["scanlines", "television", "TV", "monitor", "retro", "VHS"],
    number: [spacing, intensity, curvature, mask_strength],
);
