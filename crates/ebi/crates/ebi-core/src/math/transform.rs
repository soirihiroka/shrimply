//! The local-to-parent transform shared by drawing and geometric bounds.
use super::to_f64;
use crate::{Element, Fraction, Geometry};
use panko::{DAffine2, DVec2};

pub fn element(element: &Element) -> Result<DAffine2, String> {
    if element.rotation == 0.into()
        && element.scale == 1.into()
        && element.horizontal.scale == 1.into()
    {
        return Ok(DAffine2::from_translation(DVec2::from_array(
            element.position.values,
        )));
    }
    let mut transform = element_at(
        element,
        element.position.values,
        element.rotation,
        to_f64(element.scale)?,
    )?;
    if element.horizontal.scale != 1.into() {
        let stretch = to_f64(element.horizontal.scale)?;
        let origin = to_f64(element.horizontal.origin.value)?;
        transform *= DAffine2::from_scale_angle_translation(
            DVec2::new(stretch, 1.),
            0.,
            DVec2::new(origin - stretch * origin, 0.),
        );
    }
    Ok(transform)
}

pub(crate) fn element_at(
    element: &Element,
    position: [f64; 2],
    rotation: Fraction,
    scale: f64,
) -> Result<DAffine2, String> {
    let mut transform = DAffine2::from_scale_angle_translation(
        DVec2::splat(scale),
        to_f64(rotation)?.to_radians(),
        DVec2::from_array(position),
    );
    if rotation != 0.into() && matches!(element.geometry.as_ref(), Geometry::Box { .. }) {
        let [_, _, width, height] = crate::scrolling::viewport(element)?;
        let center = DVec2::new(width, height) * 0.5;
        // Keep the scaled layout center in place as rotation changes.
        transform.translation += center * scale - transform.transform_vector2(center);
    }
    Ok(transform)
}

pub(crate) fn bounds(
    transform: DAffine2,
    [left, top, right, bottom]: [f64; 4],
) -> Result<[f64; 4], String> {
    let mut min = DVec2::splat(f64::INFINITY);
    let mut max = DVec2::splat(f64::NEG_INFINITY);
    for x in [left, right] {
        for y in [top, bottom] {
            let point = transform.transform_point2(DVec2::new(x, y));
            if !point.is_finite() {
                return Err("bounds arithmetic overflow".into());
            }
            min = min.min(point);
            max = max.max(point);
        }
    }
    let span = transform.matrix2.x_axis.abs() * (right - left)
        + transform.matrix2.y_axis.abs() * (bottom - top);
    if (span.cmpgt(DVec2::ZERO) & min.cmpeq(max)).any() {
        return Err("geometry is too small relative to its coordinate magnitude for f64 bounds; reduce the coordinate magnitude or increase the size".into());
    }
    Ok([min.x, min.y, max.x, max.y])
}
