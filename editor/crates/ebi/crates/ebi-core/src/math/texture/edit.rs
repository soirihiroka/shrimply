use super::*;
use ::image::imageops::FilterType;
use panko::LayerBlendMode;

fn source_size(source: &Texture) -> [u32; 2] {
    [source.width(), source.height()]
}
fn size(args: &Arguments) -> Result<[u32; 2], String> {
    pair(required(args, "size")?)
}
fn offset(args: &Arguments, default: [i64; 2]) -> Result<[i64; 2], String> {
    let Some(value) = args.get("at") else {
        return Ok(default);
    };
    let values = value.list()?;
    if values.len() != 2 {
        return Err("texture at requires two signed integer offsets".into());
    }
    let mut result = [0; 2];
    for (out, value) in result.iter_mut().zip(values) {
        let value = math::to_f64(value.number()?.value)?;
        if value.fract() != 0.0 || value.abs() > f64::from(i32::MAX) {
            return Err("texture offsets require integers within the signed 32-bit range".into());
        }
        *out = value as i64;
    }
    Ok(result)
}
fn unit(args: &Arguments, name: &str, default: f64) -> Result<f64, String> {
    let value = number(args, name, default)?;
    if !(0.0..=1.0).contains(&value) {
        Err(format!("texture {name} must be within 0..=1"))
    } else {
        Ok(value)
    }
}
fn nonnegative(args: &Arguments, name: &str, default: f64) -> Result<f64, String> {
    let value = number(args, name, default)?;
    if value < 0.0 || value > f64::from(f32::MAX) {
        Err(format!(
            "texture {name} must be finite, nonnegative and representable as f32"
        ))
    } else {
        Ok(value)
    }
}
fn matching<'a>(
    source: &Texture,
    args: &'a Arguments,
    name: &str,
) -> Result<&'a Arc<Texture>, String> {
    let other = texture(args, name)?;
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
fn mode(args: &Arguments) -> Result<LayerBlendMode, String> {
    serde_json::from_value(serde_json::Value::String(
        text(args, "mode", "normal")?.into(),
    ))
    .map_err(|error| format!("texture composite mode: {error}"))
}
fn crop(args: &Arguments, source: &Texture) -> Result<([u32; 2], [u32; 2]), String> {
    let min = pair(required(args, "min")?)?;
    let size = size(args)?;
    texture_bytes(size[0], size[1])?;
    if (0..2).any(|axis| {
        u64::from(min[axis]) + u64::from(size[axis]) > u64::from(source_size(source)[axis])
    }) {
        return Err(format!(
            "texture crop min {min:?} and size {size:?} exceed source size {:?}",
            source_size(source)
        ));
    }
    Ok((min, size))
}
fn result_cost(size: [u32; 2], work: usize, scratch: usize) -> Result<Cost, String> {
    let bytes = texture_bytes(size[0], size[1])?;
    Ok(Cost {
        work,
        output_bytes: bytes,
        bytes: checked_product(bytes, 2)?
            .checked_add(scratch)
            .ok_or("texture scratch byte count overflow")?,
    })
}
fn radius(args: &Arguments, source: &Texture) -> Result<f64, String> {
    let radius = nonnegative(args, "radius", 2.0)?;
    if radius > usize::MAX as f64 || !radius.is_normal() && radius != 0.0 {
        return Err("texture blur radius is outside the supported numeric range".into());
    }
    if (radius.ceil() as usize)
        .checked_mul((source.width() as usize + source.height() as usize) * 8)
        .is_none()
    {
        return Err("texture blur radius exceeds its work budget".into());
    }
    Ok(radius)
}
fn valid_axes(args: &Arguments) -> Result<&'static str, String> {
    let axes = text(args, "axes", "x")?;
    image::FLIP_AXES
        .into_iter()
        .find(|&candidate| candidate == axes)
        .ok_or_else(|| "texture flip axes must be x, y or xy".into())
}
fn channel(args: &Arguments) -> Result<&'static str, String> {
    let name = text(args, "channel", "alpha")?;
    image::MASK_CHANNELS
        .into_iter()
        .find(|&candidate| candidate == name)
        .ok_or_else(|| "texture mask channel must be alpha or luma".into())
}
fn identity(source: &Texture) -> Cost {
    Cost {
        work: 0,
        bytes: 0,
        output_bytes: source.retained_bytes(),
    }
}

