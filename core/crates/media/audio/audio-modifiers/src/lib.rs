mod cache;
#[cfg(feature = "dsp")]
pub mod dsp;
mod effect;
mod modifier;
mod modifiers;
mod voice_change;

pub use cache::{CacheFormat, CacheModifier, OpusCacheQuality};
pub use effect::AudioModifierEffect;
#[cfg(feature = "dsp")]
pub use effect::BuiltinDspState;
pub use modifier::AudioModifier;
pub use modifiers::*;
pub use voice_change::{
    F0Method, PNEUMA_MAX_PITCH_OFFSET, PNEUMA_MAX_SPEED, PNEUMA_MIN_PITCH_OFFSET, PNEUMA_MIN_SPEED,
    PNEUMA_NO_MODEL, VoiceChangeModifier,
};

fn default_true() -> bool {
    true
}
