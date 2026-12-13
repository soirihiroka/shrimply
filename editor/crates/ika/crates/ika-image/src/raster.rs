use moxcms::{ColorProfile, DataColorSpace, Layout, ToneReprCurve, TransformOptions};
use panko::Color;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU64, Ordering},
};

static NEXT_RASTER: AtomicU64 = AtomicU64::new(1);

fn srgb_u8_to_linear() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.;
            Color::from([c, 0., 0., 1.]).to_linear().r
        })
    })
}

#[inline]
fn rgba8_to_linear(lut: &[f32; 256], [r, g, b, a]: [u8; 4]) -> [f32; 4] {
    [
        lut[usize::from(r)],
        lut[usize::from(g)],
        lut[usize::from(b)],
        f32::from(a) / 255.,
    ]
}

/// Native-precision RGBA samples with straight alpha and no row padding.
pub enum PixelData {
    Rgba8(Arc<[u8]>),
    Rgba16(Arc<[u16]>),
    Rgba32F(Arc<[f32]>),
}

impl PixelData {
    fn len(&self) -> usize {
        match self {
            Self::Rgba8(p) => p.len(),
            Self::Rgba16(p) => p.len(),
            Self::Rgba32F(p) => p.len(),
        }
    }

    fn sample_rgba(&self, offset: usize) -> [f32; 4] {
        match self {
            Self::Rgba8(p) => p[offset..]
                .first_chunk()
                .unwrap()
                .map(|v| f32::from(v) / 255.),
            Self::Rgba16(p) => p[offset..]
                .first_chunk()
                .unwrap()
                .map(|v| f32::from(v) / 65535.),
            Self::Rgba32F(p) => *p[offset..].first_chunk().unwrap(),
        }
    }

    fn to_f32_vec(&self) -> Vec<f32> {
        match self {
            Self::Rgba8(p) => p.iter().map(|&c| f32::from(c) / 255.).collect(),
            Self::Rgba16(p) => p.iter().map(|&c| f32::from(c) / 65535.).collect(),
            Self::Rgba32F(p) => p.to_vec(),
        }
    }
}

pub enum RgbProfile {
    Srgb,
    LinearSrgb,
    Profile(Box<ColorProfile>),
}

impl RgbProfile {
    pub fn from_icc(bytes: &[u8]) -> Option<Self> {
        let profile = ColorProfile::new_from_slice(bytes).ok()?;
        matches!(
            profile.color_space,
            DataColorSpace::Rgb | DataColorSpace::Gray
        )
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
                profile.update_rgb_colorimetry(
                    white.to_xyyb(),
                    moxcms::ColorPrimaries { red, green, blue },
                );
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
    identity: u64,
    size: [u32; 2],
    pixels: PixelData,
    profile: RgbProfile,
    srgb: OnceLock<Result<Arc<[u8]>, String>>,
    opaque: OnceLock<bool>,
}

/// Immutable decoded pixels retain source precision and the input RGB profile.
#[derive(Clone)]
pub struct Raster(Arc<Storage>);

impl Raster {
    pub fn new(size: [u32; 2], pixels: PixelData, profile: RgbProfile) -> Result<Self, String> {
        if crate::rgba_len(size) != Some(pixels.len()) {
            return Err("invalid RGBA raster dimensions or length".into());
        }
        Ok(Self(Arc::new(Storage {
            identity: NEXT_RASTER.fetch_add(1, Ordering::Relaxed),
            size,
            pixels,
            profile,
            srgb: OnceLock::new(),
            opaque: OnceLock::new(),
        })))
    }

    pub fn from_rgba8(size: [u32; 2], pixels: impl Into<Arc<[u8]>>) -> Result<Self, String> {
        Self::new(size, PixelData::Rgba8(pixels.into()), RgbProfile::Srgb)
    }

    pub fn size(&self) -> [u32; 2] {
        self.0.size
    }

    pub fn has_float_samples(&self) -> bool {
        matches!(self.0.pixels, PixelData::Rgba32F(_))
    }

    /// Stable for cached uploads, including after the raster is dropped.
    pub fn identity(&self) -> u64 {
        self.0.identity
    }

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
        if x >= width || y >= height {
            return 0.;
        }
        let channel = (y as usize * width as usize + x as usize) * 4 + 3;
        match &self.0.pixels {
            PixelData::Rgba8(pixels) => f32::from(pixels[channel]) / 255.,
            PixelData::Rgba16(pixels) => f32::from(pixels[channel]) / 65535.,
            PixelData::Rgba32F(pixels) => pixels[channel],
        }
    }

