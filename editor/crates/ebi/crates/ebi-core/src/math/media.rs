//! Intrinsic image sizing uses the language's existing CSS-pixel unit definition.
use super::{Fraction, Number, arithmetic};

pub fn element_size(
    source: [u32; 2],
    width: Option<Number>,
    height: Option<Number>,
) -> Result<[Fraction; 2], String> {
    let fixed = |n: Option<Number>| n.filter(|n| n.unit == crate::Unit::Length).map(|n| n.value);
    if source == [0, 0] {
        let (Some(w), Some(h)) = (width, height) else {
            return Err("Image with a layout-sized shader requires width and height".into());
        };
        return Ok([w, h].map(|d| fixed(Some(d)).unwrap_or_else(|| 0.into())));
    }
    match (fixed(width), fixed(height)) {
        (Some(len), None) if height.is_none() => aspect_size(source, 0, len),
        (None, Some(len)) if width.is_none() => aspect_size(source, 1, len),
        (fw, fh) => {
            let mut size = intrinsic_size(source)?;
            if let Some(w) = fw {
                size[0] = w;
            }
            if let Some(h) = fh {
                size[1] = h;
            }
            Ok(size)
        }
    }
}

pub fn intrinsic_size(source: [u32; 2]) -> Result<[Fraction; 2], String> {
    Ok(source.map(|px| Fraction::new(u64::from(px) * 3, 4u64)))
}

pub fn svg_dimensions(tree: &usvg::Tree) -> [u32; 2] {
    let s = tree.size();
    [s.width(), s.height()].map(|l| l.round().max(1.) as u32)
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

pub fn fit_size(fit: crate::media::Fit, source: [f32; 2], frame @ [w, h]: [f32; 2]) -> [f32; 2] {
    let aspect = source[0] / source[1];
    match fit {
        crate::media::Fit::Fill => frame,
        crate::media::Fit::Cover => [w.max(h * aspect), h.max(w / aspect)],
        crate::media::Fit::Contain => [w.min(h * aspect), h.min(w / aspect)],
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

fn playback_time(
    elapsed: Fraction,
    duration: Fraction,
    offset: Fraction,
    rate: Fraction,
    repeat: bool,
) -> Result<Fraction, String> {
    let time = arithmetic("+", offset, arithmetic("*", elapsed, rate)?)?;
    if repeat {
        arithmetic("%", time, duration)
    } else {
        Ok(time.min(duration))
    }
}

pub fn video_time(elapsed: Fraction, video: &crate::media::Video) -> Result<Fraction, String> {
    playback_time(
        elapsed,
        video.duration,
        video.offset,
        video.rate,
        video.repeat,
    )
}

pub fn asciinema_time(
    elapsed: Fraction,
    asciinema: &crate::media::Asciinema,
) -> Result<Fraction, String> {
    playback_time(
        elapsed,
        asciinema.duration,
        asciinema.offset,
        asciinema.rate,
        asciinema.repeat,
    )
}
