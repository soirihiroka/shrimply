use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReverbModifier {
    #[serde(default = "classic_mode")]
    pub mode: ReverbMode,
    pub room_size: TimelineValue<f32>,
    pub decay_seconds: TimelineValue<f32>,
    pub damping: TimelineValue<f32>,
    pub pre_delay_ms: TimelineValue<f32>,
    pub mix: TimelineValue<f32>,
    #[serde(default = "default_distance")]
    pub distance_m: TimelineValue<f32>,
}

impl Default for ReverbModifier {
    fn default() -> Self {
        Self {
            mode: ReverbMode::RoomCapture,
            room_size: TimelineValue::new_const(0.5),
            decay_seconds: TimelineValue::new_const(1.5),
            damping: TimelineValue::new_const(0.5),
            pre_delay_ms: TimelineValue::new_const(20.0),
            mix: TimelineValue::new_const(0.25),
            distance_m: default_distance(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReverbMode {
    #[default]
    Classic,
    RoomCapture,
}

shrimply_property_model::impl_modifier_model!(
    ReverbModifier,
    "Reverb",
    keywords: ["room", "ambience", "space", "recording", "distance"],
    number: [room_size, decay_seconds, damping, pre_delay_ms, mix, distance_m],
);

fn classic_mode() -> ReverbMode {
    ReverbMode::Classic
}

fn default_distance() -> TimelineValue<f32> {
    TimelineValue::new_const(1.5)
}
