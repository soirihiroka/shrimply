use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget, Rect};
use shrimply_property_model::{TextureAddressMode, VisualEdges, timeline_value::*};

#[cfg(feature = "preview")]
use super::preview::{self, BoundsEdges, Handle};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TextureBoundsModifier {
    pub edges: VisualEdges,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub address_mode: TimelineValue<TextureAddressMode>,
}

shrimply_property_model::impl_modifier_model!(
    TextureBoundsModifier,
    "Texture bounds",
    keywords: ["UV", "texture coordinates", "mapping"],
    number: [edges.top, edges.right, edges.bottom, edges.left],
    other: [address_mode],
);

#[cfg(feature = "preview")]
impl TextureBoundsModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        preview::bounds_edges(
            self,
            target,
            builder,
            BoundsEdges {
                state: (),
                get: |m| [&m.edges.top, &m.edges.right, &m.edges.bottom, &m.edges.left],
                get_mut: |m| {
                    [
                        &mut m.edges.top,
                        &mut m.edges.right,
                        &mut m.edges.bottom,
                        &mut m.edges.left,
                    ]
                },
                rect: |(), values, size| Rect {
                    min: panko::Vec2::new(-values[3], -values[0]),
                    max: size + panko::Vec2::new(values[1], values[2]),
                },
                update: update_bounds,
            },
        )
    }
}

#[cfg(feature = "preview")]
fn update_bounds(
    (): (),
    handle: Handle,
    mut values: [f32; 4],
    bounds: Rect,
    size: panko::Vec2,
) -> [f32; 4] {
    let (x, y) = handle.axes();
    if y < 0 {
        values[0] = -bounds.min.y;
    }
    if x > 0 {
        values[1] = bounds.max.x - size.x;
    }
    if y > 0 {
        values[2] = bounds.max.y - size.y;
    }
    if x < 0 {
        values[3] = -bounds.min.x;
    }
    values
}
