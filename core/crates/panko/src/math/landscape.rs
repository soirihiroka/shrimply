//! Object-space anchors for analytic landscape scattering. The ray
//! shader evaluates the full displaced surface per sample.
use crate::{DMat4, DVec3, DVec4, Vec3};

/// Local endpoints with radii, arc interval with length and tint, and the
/// parent contribution to wind displacement. Only bent endpoints go to the GPU.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StrandSegment(
    pub [f32; 4],
    pub [f32; 4],
    pub [f32; 4],
    #[serde(default)] pub f32,
);

/// Extinction per world unit at regularly spaced points, X fastest.
/// The surface of the last cell fades into a one-sample vacuum border.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DensityGrid {
    pub origin: [f32; 3],
    pub spacing: f32,
    pub size: [u32; 3],
    pub samples: Box<[f32]>,
    /// Optional dimensionless columns. World = origin + basis * (spacing * voxel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<[[f32; 3]; 3]>,
}

impl DensityGrid {
    pub fn validate(&self) -> Result<(), String> {
        self.validated_inverse().map(drop)
    }

    /// Rows for transforming world offsets to voxel coordinates. The origin
    /// is subtracted separately to avoid rounding a large inverse translation.
    pub fn validated_inverse(&self) -> Result<[[f32; 4]; 3], String> {
        // Bound both storage and cell crossings per ray.
        if !self.size.iter().all(|d| (2..=256).contains(d))
            || self.size.iter().product::<u32>() as usize != self.samples.len()
            || self.samples.len() > 262_144
            || !self.origin.iter().all(|x| x.is_finite())
            || !(0.001..=1e6).contains(&self.spacing)
            || !self.samples.iter().all(|x| (0. ..=1e4).contains(x))
        {
            return Err("invalid density grid dimensions, transform or extinction".into());
        }
        // Keep the same scale limits for the transformed edges and the
        // perpendicular distances between consecutive voxel planes.
        let mut extent = Vec3::from_array(self.origin).abs();
        let axes = self.basis.map_or([DVec3::X, DVec3::Y, DVec3::Z], |cols| {
            cols.map(|c| DVec3::from_array(c.map(f64::from)))
        });
        let [x, y, z] = axes.map(|axis| axis * f64::from(self.spacing));
        for (edge, count) in [x, y, z].into_iter().zip(self.size) {
            if !edge.is_finite() || edge.length() > 1e6 {
                return Err("density grid voxel edge exceeds scale limit".into());
            }
            extent += edge.as_vec3().abs() * count as f32;
        }
        let rows = DMat4::from_cols(x.extend(0.), y.extend(0.), z.extend(0.), DVec4::W)
            .inverse()
            .as_mat4()
            .to_affine_rows();
        for [a, b, c, _] in rows {
            let row = Vec3::new(a, b, c);
            if !row.is_finite() || row.length() > 1e3 {
                return Err("singular or excessively thin density grid".into());
            }
            // Bound a world-space ULP in grid units, allowing headroom for
            // the multiply-adds in the GPU intersection and interpolation.
            if row.abs().dot(extent) * f32::EPSILON > 1. / 16. {
                return Err("density grid exceeds GPU coordinate precision".into());
            }
        }
        Ok(rows)
    }
}

pub struct Bed {
    pub path: [f32; 4],
    pub slope: [f32; 4],
    pub relief: [f32; 4],
}