    pub fn is_opaque(&self) -> bool {
        *self.0.opaque.get_or_init(|| match &self.0.pixels {
            PixelData::Rgba8(pixels) => pixels.as_chunks::<4>().0.iter().all(|p| p[3] == u8::MAX),
            PixelData::Rgba16(pixels) => pixels.as_chunks::<4>().0.iter().all(|p| p[3] == u16::MAX),
            PixelData::Rgba32F(pixels) => pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 1.),
        })
    }

    /// Tightly packed straight-alpha sRGB pixels for presentation and export.
    pub fn rgba8(&self) -> Result<Arc<[u8]>, String> {
        if let (PixelData::Rgba8(pixels), RgbProfile::Srgb) = (&self.0.pixels, &self.0.profile) {
            return Ok(pixels.clone());
        }
        self.0
            .srgb
            .get_or_init(|| {
                let samples = self.convert(false)?;
                let mut out = Vec::with_capacity(samples.len());
                for &sample in samples.as_chunks::<4>().0 {
                    out.extend_from_slice(&Color::<u8>::from_srgba(sample).to_array());
                }
                Ok(out.into())
            })
            .clone()
    }

    /// Straight-alpha, linear sRGB samples with HDR excursions preserved.
    pub fn linear_rgba(&self) -> Result<Vec<f32>, String> {
        self.convert(true)
    }

    /// Bilinear sampling in premultiplied linear light, retaining HDR values.
    pub fn resize_linear(&self, size: [u32; 2]) -> Result<Self, String> {
        let source = self.size();
        if size == source {
            return Ok(self.clone());
        }
        let count = crate::rgba_len(size).ok_or("invalid resized RGBA dimensions")?;
        let linear = matches!(self.0.profile, RgbProfile::Profile(_))
            .then(|| self.linear_rgba())
            .transpose()?;
        let is_srgb = matches!(self.0.profile, RgbProfile::Srgb);
        let lut = is_srgb.then(srgb_u8_to_linear);
        let at = |x: usize, y: usize| {
            let offset = (y * source[0] as usize + x) * 4;
            let rgba = if let Some(linear) = &linear {
                *linear[offset..].first_chunk().expect("checked RGBA offset")
            } else if let (Some(lut), PixelData::Rgba8(p)) = (lut, &self.0.pixels) {
                rgba8_to_linear(lut, *p[offset..].first_chunk().unwrap())
            } else {
                let sample = self.0.pixels.sample_rgba(offset);
                if is_srgb {
                    Color::from(sample).to_linear().to_array()
                } else {
                    sample
                }
            };
            Color::from(rgba).premultiply()
        };
        let step = |coordinate: u32, axis: usize| {
            let last = source[axis] - 1;
            let sample = ((coordinate as f32 + 0.5) * source[axis] as f32 / size[axis] as f32
                - 0.5)
                .clamp(0., last as f32);
            let start = sample as usize;
            (start, (start + 1).min(last as usize), sample.fract())
        };
        let x_steps: Vec<_> = (0..size[0]).map(|x| step(x, 0)).collect();
        let mut pixels = Vec::with_capacity(count);
        for y in 0..size[1] {
            let (top, bottom, v) = step(y, 1);
            for &(left, right, u) in &x_steps {
                let a = at(left, top).lerp(at(right, top), u);
                let b = at(left, bottom).lerp(at(right, bottom), u);
                pixels.extend_from_slice(&a.lerp(b, v).unpremultiply().to_array());
            }
        }
        Self::new(
            size,
            PixelData::Rgba32F(pixels.into()),
            RgbProfile::LinearSrgb,
        )
    }

    fn convert(&self, linear: bool) -> Result<Vec<f32>, String> {
        if linear
            && matches!(self.0.profile, RgbProfile::Srgb)
            && let PixelData::Rgba8(p) = &self.0.pixels
        {
            let lut = srgb_u8_to_linear();
            let mut out = Vec::with_capacity(p.len());
            for &pixel in p.as_chunks::<4>().0 {
                out.extend_from_slice(&rgba8_to_linear(lut, pixel));
            }
            return Ok(out);
        }
        let mut samples = self.0.pixels.to_f32_vec();
        match &self.0.profile {
            RgbProfile::Srgb if linear => {
                for rgba in samples.as_chunks_mut::<4>().0 {
                    *rgba = Color::from(*rgba).to_linear().to_array();
                }
            }
            RgbProfile::LinearSrgb if !linear => {
                for rgba in samples.as_chunks_mut::<4>().0 {
                    *rgba = Color::from(*rgba).linear_to_srgb::<false>().to_array();
                }
            }
            RgbProfile::Profile(source) => {
                let mut destination = ColorProfile::new_srgb();
                if linear {
                    set_gamma(&mut destination, 1.);
                }
                let gray = source.color_space == DataColorSpace::Gray;
                let layout = if gray {
                    Layout::GrayAlpha
                } else {
                    Layout::Rgba
                };
                let mut gray_samples = Vec::new();
                let input = if gray {
                    gray_samples.reserve_exact(samples.len() / 2);
                    for p in samples.as_chunks::<4>().0 {
                        gray_samples.extend_from_slice(&[p[0], p[3]]);
                    }
                    gray_samples.as_slice()
                } else {
                    &samples
                };
                let options = TransformOptions {
                    allow_extended_range_rgb_xyz: true,
                    ..Default::default()
                };
                let transform = source
                    .create_transform_f32(layout, &destination, Layout::Rgba, options)
                    .map_err(|error| format!("Prepare raster color transform: {error:?}"))?;
                let mut converted = vec![0.; samples.len()];
                transform
                    .transform(input, &mut converted)
                    .map_err(|error| format!("Apply raster color transform: {error:?}"))?;
                for (out, original) in converted
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(samples.as_chunks::<4>().0)
                {
                    out[3] = original[3];
                }
                samples = converted;
            }
            _ => {}
        }
        Ok(samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_raster_check_preserves_transparency() {
        let opaque = Raster::from_rgba8([1, 1], [7, 8, 9, 255]).unwrap();
        let translucent = Raster::from_rgba8([1, 1], [7, 8, 9, 254]).unwrap();
        let hdr = Raster::new(
            [1, 1],
            PixelData::Rgba32F([2., 1., 0., 1.].into()),
            RgbProfile::LinearSrgb,
        )
        .unwrap();
        assert!(opaque.is_opaque() && hdr.is_opaque());
        assert!(!translucent.is_opaque());
    }

    #[test]
    fn linear_and_encoded_outputs_preserve_alpha_and_hdr() {
        let source = [2.0, 0.25, 0.0, 0.375];
        let raster = Raster::new(
            [1, 1],
            PixelData::Rgba32F(Arc::from(source)),
            RgbProfile::LinearSrgb,
        )
        .unwrap();
        assert_eq!(raster.linear_rgba().unwrap(), source);
        assert_eq!(raster.alpha_at([0, 0]), source[3]);
        assert_eq!(raster.rgba8().unwrap().as_ref(), [255, 137, 0, 96]);
    }

    #[test]
    fn resize_interpolates_premultiplied_linear_light() {
        let raster = Raster::new(
            [2, 1],
            PixelData::Rgba32F(Arc::from([2., 0.25, 0., 1., 0., 0., 4., 0.])),
            RgbProfile::LinearSrgb,
        )
        .unwrap();
        let preview = raster.resize_linear([1, 1]).unwrap();
        assert_eq!(preview.linear_rgba().unwrap(), [2., 0.25, 0., 0.5]);
    }

    #[test]
    fn icc_rgb_primaries_change_color_without_changing_alpha() {
        let profile = ColorProfile::new_display_p3().encode().unwrap();
        let raster = Raster::new(
            [1, 1],
            PixelData::Rgba8(Arc::from([255, 0, 0, 37])),
            RgbProfile::from_icc(&profile).unwrap(),
        )
        .unwrap();
        let converted = raster.linear_rgba().unwrap();
        assert!((converted[0] - 1.225).abs() < 0.002, "{converted:?}");
        assert!((converted[1] + 0.042).abs() < 0.002, "{converted:?}");
        assert!((converted[2] + 0.020).abs() < 0.002, "{converted:?}");
        assert_eq!(converted[3], 37. / 255.);
        assert_eq!(raster.rgba8().unwrap().as_ref(), [255, 0, 0, 37]);
    }

    #[test]
    fn gray_icc_keeps_high_precision_and_uses_its_transfer_curve() {
        let profile = ColorProfile::new_gray_with_gamma(2.2).encode().unwrap();
        let raster = Raster::new(
            [1, 1],
            PixelData::Rgba16(Arc::from([32768, 32768, 32768, 12345])),
            RgbProfile::from_icc(&profile).unwrap(),
        )
        .unwrap();
        let converted = raster.linear_rgba().unwrap();
        let expected = (32768.0_f32 / 65535.).powf(2.2);
        for channel in &converted[..3] {
            assert!((*channel - expected).abs() < 0.002, "{converted:?}");
        }
        assert_eq!(converted[3], 12345. / 65535.);
    }
}
