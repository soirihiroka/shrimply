use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;
use strum::{Display, EnumIter};

pub const SNAP_THRESHOLD: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Display, EnumIter)]
#[serde(rename_all = "snake_case")]
pub enum TextMaskPartialMode {
    #[default]
    Clip,
    Fade,
    Snap,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Display, EnumIter)]
#[serde(rename_all = "snake_case")]
pub enum TextMaskDirection {
    #[default]
    #[strum(to_string = "Left to right")]
    LeftToRight,
    #[strum(to_string = "Right to left")]
    RightToLeft,
    #[strum(to_string = "Top to bottom")]
    TopToBottom,
    #[strum(to_string = "Bottom to top")]
    BottomToTop,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextMaskModifier {
    pub amount: TimelineValue<f32>,
    pub partial_mode: TextMaskPartialMode,
    pub direction: TextMaskDirection,
}

impl Default for TextMaskModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::new_const(1.0),
            partial_mode: TextMaskPartialMode::Clip,
            direction: TextMaskDirection::LeftToRight,
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    TextMaskModifier,
    "Text mask",
    keywords: ["text", "reveal", "typewriter", "alpha", "clip"],
    number: [amount],
);
