use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EchoModifier {
    pub delay_ms: TimelineValue<f32>,
    pub feedback: TimelineValue<f32>,
    #[serde(default)]
    pub ping_pong: bool,
    pub mix: TimelineValue<f32>,
}

impl Default for EchoModifier {
    fn default() -> Self {
        Self {
            delay_ms: TimelineValue::new_const(250.0),
            feedback: TimelineValue::new_const(0.35),
            ping_pong: false,
            mix: TimelineValue::new_const(0.25),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    EchoModifier,
    "Echo",
    keywords: ["delay", "repeat", "feedback"],
    number: [delay_ms, feedback, mix],
);
