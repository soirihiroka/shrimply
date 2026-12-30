use super::*;
use ::image::imageops::FilterType;
use panko::LayerBlendMode;

fn source_size(source: &Texture) -> [u32; 2] {
    [source.width(), source.height()]
}

fn px_count(size: [u32; 2]) -> Result<usize, String> {
    checked_product(size[0] as usize, size[1] as usize)
}

fn offset(a: &Args<'_>, default: [i64; 2]) -> Result<[i64; 2], String> {
    if a.get("at").is_none() {
        return Ok(default);
    }
    let vals = a.pair_f64("at", None)?;
    if vals
        .iter()
        .any(|&n| n.fract() != 0.0 || n.abs() > f64::from(i32::MAX))
    {
        return Err("texture offsets require integers within the signed 32-bit range".into());
    }
    Ok(vals.map(|n| n as i64))
}

fn nonnegative(a: &Args<'_>, name: &str, default: f64) -> Result<f64, String> {
    let v = a.f64_or(name, default)?;
    if v < 0.0 || v > f64::from(f32::MAX) {
        return Err(format!(
            "texture {name} must be finite, nonnegative and representable as f32"
        ));
    }
    Ok(v)
}

fn matching<'a>(source: &Texture, a: &Args<'a>, name: &str) -> Result<&'a Arc<Texture>, String> {
    let other = a.texture(name)?;
    if source_size(source) != source_size(other) {
        return Err(format!(
            "texture {name} requires equal sizes; source is {}×{}, {name} is {}×{}",
            source.width(),
            source.height(),
            other.width(),
            other.height()
        ));
    }
    Ok(other)
}

fn emit(
    out: [u32; 2],
    work: usize,
    scratch: usize,
    charge: &mut impl FnMut(Cost) -> Result<(), String>,
    build: impl FnOnce() -> Result<::image::RgbaImage, String>,
) -> Result<Value, String> {
    emit_texture(out, false, work, scratch, charge, || {
        let img = build()?;
        Texture::new(out[0], out[1], img.into_raw().into())
    })
}

fn emit_texture(
    out: [u32; 2],
    hdr: bool,
    work: usize,
    scratch: usize,
    charge: &mut impl FnMut(Cost) -> Result<(), String>,
    build: impl FnOnce() -> Result<Texture, String>,
) -> Result<Value, String> {
    let display = texture_bytes(out[0], out[1])?;
    let output_bytes = if hdr {
        checked_product(display, 3)?
    } else {
        display
    };
    // The larger of the two Vec-to-Arc copies is the linear plane.
    let total = checked_product(display, if hdr { 5 } else { 2 })?
        .checked_add(scratch)
        .ok_or("texture scratch byte count overflow")?;
    charge(Cost {
        work,
        output_bytes,
        bytes: total,
    })?;
    Ok(Value::Texture(Arc::new(build()?)))
}

fn noop(
    target: &Arc<Texture>,
    charge: &mut impl FnMut(Cost) -> Result<(), String>,
) -> Result<Value, String> {
    charge(Cost {
        work: 0,
        bytes: 0,
        output_bytes: target.retained_bytes(),
    })?;
    Ok(Value::Texture(target.clone()))
}

fn bill_work(
    work: usize,
    charge: &mut impl FnMut(Cost) -> Result<(), String>,
) -> Result<(), String> {
    charge(Cost {
        work,
        bytes: 0,
        output_bytes: 0,
    })
}

