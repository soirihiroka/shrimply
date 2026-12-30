//! Snapshot imported assets at the same hierarchy and skin transforms used by Ika.
use super::{geometry::Mesh, *};
use ika::core_3d::pose::evaluate_scene_primitives;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    match op {
        Op::ImageInfo => (
            vec![("texture", Type::Texture, true)],
            Type::record([("width", NUM), ("height", NUM), ("aspect", NUM)]),
        ),
        Op::ModelMeshes => (
            vec![
                ("model", Type::Model3D, true),
                ("pose", Type::Pose3D, false),
                ("dual_quat", Type::Bool, false),
            ],
            Type::list(Series::ty()),
        ),
        Op::BoneInfo => (
            vec![("pose", Type::Pose3D, true)],
            Type::record([
                ("names", Type::list(Type::String)),
                ("parents", Type::list(NUM)),
                ("positions", points_type(3, Unit::Length)),
                ("lengths", Type::list(LEN)),
                ("matrices", Type::list(Type::vec(Type::vec(NUM, 3), 4))),
            ]),
        ),
        _ => unreachable!(),
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::ImageInfo {
        let texture = a.texture("texture")?;
        let (w, h) = (texture.width(), texture.height());
        return Ok(Value::record([
            ("width", Value::scalar(w)),
            ("height", Value::scalar(h)),
            (
                "aspect",
                Value::scalar(crate::Fraction::from(w) / crate::Fraction::from(h)),
            ),
        ]));
    }
    if op == Op::BoneInfo {
        let pose = a.req("pose")?.pose_3d()?;
        let bones = &pose.skeleton.bones;
        reserve(point_cost(bones.len() * 7))?;
        let matrices = pose
            .pose
            .model_transforms(&pose.skeleton)
            .into_iter()
            .map(|m| DMat4::from_cols_array(&m.to_cols_array().map(f64::from)))
            .collect::<Vec<_>>();
        return Ok(Value::record([
            (
                "names",
                Value::List(
                    bones
                        .iter()
                        .map(|b| Value::String(b.name.as_ref().into()))
                        .collect(),
                ),
            ),
            (
                "parents",
                Value::List(
                    bones
                        .iter()
                        .map(|b| Value::scalar(b.parent.map_or(-1, |i| i as i64)))
                        .collect(),
                ),
            ),
            (
                "positions",
                vector_list(
                    &matrices
                        .iter()
                        .map(|m| m.w_axis.truncate().to_array())
                        .collect::<Vec<_>>(),
                    Unit::Length,
                )?,
            ),
            (
                "lengths",
                numbers(bones.iter().map(|b| f64::from(b.length)), Unit::Length)?,
            ),
            (
                "matrices",
                super::super::mesh_shader::models_value(&matrices)?,
            ),
        ]));
    }
    let asset = &a.req("model")?.model_3d()?.asset;
    let pose = a.get("pose").map(Value::pose_3d).transpose()?;
    if pose.is_some_and(|p| asset.primary_skeleton() != Some(p.skeleton.as_ref())) {
        return Err("retarget pose to the model skeleton first".into());
    }
    let mut count = 0;
    for node in &asset.nodes {
        let Some(id) = node.mesh else { continue };
        let mesh = asset.meshes.get(id).ok_or("invalid model mesh index")?;
        for p in &mesh.primitives {
            count += 1;
            if p.vertex_count() > MAX_POINTS
                || p.triangle_count() > MAX_POINTS
                || count > MAX_POINTS
            {
                return Err("model exceeds editable mesh limits".into());
            }
            let mut budget = point_cost(5 + p.vertex_count() * 3 + p.triangle_count());
            budget.work = budget.work.saturating_mul(32 + p.morph_targets.len());
            reserve(budget)?;
        }
    }
    if count == 0 {
        return Err("model contains no mesh primitives".into());
    }
    let mut result = Vec::with_capacity(count);
    let mut textures = std::collections::BTreeMap::new();
    for part in
        evaluate_scene_primitives(asset, pose.map(|p| &p.pose), a.bool_or("dual_quat", false)?)
    {
        let src = part.primitive;
        let world = part.node_world;
        let points = part
            .positions()
            .iter()
            .map(|&p| world.transform_point3(p).to_array().map(f64::from))
            .collect::<Vec<_>>();
        let flip = panko::Mat3::from_mat4(world).determinant() < 0.;
        let (tris, rem) = src.indices.as_chunks::<3>();
        if !rem.is_empty() || src.indices.iter().any(|&i| i as usize >= points.len()) {
            return Err("invalid model triangles".into());
        }
        let faces = tris
            .iter()
            .map(|tri| {
                let mut f = tri.map(|i| i as usize);
                if flip {
                    f.swap(1, 2)
                }
                f
            })
            .collect();
        let mut style = ArgMap::new();
        let material = src.material.and_then(|i| asset.materials.get(i));
        let uvs = if let Some(map) = material.and_then(|m| m.base_color_texture) {
            use ika::core_3d::asset::WrapMode;
            for (key, mode) in [("repeat_x", map.wrap_u), ("repeat_y", map.wrap_v)] {
                if mode == WrapMode::MirroredRepeat {
                    return Err("editable meshes do not support mirror wrapping".into());
                }
                style.insert(key.into(), Value::Bool(mode == WrapMode::Repeat));
            }
            let texture = match textures.entry(map.texture) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let t = asset
                        .textures
                        .get(map.texture)
                        .ok_or("missing base color texture")?;
                    entry.insert(Value::Texture(std::sync::Arc::new(
                        super::super::texture::Texture::new(t.width, t.height, t.rgba8.clone())?,
                    )))
                }
            };
            style.insert("texture".into(), texture.clone());
            let coords = match map.uv_set {
                0 => &src.uv0,
                1 => &src.uv1,
                _ => return Err("unsupported texture coordinate set".into()),
            };
            if coords.len() != points.len() {
                return Err("missing texture coordinates".into());
            }
            let (s, c) = map.rotation.sin_cos();
            coords
                .iter()
                .map(|p| {
                    let x = p.x * map.scale.x;
                    let y = p.y * map.scale.y;
                    [map.offset.x + c * x - s * y, map.offset.y + s * x + c * y].map(f64::from)
                })
                .collect::<Vec<_>>()
        } else {
            src.uv0
                .iter()
                .map(|p| p.to_array().map(f64::from))
                .collect::<Vec<_>>()
        };
        if [uvs.len(), part.normals().len()]
            .iter()
            .any(|&n| n != 0 && n != points.len())
        {
            return Err("invalid model attribute length".into());
        }
        if !part.normals().is_empty() {
            let normal = world.normal_matrix();
            let normals = part
                .normals()
                .iter()
                .map(|&n| (normal * n).normalize_or_zero().to_array().map(f64::from))
                .collect::<Vec<_>>();
            style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
        }
        let color = material.map_or([1.; 4], |m| m.base_color.to_array());
        style.insert(
            "fill".into(),
            Value::Color(super::super::color::from_rgba(color)?),
        );
        style.insert("lit".into(), Value::Bool(material.is_none_or(|m| !m.unlit)));
        result.push(Mesh { points, faces, uvs }.finish(&style)?);
    }
    Ok(Value::List(result.into()))
}
