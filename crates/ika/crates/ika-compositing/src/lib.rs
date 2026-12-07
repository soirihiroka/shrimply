//! GPU compositing and pixel effects shared by Ika renderers.

#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
pub use gpu::{AlignedCompositor, AlignedLayer, ColorGradingPipeline, Compositor, PixelPipeline};

pub mod grading;
pub use grading::{
    ColorGradingGamut, ColorGradingSpec, ColorGradingTransfer, CubeLut, kelvin_tint_relative_gains,
    load_lut_cached, read_braw_grading_lut,
};

use panko::Color;

extern crate self as ika_compositing;

#[cfg(feature = "native")]
pub mod native;

#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum VideoSampleMethod {
    #[default]
    Bicubic = 2,
    Nearest = 0,
    Bilinear = 1,
    Mitchell = 3,
    Lanczos2 = 4,
    Fsr1Easu = 5,
    NvidiaImageScaling = 6,
    Anime4k = 7,
    Anime4kSrgan = 8,
    Xbrz = 9,
    Lanczos3 = 10,
}

impl VideoSampleMethod {
    pub fn samples_texel_centers_exactly(self) -> bool {
        matches!(self, Self::Nearest | Self::Bilinear | Self::Bicubic)
    }
}

pub use panko::ColorCorrectionParams;
use serde::{Deserialize, Serialize};
use shrimply_resource_pipeline::cache::Cache;

/// A device-space rectangle with a pixel-aligned origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

impl Region {
    pub fn full(size: [u32; 2]) -> Self {
        Self {
            origin: [0; 2],
            size,
        }
    }

    pub fn fits(self, size: [u32; 2]) -> bool {
        (0..2).all(|axis| {
            self.size[axis] > 0
                && self.origin[axis]
                    .checked_add(self.size[axis])
                    .is_some_and(|end| end <= size[axis])
        })
    }

    /// A texture placed by an integer translation, with no resampling.
    pub fn from_inverse_translation(
        inverse: panko::Mat3,
        source: [u32; 2],
        target: [u32; 2],
    ) -> Option<Self> {
        if inverse.x_axis != panko::Vec3::X
            || inverse.y_axis != panko::Vec3::Y
            || inverse.z_axis.z != 1.
        {
            return None;
        }
        let offset = [-inverse.z_axis.x, -inverse.z_axis.y];
        if !offset
            .iter()
            .all(|&pixel| pixel >= 0. && pixel == pixel.floor())
        {
            return None;
        }
        let region = Self {
            origin: offset.map(|pixel| pixel as u32),
            size: source,
        };
        region.fits(target).then_some(region)
    }
}

/// Retain immutable GPU layers until their byte or layer budget is reached.
pub struct RetainedLayers<K, T>(Cache<K, T, (T, Region)>);

impl<K: Eq + std::hash::Hash + Clone, T: Clone> Default for RetainedLayers<K, T> {
    fn default() -> Self {
        Self(Cache::new(64 * 1024 * 1024, 32))
    }
}

impl<K: Eq + std::hash::Hash + Clone, T: Clone> RetainedLayers<K, T> {
    pub fn get(&mut self, key: Option<&K>) -> Option<(T, Region)> {
        self.0.get(key?)
    }

    pub fn insert(&mut self, key: Option<K>, output: &(T, Region), bytes: usize) {
        if let Some(key) = key {
            self.0.insert(key, output.clone(), bytes);
        }
    }

    pub fn clear(&mut self) -> bool {
        let used = self.0.usage().1 != 0;
        self.0.clear();
        used
    }
}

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
