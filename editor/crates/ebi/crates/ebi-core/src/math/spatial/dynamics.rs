//! Distance constraints for connected particles, cloth and guide strands.
use super::*;
use parry3d::query::{PointQueryWithLocation, Ray, RayCast};

pub(super) fn effector_type() -> Type {
    Type::record([
        ("kind", Type::String),
        ("center", Type::vec(LEN, 3)),
        ("axis", Type::vec(NUM, 3)),
        ("strength", LEN),
        ("radius", LEN),
    ])
}

struct Effector<'a> {
    kind: &'a str,
    center: DVec3,
    axis: DVec3,
    strength: f64,
    radius: f64,
}

impl<'a> Effector<'a> {
    fn read(a: Args<'a>) -> Result<Self, String> {
        let kind = a.str("kind")?;
        if !matches!(kind, "wind" | "radial" | "vortex") {
            return Err("expected wind, radial or vortex".into());
        }
        let vector = |key, unit, fallback| {
            a.get(key)
                .map(|v| read_vector(v, unit).map(DVec3::from_array))
                .transpose()
                .map(|v| v.unwrap_or(fallback))
        };
        Ok(Self {
            kind,
            center: vector("center", Unit::Length, DVec3::ZERO)?,
            axis: vector("axis", Unit::Number, DVec3::Z)?
                .try_normalize()
                .ok_or("zero effector axis")?,
            strength: a.f64("strength")?,
            radius: a.nonnegative_f64_unit("radius", Unit::Length, 0.)?,
        })
    }
    fn sample(&self, p: DVec3) -> DVec3 {
        let delta = p - self.center;
        let factor = if self.radius > 0. {
            (1. - delta.length_squared() / self.radius.powi(2))
                .max(0.)
                .powi(2)
        } else {
            1.
        };
        let dir = match self.kind {
            "wind" => self.axis,
            "radial" => delta.normalize_or_zero(),
            _ => self.axis.cross(delta).normalize_or_zero(),
        };
        dir * (self.strength * factor)
    }
}

