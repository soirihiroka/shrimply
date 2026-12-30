//! Cellular texture fields. Evaluate the lattice in single precision and
//! retain linear RGB even when fractal accumulation leaves display gamut.
use super::*;
use panko::{Vec3, Vec4};

define_string_enum! {
    #[derive(Clone,Copy,PartialEq,Eq)]
    pub enum Feature ("Voronoi feature") {
        First => "f1", Second => "f2", Smooth => "smooth_f1",
        Edge => "distance_to_edge", Radius => "n_sphere_radius",
    }
}
define_string_enum! {
    #[derive(Clone,Copy,PartialEq,Eq)]
    pub enum Metric ("Voronoi metric") {
        Euclidean => "euclidean", Manhattan => "manhattan",
        Chebyshev => "chebychev" | "chebyshev", Minkowski => "minkowski",
    }
}

pub(super) fn signature(_: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut inputs = texture::dimension_inputs();
    inputs.extend([
        ("feature", Feature::ty(), false),
        (
            "metric",
            Type::union_of([Metric::ty(), Type::string_choices(["chebyshev"])]),
            false,
        ),
        ("normalize", Type::Bool, false),
    ]);
    inputs.extend(
        [
            "detail",
            "roughness",
            "lacunarity",
            "smoothness",
            "exponent",
            "randomness",
        ]
        .map(|name| (name, strands::field_type(NUM), false)),
    );
    let vectors = points_type(3, Unit::Number);
    (
        inputs,
        Type::record([
            ("distances", Type::list(NUM)),
            ("rgb", vectors.clone()),
            ("colors", Type::list(Type::Color)),
            ("positions", vectors),
            ("w", Type::list(NUM)),
            ("radii", Type::list(NUM)),
        ]),
    )
}

// Vector PCG (Jarzynski & Olano, JCGT 2020). Use signed lanes for the
// arithmetic right shift and the low 31 bits for the unit interval.
fn pcg(cell: Vec4, dim: usize) -> Vec4 {
    const A: i32 = 1_664_525;
    let mut lanes = cell
        .to_array()
        .map(|v| (v as i32).wrapping_mul(A).wrapping_add(1_013_904_223));
    for round in 0..2 {
        if round == 1 {
            lanes = lanes.map(|n| n ^ (n >> 16));
        }
        for i in 0..dim {
            let (a, b) = match (dim, i) {
                (2, _) => (lanes[1 - i], A),
                (4, 0) => (lanes[1], lanes[3]),
                _ => (lanes[(i + 1) % 3], lanes[(i + 2) % 3]),
            };
            lanes[i] = lanes[i].wrapping_add(a.wrapping_mul(b));
        }
    }
    let mut out = Vec4::ZERO;
    for i in 0..dim {
        out[i] = (lanes[i] & i32::MAX) as f32 / i32::MAX as f32;
    }
    out
}

#[derive(Clone, Copy, Default)]
struct Sample {
    distance: f32,
    position: Vec4,
    rgb: Vec3,
}

struct Pattern {
    dim: usize,
    feature: Feature,
    metric: Metric,
    exponent: f32,
    randomness: f32,
    smooth: f32,
}

impl Pattern {
    fn color(&self, cell: Vec4, jitter: Vec4) -> Vec3 {
        match self.dim {
            1 => Vec3::from_array(texture::random3(&[cell.x])),
            2 => pcg(cell, 3).truncate(),
            _ => jitter.truncate(),
        }
    }

    fn distance(&self, v: Vec4) -> f32 {
        let v = v.abs();
        if self.dim == 1 {
            return v.x;
        }
        match self.metric {
            Metric::Euclidean => v.length(),
            Metric::Manhattan => v.x + v.y + v.z + v.w,
            Metric::Chebyshev => v.max_element(),
            Metric::Minkowski => v.to_array()[..self.dim]
                .iter()
                .map(|c| c.powf(self.exponent))
                .sum::<f32>()
                .powf(self.exponent.recip()),
        }
    }

    // Visit x first for stable ties. Use local cell coordinates so that
    // jitter and bisector distances retain precision far from the origin.
    fn visit(&self, base: Vec4, span: i32, mut accept: impl FnMut(Vec4, Vec4, Vec4)) {
        let axis = |i| if self.dim > i { span } else { 0 };
        for w in -axis(3)..=axis(3) {
            for z in -axis(2)..=axis(2) {
                for y in -axis(1)..=axis(1) {
                    for x in -span..=span {
                        let offset = Vec4::new(x as f32, y as f32, z as f32, w as f32);
                        let cell = base + offset;
                        let jitter = if self.dim == 1 {
                            Vec4::X * texture::random(&[cell.x])
                        } else {
                            pcg(cell, self.dim)
                        };
                        accept(offset, offset + jitter * self.randomness, jitter);
                    }
                }
            }
        }
    }

