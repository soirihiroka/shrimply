//! Data geometry for categorical and distribution plots.
use super::{LinearScale, calc, coordinates::polar, plot};
use crate::{
    Geometry, Values, Vec2,
    math::{
        self,
        path::{self, Segment},
    },
};
use std::sync::Arc;

/// Flat data gives one bar series. Matrix rows share a category count.
/// Non-stacked values are endpoints, stacked values are signed contributions.
pub fn intervals(
    rows: &[&Values],
    baseline: f64,
    stacked: bool,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let columns = rows.first().ok_or("expected at least one series")?.len();
    if rows.iter().any(|row| row.len() != columns) {
        return Err("all series must have the same number of values".into());
    }
    let mut totals = if stacked {
        vec![[baseline; 2]; columns]
    } else {
        Vec::new()
    };
    rows.iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(i, v)| {
                    let value = math::to_f64(v.number()?.value)?;
                    if !stacked {
                        return Ok([baseline, value]);
                    }
                    let total = &mut totals[i][usize::from(value < 0.)];
                    let start = *total;
                    *total = calc("+", start, value)?;
                    Ok([start, *total])
                })
                .collect()
        })
        .collect()
}

pub fn violin(
    samples: &[[f64; 2]],
    scale: LinearScale,
    width: f64,
    vertical: bool,
) -> Result<Vec<[f64; 2]>, String> {
    let peak = samples.iter().map(|p| p[1]).fold(0., f64::max);
    if peak == 0. {
        return Err("ViolinPlot density is zero across the scale domain".into());
    }
    let mut vertices = Vec::with_capacity(2 * samples.len());
    for &[v, density] in samples {
        let along = scale.map(v)?;
        let across = width * 0.5 * (density / peak);
        vertices.push(if vertical {
            [across, along]
        } else {
            [along, across]
        });
    }
    let mirror = usize::from(!vertical);
    for i in (0..samples.len()).rev() {
        let mut p = vertices[i];
        p[mirror] = -p[mirror];
        vertices.push(p);
    }
    Ok(vertices)
}

/// Closed circular sectors retain native arcs at any zoom. Return the center
/// of each bound so layout's per-shape centering preserves the common origin.
pub fn sectors(
    values: &[f64],
    outer: f64,
    inner: f64,
    mut emit: impl FnMut(usize, Geometry, [f64; 2]) -> Result<(), String>,
) -> Result<(), String> {
    plot::finite_samples(values)?;
    let total = values
        .iter()
        .try_fold(0., |total, &value| calc("+", total, value))?;
    if total <= 0. || values.iter().any(|v| *v < 0.) {
        return Err("PieChart needs nonnegative values with a positive sum".into());
    }
    if !(0. ..outer).contains(&inner) {
        return Err("inner_radius must be nonnegative and smaller than radius".into());
    }
    let center = Vec2::length(0., 0.);
    let point = |radius, angle: f64| {
        let [x, y] = polar(radius, angle.to_radians());
        Vec2::length(x, y)
    };
    let mut sum = 0.;
    let mut angle = -90.;
    for (i, &value) in values.iter().enumerate() {
        if value == 0. {
            continue;
        }
        sum += value;
        let end = 360. * (sum / total) - 90.;
        let sweep = math::from_visual_f64(end - angle)?;
        if sweep <= 0.into() {
            return Err("PieChart slice is too small to represent".into());
        }
        let start = point(outer, angle);
        let mut segments = vec![Segment::Arc { center, sweep }];
        if inner > 0. {
            segments.push(Segment::Line(point(inner, end)));
            segments.push(Segment::Arc {
                center,
                sweep: -sweep,
            });
        } else if value != total {
            segments.push(Segment::Line(center));
        }
        let bounds = path::bounds(&path::build(start, &segments, true)?);
        let position = std::array::from_fn(|i| bounds.min.values[i].midpoint(bounds.max.values[i]));
        emit(
            i,
            Geometry::Path {
                start,
                segments: Arc::new(segments),
                closed: true,
                bounds,
                width: None,
            },
            position,
        )?;
        angle = end;
    }
    Ok(())
}
