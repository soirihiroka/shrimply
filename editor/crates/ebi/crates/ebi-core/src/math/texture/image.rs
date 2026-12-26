//! Raster mathematics; image supplies standard filters and shared math-color supplies color operations.
use super::*;
use ::image::{
    ImageBuffer, Rgba, Rgba32FImage, RgbaImage,
    imageops::{self, FilterType},
};
use panko::{Color as FloatColor, LayerBlendMode};
define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ResizeFilter ("texture resize filter") {
        Nearest => "nearest", Triangle => "triangle", CatmullRom => "catmull-rom", Gaussian => "gaussian", Lanczos3 => "lanczos3",
    }
}
impl ResizeFilter {
    pub(super) fn into_filter(self) -> FilterType {
        match self {
            Self::Nearest => FilterType::Nearest,
            Self::Triangle => FilterType::Triangle,
            Self::CatmullRom => FilterType::CatmullRom,
            Self::Gaussian => FilterType::Gaussian,
            Self::Lanczos3 => FilterType::Lanczos3,
        }
    }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum FlipAxes ("texture flip axes") { X => "x", Y => "y", Xy => "xy" }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum MaskChannel ("texture mask channel") { Alpha => "alpha", Luma => "luma" }
}
type View<'a> = ImageBuffer<Rgba<u8>, &'a [u8]>;
fn view(t: &Texture) -> View<'_> {
    ImageBuffer::from_raw(t.width(), t.height(), t.pixels().as_ref())
        .expect("validated texture layout")
}
fn rgba(px: [u8; 4]) -> FloatColor<f32> {
    FloatColor::from_rgba_u32(u32::from_le_bytes(px))
}
fn bytes(c: FloatColor<f32>) -> [u8; 4] {
    c.to_rgba_u32().to_le_bytes()
}
fn load(source: &Texture, x: u32, y: u32) -> FloatColor<f32> {
    let index = (y * source.width() + x) as usize;
    if let Some(linear) = source.linear_pixels() {
        let channels = linear.as_chunks::<8>().0[index];
        FloatColor::from(std::array::from_fn::<_, 4, _>(|i| {
            half::f16::from_le_bytes([channels[i * 2], channels[i * 2 + 1]]).to_f32()
        }))
    } else {
        rgba(source.pixels().as_chunks::<4>().0[index]).to_linear()
    }
}

fn bilerp([[a, b], [c, d]]: [[[f32; 4]; 2]; 2], tx: f32, ty: f32) -> [f32; 4] {
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * tx;
        top + (c[i] + (d[i] - c[i]) * tx - top) * ty
    })
}
fn map_pixels(t: &Texture, f: impl Fn([u8; 4], u32, u32) -> [u8; 4]) -> RgbaImage {
    let input = view(t);
    ImageBuffer::from_fn(t.width(), t.height(), |x, y| {
        Rgba(f(input.get_pixel(x, y).0, x, y))
    })
}
fn linear(t: &Texture) -> Rgba32FImage {
    ImageBuffer::from_fn(t.width(), t.height(), |x, y| {
        Rgba(load(t, x, y).premultiply().to_array())
    })
}

fn finish(
    source: &Texture,
    [w, h]: [u32; 2],
    f: impl Fn(u32, u32) -> [f32; 4],
) -> Result<Texture, String> {
    let color = |x, y| FloatColor::from(f(x, y)).unpremultiply();
    if source.linear_pixels().is_some() {
        Texture::from_linear_pixels(
            w,
            h,
            (0..h).flat_map(|y| (0..w).map(move |x| color(x, y).to_array())),
        )
    } else {
        let img = ImageBuffer::from_fn(w, h, |x, y| {
            Rgba(bytes(color(x, y).linear_to_srgb::<true>()))
        });
        Texture::new(w, h, img.into_raw().into())
    }
}

