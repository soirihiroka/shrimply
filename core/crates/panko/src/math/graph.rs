//! Numeric helpers for graph axes and sampled curves.

/// Round a desired tick spacing up to one of the supplied decimal multiples.
pub fn tick_step(raw: f64, multiples: &[f64]) -> Option<f64> {
    let decade = 10f64.powf(raw.log10().floor());
    if !decade.is_finite() || decade == 0.0 {
        return None;
    }
    let ratio = raw / decade;
    multiples
        .iter()
        .find(|&&multiple| multiple >= ratio)
        .map(|multiple| multiple * decade)
        .filter(|step| step.is_finite())
}

pub fn polar(radius: f64, theta: f64) -> [f64; 2] {
    [radius * theta.cos(), radius * theta.sin()]
}

pub fn to_polar([x, y]: [f64; 2]) -> [f64; 2] {
    [x.hypot(y), y.atan2(x).rem_euclid(std::f64::consts::TAU)]
}

/// Clip a segment to an axis-aligned viewport. This keeps excursions outside
/// the plotting window separate from the visible portions of a sampled path.
pub fn clip(a: [f64; 2], b: [f64; 2], bounds: [[f64; 2]; 2]) -> Option<[[f64; 2]; 2]> {
    let mut begin: f64 = 0.;
    let mut end: f64 = 1.;
    for (axis, [low, high]) in bounds.into_iter().enumerate() {
        let delta = b[axis] - a[axis];
        if delta == 0. {
            if !(low..=high).contains(&a[axis]) {
                return None;
            }
            continue;
        }
        let first = (low - a[axis]) / delta;
        let last = (high - a[axis]) / delta;
        begin = begin.max(first.min(last));
        end = end.min(first.max(last));
        if begin >= end {
            return None;
        }
    }
    let interpolate = |t| match t {
        0. => a,
        1. => b,
        _ => std::array::from_fn(|i| (1. - t) * a[i] + t * b[i]),
    };
    Some([interpolate(begin), interpolate(end)])
}

pub fn contour(xs: &[f64], ys: &[f64], heights: &[f64], level: f64) -> Vec<[[f64; 2]; 2]> {
    let mut lines = vec![];
    for (y, y_pair) in ys.windows(2).enumerate() {
        for (x, x_pair) in xs.windows(2).enumerate() {
            let corner = y * xs.len() + x;
            let indices = [corner, corner + 1, corner + 1 + xs.len(), corner + xs.len()];
            let values = indices.map(|i| heights[i] - level);
            let [x0, x1] = *x_pair else { unreachable!() };
            let [y0, y1] = *y_pair else { unreachable!() };
            let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let mut crossings = [[0.; 2]; 4];
            let mut count = 0;
            for i in 0..4 {
                let j = (i + 1) % 4;
                if (values[i] >= 0.) != (values[j] >= 0.) {
                    let t = values[i] / (values[i] - values[j]);
                    crossings[count] = std::array::from_fn(|axis| {
                        corners[i][axis] + (corners[j][axis] - corners[i][axis]) * t
                    });
                    count += 1;
                }
            }
            match count {
                2 => lines.push([crossings[0], crossings[1]]),
                4 if values[0] * values[2] >= values[1] * values[3] => {
                    lines.extend([[crossings[0], crossings[1]], [crossings[2], crossings[3]]]);
                }
                4 => lines.extend([[crossings[0], crossings[3]], [crossings[1], crossings[2]]]),
                _ => {}
            }
        }
    }
    lines.retain(|[a, b]| a != b);
    lines
}

/// Combine clipped segments without joining disjoint or explicitly split paths.
pub fn paths(segments: impl IntoIterator<Item = Option<[[f64; 2]; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let mut paths = Vec::new();
    let mut path = Vec::new();
    for segment in segments {
        if segment.is_none_or(|[start, _]| path.last().is_some_and(|&end| end != start))
            && !path.is_empty()
        {
            paths.push(std::mem::take(&mut path));
        }
        if let Some([start, end]) = segment {
            if path.is_empty() {
                path.push(start);
            }
            path.push(end);
        }
    }
    if !path.is_empty() {
        paths.push(path);
    }
    paths
}

/// Integrate trajectories by the midpoint method, stopping at the boundary of the field.
pub fn streamlines(
    seeds: impl IntoIterator<Item = [f64; 2]>,
    bounds: [[f64; 2]; 2],
    step: f64,
    steps: usize,
    mut field: impl FnMut([f64; 2]) -> Result<[f64; 2], String>,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let inside = |point: [f64; 2]| {
        point
            .iter()
            .zip(bounds)
            .all(|(&value, [low, high])| (low..=high).contains(&value))
    };
    let advance = |point: [f64; 2], velocity: [f64; 2], step| {
        std::array::from_fn(|axis| point[axis] + step * velocity[axis])
    };
    let mut paths = Vec::new();
    for seed in seeds {
        let mut point = seed;
        let mut path = vec![point];
        for _ in 0..steps {
            let midpoint = advance(point, field(point)?, step / 2.);
            if !inside(midpoint) {
                if let Some([_, edge]) = clip(point, midpoint, bounds) {
                    path.push(edge);
                }
                break;
            }
            let next = advance(point, field(midpoint)?, step);
            if point == next {
                break;
            }
            if !inside(next) {
                if let Some([_, edge]) = clip(point, next, bounds) {
                    path.push(edge);
                }
                break;
            }
            point = next;
            path.push(point);
        }
        if path.len() > 1 {
            paths.push(path);
        }
    }
    Ok(paths)
}
