//! Intrinsic image sizing uses the language's existing CSS-pixel unit definition.
use super::{Fraction, Number, arithmetic};
pub fn element_size(
    source: [u32; 2],
    width: Option<Number>,
    height: Option<Number>,
) -> Result<[Fraction; 2], String> {
    if source == [0, 0] {
        let (Some(width), Some(height)) = (width, height) else {
            return Err("Image with a layout-sized shader requires width and height".into());
        };
        return Ok([width, height].map(|dimension| {
            if dimension.unit == crate::Unit::Length {
                dimension.value
            } else {
                Fraction::from(0)
            }
        }));
    }
    let fixed_width = width
        .filter(|number| number.unit == crate::Unit::Length)
        .map(|number| number.value);
    let fixed_height = height
        .filter(|number| number.unit == crate::Unit::Length)
        .map(|number| number.value);
    match (fixed_width, fixed_height) {
        (Some(length), None) if height.is_none() => aspect_size(source, 0, length),
        (None, Some(length)) if width.is_none() => aspect_size(source, 1, length),
        _ => {
            let mut size = intrinsic_size(source)?;
            if let Some(width) = fixed_width {
                size[0] = width;
            }
            if let Some(height) = fixed_height {
                size[1] = height;
            }
            Ok(size)
        }
    }
}
pub fn intrinsic_size(source: [u32; 2]) -> Result<[Fraction; 2], String> {
    Ok([
        Number::parse(&format!("{}px", source[0]))?.value,
        Number::parse(&format!("{}px", source[1]))?.value,
    ])
}
pub fn aspect_size(
    source: [u32; 2],
    axis: usize,
    length: Fraction,
) -> Result<[Fraction; 2], String> {
    if axis > 1 || source.contains(&0) {
        return Err(
            "image aspect sizing requires a valid axis and positive source dimensions".into(),
        );
    }
    let mut size = [length; 2];
    size[1 - axis] = arithmetic(
        "*",
        length,
        Fraction::new(u64::from(source[1 - axis]), u64::from(source[axis])),
    )?;
    Ok(size)
}

pub fn cover_size(source: [f32; 2], [width, height]: [f32; 2]) -> [f32; 2] {
    let aspect = source[0] / source[1];
    [width.max(height * aspect), height.max(width / aspect)]
}
