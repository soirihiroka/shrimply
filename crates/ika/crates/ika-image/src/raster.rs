use moxcms::{ColorProfile, DataColorSpace, Layout, ToneReprCurve, TransformOptions};
use panko::Color;
use std::sync::{Arc, OnceLock};

/// Native-precision RGBA samples with straight alpha and no row padding.
pub enum PixelData {
    Rgba8(Arc<[u8]>),
    Rgba16(Arc<[u16]>),
    Rgba32F(Arc<[f32]>),
}

pub enum RgbProfile {
    Srgb,
    LinearSrgb,
    Profile(Box<ColorProfile>),
}

impl RgbProfile {
    pub fn from_icc(bytes: &[u8]) -> Option<Self> {
        let profile = ColorProfile::new_from_slice(bytes).ok()?;
        matches!(profile.color_space, DataColorSpace::Rgb | DataColorSpace::Gray)
            .then(|| Self::Profile(Box::new(profile)))
    }

    pub fn from_cicp(primaries: u16, transfer: u16) -> Option<Self> {
        let profile = ColorProfile::new_from_cicp(moxcms::CicpProfile {
            color_primaries: u8::try_from(primaries).ok()?.try_into().ok()?,
            transfer_characteristics: u8::try_from(transfer).ok()?.try_into().ok()?,
            matrix_coefficients: moxcms::MatrixCoefficients::Identity,
            full_range: true,
        });
        profile.cicp?;
        Some(Self::Profile(Box::new(profile)))
    }

    pub fn from_png(chromaticities: Option<png::SourceChromaticities>, gamma: Option<f32>) -> Self {
        let mut profile = ColorProfile::new_srgb();
        if let Some(chromaticities) = chromaticities {
            let chroma = |(x, y): (png::ScaledFloat, png::ScaledFloat)| {
                moxcms::Chromaticity::new(x.into_value(), y.into_value())
            };
            let white = chroma(chromaticities.white);
            let red = chroma(chromaticities.red);
            let green = chroma(chromaticities.green);
            let blue = chroma(chromaticities.blue);
            if [white, red, green, blue].iter().all(|c| c.y > 0.) {
                profile.update_rgb_colorimetry(white.to_xyyb(), moxcms::ColorPrimaries { red, green, blue });
            }
        }
        if let Some(gamma) = gamma.filter(|gamma| gamma.is_finite() && *gamma > 0.) {
            set_gamma(&mut profile, gamma.recip());
        } else {
            profile.cicp = None;
        }
        Self::Profile(Box::new(profile))
    }
}

fn set_gamma(profile: &mut ColorProfile, exponent: f32) {
    let curve = ToneReprCurve::Parametric(vec![exponent]);
    profile.red_trc = Some(curve.clone());
    profile.green_trc = Some(curve.clone());
    profile.blue_trc = Some(curve);
    profile.cicp = None;
}

struct Storage {
    size: [u32; 2],
    pixels: PixelData,
    profile: RgbProfile,
    srgb: OnceLock<Arc<[u8]>>,
}

/// Immutable decoded pixels retain source precision and the input RGB profile.
#[derive(Clone)]
pub struct Raster(Arc<Storage>);

impl Raster {
    pub fn new(size: [u32; 2], pixels: PixelData, profile: RgbProfile) -> Result<Self, String> {
        let samples = match &pixels {
            PixelData::Rgba8(pixels) => pixels.len(),
            PixelData::Rgba16(pixels) => pixels.len(),
            PixelData::Rgba32F(pixels) => pixels.len(),
        };
        let expected = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if samples == 0 || expected != Some(samples) {
            return Err("invalid RGBA raster dimensions or length".into());
        }
        Ok(Self(Arc::new(Storage { size, pixels, profile, srgb: OnceLock::new() })))
    }

    pub fn from_rgba8(size: [u32; 2], pixels: impl Into<Arc<[u8]>>) -> Result<Self, String> {
        Self::new(size, PixelData::Rgba8(pixels.into()), RgbProfile::Srgb)
    }

    pub fn size(&self) -> [u32; 2] { self.0.size }

    /// Stable while the image or one of its clones is retained.
    pub fn identity(&self) -> usize { Arc::as_ptr(&self.0) as usize }