fn effectors(a: Args<'_>) -> Result<Vec<Effector<'_>>, String> {
    a.opt_list("effectors")?
        .into_iter()
        .flatten()
        .map(|v| Effector::read(Args::new(v.fields()?)))
        .collect()
}

fn field(effectors: &[Effector<'_>], p: DVec3) -> DVec3 {
    effectors.iter().map(|eff| eff.sample(p)).sum()
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Effector {
        let e = Effector::read(a)?;
        return Ok(Value::record([
            ("kind", Value::String(e.kind.into())),
            ("center", numbers(e.center.to_array(), Unit::Length)?),
            ("axis", numbers(e.axis.to_array(), Unit::Number)?),
            ("strength", a.req("strength")?.clone()),
            (
                "radius",
                a.get("radius").cloned().unwrap_or_else(|| Value::length(0)),
            ),
        ]));
    }
    let points = read_points::<3>(a.req("points")?, Unit::Length)?;
    let fields = effectors(a)?;
    let mut cost = point_cost(points.len());
    cost.work = points
        .len()
        .saturating_mul(fields.len().max(1))
        .saturating_mul(16);
    reserve(cost)?;
    let forces = points
        .into_iter()
        .map(|p| field(&fields, DVec3::from_array(p)).to_array())
        .collect::<Vec<_>>();
    vector_list(&forces, Unit::Length)
}

fn contact(
    target: &parry3d::shape::TriMesh,
    start: DVec3,
    end: DVec3,
    radius: f64,
) -> Result<Option<(DVec3, DVec3)>, String> {
    let ray = Ray::new(
        surface::vector(start.to_array())?,
        surface::vector((end - start).to_array())?,
    );
    if start != end && radius > 0. {
        use parry3d::{
            math::{Pose, Vector},
            query::{ShapeCastOptions, cast_shapes},
            shape::Ball,
        };
        let origin = Pose::translation(ray.origin.x, ray.origin.y, ray.origin.z);
        let settings = ShapeCastOptions {
            max_time_of_impact: 1.,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
            ..Default::default()
        };
        if let Some(hit) = cast_shapes(
            &Pose::IDENTITY,
            Vector::ZERO,
            target,
            &origin,
            ray.dir,
            &Ball::new(radius as f32),
            settings,
        )
        .map_err(|_| "unsupported mesh collider")?
            && hit.normal1.dot(ray.dir) < 0.
        {
            let n = DVec3::from_array(hit.normal1.to_array().map(f64::from));
            return Ok(Some((start.lerp(end, f64::from(hit.time_of_impact)), n)));
        }
    }
    if start != end
        && radius == 0.
        && let Some(hit) = target.cast_local_ray_and_get_normal(&ray, 1., false)
    {
        let normal = target
            .triangle(hit.subshape)
            .normal()
            .ok_or("degenerate collision face")?;
        if normal.dot(ray.dir) < 0. {
            let n = DVec3::from_array(normal.to_array().map(f64::from));
            let center = start.lerp(end, hit.time_of_impact as f64);
            return Ok(Some((center, n)));
        }
    }
    let (proj, (i, _)) =
        target.project_local_point_and_get_location(surface::vector(end.to_array())?, false);
    let closest = DVec3::from_array(proj.point.to_array().map(f64::from));
    let delta = end - closest;
    if !proj.is_inside && delta.length_squared() >= radius * radius {
        return Ok(None);
    }
    let dir = if proj.is_inside { -delta } else { delta };
    let normal = if let Some(n) = dir.try_normalize() {
        n
    } else {
        DVec3::from_array(
            target
                .triangle(i)
                .normal()
                .ok_or("degenerate collision face")?
                .to_array()
                .map(f64::from),
        )
    };
    Ok(Some((closest + normal * radius, normal)))
}

struct Link {
    i: usize,
    j: usize,
    rest: f64,
    lambda: f64,
}

pub(super) fn solve(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let vectors = |name| -> Result<Vec<DVec3>, String> {
        Ok(read_points(a.req(name)?, Unit::Length)?
            .into_iter()
            .map(DVec3::from_array)
            .collect())
    };
    let mut p = vectors("points")?;
    let n = p.len();
    let mut v = if a.get("velocities").is_some() {
        vectors("velocities")?
    } else {
        vec![DVec3::ZERO; n]
    };
    if v.len() != n {
        return Err("one velocity required per point".into());
    }
    let steps = a.usize_in("steps", 1, 4096, 1)?;
    let iterations = a.usize_in("iterations", 1, 128, 8)?;
    let constraints = a.opt_list("edges")?;
    let edge_count = constraints.map_or(0, |v| v.len());
    let fields = effectors(a)?;
    let collider = if let Some(v) = a.get("collider") {
        let mesh = geometry::Mesh::read(v)?;
        reserve(point_cost(mesh.points.len() + mesh.faces.len() * 4))?;
        Some(surface::surface(&mesh, true)?)
    } else {
        None
    };
    let mut cost = point_cost(2 * n);
    cost.work = steps.saturating_mul(n.saturating_add(iterations.saturating_mul(edge_count)));
    cost.work = cost.work.saturating_add(
        steps
            .saturating_mul(n)
            .saturating_mul(fields.len() * 16 + usize::from(collider.is_some()) * 96),
    );
    cost.bytes = n * size_of::<DVec3>() * 5 + edge_count * size_of::<Link>();
    reserve(cost)?;
    let dt = super::super::to_f64(
        a.fraction("duration", Unit::Duration)? / crate::Fraction::from(steps as u64),
    )?;
    if dt < 0. {
        return Err("duration cannot be negative".into());
    }
    let weights = if let Some(m) = a.opt_list("inverse_masses")? {
        if m.len() != n {
            return Err("one inverse mass required per point".into());
        }
        m.iter()
            .map(|x| {
                let w = super::super::to_f64(x.number()?.value)?;
                if w < 0. {
                    return Err("inverse mass must be nonnegative".to_string());
                }
                Ok(w)
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![1.; n]
    };
    let rest = a.opt_list("rest_lengths")?;
    if rest.is_some_and(|r| r.len() != edge_count) {
        return Err("one rest length required per edge".into());
    }
    let mut links = Vec::new();
    for (index, edge) in constraints.into_iter().flatten().enumerate() {
        let [i, j] = network::edge(edge, n)?;
        let length = rest.map_or(Ok(p[i].distance(p[j])), |r| {
            super::super::to_f64(r[index].number()?.value)
        })?;
        if length <= 0. {
            return Err("rest length must be positive".into());
        }
        if weights[i] + weights[j] > 0. {
            links.push(Link {
                i,
                j,
                rest: length,
                lambda: 0.,
            });
        }
    }
    let accel = a
        .get("acceleration")
        .map(|v| read_vector(v, Unit::Length))
        .transpose()?
        .map(DVec3::from_array)
        .unwrap_or_default();
    let forces = if a.get("forces").is_some() {
        vectors("forces")?
    } else {
        vec![DVec3::ZERO; n]
    };
    if forces.len() != n {
        return Err("one force required per point".into());
    }
    let attenuation = (-a.nonnegative_f64_unit("drag", Unit::Number, 0.)? * dt).exp();
    let bounce = a.f64_in("restitution", 0., 1., 0.5)?;
    let floor = a.f64_unit_or("floor_z", Unit::Length, f64::NEG_INFINITY)?;
    let compliance = a.nonnegative_f64_unit("compliance", Unit::Number, 0.)?;
    let radius = a.nonnegative_f64_unit("radius", Unit::Length, 0.)?;
    let friction = a.f64_in("friction", 0., 1., 0.)?;
    let reflect = |v: &mut DVec3, n: DVec3| {
        let vn = v.dot(n);
        if vn < 0. {
            *v = (*v - n * vn) * (1. - friction) - n * (vn * bounce);
        }
    };
    let mut previous = Vec::new();
    let mut predicted = Vec::new();
    if dt > 0. {
        let alpha = compliance / (dt * dt);
        for _ in 0..steps {
            if collider.is_some() {
                previous.clone_from(&p);
            }
            for i in 0..n {
                if weights[i] == 0. {
                    v[i] = DVec3::ZERO;
                    continue;
                }
                let next = (v[i] + (accel + (forces[i] + field(&fields, p[i])) * weights[i]) * dt)
                    * attenuation;
                p[i] += (v[i] + next) * (0.5 * dt);
                v[i] = next;
            }
            if !links.is_empty() {
                predicted.clone_from(&p);
            }
            for link in &mut links {
                link.lambda = 0.;
            }
            for _ in 0..iterations {
                if links.is_empty() {
                    break;
                }
                for Link { i, j, rest, lambda } in &mut links {
                    let (i, j) = (*i, *j);
                    let d = p[i] - p[j];
                    let length = d.length();
                    if length == 0. {
                        continue;
                    }
                    let delta =
                        (*rest - length - alpha * *lambda) / (weights[i] + weights[j] + alpha);
                    *lambda += delta;
                    let correction = d * (delta / length);
                    p[i] += correction * weights[i];
                    p[j] -= correction * weights[j];
                }
            }
            for i in 0..n {
                if weights[i] == 0. {
                    continue;
                }
                if !links.is_empty() {
                    v[i] += (p[i] - predicted[i]) / dt;
                }
                if let Some(target) = &collider
                    && let Some((center, normal)) = contact(target, previous[i], p[i], radius)?
                {
                    p[i] = center;
                    reflect(&mut v[i], normal);
                }
                if p[i].z < floor + radius {
                    p[i].z = floor + radius;
                    reflect(&mut v[i], DVec3::Z);
                }
            }
        }
    }
    let list = |v: &[DVec3]| {
        vector_list(
            &v.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
            Unit::Length,
        )
    };
    Ok(Value::record([
        ("points", list(&p)?),
        ("velocities", list(&v)?),
    ]))
}
