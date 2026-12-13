use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{Cursor, PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PixelateMosaicModifier {
    pub block_width: TimelineValue<f32>,
    pub block_height: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl PixelateMosaicModifier {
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
                    get: |m: &Self| &m.block_width,
                    get_mut: |m: &mut Self| &mut m.block_width,
                    offset: |v, _| panko::Vec2::X * v.max(1.0),
                    from_delta: |d, _| d.x.max(1.0),
                },
                ScalarHandle {
                    color: SECONDARY_COLOR,
                    cursor: Cursor::ResizeVertical,
                    get: |m: &Self| &m.block_height,
                    get_mut: |m: &mut Self| &mut m.block_height,
                    offset: |v, _| panko::Vec2::Y * v.max(1.0),
                    from_delta: |d, _| d.y.max(1.0),
                },
            ],
        )
    }
}

impl Default for PixelateMosaicModifier {
    fn default() -> Self {
        Self {
            block_width: TimelineValue::new_const(16.0),
            block_height: TimelineValue::new_const(16.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    PixelateMosaicModifier,
    "Mosaic",
    keywords: ["pixelate", "pixels", "blocky", "censor"],
    number: [block_width, block_height],
);