pub(super) struct PreparedEdit<'a> {
    source: &'a Arc<Texture>,
    kind: EditKind<'a>,
}

enum EditKind<'a> {
    Size([u32; 2]),
    Pixel([u32; 2]),
    Sample([f64; 2], bool),
    Identity(&'a Arc<Texture>),
    Crop([u32; 2], [u32; 2]),
    Resize([u32; 2], FilterType),
    Flip(&'static str),
    Rotate([u32; 2], f64, bool, [u8; 4]),
    Pad([u32; 2], [i64; 2], [u8; 4]),
    Tile([u32; 2]),
    Blur(f32, Option<(f32, f32)>),
    Adjust(Op, f32),
    Blend(&'a Arc<Texture>, f64, math::color::MixSpace),
    Composite(&'a Arc<Texture>, [i64; 2], LayerBlendMode, f32),
    Alpha(Option<&'a Arc<Texture>>, f32, &'static str, bool),
    Cutout(f64),
}

pub(super) fn prepare<'a>(
    operation: Op,
    args: &'a Arguments,
) -> Result<(Cost, PreparedEdit<'a>), String> {
    let source = texture(args, "texture")?;
    let original = source_size(source);
    let count = source.pixels().len() / 4;
    let mut out = original;
    let mut work = count;
    let mut scratch = 0;
    let wrap = |cost, kind: EditKind<'a>| -> Result<(Cost, PreparedEdit<'a>), String> {
        Ok((cost, PreparedEdit { source, kind }))
    };
    let noop = |target: &'a Arc<Texture>| wrap(identity(source), EditKind::Identity(target));
    let kind = match operation {
        Op::Size => {
            return wrap(
                Cost {
                    work: 1,
                    bytes: 0,
                    output_bytes: 0,
                },
                EditKind::Size(original),
            );
        }
        Op::Pixel => {
            let at = pair(required(args, "at")?)?;
            if at[0] >= original[0] || at[1] >= original[1] {
                return Err(format!(
                    "texture pixel {at:?} is outside source size {original:?}"
                ));
            }
            return wrap(
                Cost {
                    work: 1,
                    bytes: 0,
                    output_bytes: 0,
                },
                EditKind::Pixel(at),
            );
        }
        Op::Sample => {
            let uv = math::projection::read_vector(required(args, "uv")?, Unit::Number)?;
            let repeat_x = boolean(args, "repeat_x", false)?;
            return wrap(
                Cost {
                    work: 4,
                    bytes: 0,
                    output_bytes: 0,
                },
                EditKind::Sample(uv, repeat_x),
            );
        }
        Op::Crop => {
            let (min, size) = crop(args, source)?;
            out = size;
            if min == [0, 0] && out == original {
                return noop(source);
            }
            work = out[0] as usize * out[1] as usize;
            EditKind::Crop(min, out)
        }
        Op::Resize => {
            out = size(args)?;
            texture_bytes(out[0], out[1])?;
            let filter = image::filter(args, "lanczos3")?;
            if out == original {
                return noop(source);
            }
            let pixels = checked_product(out[0] as usize, out[1] as usize)?;
            work = pixels;
            if filter != FilterType::Nearest {
                let cross = checked_product(original[0] as usize, out[1] as usize)?;
                scratch = checked_product(
                    count
                        .checked_add(cross)
                        .and_then(|v| v.checked_add(pixels))
                        .ok_or("texture resampling scratch overflow")?,
                    16,
                )?
                .checked_add(checked_product(original[0].max(original[1]) as usize, 16)?)
                .ok_or("texture resampling weights overflow")?;
                let support = match filter {
                    FilterType::Triangle => 1,
                    FilterType::CatmullRom => 2,
                    _ => 3,
                };
                let vertical =
                    2 * support * (original[1] as usize).div_ceil(out[1] as usize).max(1) + 1;
                let horizontal =
                    2 * support * (original[0] as usize).div_ceil(out[0] as usize).max(1) + 1;
                work = checked_product(cross, vertical)?
                    .checked_add(checked_product(pixels, horizontal)?)
                    .ok_or("texture resampling work overflow")?;
            }
            EditKind::Resize(out, filter)
        }
        Op::Flip => EditKind::Flip(valid_axes(args)?),
        Op::Rotate => {
            let angle = number(args, "angle", 90.0)?;
            let expand = boolean(args, "expand", true)?;
            let filter = image::filter(args, "triangle")?;
            if !matches!(filter, FilterType::Nearest | FilterType::Triangle) {
                return Err("texture rotation supports nearest or triangle filtering".into());
            }
            let fill = color(args, "fill")?;
            out = image::rotated_size(original, angle, expand)?;
            if angle.rem_euclid(360.0) == 0.0 {
                return noop(source);
            }
            work = checked_product(
                checked_product(out[0] as usize, out[1] as usize)?,
                if filter == FilterType::Nearest { 1 } else { 16 },
            )?;
            EditKind::Rotate(out, angle, filter == FilterType::Nearest, fill)
        }
        Op::Pad => {
            out = size(args)?;
            let at = offset(
                args,
                [
                    (i64::from(out[0]) - i64::from(original[0])) / 2,
                    (i64::from(out[1]) - i64::from(original[1])) / 2,
                ],
            )?;
            let fill = color(args, "fill")?;
            if out == original && at == [0, 0] {
                return noop(source);
            }
            work = checked_product(out[0] as usize, out[1] as usize)?
                .checked_add(count)
                .ok_or("texture padding work overflow")?;
            EditKind::Pad(out, at, fill)
        }
        Op::Tile => {
            out = size(args)?;
            if out == original {
                return noop(source);
            }
            work = checked_product(out[0] as usize, out[1] as usize)?;
            EditKind::Tile(out)
        }
        Op::Blur | Op::Sharpen => {
            let radius = radius(args, source)?;
            let amount = if operation == Op::Sharpen {
                nonnegative(args, "amount", 1.0)?
            } else {
                1.0
            };
            let threshold = number(args, "threshold", 0.0)?;
            if !(0.0..=255.0).contains(&threshold) {
                return Err("texture sharpen threshold must be within 0..=255".into());
            }
            if radius == 0.0 || amount == 0.0 {
                return noop(source);
            }
            scratch = checked_product(count, 48)?;
            let edges = checked_product(
                radius.ceil() as usize,
                (original[0] as usize + original[1] as usize) * 8,
            )?;
            work = checked_product(count, if operation == Op::Sharpen { 32 } else { 24 })?
                .checked_add(edges)
                .ok_or("texture filtering work overflow")?;
            EditKind::Blur(
                radius as f32,
                (operation == Op::Sharpen).then_some((amount as f32, (threshold / 255.0) as f32)),
            )
        }
        Op::Brightness | Op::Contrast | Op::Saturation => {
            let factor = nonnegative(args, "factor", 1.0)?;
            if factor == 1.0 {
                return noop(source);
            }
            work = checked_product(count, if operation == Op::Contrast { 8 } else { 4 })?;
            EditKind::Adjust(operation, factor as f32)
        }
        Op::Hue => {
            let angle = number(args, "angle", 0.0)?.rem_euclid(360.0);
            if angle == 0.0 {
                return noop(source);
            }
            work = checked_product(count, 4)?;
            EditKind::Adjust(operation, angle as f32)
        }
        Op::Blend => {
            let other = matching(source, args, "other")?;
            let amount = unit(args, "amount", 0.5)?;
            let space: math::color::MixSpace = text(args, "space", "oklab")?.parse()?;
            if amount == 0.0 {
                return noop(source);
            }
            if amount == 1.0 {
                return noop(other);
            }
            work = checked_product(count, math::color::Ramp::MAX_SAMPLE_WORK + 2)?;
            EditKind::Blend(other, amount, space)
        }
        Op::Composite => {
            let over = texture(args, "over")?;
            let at = offset(args, [0, 0])?;
            let blend_mode = mode(args)?;
            let opacity = unit(args, "opacity", 1.0)?;
            if opacity == 0.0
                || at[0] >= i64::from(source.width())
                || at[1] >= i64::from(source.height())
                || at[0] + i64::from(over.width()) <= 0
                || at[1] + i64::from(over.height()) <= 0
            {
                return noop(source);
            }
            work = checked_product(count, 16)?;
            EditKind::Composite(over, at, blend_mode, opacity as f32)
        }
        Op::Mask => {
            let mask = matching(source, args, "mask")?;
            let ch = channel(args)?;
            work = checked_product(count, 4)?;
            EditKind::Alpha(Some(mask), 1.0, ch, false)
        }
        Op::WithAlpha => {
            let (mask, scalar) = match required(args, "alpha")? {
                Value::Texture(_) => (Some(matching(source, args, "alpha")?), 1.0),
                Value::Number(_) => (None, unit(args, "alpha", 1.0)? as f32),
                _ => return Err("texture alpha requires Number or Texture".into()),
            };
            let ch = channel(args)?;
            work = checked_product(count, 4)?;
            EditKind::Alpha(mask, scalar, ch, true)
        }
        Op::Cutout => {
            let threshold = unit(args, "threshold", 0.5)?;
            if !source.has_partial_alpha() && threshold > 0.0 {
                return noop(source);
            }
            EditKind::Cutout(threshold)
        }
        Op::Grayscale => {
            work = checked_product(count, 4)?;
            EditKind::Adjust(Op::Grayscale, 1.0)
        }
        Op::Invert => EditKind::Adjust(Op::Invert, 1.0),
        Op::Texture | Op::Draw | Op::Shader => unreachable!("texture specialized cost"),
    };
    wrap(result_cost(out, work, scratch)?, kind)
}

impl PreparedEdit<'_> {
    pub(super) fn run(self) -> Result<Value, String> {
        let source = self.source;
        let output = match self.kind {
            EditKind::Size(original) => {
                return Ok(Value::List(crate::List::typed(
                    Type::number(),
                    original.into_iter().map(Value::scalar).collect(),
                )));
            }
            EditKind::Pixel([x, y]) => {
                let start = (y as usize * source.width() as usize + x as usize) * 4;
                let pixel = source.pixels()[start..start + 4]
                    .try_into()
                    .expect("validated pixel");
                return math::color::from_rgba(
                    panko::Color::<f32>::from_rgba_u32(u32::from_le_bytes(pixel)).to_array(),
                )
                .map(Value::Color);
            }
            EditKind::Sample(uv, repeat_x) => {
                let rgba = image::sample(source, uv, repeat_x);
                return math::projection::output_vector(rgba.map(f64::from), Unit::Number);
            }
            EditKind::Identity(target) => return Ok(Value::Texture(target.clone())),
            EditKind::Crop(min, size) => image::crop(source, min, size),
            EditKind::Resize(size, filter) => image::resize(source, size, filter),
            EditKind::Flip(axes) => image::flip(source, axes),
            EditKind::Rotate(size, angle, nearest, fill) => {
                image::rotate(source, size, angle, nearest, fill)
            }
            EditKind::Pad(size, at, fill) => image::pad(source, size, at, fill),
            EditKind::Tile(size) => image::tile(source, size),
            EditKind::Blur(radius, sharpen) => image::blur(source, radius, sharpen),
            EditKind::Adjust(op, factor) => image::adjust(source, op, factor),
            EditKind::Blend(other, amount, space) => image::blend(source, other, amount, space)?,
            EditKind::Composite(over, at, mode, opacity) => {
                image::composite(source, over, at, mode, opacity)
            }
            EditKind::Alpha(mask, scalar, ch, replace) => {
                image::alpha(source, mask.map(Arc::as_ref), scalar, ch, replace)
            }
            EditKind::Cutout(threshold) => image::cutout(source, threshold),
        };
        publish([output.width(), output.height()], output.into_raw())
    }
}