pub(super) fn sample(
    texture: &Texture,
    [u, v]: [f64; 2],
    repeat_x: bool,
    repeat_y: bool,
) -> [f32; 4] {
    let axis = |uv: f64, size: u32, repeat: bool| {
        let uv = if repeat {
            uv.rem_euclid(1.)
        } else {
            uv.clamp(0., 1.)
        };
        let texel = uv * f64::from(size) - 0.5;
        let floor = texel.floor();
        let idx = [floor as i64, floor as i64 + 1].map(|i| {
            (if repeat {
                i.rem_euclid(i64::from(size))
            } else {
                i.clamp(0, i64::from(size) - 1)
            }) as u32
        });
        (idx, (texel - floor) as f32)
    };
    let ((xs, tx), (ys, ty)) = (
        axis(u, texture.width(), repeat_x),
        axis(v, texture.height(), repeat_y),
    );
    bilerp(
        ys.map(|y| xs.map(|x| load(texture, x, y).to_array())),
        tx,
        ty,
    )
}

pub(super) fn rotated_size(size: [u32; 2], angle: f64, expand: bool) -> Result<[u32; 2], String> {
    if !angle.is_finite() {
        return Err("texture rotation angle must be finite".into());
    }
    let angle = angle.rem_euclid(360.0);
    if !expand || angle == 0.0 || angle == 180.0 {
        return Ok(size);
    }
    if angle == 90.0 || angle == 270.0 {
        return Ok([size[1], size[0]]);
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let [w, h] = size.map(f64::from);
    let out = [
        (w * cos.abs() + h * sin.abs() - f64::EPSILON).ceil(),
        (w * sin.abs() + h * cos.abs() - f64::EPSILON).ceil(),
    ];
    if out.iter().any(|&v| v > u32::MAX as f64) {
        return Err("rotated texture dimensions exceed u32".into());
    }
    Ok(out.map(|v| v.max(1.0) as u32))
}
pub(super) fn resize(
    source: &Texture,
    size: [u32; 2],
    filter: FilterType,
) -> Result<Texture, String> {
    if filter == FilterType::Nearest {
        let map = |c, src, dst| {
            (((u64::from(c) * 2 + 1) * u64::from(src) / (u64::from(dst) * 2)) as u32).min(src - 1)
        };
        return source.remap(size, [0; 4], |x, y| {
            Some([
                map(x, source.width(), size[0]),
                map(y, source.height(), size[1]),
            ])
        });
    }
    let input = linear(source);
    let resized = if source.linear_pixels().is_none() {
        imageops::resize(&input, size[0], size[1], filter)
    } else {
        // imageops::resize clamps float RGB to [0, 1]. Keep extended values until display conversion.
        use pic_scale::{
            ImageStoreScaling, ResamplingFunction, RgbaF32ImageStore, RgbaF32ImageStoreMut,
            ScalingOptions,
        };
        let resampling_function = match filter {
            FilterType::Triangle => ResamplingFunction::Bilinear,
            FilterType::CatmullRom => ResamplingFunction::CatmullRom,
            FilterType::Gaussian => ResamplingFunction::Gaussian,
            FilterType::Lanczos3 => ResamplingFunction::Lanczos3,
            FilterType::Nearest => unreachable!(),
        };
        let mut output = Rgba32FImage::new(size[0], size[1]);
        let input = RgbaF32ImageStore::borrow(
            input.as_raw(),
            input.width() as usize,
            input.height() as usize,
        )
        .map_err(|e| e.to_string())?;
        let mut destination =
            RgbaF32ImageStoreMut::borrow(output.as_mut(), size[0] as usize, size[1] as usize)
                .map_err(|e| e.to_string())?;
        input
            .scale(
                &mut destination,
                ScalingOptions {
                    resampling_function,
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())?;
        output
    };
    finish(source, size, |x, y| resized.get_pixel(x, y).0)
}

pub(super) fn rotate(
    source: &Texture,
    size: [u32; 2],
    angle: f64,
    nearest: bool,
    fill: [u8; 4],
) -> Result<Texture, String> {
    let angle = angle.rem_euclid(360.0);
    let (sw, sh) = (source.width(), source.height());
    match (angle, size == [sh, sw]) {
        (90.0, true) => return source.remap(size, fill, |x, y| Some([y, sh - 1 - x])),
        (270.0, true) => return source.remap(size, fill, |x, y| Some([sw - 1 - y, x])),
        (180.0, _) => return source.remap(size, fill, |x, y| Some([sw - 1 - x, sh - 1 - y])),
        _ => {}
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let in_bounds = |px: i64, py: i64| {
        (px >= 0 && py >= 0 && px < i64::from(sw) && py < i64::from(sh))
            .then_some([px as u32, py as u32])
    };
    let point = |x: u32, y: u32| {
        let dx = f64::from(x) + 0.5 - f64::from(size[0]) / 2.0;
        let dy = f64::from(y) + 0.5 - f64::from(size[1]) / 2.0;
        [
            cos * dx + sin * dy + f64::from(sw) / 2.0 - 0.5,
            -sin * dx + cos * dy + f64::from(sh) / 2.0 - 0.5,
        ]
    };
    if nearest {
        return source.remap(size, fill, |x, y| {
            let [x, y] = point(x, y).map(|c| (c + 0.5).floor() as i64);
            in_bounds(x, y)
        });
    }
    let fill = rgba(fill).to_linear();
    finish(source, size, |x, y| {
        let at = point(x, y);
        let left = at.map(f64::floor);
        let corners = [0, 1].map(|oy| {
            [0, 1].map(|ox| {
                in_bounds(left[0] as i64 + ox, left[1] as i64 + oy)
                    .map_or(fill, |[x, y]| load(source, x, y))
                    .premultiply()
                    .to_array()
            })
        });
        bilerp(corners, (at[0] - left[0]) as f32, (at[1] - left[1]) as f32)
    })
}

pub(super) fn blur(
    source: &Texture,
    radius: f32,
    sharpen: Option<(f32, f32)>,
) -> Result<Texture, String> {
    let mut input = linear(source);
    let blurred = if source.linear_pixels().is_some() {
        // fast_blur clamps each pass to [0, 1]. Its kernel is linear, so we can
        // filter positive and negative light separately without biasing dark pixels.
        let scale = half::f16::MAX.to_f32();
        let component = |sign: f32| {
            let plane = Rgba32FImage::from_fn(input.width(), input.height(), |x, y| {
                Rgba(
                    input
                        .get_pixel(x, y)
                        .0
                        .map(|c| (sign * c).max(0.) * scale.recip()),
                )
            });
            imageops::fast_blur(&plane, radius)
        };
        let mut positive = component(1.);
        if input.as_raw().iter().any(|&c| c < 0.) {
            let negative = component(-1.);
            for (value, n) in positive.iter_mut().zip(negative.as_raw()) {
                *value -= n;
            }
        }
        for value in positive.iter_mut() {
            *value *= scale;
        }
        positive
    } else {
        imageops::fast_blur(&input, radius)
    };
    let output = if let Some((amount, threshold)) = sharpen {
        for (px, b) in input.pixels_mut().zip(blurred.pixels()) {
            for ch in 0..3 {
                let delta = px.0[ch] - b.0[ch];
                if delta.abs() > threshold {
                    px.0[ch] += delta * amount;
                }
            }
        }
        input
    } else {
        blurred
    };
    finish(source, [source.width(), source.height()], |x, y| {
        output.get_pixel(x, y).0
    })
}
pub(super) fn adjust(source: &Texture, op: Op, factor: f32) -> RgbaImage {
    let mean = if op == Op::Contrast {
        let (sum, w) = view(source).pixels().fold((0.0f64, 0.0f64), |(s, w), p| {
            let c = rgba(p.0).to_linear();
            (s + f64::from(c.rec709_luma() * c.a), w + f64::from(c.a))
        });
        if w > 0.0 { (sum / w) as f32 } else { 0.0 }
    } else {
        0.0
    };
    map_pixels(source, |px, _, _| {
        if op == Op::Invert {
            return [255 - px[0], 255 - px[1], 255 - px[2], px[3]];
        }
        let color = rgba(px);
        if op == Op::Hue {
            let mut hsv = math::color::rgba_to_hsv(color.to_array());
            hsv[0] = (hsv[0] + factor).rem_euclid(360.0);
            return bytes(FloatColor::from(math::color::hsv_to_rgba(hsv)));
        }
        let mut c = color.to_linear();
        let luma = c.rec709_luma();
        for ch in [&mut c.r, &mut c.g, &mut c.b] {
            *ch = match op {
                Op::Grayscale => luma,
                Op::Brightness => *ch * factor,
                Op::Contrast => mean + (*ch - mean) * factor,
                Op::Saturation => luma + (*ch - luma) * factor,
                _ => unreachable!("color adjustment"),
            };
        }
        bytes(c.linear_to_srgb::<true>())
    })
}
pub(super) fn blend(
    source: &Texture,
    other: &Texture,
    amount: f64,
    space: math::color::MixSpace,
) -> Result<RgbaImage, String> {
    let (left, right) = (view(source), view(other));
    let mut output = ImageBuffer::new(source.width(), source.height());
    let opts = math::color::MixOptions {
        space,
        ..Default::default()
    };
    for (x, y, px) in output.enumerate_pixels_mut() {
        let a = rgba(left.get_pixel(x, y).0).to_array();
        let b = rgba(right.get_pixel(x, y).0).to_array();
        *px = Rgba(bytes(FloatColor::from(math::color::mix_rgba(
            a, b, amount, opts,
        )?)));
    }
    Ok(output)
}
pub(super) fn composite(
    source: &Texture,
    over: &Texture,
    at: [i64; 2],
    mode: LayerBlendMode,
    opacity: f32,
) -> RgbaImage {
    let mut output: RgbaImage =
        ImageBuffer::from_raw(source.width(), source.height(), source.pixels().to_vec())
            .expect("validated texture layout");
    let over = view(over);
    let (x0, y0) = (at[0].max(0), at[1].max(0));
    let x1 = (at[0] + i64::from(over.width())).min(i64::from(source.width()));
    let y1 = (at[1] + i64::from(over.height())).min(i64::from(source.height()));
    for y in y0..y1 {
        for x in x0..x1 {
            let px = over.get_pixel((x - at[0]) as u32, (y - at[1]) as u32).0;
            if px[3] == 0 {
                continue;
            }
            let out = if px[3] == 255 && opacity == 1.0 && mode == LayerBlendMode::Normal {
                px
            } else {
                let inc = rgba(px).to_linear();
                let index = x as u32 | ((y as u32) << 16);
                let alpha = mode.coverage(inc.a * opacity, 0, index);
                if alpha == 0. {
                    continue;
                }
                let bg = rgba(output.get_pixel(x as u32, y as u32).0).to_linear();
                bytes(
                    inc.blend_over::<true>(bg, mode, alpha)
                        .linear_to_srgb::<true>(),
                )
            };
            output.put_pixel(x as u32, y as u32, Rgba(out));
        }
    }
    output
}
pub(super) fn alpha(
    source: &Texture,
    mask: Option<&Texture>,
    scalar: f32,
    channel: &str,
    replace: bool,
) -> RgbaImage {
    let mask = mask.map(view);
    map_pixels(source, |mut px, x, y| {
        let w = mask.as_ref().map_or(scalar, |m| {
            let c = rgba(m.get_pixel(x, y).0);
            if channel == "alpha" {
                c.a
            } else {
                c.to_linear().rec709_luma()
            }
        });
        px[3] = ((if replace { 255.0 } else { f32::from(px[3]) }) * w)
            .round()
            .clamp(0.0, 255.0) as u8;
        px
    })
}
pub(super) fn cutout(source: &Texture, threshold: f64) -> RgbaImage {
    map_pixels(source, |mut px, _, _| {
        px[3] = if f64::from(px[3]) / 255.0 >= threshold {
            255
        } else {
            0
        };
        px
    })
}
