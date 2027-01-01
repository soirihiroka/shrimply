use super::{Mesh, Projection};
use panko::{Affine2, DMat4, DVec3, DVec4, Mat4, Vec2, Vec3, Vec4};
use std::sync::Arc;

impl Projection {
    /// Physical pixels per unit of U and V. Invert each triangle's UV
    /// basis so rotation, tiling and partial UV islands affect demand.
    pub fn texture_extent<M>(
        &self,
        mesh: &Mesh<M>,
        uvs: &[[f32; 2]],
        transform: Affine2,
        viewport: [f32; 2],
    ) -> [f32; 2] {
        if !mesh.instances.is_empty() || uvs.len() != mesh.vertices.len() || mesh.indices.is_empty()
        {
            return viewport;
        }
        let camera = Mat4::from_affine_rows(mesh.camera);
        let projected = |i: usize| {
            let v = camera.transform_point3(Vec3::from_array(mesh.vertices[i]));
            let w = self.weight[0] * v.z + self.weight[1];
            let xy = transform.matrix2 * Vec2::new(v.x, -v.y);
            (xy * self.zoom, w)
        };
        let mut demand = Vec2::ZERO;
        for &tri in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| i as usize);
            let uv = Vec2::from_array(uvs[a]);
            let du = Vec2::from_array(uvs[b]) - uv;
            let dv = Vec2::from_array(uvs[c]) - uv;
            let det = du.perp_dot(dv);
            if det == 0. {
                continue;
            }
            let [(p, w), (q, x), (r, y)] = [a, b, c].map(projected);
            if w.min(x).min(y) <= 0. {
                if w.max(x).max(y) <= 0. {
                    continue;
                }
                return viewport;
            }
            // Evaluate the perspective derivative at the nearest vertex.
            let origin = if w <= x.min(y) {
                p / w
            } else if x <= y {
                q / x
            } else {
                r / y
            };
            let e = (q - p) - origin * (x - w);
            let f = (r - p) - origin * (y - w);
            let denominator = det * w.min(x).min(y);
            let u = e * dv.y - f * du.y;
            let v = f * du.x - e * dv.x;
            demand = demand.max(
                Vec2::new(u.length_squared(), v.length_squared()) / (denominator * denominator),
            );
        }
        if demand == Vec2::ZERO {
            viewport
        } else {
            demand.to_array().map(f32::sqrt)
        }
    }

    /// Preserve framing when drawing through a rotated or stretched layer.
    pub fn render_target(&self, logical: Vec2, transform: Affine2, limit: u32) -> ([u32; 2], Self) {
        let axes = transform.matrix2;
        let density = axes
            .x_axis
            .length()
            .max(axes.y_axis.length())
            .min(limit as f32 / logical.max_element());
        let size = (logical * density)
            .to_array()
            .map(|n| (n.round() as u32).clamp(1, limit));
        (
            size,
            Self {
                zoom: self.zoom * density,
                ..*self
            },
        )
    }

    /// Centered perspective or orthographic projection with WebGPU depth.
    pub fn from_matrix(matrix: Mat4, height: u32) -> Self {
        Self {
            zoom: matrix.y_axis.y * (height as f32 * 0.5),
            depth: [matrix.z_axis.z, matrix.w_axis.z],
            weight: [matrix.z_axis.w, matrix.w_axis.w],
        }
    }
}
/// Basis for an orbit camera. Projection and clipping stay in double precision
/// until the scene is packed for WebGPU.
pub struct View {
    target: [f64; 3],
    zoom: f64,
    focal_distance: f64,
    perspective: bool,
    right: DVec3,
    up: DVec3,
    depth: DVec3,
}

impl View {
    pub fn orbit(
        angles: [f64; 3],
        target: [f64; 3],
        zoom: f64,
        focal_distance: f64,
        perspective: bool,
    ) -> Self {
        let [azimuth, elevation, roll] = angles.map(f64::to_radians);
        let ((sin_a, cos_a), (sin_e, cos_e), (sin_r, cos_r)) =
            (azimuth.sin_cos(), elevation.sin_cos(), roll.sin_cos());
        let right = DVec3::new(-sin_a, cos_a, 0.);
        let up = DVec3::new(-sin_e * cos_a, -sin_e * sin_a, cos_e);
        View {
            target,
            zoom,
            focal_distance,
            perspective,
            right: right * cos_r + up * sin_r,
            up: up * cos_r - right * sin_r,
            depth: right.cross(up),
        }
    }

    /// Project relative to a focal plane, as used by orbit cameras.
    pub fn projection(&self, far: f64, near: f64) -> Projection {
        let weight_z = if self.perspective {
            -1. / self.focal_distance
        } else {
            0.
        };
        let depth = if near == far {
            [0.5 * weight_z, 0.5]
        } else if self.perspective {
            [near * weight_z / (near - far), (near - 1.) / (near - far)]
        } else {
            [-1. / (near - far), near / (near - far)]
        };
        Projection {
            zoom: self.zoom as f32,
            depth: depth.map(|v| v as f32),
            weight: [weight_z as f32, 1.],
        }
    }

    pub fn transform(&self, point: [f64; 3]) -> DVec3 {
        self.rotate(DVec3::from_array(point) - DVec3::from_array(self.target))
    }

    pub fn rotate(&self, p: DVec3) -> DVec3 {
        DVec3::new(p.dot(self.right), p.dot(self.up), p.dot(self.depth))
    }

