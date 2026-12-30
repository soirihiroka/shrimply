//! Exchange finite scalar lattices with sparse OpenVDB archives.
use super::{Limits, consume};
use ebi_core::{
    Type, Unit, Value,
    args::Args,
    math::{
        from_visual_f64,
        projection::{output_vector, read_vector},
        spatial::{Op, grid_size, voxel_count},
        to_f64,
    },
};
use openvdb::{AnyGrid, Coord, DoubleGrid, Grid, Transform, Vec3d, Vec3i, io};
use std::collections::HashSet;

// Preserve inactive borders when an archive returns from another application.
const EXTENT: &str = "ebi_size";

pub(super) fn decode(bytes: &[u8], ty: &Type, mut limits: Limits) -> Result<Value, String> {
    let single = *ty == Op::GridField.signature().1;
    if !single && *ty != Op::StoreGrid.signature().1 {
        return Err("read VDB as FieldToGrid3D or VolumeGrids3D".into());
    }
    let archive = io::Stream::read(bytes).map_err(|e| format!("VDB: {e}"))?;
    if archive.grids.is_empty() || (single && archive.grids.len() != 1) {
        return Err("expected one VDB grid or a nonempty VolumeGrids3D archive".into());
    }
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    for item in &archive.grids {
        let grid = item.as_ref().ok_or("unsupported OpenVDB grid type")?;
        let value = match grid {
            AnyGrid::Float(g) => sample(g, &mut limits, f64::from),
            AnyGrid::Double(g) => sample(g, &mut limits, |x| x),
            AnyGrid::Int32(g) => sample(g, &mut limits, f64::from),
            AnyGrid::Bool(g) | AnyGrid::Mask(g) => {
                sample(g, &mut limits, |v| f64::from(u8::from(v)))
            }
            _ => return Err("expected float, double, int32, bool or mask VDB grid".into()),
        }?;
        if single {
            return Ok(value);
        }
        if grid.name().is_empty() || !names.insert(grid.name()) {
            return Err("expected unique nonempty VDB grid names".into());
        }
        entries.push(Value::record([
            ("name", Value::String(grid.name().into())),
            ("grid", value),
        ]));
    }
    Ok(Value::List(entries.into()))
}

fn sample<T: openvdb::Value>(
    grid: &Grid<T>,
    limits: &mut Limits,
    scalar: impl Fn(T) -> f64,
) -> Result<Value, String> {
    let t = grid.transform();
    let spacing = grid
        .uniform_voxel_size()
        .filter(|s| s.is_finite() && *s > 0.)
        .ok_or("expected uniform VDB voxel spacing")?;
    for axis in 0..3 {
        let mut unit = [0.; 3];
        unit[axis] = 1.;
        let basis = t
            .map()
            .apply_jacobian(Vec3d::new(unit[0], unit[1], unit[2]))
            .0;
        if !t.is_linear()
            || basis
                .into_iter()
                .zip(unit)
                .any(|(v, u)| !v.is_finite() || (v / spacing - u).abs() > 1e-9)
        {
            return Err("expected axis-aligned VDB grid with positive uniform scale".into());
        }
    }
    let bounds = grid.eval_active_voxel_bbox();
    let (min, size) = if let Some(size) = grid.metadata().get(EXTENT).and_then(|v| v.as_vec3i()) {
        if !bounds.is_empty() && (0..3).any(|k| bounds.min.0[k] < 0 || bounds.max.0[k] >= size.0[k])
        {
            return Err("active voxels outside stored VDB extent".into());
        }
        ([0; 3], size.0.map(|d| d.max(0) as usize))
    } else {
        if bounds.is_empty() {
            return Err("empty VDB grid has no extent".into());
        }
        (
            bounds.min.0,
            std::array::from_fn(|k| {
                (i64::from(bounds.max.0[k]) - i64::from(bounds.min.0[k]) + 1).max(2) as usize
            }),
        )
    };
    let n = voxel_count(size)?;
    consume(
        &mut limits.max_values,
        n * 2 + 12,
        "VDB exceeds value limit",
    )?;
    let origin = t.index_to_world_coord(Coord(min));
    let mut values = Vec::with_capacity(n);
    let mut active = Vec::with_capacity(n);
    let accessor = grid.accessor();
    for coord in coordinates(size) {
        let mut xyz = min;
        for (v, i) in xyz.iter_mut().zip(coord.0) {
            *v = v.checked_add(i).ok_or("VDB voxel coordinate overflow")?
        }
        let (value, on) = accessor.probe_value(&Coord(xyz));
        values.push(scalar(value));
        active.push(Value::Bool(on));
    }
    Ok(Value::record([
        ("origin", output_vector(origin.0, Unit::Length)?),
        ("size", output_vector(size.map(|n| n as f64), Unit::Number)?),
        ("spacing", Value::length(from_visual_f64(spacing)?)),
        (
            "background",
            Value::scalar(from_visual_f64(scalar(*grid.background()))?),
        ),
        ("values", output_vector(values, Unit::Number)?),
        ("active", Value::List(active.into())),
    ]))
}

