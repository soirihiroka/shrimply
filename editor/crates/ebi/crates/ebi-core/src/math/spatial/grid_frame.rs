//! A voxel offset is expressed in columns of the index-to-world map.
//! The reciprocal basis maps world displacements back to index coordinates.
use super::*;

pub(super) fn basis_type() -> Type {
    Type::vec(Type::vec(NUM, 3), 3)
}

pub(super) fn info_type(item: Type) -> Type {
    Type::record([
        ("transform", matrices::matrix_type()),
        ("background", item),
        ("voxel_size", Type::vec(LEN, 3)),
        ("basis", basis_type()),
    ])
}

const IDENTITY: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub axes: [DVec3; 3],
    pub dual: [DVec3; 3],
    pub det: f64,
}

impl Frame {
    pub(super) fn read(a: Args<'_>) -> Result<Self, String> {
        let axes = if let Some(v) = a.opt("basis") {
            let columns = v.list()?;
            if columns.len() != 3 {
                return Err("grid basis needs three XYZ columns".into());
            }
            let column = |i: usize| read_vector(&columns[i], Unit::Number).map(DVec3::from_array);
            [column(0)?, column(1)?, column(2)?]
        } else {
            IDENTITY
        };
        let [x, y, z] = axes;
        let cofactors = [y.cross(z), z.cross(x), x.cross(y)];
        let det = x.dot(cofactors[0]);
        let volume = x.length() * y.length() * z.length();
        if !det.is_finite() || det.abs() <= 64. * f64::EPSILON * volume {
            return Err("grid basis must be finite and invertible".into());
        }
        Ok(Self {
            axes,
            dual: cofactors.map(|v| v / det),
            det,
        })
    }

    pub(super) fn offset(self, v: DVec3) -> DVec3 {
        self.axes[0] * v.x + self.axes[1] * v.y + self.axes[2] * v.z
    }

    pub(super) fn project(self, v: DVec3) -> DVec3 {
        DVec3::from_array(self.dual.map(|row| row.dot(v)))
    }

    pub(super) fn gradient(self, d: [f64; 3]) -> DVec3 {
        self.dual[0] * d[0] + self.dual[1] * d[1] + self.dual[2] * d[2]
    }
}

/// Dimensionless columns shared by interchange and GPU upload. A missing
/// basis preserves the compact representation of axis-aligned uniform grids.
pub fn grid_basis(a: Args<'_>) -> Result<Option<[[f64; 3]; 3]>, String> {
    a.opt("basis")
        .map(|_| Frame::read(a).map(|f| f.axes.map(DVec3::to_array)))
        .transpose()
}

pub(super) fn basis_value(grid: Args<'_>) -> Result<Value, String> {
    match grid.opt("basis") {
        Some(v) => Ok(v.clone()),
        None => vector_list(&IDENTITY.map(DVec3::to_array), Unit::Number),
    }
}

pub(super) fn info(grid: Args<'_>, layout: &volume::Layout) -> Result<Value, String> {
    let axes = layout.frame.axes;
    let [x, y, z] = axes.map(|v| (v * layout.spacing).extend(0.));
    let m = DMat4::from_cols(x, y, z, layout.origin.extend(1.));
    Ok(Value::record([
        (
            "transform",
            vector_list(&m.to_cols_array_2d(), Unit::Number)?,
        ),
        ("background", grid.req("background")?.clone()),
        ("basis", basis_value(grid)?),
        (
            "voxel_size",
            numbers(axes.map(|v| v.length() * layout.spacing), Unit::Length)?,
        ),
    ]))
}

pub(super) fn set(args: Args<'_>, grid: Args<'_>) -> Result<Value, String> {
    let mut out = grid.map.clone();
    if let Some(transform) = args.opt("transform") {
        let m = matrices::read(transform)?;
        if !matrices::affine(&m) {
            return Err("expected an affine grid transform".into());
        }
        let axes = [m.x_axis, m.y_axis, m.z_axis].map(|v| v.truncate().to_array());
        out.insert("basis".into(), vector_list(&axes, Unit::Number)?);
        out.insert("spacing".into(), Value::length(1));
        out.insert(
            "origin".into(),
            numbers(m.w_axis.truncate().to_array(), Unit::Length)?,
        );
    } else {
        for key in ["origin", "spacing", "basis"] {
            if let Some(v) = args.opt(key) {
                out.insert(key.into(), v.clone());
            }
        }
    }
    let result = volume::Layout::new(Args::new(&out))?;
    // Absolute transforms use the OpenVDB affine determinant tolerance.
    // The dimensionless basis on its own has no physical scale.
    if args.opt("transform").is_some() && result.frame.det.abs() <= 3e-15 {
        return Err("grid transform is too close to singular".into());
    }
    Ok(Value::Record(out))
}