    /// World-to-camera affine matrix in double precision.
    pub fn matrix(&self) -> DMat4 {
        let offset = -self.rotate(DVec3::from_array(self.target));
        DMat4::from_cols(
            self.right.extend(offset.x),
            self.up.extend(offset.y),
            self.depth.extend(offset.z),
            DVec4::W,
        )
        .transpose()
    }

    /// Pack an object-to-world `DMat4` into the row-major 3x4 object-to-camera matrix
    /// consumed by `ika::scene_3d::Mesh`.
    pub fn camera_matrix(&self, model: DMat4, depth_scale: f64) -> [[f32; 4]; 3] {
        (self.matrix() * DMat4::from_scale(DVec3::new(1., 1., depth_scale)) * model)
            .as_mat4()
            .to_affine_rows()
    }

    pub fn near(&self) -> f64 {
        self.focal_distance * 0.98
    }

    // Perspective raster depth is affine in reciprocal camera distance
    // after projection. Orthographic depth is linear in camera-space z.
    pub fn closeness(&self, z: f64) -> f64 {
        if self.perspective {
            self.focal_distance / (self.focal_distance - z)
        } else {
            z
        }
    }

    pub fn project(&self, p: DVec3) -> [f64; 2] {
        let scale = if self.perspective {
            self.closeness(p.z)
        } else {
            1.
        } * self.zoom;
        [p.x * scale, -p.y * scale]
    }

    pub fn retained_stroke(
        &self,
        points: &Arc<Vec<[f64; 3]>>,
        depth_scale: f64,
        origin: DVec3,
        depth: [f64; 2],
        gradient: Option<[f32; 2]>,
    ) -> Option<Arc<Stroke>> {
        if self.perspective {
            return None;
        }
        let first = DVec3::from_array(*points.first()?);
        let extent = points.iter().fold(DVec3::ZERO, |b, &p| {
            b.max((DVec3::from_array(p) - first).abs())
        });
        if !extent.as_vec3().is_finite() {
            return None;
        }
        // Keep screen error subpixel even when the world-to-camera transform cancels out.
        let row = |basis: DVec3, scale: f64, offset: f64, error: f64| {
            let axis = basis * DVec3::new(1., 1., depth_scale) * scale;
            let bound = axis.abs().dot(extent) + offset.abs();
            let [x, y, z] = axis.to_array();
            let packed = [x, y, z, offset].map(|v| v as f32);
            (bound * f64::from(f32::EPSILON) < error && packed.iter().all(|v| v.is_finite()))
                .then_some(packed)
        };
        let zoom = self.zoom;
        Some(Arc::new(Stroke {
            gradient: gradient.unwrap_or_default(),
            points: points.clone(),
            camera: [
                row(self.right, zoom, origin.x * zoom, 1. / 64.)?,
                row(self.up, -zoom, -origin.y * zoom, 1. / 64.)?,
                row(self.depth, depth[0], depth[1], 1e-5)?,
            ],
        }))
    }

    pub fn clip<T: Copy>(
        &self,
        points: &mut Vec<T>,
        closed: bool,
        depth: impl Fn(T) -> f64,
        mix: impl Fn(T, T, f64) -> T,
    ) {
        if !self.perspective || points.is_empty() {
            return;
        }
        let near = self.near();
        let inside = |p| depth(p) <= near;
        let cross = |a, b| mix(a, b, (near - depth(a)) / (depth(b) - depth(a)));
        let original = std::mem::take(points);
        if closed {
            let mut a = *original.last().expect("face has at least three vertices");
            for b in original {
                if inside(a) != inside(b) {
                    points.push(cross(a, b));
                }
                if inside(b) {
                    points.push(b);
                }
                a = b;
            }
        } else if let [a, b] = original.as_slice() {
            match (inside(*a), inside(*b)) {
                (true, true) => points.extend([*a, *b]),
                (true, false) => points.extend([*a, cross(*a, *b)]),
                (false, true) => points.extend([cross(*a, *b), *b]),
                (false, false) => {}
            }
        } else if inside(original[0]) {
            points.extend(original);
        }
    }
}

/// An orthographic stroke's fixed world positions and per-frame camera rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub gradient: [f32; 2],
    pub points: Arc<Vec<[f64; 3]>>,
    pub camera: [[f32; 4]; 3],
}

impl Stroke {
    pub fn depth_at(&self, point: Vec2, radius: f32) -> Option<f32> {
        let origin = DVec3::from_array(*self.points.first()?);
        let rows = self.camera.map(Vec4::from_array);
        let project = |p| {
            let rel = (DVec3::from_array(p) - origin).as_vec3().extend(1.);
            let mut p = Vec3::from_array(rows.map(|r| r.dot(rel)));
            p.z += Vec2::from_array(self.gradient).dot(point - p.truncate());
            p
        };
        let mut a = project(origin.to_array());
        let max_d2 = radius * radius;
        let mut depth = (point.distance_squared(a.truncate()) <= max_d2).then_some(a.z);
        for &next in &self.points[1..] {
            let b = project(next);
            let (start, edge) = (a.truncate(), b.truncate() - a.truncate());
            let t = (point - start).dot(edge) / edge.length_squared();
            if point.distance_squared(b.truncate()) <= max_d2 {
                depth = Some(depth.map_or(b.z, |d| d.min(b.z)));
            }
            if (0. ..=1.).contains(&t) && point.distance_squared(start + edge * t) <= max_d2 {
                let z = a.z + (b.z - a.z) * t;
                depth = Some(depth.map_or(z, |d| d.min(z)));
            }
            a = b;
        }
        depth.map(|z| z.clamp(0., 1.))
    }
}
