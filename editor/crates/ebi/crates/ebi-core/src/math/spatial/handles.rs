//! Stateless handle evaluation. The host supplies the region and drag endpoints.
use super::{
    super::{mesh_shader, projection::Camera},
    *,
};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let p = Type::vec(LEN, 3);
    let d = Type::vec(NUM, 3);
    let screen = Type::vec(LEN, 2);
    let affine = Type::vec(d.clone(), 4);
    let mut args = vec![("camera", Camera::ty(), true)];
    let output = match op {
        Op::ViewportTransform => Type::record([
            ("view", affine),
            ("projection", Type::vec(Type::vec(NUM, 4), 4)),
            ("is_orthographic", Type::Bool),
        ]),
        Op::Pointer => {
            args.extend([
                ("position", Type::vec(NUM, 2), true),
                ("region", Type::vec(NUM, 2), true),
                ("pixel_size", LEN, false),
            ]);
            Type::record([("screen", screen), ("origin", p), ("direction", d)])
        }
        _ => {
            args.extend([
                ("start", screen.clone(), true),
                ("end", screen, true),
                ("position", p, true),
                ("axis", d, true),
            ]);
            match op {
                Op::LinearGizmo => LEN,
                Op::DialGizmo => Type::angle(),
                Op::TransformGizmo => {
                    args.extend([
                        ("matrix", affine.clone(), true),
                        ("operation", Type::String, true),
                    ]);
                    affine
                }
                _ => unreachable!(),
            }
        }
    };
    (args, output)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    reserve(point_cost(12))?;
    let camera = Camera::read(a.req("camera")?.fields()?)?;
    let view = camera.view().matrix();
    let world = view.inverse();
    let focal = camera.focal_distance;
    let zoom = camera.zoom;
    if op == Op::ViewportTransform {
        let weight = if camera.perspective { -1. / focal } else { 0. };
        let projection = [
            [zoom, 0., 0., 0.],
            [0., -zoom, 0., 0.],
            [0., 0., 1., weight],
            [0., 0., 0., 1.],
        ];
        return Ok(Value::record([
            ("view", mesh_shader::model_value(&view)?),
            ("projection", vector_list(&projection, Unit::Number)?),
            ("is_orthographic", Value::Bool(!camera.perspective)),
        ]));
    }
    let ray = |[x, y]: [f64; 2]| {
        let offset = DVec3::new(x / zoom, -y / zoom, 0.);
        let eye = DVec3::Z * focal;
        let (origin, dir) = if camera.perspective {
            (eye, offset - eye)
        } else {
            (offset + eye, -DVec3::Z)
        };
        (
            world.transform_point3(origin),
            (world * dir.extend(0.)).truncate().normalize(),
        )
    };
    if op == Op::Pointer {
        let [x, y] = read_vector(a.req("position")?, Unit::Number)?;
        let [w, h] = read_vector(a.req("region")?, Unit::Number)?;
        if w <= 0. || h <= 0. {
            return Err("expected a positive pixel region".into());
        }
        let px = a.positive_f64("pixel_size", 1.)?;
        let screen = [(x - w * 0.5) * px, (h * 0.5 - y) * px];
        let (origin, dir) = ray(screen);
        return Ok(Value::record([
            ("screen", numbers(screen, Unit::Length)?),
            ("origin", numbers(origin.to_array(), Unit::Length)?),
            ("direction", numbers(dir.to_array(), Unit::Number)?),
        ]));
    }
    let position = read_vector(a.req("position")?, Unit::Length)?;
    camera.project(position)?;
    let pivot = DVec3::from_array(position);
    let axis = DVec3::from_array(read_vector(a.req("axis")?, Unit::Number)?)
        .try_normalize()
        .ok_or("zero gizmo axis")?;
    let action = match op {
        Op::DialGizmo => "rotate",
        Op::LinearGizmo => "translate",
        _ => a.str("operation")?,
    };
    // Constrain each ray to the handle plane for a dial, or find its
    // closest approach to the axis for translation and scale.
    let drag = |key| -> Result<DVec3, String> {
        let (origin, dir) = ray(read_vector(a.req(key)?, Unit::Length)?);
        let delta = origin - pivot;
        let cos = axis.dot(dir);
        if action == "rotate" {
            if cos.abs() < 1e-9 {
                return Err("edge-on dial".into());
            }
            let t = -axis.dot(delta) / cos;
            if camera.perspective && t <= 0. {
                return Err("dial intersection behind camera".into());
            }
            (delta + dir * t)
                .try_normalize()
                .ok_or_else(|| "undefined angle at dial center".into())
        } else {
            let normal = axis - dir * cos;
            let denom = normal.length_squared();
            if denom < 1e-12 {
                return Err("handle axis parallel to pointer ray".into());
            }
            let distance = delta.dot(normal) / denom;
            if camera.perspective && distance * cos <= dir.dot(delta) {
                return Err("axis intersection behind camera".into());
            }
            Ok(axis * distance)
        }
    };
    let start = drag("start")?;
    let end = drag("end")?;
    let m = mesh_shader::model(a.get("matrix"))?;
    let transform = match action {
        "translate" => {
            let delta = end - start;
            if op == Op::LinearGizmo {
                return Value::approx(delta.dot(axis), Unit::Length);
            }
            return mesh_shader::model_value(&(DMat4::from_translation(delta) * m));
        }
        "rotate" => {
            let angle = axis.dot(start.cross(end)).atan2(start.dot(end));
            if op == Op::DialGizmo {
                return Value::approx(angle.to_degrees(), Unit::Angle);
            }
            DMat4::from_quat(DQuat::from_axis_angle(axis, angle))
        }
        "scale" => {
            let ratio = end.dot(axis) / start.dot(axis);
            if !ratio.is_finite() || ratio <= 0. {
                return Err("scale drag must stay on one side of the pivot".into());
            }
            let column = |v: DVec3| (v + axis * ((ratio - 1.) * axis.dot(v))).extend(0.);
            DMat4::from_cols(
                column(DVec3::X),
                column(DVec3::Y),
                column(DVec3::Z),
                panko::DVec4::W,
            )
        }
        _ => return Err("expected translate, rotate or scale".into()),
    };
    mesh_shader::model_value(
        &(DMat4::from_translation(pivot) * transform * DMat4::from_translation(-pivot) * m),
    )
}
