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

fn choice(
    a: &Args<'_>,
    name: &str,
    def: &str,
    allowed: &[&'static str],
    msg: &str,
) -> Result<&'static str, String> {
    let val = a.str_or(name, def)?;
    allowed
        .iter()
        .copied()
        .find(|&c| c == val)
        .ok_or_else(|| msg.into())
}

fn emit(
    out: [u32; 2],
    work: usize,
    scratch: usize,
    charge: &mut impl FnMut(Cost) -> Result<(), String>,
    build: impl FnOnce() -> Result<::image::RgbaImage, String>,
) -> Result<Value, String> {
    let bytes = texture_bytes(out[0], out[1])?;
    let total = checked_product(bytes, 2)?
        .checked_add(scratch)
        .ok_or("texture scratch byte count overflow")?;
    charge(Cost {
        work,
        output_bytes: bytes,
        bytes: total,
    })?;
    let img = build()?;
    publish([img.width(), img.height()], img.into_raw())
}

fn noop(
    source: &Texture,
    target: &Arc<Texture>,
    charge: &mut impl FnMut(Cost) -> Result<(), String>,
) -> Result<Value, String> {
    charge(Cost {
        work: 0,
        bytes: 0,
        output_bytes: source.retained_bytes(),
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
    let count = source.pixels().len() / 4;
    let c = &mut charge;
    match op {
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
            let i = (at[1] as usize * orig[0] as usize + at[0] as usize) * 4;
            let px: [u8; 4] = source.pixels()[i..i + 4]
                .try_into()
                .expect("validated pixel");
            math::color::from_rgba(
                panko::Color::<f32>::from_rgba_u32(u32::from_le_bytes(px)).to_array(),
            )
            .map(Value::Color)
        }
        Op::Sample => {
            let uv = math::projection::read_vector(a.req("uv")?, Unit::Number)?;
            let repeat_x = a.bool_or("repeat_x", false)?;
            bill_work(4, c)?;
            math::projection::output_vector(
                image::sample(source, uv, repeat_x).map(f64::from),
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
                return noop(source, source, c);
            }
            emit(out, out[0] as usize * out[1] as usize, 0, c, || {
                Ok(image::crop(source, min, out))
            })
        }
        Op::Resize => {
            let out = pair(a.req("size")?)?;
            texture_bytes(out[0], out[1])?;
            let filter = image::filter(&a, "lanczos3")?;
            if out == orig {
                return noop(source, source, c);
            }
            let pixels = px_count(out)?;
            let (mut work, mut scratch) = (pixels, 0);
            if filter != FilterType::Nearest {
                let cross = checked_product(orig[0] as usize, out[1] as usize)?;
                let sum = count
                    .checked_add(cross)
                    .and_then(|v| v.checked_add(pixels))
                    .ok_or("texture resampling scratch overflow")?;
                let weights = checked_product(orig[0].max(orig[1]) as usize, 16)?;
                scratch = checked_product(sum, 16)?
                    .checked_add(weights)
                    .ok_or("texture resampling weights overflow")?;
                let sup = match filter {
                    FilterType::Triangle => 1,
                    FilterType::CatmullRom => 2,
                    _ => 3,
                };
                let taps = |src, dst| 2 * sup * (src as usize).div_ceil(dst as usize).max(1) + 1;
                work = checked_product(cross, taps(orig[1], out[1]))?
                    .checked_add(checked_product(pixels, taps(orig[0], out[0]))?)
                    .ok_or("texture resampling work overflow")?;
            }
            emit(out, work, scratch, c, || {
                Ok(image::resize(source, out, filter))
            })
        }
        Op::Flip => {
            let axes = choice(
                &a,
                "axes",
                "x",
                &image::FLIP_AXES,
                "texture flip axes must be x, y or xy",
            )?;
            emit(orig, count, 0, c, || Ok(image::flip(source, axes)))
        }
        Op::Rotate => {
            let (angle, expand, filter) = (
                a.f64_or("angle", 90.0)?,
                a.bool_or("expand", true)?,
                image::filter(&a, "triangle")?,
            );
            if !matches!(filter, FilterType::Nearest | FilterType::Triangle) {
                return Err("texture rotation supports nearest or triangle filtering".into());
            }
            let (fill, out) = (
                color(args, "fill")?,
                image::rotated_size(orig, angle, expand)?,
            );
            if angle.rem_euclid(360.0) == 0.0 {
                return noop(source, source, c);
            }
            let nearest = filter == FilterType::Nearest;
            let work = checked_product(px_count(out)?, if nearest { 1 } else { 16 })?;
            emit(out, work, 0, c, || {
                Ok(image::rotate(source, out, angle, nearest, fill))
            })
        }
        Op::Pad => {
            let out = pair(a.req("size")?)?;
            let center = [0, 1].map(|i| (i64::from(out[i]) - i64::from(orig[i])) / 2);
            let (at, fill) = (offset(&a, center)?, color(args, "fill")?);
            if out == orig && at == [0, 0] {
                return noop(source, source, c);
            }
            let work = px_count(out)?
                .checked_add(count)
                .ok_or("texture padding work overflow")?;
            emit(out, work, 0, c, || Ok(image::pad(source, out, at, fill)))
        }
        Op::Tile => {
            let out = pair(a.req("size")?)?;
            if out == orig {
                return noop(source, source, c);
            }
            emit(out, px_count(out)?, 0, c, || Ok(image::tile(source, out)))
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
                return noop(source, source, c);
            }
            let work = checked_product(count, if op == Op::Sharpen { 32 } else { 24 })?
                .checked_add(edges)
                .ok_or("texture filtering work overflow")?;
            let sharpen =
                (op == Op::Sharpen).then_some((amount as f32, (threshold / 255.0) as f32));
            emit(orig, work, checked_product(count, 48)?, c, || {
                Ok(image::blur(source, radius as f32, sharpen))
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
                return noop(source, source, c);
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
                return noop(source, source, c);
            }
            if amount == 1.0 {
                return noop(source, other, c);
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
                return noop(source, source, c);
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
            let ch = choice(
                &a,
                "channel",
                "alpha",
                &image::MASK_CHANNELS,
                "texture mask channel must be alpha or luma",
            )?;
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
                return noop(source, source, c);
            }
            emit(orig, count, 0, c, || Ok(image::cutout(source, threshold)))
        }
        Op::Texture | Op::Draw | Op::Shader => unreachable!("texture specialized cost"),
    }
}
