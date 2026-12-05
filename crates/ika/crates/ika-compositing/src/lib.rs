//! GPU compositing and pixel effects shared by Ika renderers.

#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
pub use gpu::{AlignedCompositor, AlignedLayer, Compositor, PixelPipeline};

use panko::Color;
pub use panko::ColorCorrectionParams;
use serde::{Deserialize, Serialize};

/// An ordered, alpha-preserving effect on straight RGBA.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelEffect {
    ColorCorrection(ColorCorrectionParams),
    Invert {
        amount: f32,
    },
    Posterize {
        levels: u32,
    },
    Duotone {
        shadow: Color,
        highlight: Color,
    },
    Threshold {
        amount: f32,
        low: Color,
        high: Color,
    },
    ChannelMixer {
        red: [f32; 3],
        green: [f32; 3],
        blue: [f32; 3],
    },
}

impl PixelEffect {
    pub fn validate(&self) -> Result<(), String> {
        let range = |value: f32, low: f32, high: f32| (low..=high).contains(&value);
        let valid = match self {
            Self::ColorCorrection(params) => {
                range(params.exposure, -32., 32.)
                    && range(params.gamma, 0.01, 100.)
                    && range(params.brightness, -1., 1.)
                    && range(params.contrast, -1., 10.)
                    && range(params.temperature, -10., 10.)
                    && range(params.tint, -10., 10.)
                    && params.hue_turns.is_finite()
                    && range(params.saturation, 0., 16.)
                    && range(params.value, 0., 16.)
            }
            Self::Invert { amount } | Self::Threshold { amount, .. } => range(*amount, 0., 1.),
            Self::Posterize { levels } => (2..=256).contains(levels),
            Self::ChannelMixer { red, green, blue } => red
                .iter()
                .chain(green)
                .chain(blue)
                .all(|&value| value.is_finite()),
            Self::Duotone { .. } => true,
        };
        if valid {
            Ok(())
        } else {
            Err("Ika pixel effect parameters exceed their limits".into())
        }
    }
}