pub(super) fn evaluate(
    op: Op,
    args: &Arguments,
    mut charge: impl FnMut(Cost) -> Result<(), String>,
) -> Result<Value, String> {
    let a = Args::named(args, "texture");
    let source = a.texture("texture")?;
    let orig = source_size(source);
    let hdr = source.linear_pixels().is_some();
    let count = source.pixels().len() / 4;
    let c = &mut charge;
    match op {
        Op::PbrAtlas => {
            let normal_srgb = a.bool_or("normal_srgb", false)?;
            let maps = [
                source,
                matching(source, &a, "normal")?,
                matching(source, &a, "arm")?,
                matching(source, &a, "height")?,
            ];
            let size = orig.map(|n| n * 2);
            if !orig.iter().all(|n| n.is_power_of_two()) {
                return Err(
                    "PBR maps need power-of-two dimensions for independent mip levels".into(),
                );
            }
            emit_texture(size, false, count * maps.len(), 0, c, || {
                if maps
                    .iter()
                    .any(|t| t.linear_pixels().is_some() || !t.is_opaque())
                {
                    return Err("PBR maps must be opaque 8-bit textures".into());
                }
                // GPU filtering decodes sRGB before interpolation. Keep the albedo
                // unchanged and encode linear data channels once, before upload.
                let encode: [u8; 256] = std::array::from_fn(|i| {
                    let srgb = panko::Color::from([i as f32 / 255.; 4])
                        .linear_to_srgb::<true>()
                        .to_array();
                    panko::Color::<u8>::from_srgba(srgb).to_array()[0]
                });
                let row = orig[0] as usize * 4;
                let mut pixels = Vec::with_capacity(count * 16);
                for (pair, tiles) in maps.as_chunks::<2>().0.iter().enumerate() {
                    for y in 0..orig[1] as usize {
                        for (i, t) in tiles.iter().enumerate() {
                            let line = &t.pixels()[y * row..(y + 1) * row];
                            if pair == 0 && (i == 0 || normal_srgb) {
                                pixels.extend_from_slice(line);
                            } else {
                                pixels.extend(line.iter().map(|&v| encode[v as usize]));
                            }
                        }
                    }
                }
                Texture::new(size[0], size[1], pixels.into())
            })
        }
        Op::Size => {
            bill_work(1, c)?;
            Ok(Value::List(crate::List::typed(
                Type::number(),
                orig.into_iter().map(Value::scalar).collect(),
            )))
        }
        Op::Pixel => {
            let at = pair(a.req("at")?)?;
            if at[0] >= orig[0] || at[1] >= orig[1] {
                return Err(format!(
                    "texture pixel {at:?} is outside source size {orig:?}"
                ));
            }
            bill_work(1, c)?;
            let i = at[1] as usize * orig[0] as usize + at[0] as usize;
            let px = source.pixels().as_chunks::<4>().0[i];
            math::color::from_rgba(panko::Color::<u8>::from(px).to_srgba()).map(Value::Color)
        }
        Op::Sample => {
            let uv = math::projection::read_vector(a.req("uv")?, Unit::Number)?;
            let repeat_x = a.bool_or("repeat_x", false)?;
            let repeat_y = a.bool_or("repeat_y", false)?;
            bill_work(4, c)?;
            math::projection::output_vector(
                image::sample(source, uv, repeat_x, repeat_y).map(f64::from),
                Unit::Number,
            )
        }
        Op::Crop => {
            let (min, out) = (pair(a.req("min")?)?, pair(a.req("size")?)?);
            texture_bytes(out[0], out[1])?;
            if (0..2).any(|ax| u64::from(min[ax]) + u64::from(out[ax]) > u64::from(orig[ax])) {
                return Err(format!(
                    "texture crop min {min:?} and size {out:?} exceed source size {orig:?}"
                ));
            }
            if min == [0, 0] && out == orig {
                return noop(source, c);
            }
            emit_texture(out, hdr, px_count(out)?, 0, c, || {
                source.remap(out, [0; 4], |x, y| Some([x + min[0], y + min[1]]))
            })
        }
        Op::Resize => {
            let out = pair(a.req("size")?)?;
            texture_bytes(out[0], out[1])?;
            let filter = image::ResizeFilter::parse(a.str_or("filter", "lanczos3")?)?.into_filter();
            if out == orig {
                return noop(source, c);
            }
            let pixels = px_count(out)?;
            let (mut work, mut scratch) = (pixels, 0);
            if filter != FilterType::Nearest {
                let cross = checked_product(orig[0] as usize, out[1] as usize)?;
                let sum = count
                    .checked_add(cross)
                    .and_then(|v| v.checked_add(pixels))
                    .ok_or("texture resampling scratch overflow")?;
                let sup = match filter {
                    FilterType::Triangle => 1,
                    FilterType::CatmullRom => 2,
                    _ => 3,
                };
                let taps = |src, dst| 2 * sup * (src as usize).div_ceil(dst as usize).max(1) + 1;
                let weights = if hdr {
                    // pic-scale retains coefficients and bounds for every row and column.
                    (0..2)
                        .map(|i| {
                            out[i] as usize
                                * (taps(orig[i], out[i]) * size_of::<f32>()
                                    + size_of::<[usize; 2]>())
                        })
                        .sum()
                } else {
                    checked_product(orig[0].max(orig[1]) as usize, 16)?
                };
                scratch = checked_product(sum, size_of::<[f32; 4]>())?
                    .checked_add(weights)
                    .ok_or("texture resampling weights overflow")?;
                work = checked_product(cross, taps(orig[1], out[1]))?
                    .checked_add(checked_product(pixels, taps(orig[0], out[0]))?)
                    .ok_or("texture resampling work overflow")?;
            }
            emit_texture(out, hdr, work, scratch, c, || {
                image::resize(source, out, filter)
            })
        }
        Op::Flip => {
            let axes = image::FlipAxes::parse(a.str_or("axes", "x")?)?;
            emit_texture(orig, hdr, count, 0, c, || {
                source.remap(orig, [0; 4], |x, y| {
                    Some([
                        if axes == image::FlipAxes::Y {
                            x
                        } else {
                            orig[0] - 1 - x
                        },
                        if axes == image::FlipAxes::X {
                            y
                        } else {
                            orig[1] - 1 - y
                        },
                    ])
                })
            })
        }
        Op::Rotate => {
            let (angle, expand, filter) = (
                a.f64_or("angle", 90.0)?,
                a.bool_or("expand", true)?,
                image::ResizeFilter::parse(a.str_or("filter", "triangle")?)?.into_filter(),
            );
            if !matches!(filter, FilterType::Nearest | FilterType::Triangle) {
                return Err("texture rotation supports nearest or triangle filtering".into());
            }
            let (fill, out) = (
                color(args, "fill")?,
                image::rotated_size(orig, angle, expand)?,
            );
            if angle.rem_euclid(360.0) == 0.0 {
                return noop(source, c);
            }
            let nearest = filter == FilterType::Nearest;
            let work = checked_product(px_count(out)?, if nearest { 1 } else { 16 })?;
            emit_texture(out, hdr, work, 0, c, || {
                image::rotate(source, out, angle, nearest, fill)
            })
        }
        Op::Pad => {
            let out = pair(a.req("size")?)?;
            let center = [0, 1].map(|i| (i64::from(out[i]) - i64::from(orig[i])) / 2);
            let (at, fill) = (offset(&a, center)?, color(args, "fill")?);
            if out == orig && at == [0, 0] {
                return noop(source, c);
            }
            let work = px_count(out)?
                .checked_add(count)
                .ok_or("texture padding work overflow")?;
            emit_texture(out, hdr, work, 0, c, || {
                source.remap(out, fill, |x, y| {
                    let x = i64::from(x) - at[0];
                    let y = i64::from(y) - at[1];
                    (x >= 0 && y >= 0 && x < i64::from(orig[0]) && y < i64::from(orig[1]))
                        .then_some([x as u32, y as u32])
                })
            })
        }
        Op::Tile => {
            let out = pair(a.req("size")?)?;
            if out == orig {
                return noop(source, c);
            }
            emit_texture(out, hdr, px_count(out)?, 0, c, || {
                source.remap(out, [0; 4], |x, y| Some([x % orig[0], y % orig[1]]))
            })
        }
        Op::Blur | Op::Sharpen => {
            let radius = nonnegative(&a, "radius", 2.0)?;
            if radius > usize::MAX as f64 || !radius.is_normal() && radius != 0.0 {
                return Err("texture blur radius is outside the supported numeric range".into());
            }
            let edges = (radius.ceil() as usize)
                .checked_mul((orig[0] as usize + orig[1] as usize) * 8)
                .ok_or("texture blur radius exceeds its work budget")?;
            let amount = if op == Op::Sharpen {
                nonnegative(&a, "amount", 1.0)?
            } else {
                1.0
            };
            let threshold = a.f64_or("threshold", 0.0)?;
            if !(0.0..=255.0).contains(&threshold) {
                return Err("texture sharpen threshold must be within 0..=255".into());
            }
            if radius == 0.0 || amount == 0.0 {
                return noop(source, c);
            }
            let work = checked_product(count, if op == Op::Sharpen { 32 } else { 24 })?
                .checked_add(edges)
                .ok_or("texture filtering work overflow")?;
            let sharpen =
                (op == Op::Sharpen).then_some((amount as f32, (threshold / 255.0) as f32));
            // Signed HDR can require a second pass while retaining the positive result.
            let (work, planes) = if hdr {
                (checked_product(work, 2)?, 5)
            } else {
                (work, 3)
            };
            let scratch = checked_product(count, planes * size_of::<[f32; 4]>())?;
            emit_texture(orig, hdr, work, scratch, c, || {
                image::blur(source, radius as f32, sharpen)
            })
        }
        Op::Brightness | Op::Contrast | Op::Saturation | Op::Hue | Op::Grayscale | Op::Invert => {
            let (factor, mult) = match op {
                Op::Hue => (a.f64_or("angle", 0.0)?.rem_euclid(360.0), 4),
                Op::Grayscale => (1.0, 4),
                Op::Invert => (1.0, 1),
                _ => (
                    nonnegative(&a, "factor", 1.0)?,
                    if op == Op::Contrast { 8 } else { 4 },
                ),
            };
            if (op == Op::Hue && factor == 0.0)
                || (matches!(op, Op::Brightness | Op::Contrast | Op::Saturation) && factor == 1.0)
            {
                return noop(source, c);
            }
            emit(orig, checked_product(count, mult)?, 0, c, || {
                Ok(image::adjust(source, op, factor as f32))
            })
        }
        Op::Blend => {
            let (other, amount) = (
                matching(source, &a, "other")?,
                a.f64_in("amount", 0.0, 1.0, 0.5)?,
            );
            let space: math::color::MixSpace = a.str_or("space", "oklab")?.parse()?;
            if amount == 0.0 {
                return noop(source, c);
            }
            if amount == 1.0 {
                return noop(other, c);
            }
            let work = checked_product(count, math::color::Ramp::MAX_SAMPLE_WORK + 2)?;
            emit(orig, work, 0, c, || {
                image::blend(source, other, amount, space)
            })
        }
        Op::Composite => {
            let (over, at) = (a.texture("over")?, offset(&a, [0, 0])?);
            let mode: LayerBlendMode = serde_json::from_value(a.str_or("mode", "normal")?.into())
                .map_err(|e| format!("texture composite mode: {e}"))?;
            let opacity = a.f64_in("opacity", 0.0, 1.0, 1.0)?;
            let o = source_size(over);
            if opacity == 0.0
                || (0..2).any(|i| at[i] >= i64::from(orig[i]) || at[i] + i64::from(o[i]) <= 0)
            {
                return noop(source, c);
            }
            emit(orig, checked_product(count, 16)?, 0, c, || {
                Ok(image::composite(source, over, at, mode, opacity as f32))
            })
        }
        Op::Mask | Op::WithAlpha => {
            let (mask, scalar, replace) = if op == Op::Mask {
                (Some(matching(source, &a, "mask")?), 1.0, false)
            } else {
                match a.req("alpha")? {
                    Value::Texture(_) => (Some(matching(source, &a, "alpha")?), 1.0, true),
                    Value::Number(_) => (None, a.f64_in("alpha", 0.0, 1.0, 1.0)? as f32, true),
                    _ => return Err("texture alpha requires Number or Texture".into()),
                }
            };
            let ch = image::MaskChannel::parse(a.str_or("channel", "alpha")?)?.name();
            emit(orig, checked_product(count, 4)?, 0, c, || {
                Ok(image::alpha(
                    source,
                    mask.map(Arc::as_ref),
                    scalar,
                    ch,
                    replace,
                ))
            })
        }
        Op::Cutout => {
            let threshold = a.f64_in("threshold", 0.0, 1.0, 0.5)?;
            if !source.has_partial_alpha() && threshold > 0.0 {
                return noop(source, c);
            }
            emit(orig, count, 0, c, || Ok(image::cutout(source, threshold)))
        }
        Op::Texture | Op::Draw | Op::Shader | Op::QrCode => {
            unreachable!("texture specialized cost")
        }
    }
}