fn coordinates([nx, ny, nz]: [usize; 3]) -> impl Iterator<Item = Coord> {
    (0..nz).flat_map(move |z| {
        (0..ny).flat_map(move |y| (0..nx).map(move |x| Coord::new(x as i32, y as i32, z as i32)))
    })
}

pub fn bake_vdb(value: &Value, mut limits: Limits) -> Result<Vec<u8>, String> {
    let mut tree_budget = limits.max_bytes;
    let mut grids = Vec::new();
    let mut names = HashSet::new();
    let mut add = |name: &str, grid: &Value| -> Result<(), String> {
        consume(
            &mut tree_budget,
            name.len().saturating_mul(3),
            "VDB names exceed byte limit",
        )?;
        if name.is_empty() || !names.insert(name.to_owned()) {
            return Err("expected unique nonempty VDB grid names".into());
        }
        ebi_core::validate_value(&Op::GridField.signature().1, grid)?;
        let a = Args::new(grid.fields()?);
        let (size, n) = grid_size(a)?;
        consume(
            &mut limits.max_values,
            n * 2 + 12,
            "VDB exceeds value limit",
        )?;
        // OpenVDB 5/4/3 topology. Budget for leaf blocks and internal tiles
        // before inserting even a very narrow field with a large footprint.
        for (width, slots) in [(8, 512), (128, 4096), (4096, 32768)] {
            let nodes = size
                .map(|d| d.div_ceil(width))
                .into_iter()
                .product::<usize>();
            consume(
                &mut tree_budget,
                nodes.saturating_mul(slots * 16),
                "VDB tree exceeds byte limit",
            )?;
        }
        let values = a.list("values")?;
        let active = a.list("active")?;
        if values.len() != n || active.len() != n {
            return Err("expected one value and flag per voxel".into());
        }
        let [x, y, z] = read_vector(a.req("origin")?, Unit::Length)?;
        let mut transform = Transform::linear(a.positive_f64("spacing", 0.)?);
        transform.post_translate(Vec3d::new(x, y, z));
        let background = a.f64("background")?;
        let mut out = DoubleGrid::new(background)
            .with_transform(transform)
            .with_name(name);
        let [nx, ny, nz] = size.map(|n| n as i32);
        out.insert_meta(EXTENT, Vec3i::new(nx, ny, nz));
        for ((coord, v), on) in coordinates(size).zip(values).zip(active) {
            let x = to_f64(v.number()?.value)?;
            if on.boolean()? {
                out.set_value(&coord, x)
            } else if x != background {
                out.tree_mut().set_value_off(&coord, x)
            }
        }
        grids.push(AnyGrid::Double(out));
        Ok(())
    };
    if let Value::List(entries) = value {
        if entries.is_empty() {
            return Err("cannot bake an empty VDB archive".into());
        }
        for item in entries.iter() {
            let a = Args::new(item.fields()?);
            add(a.str("name")?, a.req("grid")?)?;
        }
    } else {
        add("density", value)?
    }
    let mut bytes = super::Output(Vec::new(), limits.max_bytes);
    io::write_to(&mut bytes, &grids, &Default::default(), &Default::default())
        .map_err(|e| format!("VDB: {e}"))?;
    Ok(bytes.0)
}
