use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! selector_enum {
    (
        #[serde(rename_all = $rename:literal)]
        pub enum $name:ident {
            $($(#[$vmeta:meta])* $var:ident => ($key:literal, $label:literal)),+ $(,)?
        }
    ) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = $rename)]
        pub enum $name {
            $($(#[$vmeta])* $var,)+
        }

        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$var => $key,)+
                }
            }

            pub(crate) const OPTIONS: &[(&str, &str)] = &[$(($key, $label),)+];

            pub(crate) fn param(
                self,
                field: &'static str,
                label: &'static str,
            ) -> shrimply_property_model::Param<'static> {
                shrimply_property_model::Param::selector(
                    field,
                    label,
                    self.as_str(),
                    Self::OPTIONS,
                    "",
                )
            }
        }
    };
}

mod cache;
#[cfg(feature = "dsp")]
pub mod dsp;
mod effect;
mod modifiers;
mod voice_change;

pub use cache::{CacheFormat, CacheModifier, OpusCacheQuality};
pub use effect::AudioModifierEffect;
#[cfg(feature = "dsp")]
pub use effect::BuiltinDspState;
pub use modifiers::*;
pub use voice_change::{
    F0Method, PNEUMA_MAX_PITCH_OFFSET, PNEUMA_MAX_SPEED, PNEUMA_MIN_PITCH_OFFSET, PNEUMA_MIN_SPEED,
    PNEUMA_NO_MODEL, VoiceChangeModifier,
};

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioModifier {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub effect: AudioModifierEffect,
}

shrimply_property_model::modifier_model::impl_visit_timelines!(
    AudioModifier,
    ids: [id],
    fields: [effect]
);

impl AudioModifier {
    pub fn affects_audio(&self) -> bool {
        use shrimply_property_model::timeline_value::TimelineBase;
        self.enabled
            && !matches!(&self.effect, AudioModifierEffect::Gain(gain)
            if gain.decibels.expression.is_none() && matches!(gain.decibels.base, TimelineBase::Const(0.0)))
    }

    pub fn new(effect: AudioModifierEffect) -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            effect,
        }
    }
}
