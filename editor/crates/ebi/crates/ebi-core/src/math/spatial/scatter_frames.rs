//! Orientation shared by count-based and geometry-field scatter.
use super::{face_sites::Site, geometry::Mesh, instances::Order, *};

pub(super) fn rotation(normal: DVec3, order: Order) -> [f64; 3] {
    if normal == DVec3::ZERO {
        return [0.; 3];
    }
    // Local Z follows the surface. A horizontal X places Y uphill,
    // with the same -X reference at either vertical pole.
    let x = DVec3::Z.cross(normal).try_normalize().unwrap_or(-DVec3::X);
    let frame = DMat4::from_cols(
        x.extend(0.),
        normal.cross(x).extend(0.),
        normal.extend(0.),
        panko::DVec4::W,
    );
    instances::to_angles(order, frame.to_scale_rotation_translation().1)
}

// A two-triangle hinge with one right angle exposes the other corner's
// weight as (pi/2) times the ratio of the two normal components. Fit to
// 8192 Blender 5.3 hinges, with exact endpoints and right angle. Keep the
// normalized dot in socket precision, especially near parallel edges.
fn corner_weight(a: DVec3, b: DVec3) -> f64 {
    let unit = |v: DVec3| {
        let edge = v.as_vec3();
        let len = edge.length();
        if len.is_normal() {
            edge / len
        } else {
            v.normalize_or_zero().as_vec3()
        }
    };
    let dot = f64::from(unit(a).dot(unit(b)));
    let x = dot.abs().min(1.);
    let scale = PI * 0.5 + x * (-0.2133013 + x * (0.0779812 - 0.0216414 * x));
    let acute = (1. - x).sqrt() * scale;
    if dot < 0. { PI - acute } else { acute }
}

pub(super) fn frames(
    mesh: &Mesh,
    sites: &[Site],
    smooth: bool,
    order: Order,
) -> Result<(Value, Value), String> {
    // Smooth over the complete mesh, including faces outside the selection.
    // Degenerate triangles receive no sites but can share vertices.
    let vertices = if smooth && !sites.is_empty() {
        topology::surface_normals(mesh, true, corner_weight, |_, _, _| {})?.0
    } else {
        Vec::new()
    };
    let normals: Vec<_> = sites
        .iter()
        .map(|site| {
            let face = mesh.faces[site.face];
            if smooth {
                face.into_iter()
                    .zip(site.weights)
                    .map(|(i, w)| vertices[i] * w)
                    .sum::<DVec3>()
                    .normalize_or_zero()
            } else {
                let [a, b, c] = face.map(|i| mesh.point(i));
                (b - a).cross(c - a).normalize_or_zero()
            }
        })
        .collect();
    Ok((
        sockets::vectors(normals.iter().map(|n| n.to_array()), Unit::Number)?,
        sockets::vectors(normals.into_iter().map(|n| rotation(n, order)), Unit::Angle)?,
    ))
}