    fn octave(&self, p: Vec4) -> Sample {
        let base = p.floor();
        let local = p - base;
        let mut out = Sample {
            distance: f32::INFINITY,
            ..Default::default()
        };
        if self.feature == Feature::Edge && self.dim == 1 {
            // The two bisectors bounding this cell are just midpoints.
            let site = |x| texture::random(&[x]) * self.randomness;
            let center = site(base.x);
            for dx in [-1., 1.] {
                let edge = 0.5 * (center + dx + site(base.x + dx));
                out.distance = out.distance.min((local.x - edge).abs());
            }
            return out;
        }
        if self.feature == Feature::Smooth && self.smooth > 0. {
            self.visit(base, 2, |offset, site, jitter| {
                let distance = self.distance(site - local);
                let x = 0.5 + 0.5 * (out.distance - distance) / self.smooth;
                if x <= 0. {
                    return;
                }
                let t = texture::smooth(x);
                let k = self.smooth * t * (1. - t);
                let bias = k / (1. + 3. * self.smooth);
                out.distance = if t == 1. {
                    distance
                } else {
                    out.distance * (1. - t) + distance * t - k
                };
                out.rgb = out.rgb.lerp(self.color(base + offset, jitter), t) - Vec3::splat(bias);
                out.position = out.position.lerp(site, t) - Vec4::splat(bias);
            });
            out.position += base;
            return out;
        }
        let mut best = (f32::INFINITY, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
        let mut second = best;
        self.visit(base, 1, |offset, site, jitter| {
            let distance = self.distance(site - local);
            let hit = (distance, offset, site, jitter);
            if distance < best.0 {
                second = best;
                best = hit;
            } else if distance < second.0 {
                second = hit;
            }
        });
        let (distance, offset, site, jitter) = if self.feature == Feature::Second {
            second
        } else {
            best
        };
        match self.feature {
            Feature::Radius => {
                self.visit(base + offset, 1, |delta, other, _| {
                    if delta != Vec4::ZERO {
                        out.distance = out.distance.min((other + offset - site).length() * 0.5);
                    }
                });
            }
            Feature::Edge => {
                self.visit(base, 1, |_, other, _| {
                    let edge = other - site;
                    if edge.length_squared() > 1e-4 {
                        let midpoint = (site + other) * 0.5;
                        out.distance = out.distance.min((midpoint - local).dot(edge.normalize()));
                    }
                });
            }
            _ => {
                out.distance = distance;
                out.position = base + site;
                out.rgb = self.color(base + offset, jitter);
            }
        }
        out
    }

    fn sample(
        &self,
        point: Vec4,
        detail: f32,
        roughness: f32,
        lacunarity: f32,
        normalize: bool,
    ) -> Result<Sample, String> {
        let mut out = Sample::default();
        let mut amplitude = 1.;
        let mut frequency = 1.;
        let mut norm = 0.;
        for layer in 0..=detail.ceil() as usize {
            if amplitude == 0. {
                break;
            }
            let part = (detail + 1. - layer as f32).min(1.);
            let weight = amplitude * part;
            let scaled = point * frequency;
            // Avoid aliased cells from a saturating float-to-integer cast.
            if frequency == 0.
                || !scaled.is_finite()
                || self.dim > 1 && scaled.abs().max_element() >= i32::MAX as f32
            {
                return Err("Voronoi octave outside the supported coordinate range".into());
            }
            let sample = self.octave(scaled);
            if self.feature == Feature::Radius {
                return Ok(sample);
            }
            if self.feature == Feature::Edge {
                let edge = sample.distance / frequency;
                if layer == 0 {
                    out.distance = edge;
                } else {
                    // Fractional octaves only refine the preceding minimum,
                    // even when a negative roughness reverses the blend.
                    let delta = weight * (edge - out.distance).min(0.);
                    out.distance += if part < 1. { delta.min(0.) } else { delta };
                }
                norm += weight * (frequency.recip() - norm);
            } else {
                out.distance += sample.distance * weight;
                out.rgb += sample.rgb * weight;
                out.position = out.position.lerp(sample.position / frequency, weight);
                norm += weight;
            }
            amplitude *= roughness;
            frequency *= lacunarity;
        }
        if normalize {
            let unit = 0.5 * (1. + self.randomness);
            let limit = if self.feature == Feature::Edge {
                unit
            } else {
                let mut corner = Vec4::ZERO;
                for i in 0..self.dim {
                    corner[i] = unit;
                }
                self.distance(corner)
                    * if self.feature == Feature::Second {
                        2.
                    } else {
                        1.
                    }
            };
            out.distance /= norm * limit;
            out.rgb /= norm;
        }
        Ok(out)
    }
}

pub(super) fn evaluate(
    _: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = a.list("points")?.len();
    let dim = a.usize_in("dimensions", 1, 4, 3)?;
    let feature = Feature::parse(a.str_or("feature", "f1")?)?;
    let sites = !matches!(feature, Feature::Edge | Feature::Radius);
    let metric = Metric::parse(a.str_or("metric", "euclidean")?)?;
    let metric = if sites && dim > 1 {
        metric
    } else {
        Metric::Euclidean
    };
    let normalize = a.bool_or("normalize", false)?;
    reserve(NativeCost {
        work: n * 16,
        bytes: n * size_of::<[f32; 36]>(),
        ..point_cost(n * if sites { 4 } else { 1 })
    })?;
    let field = |name, default| texture::field(&a, name, n, default);
    let scales = field("scale", 5.)?;
    let coords = texture::coords(&a, &scales, dim)?;
    let detail = field("detail", 0.)?;
    let roughness = field("roughness", 0.5)?;
    let lacunarity = field("lacunarity", 2.)?;
    let smoothness = field("smoothness", 1.)?;
    let randomness = field("randomness", 1.)?;
    let exponent = field("exponent", 0.5)?;
    let mut distances = Vec::with_capacity(n);
    let mut rgb = Vec::new();
    let mut positions = Vec::new();
    let mut w = Vec::new();
    for (i, mut p) in coords.into_iter().enumerate() {
        let levels = if feature == Feature::Radius || roughness[i] == 0. {
            0.
        } else {
            detail[i].clamp(0., 15.)
        };
        if levels > 0. && lacunarity[i] == 0. || metric == Metric::Minkowski && exponent[i] == 0. {
            return Err("Voronoi requires nonzero octave lacunarity and Minkowski exponent".into());
        }
        let pattern = Pattern {
            dim,
            feature,
            metric,
            exponent: exponent[i],
            randomness: randomness[i].clamp(0., 1.),
            smooth: 0.5 * smoothness[i].clamp(0., 1.),
        };
        let cells = match feature {
            Feature::Smooth if pattern.smooth > 0. => 5usize.pow(dim as u32),
            Feature::Edge | Feature::Radius => 2 * 3usize.pow(dim as u32),
            _ => 3usize.pow(dim as u32),
        };
        reserve(NativeCost {
            work: cells * (1 + levels.ceil() as usize) * 16,
            ..point_cost(0)
        })?;
        p[dim..].fill(0.);
        let mut hit = pattern.sample(
            Vec4::from_array(p),
            levels,
            roughness[i],
            lacunarity[i],
            normalize,
        )?;
        distances.push(f64::from(hit.distance));
        if sites {
            hit.position = if scales[i] == 0. {
                Vec4::ZERO
            } else {
                hit.position / scales[i]
            };
            rgb.push(hit.rgb.to_array());
            if dim > 1 {
                if dim == 2 {
                    hit.position.z = 0.;
                }
                positions.push(hit.position.truncate().to_array());
            }
            if dim == 1 || dim == 4 {
                w.push(f64::from(hit.position[dim - 1]));
            }
        }
    }
    let colors = rgb
        .iter()
        .copied()
        .map(texture::color)
        .collect::<Result<crate::List, _>>()?;
    let values = numbers(distances, Unit::Number)?;
    let empty = numbers([], Unit::Number)?;
    let (distance, radius) = if feature == Feature::Radius {
        (empty, values)
    } else {
        (values, empty)
    };
    Ok(Value::record([
        ("distances", distance),
        ("radii", radius),
        ("colors", Value::List(colors)),
        ("rgb", texture::rgb(&rgb)?),
        ("positions", texture::rgb(&positions)?),
        ("w", numbers(w, Unit::Number)?),
    ]))
}
