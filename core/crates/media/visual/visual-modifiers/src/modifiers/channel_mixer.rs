use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChannelMixerModifier {
    pub rr: TimelineValue<f32>,
    pub rg: TimelineValue<f32>,
    pub rb: TimelineValue<f32>,
    pub gr: TimelineValue<f32>,
    pub gg: TimelineValue<f32>,
    pub gb: TimelineValue<f32>,
    pub br: TimelineValue<f32>,
    pub bg: TimelineValue<f32>,
    pub bb: TimelineValue<f32>,
}

impl Default for ChannelMixerModifier {
    fn default() -> Self {
        Self {
            rr: TimelineValue::<f32>::new_const(1.0),
            rg: TimelineValue::<f32>::new_const(0.0),
            rb: TimelineValue::<f32>::new_const(0.0),
            gr: TimelineValue::<f32>::new_const(0.0),
            gg: TimelineValue::<f32>::new_const(1.0),
            gb: TimelineValue::<f32>::new_const(0.0),
            br: TimelineValue::<f32>::new_const(0.0),
            bg: TimelineValue::<f32>::new_const(0.0),
            bb: TimelineValue::<f32>::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ChannelMixerModifier,
    "Channel mixer",
    keywords: ["RGB", "color channels", "colour channels"],
    number: [rr, rg, rb, gr, gg, gb, br, bg, bb],
);
