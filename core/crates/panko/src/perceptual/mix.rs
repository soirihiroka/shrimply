use super::{ACHROMATIC_EPSILON, Gamut, conversion, gamut::GAMUT_STEPS, map_oklab, validate_rgba};
use crate::{Color, Oklab};

named_enum!(
    MixSpace, 4, "color space",
    #[default] Oklab => "oklab",
    Oklch => "oklch",
    LinearRgb => "linear-rgb",
    Srgb => "srgb",
);

named_enum!(
    HueInterpolation, 4, "hue interpolation",
    #[default] Shorter => "shorter",
    Longer => "longer",
    Increasing => "increasing",
    Decreasing => "decreasing",
);

impl HueInterpolation {
    fn delta(self, start: f32, end: f32) -> f32 {
        let delta = end - start;
        match self {
            Self::Shorter if delta > 180.0 => delta - 360.0,
            Self::Shorter if delta < -180.0 => delta + 360.0,
            Self::Longer if delta > 0.0 && delta < 180.0 => delta - 360.0,
            Self::Longer if delta > -180.0 && delta <= 0.0 => delta + 360.0,
            Self::Increasing => delta.rem_euclid(360.0),
            Self::Decreasing => -(-delta).rem_euclid(360.0),
            _ => delta,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MixOptions {
    pub space: MixSpace,
    pub hue: HueInterpolation,
    pub gamut: Gamut,
}

fn coordinates(color: [f32; 4], space: MixSpace) -> [f32; 3] {
    match space {
        MixSpace::Srgb => [color[0], color[1], color[2]],
        MixSpace::LinearRgb => Color::<f32>::from(color).to_linear().to_rgb_array(),
        MixSpace::Oklab => {
            let lab = conversion::rgba_to_oklab(color);
            [lab.l, lab.a, lab.b]
        }
        MixSpace::Oklch => conversion::oklab_to_oklch(conversion::rgba_to_oklab(color)),
    }
}

fn interpolate(
    left: [f32; 3],
    right: [f32; 3],
    alpha: [f32; 2],
    amount: f64,
    options: MixOptions,
) -> Result<[f32; 4], String> {
    let output_alpha = f64::from(alpha[0]) * (1.0 - amount) + f64::from(alpha[1]) * amount;
    if output_alpha == 0.0 {
        return Ok([0.0; 4]);
    }
    let mut channels = std::array::from_fn::<_, 3, _>(|at| {
        ((f64::from(left[at]) * f64::from(alpha[0]) * (1.0 - amount)
            + f64::from(right[at]) * f64::from(alpha[1]) * amount)
            / output_alpha) as f32
    });
    if options.space == MixSpace::Oklch {
        let (mut start, mut end) = (left[2], right[2]);
        if left[1] <= ACHROMATIC_EPSILON || alpha[0] == 0.0 {
            start = end;
        }
        if right[1] <= ACHROMATIC_EPSILON || alpha[1] == 0.0 {
            end = start;
        }
        // Cylindrical hue is carried through powerless endpoints, never premultiplied.
        channels[2] = (f64::from(start) + f64::from(options.hue.delta(start, end)) * amount)
            .rem_euclid(360.0) as f32;
    }
    let out_alpha = output_alpha as f32;
    match options.space {
        MixSpace::Oklab => map_oklab(
            Oklab {
                l: channels[0],
                a: channels[1],
                b: channels[2],
            },
            out_alpha,
            options.gamut,
        ),
        MixSpace::Oklch => map_oklab(
            conversion::oklch_to_oklab(channels),
            out_alpha,
            options.gamut,
        ),
        MixSpace::Srgb => Ok([channels[0], channels[1], channels[2], out_alpha]),
        MixSpace::LinearRgb => {
            Ok(
                Color::<f32>::from([channels[0], channels[1], channels[2], out_alpha])
                    .linear_to_srgb::<true>()
                    .to_array(),
            )
        }
    }
}

pub fn mix_rgba(
    left: [f32; 4],
    right: [f32; 4],
    amount: f64,
    options: MixOptions,
) -> Result<[f32; 4], String> {
    validate_rgba(left)?;
    validate_rgba(right)?;
    if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
        return Err("color mix amount must be finite within 0..=1".into());
    }
    if amount == 0.0 {
        return Ok(left);
    }
    if amount == 1.0 {
        return Ok(right);
    }
    interpolate(
        coordinates(left, options.space),
        coordinates(right, options.space),
        [left[3], right[3]],
        amount,
        options,
    )
}

/// A prepared palette converts stops once, never once per generated texel.
pub struct Ramp {
    colors: Vec<[f32; 4]>,
    coordinates: Vec<[f32; 3]>,
    options: MixOptions,
}

impl Ramp {
    pub const MAX_SAMPLE_WORK: usize = GAMUT_STEPS + 2;

    /// Bound storage before allocating exactly `count` input stops and conversions.
    pub fn allocation_bytes(count: usize) -> Result<usize, String> {
        count
            .checked_mul(std::mem::size_of::<[f32; 4]>() + std::mem::size_of::<[f32; 3]>())
            .and_then(|bytes| bytes.checked_add(std::mem::size_of::<Self>()))
            .ok_or_else(|| "color ramp storage exceeds the host address range".into())
    }

    pub fn new(colors: Vec<[f32; 4]>, options: MixOptions) -> Result<Self, String> {
        if colors.is_empty() {
            return Err("color ramp needs at least one Color".into());
        }
        for color in &colors {
            validate_rgba(*color)?;
        }
        let coordinates = colors
            .iter()
            .map(|color| coordinates(*color, options.space))
            .collect();
        Ok(Self {
            colors,
            coordinates,
            options,
        })
    }

    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.colors.capacity() * std::mem::size_of::<[f32; 4]>()
            + self.coordinates.capacity() * std::mem::size_of::<[f32; 3]>()
    }

    pub fn sample(&self, position: f64) -> Result<[f32; 4], String> {
        if !position.is_finite() {
            return Err("color ramp position must be finite".into());
        }
        let at = position.clamp(0.0, 1.0) * (self.colors.len() - 1) as f64;
        let left = at.floor() as usize;
        let right = (left + 1).min(self.colors.len() - 1);
        let amount = at - left as f64;
        if amount == 0.0 {
            return Ok(self.colors[left]);
        }
        interpolate(
            self.coordinates[left],
            self.coordinates[right],
            [self.colors[left][3], self.colors[right][3]],
            amount,
            self.options,
        )
    }
}