impl Bed {
    /// Estimate elevation at (east, north), with a downward root offset.
    /// Roots buried deeper than the envelope only need the coarse bank.
    pub fn height(&self, x: f32, y: f32, embed: f32) -> f32 {
        let [base, amp, freq, phase] = self.path;
        let [rise, start, grade, ridge] = self.slope;
        let [feature, persistence, roughness, _] = self.relief;
        let amplitude = 0.21 * feature * roughness;
        let max_relief = amplitude / (1. - persistence);
        let bank = |u: f32| 0.5 * (u + (u * u + 0.16).sqrt());
        let shoulder = (x - base - amp * (freq * y + phase).sin()).abs() - 0.75;
        let b = 2.07 * x + y;
        let c = 2.21 * y - 0.48 * x;
        let t = ((y - 5.) / 6.).clamp(0., 1.);
        let warp = t * t * (3. - 2. * t);
        let coarse = rise * y
            + grade * bank(x - start)
            + ridge * ((y - 8.) / 6.).clamp(0., 1.)
            + 0.138 * (bank(shoulder) - bank(shoulder - 2.))
            + 0.048 * (x * 2. + y * 0.77 + warp * 0.86 * (0.93 * y - 1.43 * x).sin()).sin()
            + 0.029 * (y * 2.6 - x * 0.9 + warp * 1.13 * (1.61 * x + 0.87 * y).sin()).sin()
            + 0.012 * (4.38 * x - 2.85 * y + 0.85 * b.sin()).sin()
            + 0.016 * (2.37 * x + 1.39 * y + 0.85 * c.sin()).sin()
            + 0.004 * (11.03 * x + 7.42 * y + 1.64 * (1.81 * b).sin()).sin()
            + 0.003 * (12.66 * y - 4.03 * x + 1.64 * (1.81 * c).sin()).sin();
        if max_relief <= embed {
            return coarse - embed;
        }
        // Approximate contact with the shader's implicit bed. Bound the
        // cost per anchor to three fixed-point steps and six octaves.
        let mut z = coarse;
        let mut previous = (z, 0.);
        for _ in 0..3 {
            let mut q = Vec3::new(x, y, z) / feature;
            let mut weight = amplitude;
            let mut relief = 0.;
            for _ in 0..6 {
                let a = q.dot(Vec3::new(2.821, -4.341, 1.491));
                let b = q.dot(Vec3::new(1.382, 2.264, 5.588));
                let c = q.dot(Vec3::new(-5.125, 0.019, 1.709));
                let d = q.dot(Vec3::new(-1.996, -3.975, 1.638));
                let [e, f, g, h] = [0.31 * c, 0.34 * d, 0.29 * a, 0.33 * b];
                let bend = |x: f32, y: f32| (x + 1.43 * (0.73 * y).sin()).sin();
                let [i, j, k, l] = [bend(e, h), bend(f, e), bend(g, f), bend(h, g)];
                let wave = |x: f32, y: f32, u: f32, w: f32| {
                    (x + 2.405 * u + 1.31 * (0.63 * y + 1.73 * w).sin()).sin()
                };
                let v = Vec3::new(wave(b, c, j, l), wave(c, d, k, i), wave(d, a, l, j));
                let h = (wave(a, b, i, k) + v.x + v.y + v.z) * 0.25;
                relief += weight * h * (0.72 + 0.28 * h);
                q = Vec3::new(
                    q.dot(Vec3::new(0.36, -0.48, 0.8)),
                    q.dot(Vec3::new(0.8, 0.6, 0.)),
                    q.dot(Vec3::new(-0.48, 0.64, 0.6)),
                ) * 2.13
                    + Vec3::new(1.17, 2.43, 0.67)
                    + 0.122 * v;
                weight *= persistence;
            }
            let step = coarse + relief - z;
            if step.abs() <= feature * 0.0005 {
                z += step;
                break;
            }
            // Interpolate a bracketed crossing instead of oscillating on steep beds.
            let next = if step * previous.1 < 0. {
                z + (previous.0 - z) * (step / (step - previous.1))
            } else {
                z + step
            };
            previous = (z, step);
            z = next;
        }
        z - embed
    }

    /// A secant over the footprint of a root filters out sub-root grains.
    pub fn normal(&self, x: f32, y: f32, radius: f32) -> Vec3 {
        // Keep the endpoints distinct and use their actual separation after rounding.
        let radius = radius.max(f32::EPSILON * x.abs().max(y.abs()).max(1.));
        let (x0, x1) = (x - radius, x + radius);
        let (y0, y1) = (y - radius, y + radius);
        let dx = (self.height(x0, y, 0.) - self.height(x1, y, 0.)) / (x1 - x0);
        let dy = (self.height(x, y0, 0.) - self.height(x, y1, 0.)) / (y1 - y0);
        Vec3::new(dx, dy, 1.).normalize()
    }
}
