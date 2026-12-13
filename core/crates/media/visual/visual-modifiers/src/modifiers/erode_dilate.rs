use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{Cursor, PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErodeDilateOperation {
    Erode,
    #[default]
    Dilate,
}

shrimply_property_model::timeline_value::timeline_step_type!(
    ErodeDilateOperation,
    ErodeDilateOperation::Dilate,
    &[
        TimelineStepVariant {
            value: ErodeDilateOperation::Erode,
            key: "erode",
            label: "Erode",
            icon: None
        },
        TimelineStepVariant {
            value: ErodeDilateOperation::Dilate,
            key: "dilate",
            label: "Dilate",
            icon: None
        },
    ]
);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ErodeDilateModifier {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub operation: TimelineValue<ErodeDilateOperation>,
    pub radius: TimelineValue<f32>,
}

#[cfg(feature = "preview")]
impl ErodeDilateModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        use super::preview::{PRIMARY_COLOR, ScalarHandle, scalar_handles};
        scalar_handles(
            self,
            target,
            builder,
            [ScalarHandle {
                color: PRIMARY_COLOR,
                cursor: Cursor::ResizeHorizontal,
                get: |m: &Self| &m.radius,
                get_mut: |m: &mut Self| &mut m.radius,
                offset: |v, _| panko::Vec2::X * v.max(0.0),
                from_delta: |d, _| d.x.max(0.0),
            }],
        )
    }
}

impl Default for ErodeDilateModifier {
    fn default() -> Self {
        Self {
            operation: TimelineValue::new_const(ErodeDilateOperation::Dilate),
            radius: TimelineValue::new_const(5.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ErodeDilateModifier,
    "Erode",
    keywords: ["dilate", "morphology", "expand mask", "contract mask", "grow", "shrink"],
    number: [radius],
    other: [operation],
);