    pub fn byte_size(&self) -> usize {
        // Include space for the lazily converted rendering pixels.
        match &self.0.pixels {
            PixelData::Rgba8(pixels) if matches!(self.0.profile, RgbProfile::Srgb) => pixels.len(),
            PixelData::Rgba8(pixels) => pixels.len().saturating_mul(2),
            PixelData::Rgba16(pixels) => pixels.len().saturating_mul(3),
            PixelData::Rgba32F(pixels) => pixels.len().saturating_mul(5),
        }
    }

    pub fn alpha_at(&self, [x, y]: [u32; 2]) -> f32 {
        let [width, height] = self.size();
        if x >= width || y >= height { return 0.; }
        let channel = (y as usize * width as usize + x as usize) * 4 + 3;
        match &self.0.pixels {
            PixelData::Rgba8(pixels) => f32::from(pixels[channel]) / 255.,
            PixelData::Rgba16(pixels) => f32::from(pixels[channel]) / 65535.,
            PixelData::Rgba32F(pixels) => pixels[channel],
        }
    }

    /// Tightly packed straight-alpha sRGB pixels for presentation and export.
    pub fn rgba8(&self) -> Result<Arc<[u8]>, String> {
        if let (PixelData::Rgba8(pixels), RgbProfile::Srgb) = (&self.0.pixels, &self.0.profile) {
            return Ok(pixels.clone());
        }
        if let Some(pixels) = self.0.srgb.get() { return Ok(pixels.clone()); }
        let samples = self.convert(false)?;
        let pixels: Arc<[u8]> = samples.as_chunks::<4>().0.iter()
            .flat_map(|&sample| Color::<u8>::from_srgba(sample).to_array())
            .collect::<Vec<_>>().into();
        Ok(self.0.srgb.get_or_init(|| pixels).clone())
    }

    /// Straight-alpha, linear sRGB samples with HDR excursions preserved.
    pub fn linear_rgba(&self) -> Result<Vec<f32>, String> { self.convert(true) }

    fn convert(&self, linear: bool) -> Result<Vec<f32>, String> {
        let mut samples: Vec<f32> = match &self.0.pixels {
            PixelData::Rgba8(pixels) => pixels.iter().map(|&c| f32::from(c) / 255.).collect(),
            PixelData::Rgba16(pixels) => pixels.iter().map(|&c| f32::from(c) / 65535.).collect(),
            PixelData::Rgba32F(pixels) => pixels.to_vec(),
        };
        match &self.0.profile {
            RgbProfile::Srgb if linear => {
                for rgba in samples.as_chunks_mut::<4>().0 { *rgba = Color::from(*rgba).to_linear().to_array(); }
            }
            RgbProfile::LinearSrgb if !linear => {
                for rgba in samples.as_chunks_mut::<4>().0 {
                    for sample in &mut rgba[..3] {
                        *sample = if *sample <= 0.0031308 { 12.92 * *sample } else { 1.055 * sample.powf(1. / 2.4) - 0.055 };
                    }
                }
            }
            RgbProfile::Profile(source) => {
                let destination = if linear {
                    let mut profile = ColorProfile::new_srgb();
                    set_gamma(&mut profile, 1.);
                    profile
                } else { ColorProfile::new_srgb() };
                let gray = source.color_space == DataColorSpace::Gray;
                let layout = if gray { Layout::GrayAlpha } else { Layout::Rgba };
                let gray_samples;
                let input = if gray {
                    gray_samples = samples.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[3]]).collect::<Vec<_>>();
                    gray_samples.as_slice()
                } else { &samples };
                let options = TransformOptions { allow_extended_range_rgb_xyz: true, ..Default::default() };
                let transform = source.create_transform_f32(layout, &destination, Layout::Rgba, options)
                    .map_err(|error| format!("Prepare raster color transform: {error:?}"))?;
                let mut converted = vec![0.; samples.len()];
                transform.transform(input, &mut converted)
                    .map_err(|error| format!("Apply raster color transform: {error:?}"))?;
                for (out, original) in converted.as_chunks_mut::<4>().0.iter_mut().zip(samples.as_chunks::<4>().0) {
                    out[3] = original[3];
                }
                samples = converted;
            }
            _ => {}
        }
        Ok(samples)
    }
}
