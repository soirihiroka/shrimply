//! GPU compositing and pixel effects shared by Ika renderers.

#[cfg(feature = "gpu")]
pub mod compute;
#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
pub mod memory;
#[cfg(feature = "gpu")]
pub mod wgpu_util;
#[cfg(feature = "gpu")]
pub use gpu::{Compositor, PixelPipeline};

pub mod grading;
pub mod layers;
pub use grading::{
    ColorGradingGamut, ColorGradingSpec, ColorGradingTransfer, ColorSpaceTransformSpec, CubeLut,
    LutSpec, kelvin_tint_relative_gains, load_lut_cached, read_braw_grading_lut,
};

use panko::Color;

extern crate self as ika_compositing;

#[cfg(feature = "native")]
pub mod native;

pub use shrimply_project_types::VideoSampleMethod;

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

    /// Keep a crop inside its canvas while rounding its allocation up to a tile.
    pub fn padded_to(self, alignment: std::num::NonZeroU32, canvas: [u32; 2]) -> Self {
        debug_assert!(self.fits(canvas));
        let alignment = alignment.get();
        let size = std::array::from_fn(|axis| {
            self.size[axis]
                .div_ceil(alignment)
                .saturating_mul(alignment)
                .min(canvas[axis])
        });
        let origin = std::array::from_fn(|axis| self.origin[axis].min(canvas[axis] - size[axis]));
        Self { origin, size }
    }

    /// The canvas pixels potentially covered by an affine texture.
    #[cfg(feature = "native")]
    pub fn from_inverse_affine(
        inverse: panko::Mat3,
        source: [u32; 2],
        target: [u32; 2],
    ) -> Option<Self> {
        use panko::{DAffine2, DMat2, DVec2};
        let columns = DMat2::from_cols(
            inverse.x_axis.truncate().as_dvec2(),
            inverse.y_axis.truncate().as_dvec2(),
        );
        let translation = inverse.z_axis.truncate().as_dvec2();
        let forward = DAffine2 {
            matrix2: columns,
            translation,
        }
        .inverse();
        if !forward.is_finite() {
            return None;
        }
        let limit = DVec2::from_array(target.map(f64::from));
        // Bound the rounding of the GPU's two products and two sums before
        // projecting the source rectangle back to the canvas.
        let error =
            (columns.x_axis.abs() * limit.x + columns.y_axis.abs() * limit.y + translation.abs())
                * (4. * f64::from(f32::EPSILON));
        let min = -error;
        let max = DVec2::from_array(source.map(f64::from)) + error;
        let corners = [min, DVec2::new(max.x, min.y), DVec2::new(min.x, max.y), max]
            .map(|corner| forward.transform_point2(corner));
        let min = corners.into_iter().reduce(DVec2::min)?;
        let max = corners.into_iter().reduce(DVec2::max)?;
        let origin = min.floor().max(DVec2::ZERO).min(limit);
        let end = max.ceil().max(origin).min(limit);
        let region = Self {
            origin: origin.to_array().map(|coordinate| coordinate as u32),
            size: (end - origin).to_array().map(|extent| extent as u32),
        };
        region.fits(target).then_some(region)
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

#[cfg(test)]
#[test]
fn playback_crop_padding_contains_covered_pixels_at_the_canvas_edge() {
    let crop = Region {
        origin: [153, 87],
        size: [12, 12],
    };
    let canvas = [165, 101];
    let padded = crop.padded_to(std::num::NonZeroU32::new(32).unwrap(), canvas);
    assert_eq!(padded.size, [32, 32]);
    assert!(padded.fits(canvas));
    for axis in 0..2 {
        assert!(padded.origin[axis] <= crop.origin[axis]);
        assert!(padded.origin[axis] + padded.size[axis] >= crop.origin[axis] + crop.size[axis]);
    }
}

#[cfg(all(test, feature = "native"))]
#[test]
fn playback_affine_region_contains_gpu_samples_under_a_near_singular_transform() {
    let inverse = panko::Mat3::from_cols_array(&[
        8_201_577.,
        -7_590_801.,
        0.,
        -516_958.125,
        478_460.4375,
        0.,
        -13_307_505_664.,
        12_316_487_680.,
        1.,
    ]);
    let region = Region::from_inverse_affine(inverse, [368, 509], [1920, 1080]).unwrap();
    for (axis, coordinate) in [1686, 1014].into_iter().enumerate() {
        assert!(region.origin[axis] <= coordinate);
        assert!(coordinate < region.origin[axis] + region.size[axis]);
    }
}

/// Retain immutable GPU layers until their byte or layer budget is reached.
pub struct RetainedLayers<K, T>(Cache<K, T, (T, Region)>);

const RETAINED_LAYER_BYTES: usize = 64 * 1024 * 1024;
const RETAINED_LAYER_COUNT: usize = 32;

impl<K: Eq + std::hash::Hash + Clone, T: Clone> Default for RetainedLayers<K, T> {
    fn default() -> Self {
        Self(Cache::new(RETAINED_LAYER_BYTES, RETAINED_LAYER_COUNT))
    }
}

impl<K: Eq + std::hash::Hash + Clone, T: Clone> RetainedLayers<K, T> {
    pub fn can_retain(bytes: usize, layers: usize) -> bool {
        bytes <= RETAINED_LAYER_BYTES && layers <= RETAINED_LAYER_COUNT
    }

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
    #[cfg(feature = "native")]
    Transition(native::TransitionMask),
    Mosaic([u32; 2]),
    Mirror {
        horizontal: bool,
        vertical: bool,
    },
    ChromaKey {
        key: Color<f32>,
        similarity: f32,
        softness: f32,
        spill: f32,
    },
    LumaKey {
        threshold: f32,
        softness: f32,
        invert: bool,
    },
    Vignette {
        amount: f32,
        midpoint: f32,
        softness: f32,
    },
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
            #[cfg(feature = "native")]
            Self::Transition(mask) => {
                range(mask.visibility, 0., 1.)
                    && mask.center.is_finite()
                    && mask.angle_degrees.is_finite()
                    && mask.softness.is_finite()
                    && mask.grid_direction.is_finite()
                    && mask.grid_midpoint_radius.is_finite()
                    && mask.line_variation.is_finite()
                    && (mask.grain_size > 0
                        || matches!(
                            mask.kind,
                            native::VisualTransitionMaskKind::Iris
                                | native::VisualTransitionMaskKind::ClockWipe
                        ))
            }
            Self::Mirror { .. } => true,
            Self::LumaKey {
                threshold,
                softness,
                ..
            } => range(*threshold, 0., 1.) && range(*softness, 0., 1.),
            Self::ChromaKey {
                similarity,
                softness,
                spill,
                ..
            } => [similarity, softness, spill]
                .into_iter()
                .all(|&v| range(v, 0., 1.)),
            Self::Vignette {
                amount,
                midpoint,
                softness,
            } => [amount, midpoint, softness]
                .into_iter()
                .all(|&v| range(v, 0., 1.)),
            Self::Mosaic(block) => block.iter().all(|&b| (1..=512).contains(&b)),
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
