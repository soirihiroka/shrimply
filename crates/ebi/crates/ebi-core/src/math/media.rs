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

pub fn svg_dimensions(tree: &usvg::Tree) -> [u32; 2] {
    let size = tree.size();
    [size.width(), size.height()].map(|length| length.round().max(1.) as u32)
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

pub fn fit_size(fit: crate::media::Fit, source: [f32; 2], frame: [f32; 2]) -> [f32; 2] {
    let [width, height] = frame;
    let aspect = source[0] / source[1];
    match fit {
        crate::media::Fit::Fill => frame,
        crate::media::Fit::Cover => [width.max(height * aspect), height.max(width / aspect)],
        crate::media::Fit::Contain => [width.min(height * aspect), height.min(width / aspect)],
    }
}

pub fn orient_video(
    rotation: i32,
    size: panko::Vec2,
) -> Result<(panko::Affine2, panko::Vec2), String> {
    use panko::{Affine2, Vec2};

    Ok(match rotation.rem_euclid(360) {
        0 => (Affine2::IDENTITY, size),
        90 => (
            Affine2::from_cols_array(&[0., 1., -1., 0., 0., 0.]),
            Vec2::new(size.y, size.x),
        ),
        180 => (Affine2::from_scale(-Vec2::ONE), size),
        270 => (
            Affine2::from_cols_array(&[0., -1., 1., 0., 0., 0.]),
            Vec2::new(size.y, size.x),
        ),
        _ => return Err("video display rotation must be a right angle".into()),
    })
}

pub fn video_time(
    elapsed: crate::Fraction,
    video: &crate::media::Video,
) -> Result<crate::Fraction, String> {
    let time = super::arithmetic(
        "+",
        video.offset,
        super::arithmetic("*", elapsed, video.rate)?,
    )?;
    if video.repeat {
        super::arithmetic("%", time, video.duration)
    } else {
        Ok(time.min(video.duration))
    }
}
