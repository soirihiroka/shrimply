//! Scalar fields use the same data-to-screen convention as line and scatter plots.
use super::coordinates::{Axis, Domain};
use crate::{
    Color, Fraction, Value,
    args::Args,
    math::texture::{MAX_TEXTURE_DIMENSION, Texture, texture_bytes},
};

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Palette ("color palette") {
        Viridis => "viridis", Plasma => "plasma", Magma => "magma",
        Inferno => "inferno", Turbo => "turbo", CoolWarm => "coolwarm", Gray => "gray"
    }
}

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Normalization ("color normalization") {
        Linear => "linear", Log => "log"
    }
}

impl Palette {
    /// Compact sRGB approximations, equally spaced from low to high.
    fn stops(self) -> &'static [u32] {
        match self {
            Self::Viridis => &[
                0x440154, 0x472d7b, 0x3b528b, 0x2c728e, 0x21918c, 0x28ae80, 0x5ec962, 0xaddc30,
                0xfde725,
            ],
            Self::Plasma => &[
                0x0d0887, 0x4c02a1, 0x7e03a8, 0xaa2395, 0xcc4778, 0xe66c5c, 0xf89540, 0xfdc527,
                0xf0f921,
            ],
            Self::Magma => &[
                0x000004, 0x1d1147, 0x51127c, 0x832681, 0xb73779, 0xe75263, 0xfc8961, 0xfec488,
                0xfcfdbf,
            ],
            Self::Inferno => &[
                0x000004, 0x210c4a, 0x57106e, 0x8a226a, 0xbc3754, 0xe45a31, 0xf98e09, 0xf9cb35,
                0xfcffa4,
            ],
            Self::Turbo => &[
                0x30123b, 0x466be3, 0x28bceb, 0x32f298, 0xa4fc3c, 0xeecf3a, 0xfb7e21, 0xd02f05,
                0x7a0403,
            ],
            Self::CoolWarm => &[
                0x3b4cc0, 0x6282ea, 0x8db0fe, 0xb9d0f9, 0xdddcdc, 0xf5c4ac, 0xf4987a, 0xdd5f4b,
                0xb40426,
            ],
            Self::Gray => &[0x000000, 0xffffff],
        }
    }
}

#[derive(Clone, Copy)]
pub struct ColorScale {
    pub axis: Axis,
    stops: &'static [u32],
}

impl ColorScale {
    pub fn parse(value: &Value) -> Result<Self, String> {
        let a = Args::new(value.fields()?);
        let domain = Domain::new(&a.vec2("domain")?.values)?;
        let base = match Normalization::parse(a.str("normalization")?)? {
            Normalization::Linear => None,
            Normalization::Log => Some(10.),
        };
        Ok(Self {
            axis: Axis::new(domain, [0., 1.], base)?,
            stops: Palette::parse(a.str("palette")?)?.stops(),
        })
    }

    pub fn normalize(&self, value: f64) -> Result<f64, String> {
        let [min, max] = self.axis.domain.ends;
        self.axis.coordinate(value.clamp(min, max))
    }

    pub fn rgba(&self, value: f64) -> Result<[u8; 4], String> {
        Ok(self.sample(self.normalize(value)?))
    }

    pub fn sample(&self, t: f64) -> [u8; 4] {
        let last = self.stops.len() - 1;
        let pos = t.clamp(0., 1.) * last as f64;
        let i = (pos as usize).min(last - 1);
        let from = self.stops[i].to_be_bytes();
        let to = self.stops[i + 1].to_be_bytes();
        let channel = |j: usize| {
            let a = f64::from(from[j]);
            (a + (f64::from(to[j]) - a) * (pos - i as f64)).round() as u8
        };
        [channel(1), channel(2), channel(3), 255]
    }

    pub fn color(&self, value: f64) -> Result<Color, String> {
        Ok(self
            .rgba(value)?
            .map(|channel| Fraction::new(u64::from(channel), 255u64))
            .into())
    }
}

/// Screen ranges are ordered in increasing data order, even for inverted axes.
pub struct Raster {
    pub ranges: [[f64; 2]; 2],
    pub size: [usize; 2],
}

impl Raster {
    pub fn new(ranges: [[f64; 2]; 2], bins: Bins) -> Result<Self, String> {
        // Sample every hexagon, including the clipped corners between cells.
        let min_samples = if bins.hex { 3 } else { 1 };
        let limit = MAX_TEXTURE_DIMENSION as usize / min_samples;
        let cells = bins.size;
        if cells.iter().any(|&n| !(1..=limit).contains(&n)) {
            return Err(format!("field dimensions must each be 1..={limit}"));
        }
        // Repeat each cell by an integer factor so edges stay aligned when
        // rendering a small matrix through the image sampler.
        let size = std::array::from_fn(|i| {
            let span = (ranges[i][1] - ranges[i][0]).abs();
            let count = cells[i];
            let repeat = (span / count as f64).ceil() as usize;
            count * repeat.clamp(min_samples, MAX_TEXTURE_DIMENSION as usize / count)
        });
        Ok(Self { ranges, size })
    }

    pub fn texture(&self, mut sample: impl FnMut([f64; 2]) -> [u8; 4]) -> Result<Texture, String> {
        let [width, height] = self.size.map(|s| s as u32);
        let mut pixels = Vec::with_capacity(texture_bytes(width, height)?);
        let at = |i: usize, axis: usize| {
            let t = (i as f64 + 0.5) / self.size[axis] as f64;
            let [a, b] = self.ranges[axis];
            if a > b { 1. - t } else { t }
        };
        for row in 0..self.size[1] {
            let y = at(row, 1);
            for col in 0..self.size[0] {
                pixels.extend(sample([at(col, 0), y]));
            }
        }
        Texture::new(width, height, pixels.into())
    }
}

/// A rectangular lattice or two interleaved lattices of hexagon centers.
/// The outer hexagons are clipped to the data domain. Count and render use
/// the same nearest-center rule, including ties at shared edges.
#[derive(Clone, Copy)]
pub struct Bins {
    pub size: [usize; 2],
    pub hex: bool,
}

impl Bins {
    pub fn count(&self) -> usize {
        let [w, h] = self.size;
        w * h + if self.hex { (w + 1) * (h + 1) } else { 0 }
    }

    pub fn index(&self, [u, v]: [f64; 2]) -> usize {
        let [w, h] = self.size;
        let (x, y) = (u * w as f64, v * h as f64);
        let (i, j) = ((x as usize).min(w - 1), (y as usize).min(h - 1));
        if self.hex {
            // Center spacing along y is sqrt(3) times the x spacing.
            let d2 = |a: f64, b: f64| (a - x).powi(2) + 3. * (b - y).powi(2);
            let (a, b) = (x.round(), y.round());
            if d2(a, b) <= d2(i as f64 + 0.5, j as f64 + 0.5) {
                return w * h + (b as usize).min(h) * (w + 1) + (a as usize).min(w);
            }
        }
        j * w + i
    }
}

/// The contour matrix gives vertex values, including both domain endpoints.
pub fn bilinear(data: &[f64], [w, h]: [usize; 2], [u, v]: [f64; 2]) -> f64 {
    let (x, y) = (u * (w - 1) as f64, v * (h - 1) as f64);
    let (i, j) = ((x as usize).min(w - 2), (y as usize).min(h - 2));
    let row = |k: usize| {
        let start = k * w + i;
        data[start] + (data[start + 1] - data[start]) * (x - i as f64)
    };
    let a = row(j);
    a + (row(j + 1) - a) * (y - j as f64)
}
