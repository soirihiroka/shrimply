use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget, Rect};
use shrimply_property_model::timeline_value::*;

#[cfg(feature = "preview")]
use super::preview::{self, BoundsEdges, Handle};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CropEdges {
    pub top: TimelineValue<f32>,
    pub right: TimelineValue<f32>,
    pub bottom: TimelineValue<f32>,
    pub left: TimelineValue<f32>,
}

impl Default for CropEdges {
    fn default() -> Self {
        Self {
            top: TimelineValue::new_const(0.0),
            right: TimelineValue::new_const(0.0),
            bottom: TimelineValue::new_const(0.0),
            left: TimelineValue::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    CropEdges,
    "Crop",
    number: [top, right, bottom, left],
);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "mode", content = "values", rename_all = "snake_case")]
pub enum CropModifier {
    Percentage(CropEdges),
    Pixels(CropEdges),
}

impl Default for CropModifier {
    fn default() -> Self {
        Self::Percentage(CropEdges::default())
    }
}

shrimply_property_model::impl_modifier_model_enum!(CropModifier, Percentage, Pixels);

#[cfg(feature = "preview")]
impl CropModifier {
    fn edges(&self) -> &CropEdges {
        match self {
            Self::Percentage(edges) | Self::Pixels(edges) => edges,
        }
    }

    fn edges_mut(&mut self) -> &mut CropEdges {
        match self {
            Self::Percentage(edges) | Self::Pixels(edges) => edges,
        }
    }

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
                state: matches!(self, Self::Pixels(_)),
                get: |crop| {
                    let e = crop.edges();
                    [&e.top, &e.right, &e.bottom, &e.left]
                },
                get_mut: |crop| {
                    let e = crop.edges_mut();
                    [&mut e.top, &mut e.right, &mut e.bottom, &mut e.left]
                },
                rect: crop_rect,
                update: update_crop,
            },
        )
    }
}

#[cfg(feature = "preview")]
fn crop_rect(pixels: bool, values: [f32; 4], size: panko::Vec2) -> Rect {
    let [mut top, mut right, mut bottom, mut left] = if pixels {
        values
    } else {
        [
            size.y * values[0] / 100.0,
            size.x * values[1] / 100.0,
            size.y * values[2] / 100.0,
            size.x * values[3] / 100.0,
        ]
    };
    let maximum = size * 0.999_99;
    top = top.clamp(0.0, maximum.y);
    bottom = bottom.clamp(0.0, (maximum.y - top).max(0.0));
    right = right.clamp(0.0, maximum.x);
    left = left.clamp(0.0, (maximum.x - right).max(0.0));
    Rect {
        min: panko::Vec2::new(left, top),
        max: panko::Vec2::new(size.x - right, size.y - bottom),
    }
}

#[cfg(feature = "preview")]
fn update_crop(
    pixels: bool,
    handle: Handle,
    mut value: [f32; 4],
    local: panko::Vec2,
    size: panko::Vec2,
) -> [f32; 4] {
    let (x, y) = handle.axes();
    let (max_x, max_y, scale_x, scale_y) = if pixels {
        (size.x, size.y, 1.0, 1.0)
    } else {
        (
            99.999,
            99.999,
            100.0 / size.x.max(1.0),
            100.0 / size.y.max(1.0),
        )
    };
    if y < 0 {
        value[0] = (local.y * scale_y).clamp(0.0, (max_y - value[2].max(0.0)).max(0.0));
    } else if y > 0 {
        value[2] = ((size.y - local.y) * scale_y).clamp(0.0, (max_y - value[0].max(0.0)).max(0.0));
    }
    if x < 0 {
        value[3] = (local.x * scale_x).clamp(0.0, (max_x - value[1].max(0.0)).max(0.0));
    } else if x > 0 {
        value[1] = ((size.x - local.x) * scale_x).clamp(0.0, (max_x - value[3].max(0.0)).max(0.0));
    }
    value
}
